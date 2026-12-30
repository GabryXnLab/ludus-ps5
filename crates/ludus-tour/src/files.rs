//! Una lettura dal vivo, dai file del gioco all'inventario salvato.

use std::path::{Path, PathBuf};
use std::time::Instant;

use ludus_gear::goal::GoalGuide;
use ludus_gear::labels::{Label, Wanted};
use ludus_gear::{store, Catalog, GameProfile, Gear, Inventory};
use ludus_sense::cascade::ProcessOcr;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{merge, Ask, Live, Ludusd, RoleReport, Rule, Screens, Stock, Tagged, Tour};

/// Le cartelle di un gioco: i dati del repo e quelli che non vanno in git.
#[derive(Clone, Debug)]
pub struct Files {
    pub games: PathBuf,
    pub data: PathBuf,
}

/// L'ultima lettura (`reading.json`), con ciò che non è stato capito.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Reading {
    pub seconds: f64,
    pub roles: Vec<RoleReport>,
    /// Nomi a schermo che il catalogo non conosce: non letti.
    pub skipped: Vec<String>,
    /// Perché si è fermata prima della fine.
    pub error: Option<String>,
}

impl Reading {
    pub fn doubts(&self) -> usize {
        self.roles.iter().map(|r| r.doubts.len()).sum()
    }
}

impl Files {
    pub fn screens(&self) -> Result<Screens, String> {
        Screens::parse(&text(&self.games.join("screens.json"))?)
    }

    /// Il verdetto sui pezzi liberi mai potenziati, da ciò che è già in memoria: (pezzo, etichetta, a chi serve). Non tocca il gioco.
    pub fn classify(&self) -> Result<Vec<(Gear, Label, Vec<String>)>, String> {
        let (profile, inventory, wanted) = self.wanted()?;
        let name = |id: &String| inventory.roles.iter().find(|r| r.id == *id).map_or(id.clone(), |r| r.name.clone());
        let fresh = inventory.gear.iter().filter(|g| g.equipped_by.is_none() && g.level == 0);
        Ok(fresh.map(|g| (g.clone(), wanted.fresh(&profile, g), wanted.roles(g).map(name).collect())).collect())
    }

    /// Di un set, chi vuole cosa: (slot, principale, nomi).
    pub fn wants_of(&self, set: &str) -> Result<Vec<(String, String, Vec<String>)>, String> {
        let (_, inventory, wanted) = self.wanted()?;
        let name = |id: &String| inventory.roles.iter().find(|r| r.id == *id).map_or(id.clone(), |r| r.name.clone());
        Ok(wanted.of_set(set).map(|(slot, main, roles)| (slot.to_owned(), main.to_owned(), roles.iter().map(name).collect())).collect())
    }

    fn wanted(&self) -> Result<(GameProfile, Inventory, Wanted), String> {
        let profile = GameProfile::parse(&text(&self.games.join("profile.json"))?)?;
        let catalog: Catalog = json(&self.data.join("catalog.json"))?;
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun inventario: prima si leggono i personaggi")?;
        let mut guides = catalog.guides;
        let more = self.data.join("goal_guides.json");
        if more.exists() {
            guides.extend(json::<Vec<GoalGuide>>(&more)?.iter().map(GoalGuide::wants));
        }
        let wanted = Wanted::new(&profile, &guides, &inventory);
        Ok((profile, inventory, wanted))
    }

    /// Legge dalla lista del gioco i pezzi che la guida di `role` vorrebbe negli `slots`; i liberi vanno nell'inventario.
    pub fn stock_live(&self, role: &str, slots: &[String], emit: &mut dyn FnMut(&Stock)) -> Result<(), String> {
        let catalog: Catalog = json(&self.data.join("catalog.json"))?;
        let id = catalog.roles.iter().find(|r| r.name == role).map(|r| &r.id).ok_or_else(|| format!("«{role}» non è nel catalogo"))?;
        let guide = catalog.guides.iter().find(|g| g.role == *id).ok_or_else(|| format!("nessuna guida per {role}"))?;
        let asks: Vec<Ask> = slots.iter().map(|s| Ask::from_guide(guide, s).ok_or_else(|| format!("la guida di {role} tace su {s}"))).collect::<Result<_, _>>()?;
        self.asks_live(role, &asks, emit)
    }

    /// Lo stesso con richieste qualsiasi: la lista è uguale per tutti, `role` è solo da dove ci si entra.
    pub fn asks_live(&self, role: &str, asks: &[Ask], emit: &mut dyn FnMut(&Stock)) -> Result<(), String> {
        let screens = self.screens()?;
        let profile = GameProfile::parse(&text(&self.games.join("profile.json"))?)?;
        let catalog: Catalog = json(&self.data.join("catalog.json"))?;
        let path = self.data.join("inventory.json");
        let mut inventory = store::load(&path)?.unwrap_or_default();
        let (console, shot) = live(screens.size);
        let mut unsaved = None;
        let end = Tour { screens: &screens, profile: &profile, catalog: &catalog, console, player: None }.stock(role, asks, &mut |stock| {
            stock.merge(&mut inventory);
            unsaved = store::save(&path, &inventory).err().or(unsaved.take());
            emit(&stock);
        });
        let _ = std::fs::remove_file(&shot);
        end.and(unsaved.map_or(Ok(()), Err))
    }

