//! Le impostazioni di ludusd, dell'agente e del gateway (ARCHITETTURA §2, «Impostazioni»): il valore iniziale viene dal catalogo o dai
//! file di configurazione, sopra c'è la scelta del proprietario (`~/.config/ludus/settings.json`) e sopra ancora una variabile `LUDUS_*`.
//! Qui si leggono e si scrivono; chi le applica al demone vivo è `server/settings.rs`.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use ludus_pad::mixer::{MAX_ACTIONS_PER_S, PS_LONG_MS};
use ludus_proto::settings::{Held, Reader, Safeguard, SettingRow, Settings};
use ludus_settings::{catalog, Edits, Place, Setting};
use serde_json::{json, Value};

use crate::clips::ClipConfig;
use crate::config::LifeConfig;
use crate::guard::LOOK_TTL_MS;
use crate::owner::{Policy, ASSIST_TTL_S};
use crate::power::{MAX_PER_DAY, MIN_GAP_S};

pub const GIB: f64 = (1u64 << 30) as f64;
const GB: f64 = 1e9;

pub fn default_path() -> PathBuf {
    crate::config::default_path().with_file_name("settings.json")
}

pub struct Desk {
    path: PathBuf,
    catalog: Vec<Setting>,
    /// Il valore iniziale di ogni voce, nell'ordine del catalogo.
    starts: HashMap<String, Value>,
    /// Le variabili d'ambiente di ludusd, lette all'avvio.
    mine: BTreeMap<String, Held>,
    /// Quelle di chi è venuto a leggere, com'erano all'ultima lettura.
    others: HashMap<Reader, Vec<Held>>,
}

impl Desk {
    /// `env` legge una variabile d'ambiente. Una variabile sbagliata è un errore, come prima che ci fossero le impostazioni.
    pub fn new(path: PathBuf, life: Option<&LifeConfig>, clips: Option<&ClipConfig>, env: &dyn Fn(&str) -> Option<String>) -> Result<Self, String> {
        let catalog: Vec<Setting> = catalog().into_iter().filter(|s| s.place == Place::Daemon).collect();
        let starts = catalog.iter().map(|s| (s.id.clone(), start(s, life, clips))).collect();
        let mut mine = BTreeMap::new();
        let mut hold = |setting: &str, var: &str, value: Value| drop(mine.insert(setting.to_owned(), Held { setting: setting.into(), var: var.into(), value }));
        if let Some(v) = env("LUDUS_OWNER") {
            Policy::parse(&v).map_err(|e| format!("LUDUS_OWNER={e}"))?;
            hold("owner.policy", "LUDUS_OWNER", json!(v));
        }
        for (setting, var) in [("rec.session_gib", "LUDUS_REC_SESSION_MAX_BYTES"), ("rec.total_gib", "LUDUS_REC_TOTAL_MAX_BYTES")] {
            if let Some(v) = env(var) {
                let bytes: u64 = v.parse().map_err(|e| format!("{var}: {e}"))?;
                hold(setting, var, json!(bytes as f64 / GIB));
            }
        }
        Ok(Self { path, catalog, starts, mine, others: HashMap::new() })
    }

    fn setting(&self, id: &str) -> Result<&Setting, String> {
        self.catalog.iter().find(|s| s.id == id).ok_or_else(|| format!("«{id}» non è un'impostazione di ludusd"))
    }

    /// Il valore in uso. Errore se il file c'è e non si legge.
    pub fn value(&self, id: &str) -> Result<Value, String> {
        if let Some(h) = self.mine.get(id) {
            return Ok(h.value.clone());
        }
        let setting = self.setting(id)?;
        Ok(Edits::load(&self.path)?.current(setting, &self.starts[id]).value)
    }

    fn number(&self, id: &str) -> Result<f64, String> {
        self.value(id)?.as_f64().ok_or_else(|| format!("«{id}» non è un numero"))
    }

    pub fn policy(&self) -> Result<Policy, String> {
        Policy::parse(self.value("owner.policy")?.as_str().unwrap_or_default())
    }

    /// Byte per una registrazione e per tutte.
    pub fn rec_bytes(&self) -> Result<(u64, u64), String> {
        Ok(((self.number("rec.session_gib")? * GIB) as u64, (self.number("rec.total_gib")? * GIB) as u64))
    }

