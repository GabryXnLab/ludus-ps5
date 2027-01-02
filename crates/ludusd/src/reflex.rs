//! Riflessi in ludusd (traccia D, DB.6; ARCHITETTURA §6): le regole di `assist on --rules …` si caricano una volta
//! dal workspace, poi ogni blocco PCM passa dal motore (`ludus_reflex::Engine`) e uno scatto diventa un passo che
//! `server/assist.rs` manda al guardrail e al mixer. Qui niente I/O dopo il carico: il ciclo veloce non legge file.

use std::path::{Path, PathBuf};

use ludus_proto::command::ReflexInfo;
use ludus_proto::event::SafetyReason;
use ludus_proto::lan::Action;
use ludus_proto::EventKind;
use ludus_reflex::{Do, Engine, Outcome};

use crate::held::Held;
use crate::reflex_cli::load_rule;
use crate::sound_cli::load_sample;

/// Motore armato dall'assistenza: esiste solo fra `assist on` e spegnimento o scadenza.
pub struct Armed {
    pub engine: Engine,
    /// Ombra: si annota `reflex.fired` con `shadow: true` e non si preme.
    pub shadow: bool,
    /// Scatti che aspettano la lettura della schermata: stanno qui perché finiscano con l'armamento che li ha fatti.
    pub held: Vec<Held>,
}

impl Armed {
    pub fn new(engine: Engine, shadow: bool) -> Armed {
        Armed { engine, shadow, held: Vec::new() }
    }
}

/// `$LUDUS_WORKSPACE` (predefinito `~/ludus-workspace`, come l'harness): base dei percorsi di `--rules`.
pub fn workspace() -> PathBuf {
    std::env::var_os("LUDUS_WORKSPACE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("ludus-workspace"))
}

/// Carica le regole (percorsi relativi a `ws` o assoluti, con o senza `.json`) e i loro campioni al tempo `t_ms`.
/// Una regola che non si carica, o che non è `assist: true`, fa fallire tutto: in assistenza gira solo ciò che il
/// proprietario ha dichiarato, e un carico a metà sembrerebbe acceso senza esserlo. Levette, PS e durata oltre 1 s
/// li rifiuta `Engine::add`.
pub fn load(ws: &Path, rules: &[String], t_ms: u64) -> Result<Engine, String> {
    let mut engine = Engine::new();
    for r in rules {
        add(&mut engine, ws, r, t_ms)?;
    }
    if let Some(id) = engine.unknown_fired().first() {
        return Err(format!("una condizione `fired` nomina «{id}», che non è fra le regole caricate"));
    }
    Ok(engine)
}

/// Una sola regola di `load`.
pub fn add(engine: &mut Engine, ws: &Path, r: &str, t_ms: u64) -> Result<(), String> {
    let (rule, sounds) = load_rule(&ws.join(r))?;
    if !rule.assist {
        return Err(format!("{r}: la regola «{}» non è assist: true, in assistenza non gira", rule.id));
    }
    let mut resolve = |name: &str| load_sample(&sounds.join(name)).map(|x| (x.pcm, x.params));
    engine.add(rule, t_ms, &mut resolve).map_err(|e| format!("{r}: {e}"))
}

/// Cosa fare di un esito del motore.
#[derive(Debug)]
pub enum Step {
    /// Da premere: guardrail, poi mixer con priorità `reflex`; `reflex.fired` dopo il submit.
    Press { rule: String, count: u32, action: Action, lan: String, signal_ms: f64, group: Option<String> },
    /// Solo un evento: scatto in ombra (o senza azione LAN) e `rule_suspended`.
    Event { kind: EventKind, wake_agent: bool },
}

/// `elapsed_ms` è il tempo di elaborazione dall'arrivo del blocco: entra nel `lat_ms` degli scatti in ombra.
pub fn step(o: Outcome, shadow: bool, elapsed_ms: f64) -> Step {
    match o {
        Outcome::Fired(f) => {
            let signal_ms = f.signal_ago_ms.map_or(0.0, f64::from);
            match (f.lan, f.act) {
                (Some(action), Do::Lan(lan)) if !shadow => Step::Press { rule: f.rule, count: f.count, action, lan, signal_ms, group: f.group },
                _ => Step::Event { kind: fired(f.rule, f.count, signal_ms + elapsed_ms, true), wake_agent: f.wake_agent },
            }
        }
        Outcome::Suspended { rule, reason, .. } => Step::Event { kind: EventKind::RuleSuspended { rule, reason }, wake_agent: true },
    }
}

/// L'evento come lo confronta una condizione `event` (`tipo[:dettaglio]`). `None` per ciò che nasce da una pressione
/// (`action.*`, `reflex.fired`, i rifiuti del guardrail): rientrando nel motore una regola si riarmerebbe da sé.
pub fn event_key(kind: &EventKind) -> Option<String> {
    if let EventKind::Safety { reason: SafetyReason::ForbiddenInput | SafetyReason::RateLimit, .. } = kind {
        return None;
    }
    let v = serde_json::to_value(kind).ok()?;
    let tag = v["type"].as_str()?;
    if tag.starts_with("action.") || tag == "reflex.fired" {
        return None;
    }
    let detail = ["reason", "state", "screen", "rule", "label"].iter().find_map(|k| v[*k].as_str());
    Some(detail.map_or_else(|| tag.to_string(), |d| format!("{tag}:{d}")))
}

pub fn fired(rule: String, count: u32, lat_ms: f64, shadow: bool) -> EventKind {
    EventKind::ReflexFired { rule, count: Some(count), lat_ms: Some(lat_ms), shadow }
}

/// `reflex list|enable|disable` sul motore armato (`None` = assistenza mai accesa): `Some(elenco)` per `list`.
pub fn control(armed: Option<&mut Armed>, enable: Option<(&str, bool)>) -> Result<Option<Vec<ReflexInfo>>, String> {
    match (armed, enable) {
        (None, None) => Ok(Some(Vec::new())),
        (None, Some(_)) => Err("nessuna regola caricata (ludus assist on --rules …)".into()),
        (Some(a), None) => Ok(Some(
            a.engine
                .rules()
                .map(|r| ReflexInfo {
                    id: r.id.clone(),
                    assist: r.assist,
                    fires: a.engine.fires(&r.id).unwrap_or(0),
                    enabled: a.engine.enabled(&r.id).unwrap_or(true),
                    suspended: a.engine.suspended(&r.id),
                })
                .collect(),
        )),
        (Some(a), Some((id, on))) => match a.engine.set_enabled(id, on) {
            true => Ok(None),
            false => Err(format!("regola «{id}» non caricata")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ludus_proto::event::StreamState;

    #[test]
    fn event_keys_carry_the_detail_and_skip_what_the_reflexes_cause() {
        let key = |k: EventKind| event_key(&k);
        assert_eq!(key(EventKind::Stream { state: StreamState::Up }).as_deref(), Some("stream:up"));
        assert_eq!(key(EventKind::Notif { text: "x".into() }).as_deref(), Some("notif"));
        assert_eq!(key(EventKind::Safety { reason: SafetyReason::Stop, detail: None }).as_deref(), Some("safety:stop"));
        assert_eq!(key(EventKind::Safety { reason: SafetyReason::ForbiddenInput, detail: None }), None);
        assert_eq!(key(fired("r".into(), 1, 0.0, true)), None);
    }
}