    /// Le etichette ai pezzi di `ask` (senza `apply` dice solo quali). Nell'inventario va ciò che si è riletto a schermo.
    pub fn tag_live(&self, role: &str, ask: &Ask, apply: bool, most: u32, seen: &mut dyn FnMut(&Tagged)) -> Result<(), String> {
        let screens = self.screens()?;
        let (profile, mut inventory, wanted) = self.wanted()?;
        let catalog: Catalog = json(&self.data.join("catalog.json"))?;
        let rule = Rule { wanted: &wanted, roles_complete: inventory.roles_complete, apply, most };
        let (console, shot) = live(screens.size);
        let mut saved = Ok(());
        let end = Tour { screens: &screens, profile: &profile, catalog: &catalog, console, player: None }.tag(role, ask, &rule, seen, &mut |stock| {
            stock.merge(&mut inventory);
            saved = store::save(&self.data.join("inventory.json"), &inventory);
        });
        let _ = std::fs::remove_file(&shot);
        end.and(saved)
    }

    /// Legge i personaggi di `wanted` (tutti, se vuoto) e salva dopo ognuno: un'interruzione non perde i precedenti.
    /// Con `resume` si finisce un giro interrotto: chi è già in `reading.json` non si rilegge.
    pub fn read_live(&self, wanted: &[String], resume: bool, emit: &mut dyn FnMut(&RoleReport, &Inventory)) -> Result<Reading, String> {
        let screens = self.screens()?;
        let profile = GameProfile::parse(&text(&self.games.join("profile.json"))?)?;
        let catalog: Catalog = json(&self.data.join("catalog.json"))?;
        let path = self.data.join("inventory.json");
        // Un inventario illeggibile ferma tutto qui: salvarci sopra cancellerebbe ciò che conteneva.
        let mut inventory = store::load(&path)?.unwrap_or_default();
        let (console, shot) = live(screens.size);
        let (start, mut reading, mut unsaved) = (Instant::now(), Reading::default(), None);
        if resume {
            let before: Reading = json(&self.data.join("reading.json"))?;
            if before.error.is_none() {
                return Err("l'ultima lettura era finita: non c'è nulla da riprendere".into());
            }
            reading.roles = before.roles;
        }
        let done: Vec<String> = reading.roles.iter().map(|r| r.role.id.clone()).collect();
        let mut tour = Tour { screens: &screens, profile: &profile, catalog: &catalog, console, player: None };
        let mut keep = |report: RoleReport| {
            merge(&mut inventory, &report);
            unsaved = store::save(&path, &inventory).err().or(unsaved.take());
            emit(&report, &inventory);
            reading.roles.push(report);
        };
        let end = if resume { tour.resume(&done, &mut keep) } else { tour.run(wanted, &mut keep) };
        let _ = std::fs::remove_file(&shot);
        reading.seconds = start.elapsed().as_secs_f64();
        match end {
            Ok(skipped) => {
                (reading.skipped, reading.error) = (skipped, unsaved);
                if wanted.is_empty() {
                    inventory.roles_complete = reading.skipped.is_empty();
                    reading.error = store::save(&path, &inventory).err().or(reading.error.take());
                }
            }
            Err(error) => reading.error = Some(error),
        }
        let written = serde_json::to_vec_pretty(&reading).map_err(|e| e.to_string());
        let written = written.and_then(|w| std::fs::write(self.data.join("reading.json"), w).map_err(|e| e.to_string()));
        match reading.error.clone().or(written.err()) {
            Some(error) => Err(error),
            None => Ok(reading),
        }
    }
}

/// La console vera, e il file dove passano i fotogrammi.
fn live(size: [u32; 2]) -> (Live, PathBuf) {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let shot = runtime.join(format!("ludus-tour-{}.png", std::process::id()));
    let console = Live::new(Ludusd { socket: ludus_proto::socket_path() }, ocr(), shot.clone(), size);
    (console, shot)
}

/// L'OCR dell'harness (`LUDUS_OCR`, `LUDUS_UV`, come per ludusd). `LD_LIBRARY_PATH` è quello della finestra: a Python
/// darebbe librerie sbagliate.
fn ocr() -> ProcessOcr {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let dir = std::env::var("LUDUS_OCR").unwrap_or_else(|_| home.join(".local/share/ludus/ocr-harness").display().to_string());
    let uv = std::env::var("LUDUS_UV").unwrap_or_else(|_| "uv".into());
    let cmd = ["env", "-u", "LD_LIBRARY_PATH", &uv, "run", "-q", "--group", "ocr", "--directory", &dir, "python", "-m", "ludus.ocr_server"];
    ProcessOcr::new(cmd.map(String::from).to_vec())
}

fn text(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn json<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    serde_json::from_str(&text(path)?).map_err(|e| format!("{}: {e}", path.display()))
}