    /// Le scelte sulla PS5 al posto di ciò che dice `ludusd.json`.
    pub fn tune_life(&self, life: &mut LifeConfig) -> Result<(), String> {
        let text = |id: &str| self.value(id).map(|v| v.as_str().map(str::to_owned));
        life.host = text("ps5.host")?.unwrap_or_else(|| life.host.clone());
        life.nick = text("ps5.nick")?.unwrap_or_else(|| life.nick.clone());
        life.wake_timeout_s = Some(self.number("ps5.wake")? as u64);
        Ok(())
    }

    pub fn tune_clips(&self, clips: &mut ClipConfig) -> Result<(), String> {
        clips.cap_bytes = (self.number("clips.inbox_gb")? * GB) as u64;
        clips.keep_free_bytes = (self.number("clips.free_gb")? * GB) as u64;
        Ok(())
    }

    /// Chi legge per usarle dice quali gli impone il suo ambiente: la finestra lo scrive accanto alla voce.
    pub fn told(&mut self, by: Reader, held: Vec<Held>) {
        self.others.insert(by, held);
    }

    pub fn list(&self) -> Result<Settings, String> {
        let edits = Edits::load(&self.path)?;
        let held = |id: &str| self.mine.get(id).or_else(|| self.others.values().flatten().find(|h| h.setting == id)).cloned();
        let rows = self.catalog.iter().map(|s| {
            let first = &self.starts[&s.id];
            let now = edits.current(s, first);
            SettingRow {
                setting: s.id.clone(),
                start: (now.mine || now.refused.is_some()).then(|| first.clone()),
                value: now.value,
                mine: now.mine,
                advice_was: now.advice_was,
                refused: now.refused,
                held: held(&s.id),
            }
        });
        Ok(Settings { rows: rows.collect(), safeguards: safeguards() })
    }

    /// `None` = torna al valore iniziale.
    pub fn put(&self, id: &str, value: Option<Value>) -> Result<(), String> {
        let (setting, first) = (self.setting(id)?, self.starts.get(id).unwrap_or(&Value::Null));
        let mut edits = Edits::load(&self.path)?;
        match value {
            Some(_) if first.is_null() => return Err(format!("«{}»: prima va collegata la PS5 (manca ludusd.json)", setting.name)),
            Some(value) => edits.set(setting, first, value)?,
            None => edits.reset(id),
        }
        edits.save(&self.path)
    }
}

/// Il catalogo dà il valore iniziale; i file di configurazione, scritti da chi installa, lo cambiano.
fn start(s: &Setting, life: Option<&LifeConfig>, clips: Option<&ClipConfig>) -> Value {
    let configured = match s.id.as_str() {
        "ps5.host" => life.map(|l| json!(l.host)),
        "ps5.nick" => life.map(|l| json!(l.nick)),
        "ps5.wake" => life.and_then(|l| l.wake_timeout_s).map(|n| json!(n)),
        "clips.inbox_gb" => clips.map(|c| json!(c.cap_bytes as f64 / GB)),
        "clips.free_gb" => clips.map(|c| json!(c.keep_free_bytes as f64 / GB)),
        _ => None,
    };
    configured.or_else(|| s.start.clone()).unwrap_or_default()
}

fn safeguards() -> Vec<Safeguard> {
    let row = |name: &str, value: String, why: &str| Safeguard { name: name.into(), value, why: why.into() };
    vec![
        row("Acquisti", "mai senza la tua approvazione".into(), "Sulle schermate di pagamento il tasto X resta bloccato finché non approvi, e solo per il tempo che dai."),
        row("Scartare o smontare oggetti", "mai senza la tua approvazione".into(), "Ciò che il gioco distrugge non torna."),
        row(
            "Riposi della PS5",
            format!("almeno {} minuti fra uno e l'altro, al più {MAX_PER_DAY} in 24 ore", MIN_GAP_S / 60),
            "Accenderla e spegnerla di continuo la consuma.",
        ),
        row("Conferme dell'agente", format!("una per immagine guardata negli ultimi {} secondi", LOOK_TTL_MS / 1000), "L'agente preme X solo dopo aver guardato lo schermo e detto cosa si aspetta."),
        row("Tasto PS", format!("mai tenuto per {PS_LONG_MS} millisecondi"), "Tenuto a lungo apre il menu che spegne la console."),
        row("Azioni al secondo", format!("al più {MAX_ACTIONS_PER_S}"), "Un errore non può inondare il gioco di tasti."),
        row("Assistenza accesa a mano", format!("al più {} ore", ASSIST_TTL_S / 3600), "Poi si spegne da sola. Gli interruttori di un gioco invece restano come li lasci."),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIFE: &str = r#"{"host":"ps5.test","nick":"Salotto","key_file":"/segreto/chiave","passcode":"4321"}"#;

    fn desk(dir: &tempfile::TempDir, env: &[(&str, &str)]) -> Result<Desk, String> {
        let life: LifeConfig = serde_json::from_str(LIFE).unwrap();
        let env = |k: &str| env.iter().find(|e| e.0 == k).map(|e| e.1.to_owned());
        Desk::new(dir.path().join("settings.json"), Some(&life), None, &env)
    }

    #[test]
    fn untouched_everything_is_as_before() {
        let dir = tempfile::tempdir().unwrap();
        let d = desk(&dir, &[]).unwrap();
        assert_eq!(d.policy(), Ok(Policy::Observe));
        assert_eq!(d.rec_bytes(), Ok((20 << 30, 50 << 30)));
        let mut life: LifeConfig = serde_json::from_str(LIFE).unwrap();
        let before = life.wake_timeout();
        d.tune_life(&mut life).unwrap();
        assert_eq!((life.host.as_str(), life.nick.as_str(), life.wake_timeout()), ("ps5.test", "Salotto", before));
        let mut clips: ClipConfig = serde_json::from_str(r#"{"dir":"/x"}"#).unwrap();
        let (cap, free) = (clips.cap_bytes, clips.keep_free_bytes);
        d.tune_clips(&mut clips).unwrap();
        assert_eq!((clips.cap_bytes, clips.keep_free_bytes), (cap, free));
        assert!(!dir.path().join("settings.json").exists());
    }

    #[test]
    fn a_variable_wins_and_says_so_while_the_choice_stays_written() {
        let dir = tempfile::tempdir().unwrap();
        let mut d = desk(&dir, &[("LUDUS_OWNER", "precedence"), ("LUDUS_REC_TOTAL_MAX_BYTES", "1073741824")]).unwrap();
        d.put("owner.policy", Some(json!("off"))).unwrap();
        assert_eq!((d.policy(), d.rec_bytes()), (Ok(Policy::Precedence), Ok((20 << 30, 1 << 30))));
        let row = |d: &Desk, id: &str| d.list().unwrap().rows.into_iter().find(|r| r.setting == id).unwrap();
        let policy = row(&d, "owner.policy");
        assert_eq!((policy.value, policy.held.unwrap().var.as_str()), (json!("off"), "LUDUS_OWNER"));
        // L'agente dice la sua a ogni lettura: quella nuova sostituisce la vecchia.
        let walks = Held { setting: "agent.walks".into(), var: "LUDUS_WALK".into(), value: json!(true) };
        d.told(Reader::Agent, vec![walks.clone()]);
        assert_eq!(row(&d, "agent.walks").held, Some(walks));
        d.told(Reader::Agent, vec![]);
        assert_eq!(row(&d, "agent.walks").held, None);
        assert!(desk(&dir, &[("LUDUS_OWNER", "si")]).is_err() && desk(&dir, &[("LUDUS_REC_TOTAL_MAX_BYTES", "tanti")]).is_err());
    }

    #[test]
    fn the_key_and_the_pin_never_leave() {
        let dir = tempfile::tempdir().unwrap();
        let said = ludus_proto::to_line(&desk(&dir, &[]).unwrap().list().unwrap());
        assert!(said.contains("ps5.test") && !said.contains("segreto") && !said.contains("4321"), "{said}");
    }

    #[test]
    fn an_unreadable_file_stops_reading_and_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let d = desk(&dir, &[]).unwrap();
        std::fs::write(dir.path().join("settings.json"), "{rotto").unwrap();
        assert!(d.list().is_err() && d.rec_bytes().is_err() && d.put("agent.turns", Some(json!(40))).is_err());
        assert_eq!(std::fs::read_to_string(dir.path().join("settings.json")).unwrap(), "{rotto");
    }

    #[test]
    fn without_a_ps5_there_is_nothing_to_point_elsewhere() {
        let dir = tempfile::tempdir().unwrap();
        let d = Desk::new(dir.path().join("settings.json"), None, None, &|_| None).unwrap();
        assert!(d.put("ps5.host", Some(json!("altra"))).unwrap_err().contains("ludusd.json"));
        assert!(d.put("gear.scope", Some(json!("all"))).is_err(), "una voce di un gioco non è di ludusd");
    }
}
