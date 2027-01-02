//! Comandi e risposte sul socket (`proto/schemas/command.schema.json`).

use crate::assist::{AssistAction, GameSwitches};
use serde::{Deserialize, Serialize};

use crate::settings::{Held, Reader, Settings};
use crate::event::{Event, StreamState, SuspendReason};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    #[serde(flatten)]
    pub cmd: Command,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    Status,
    Subscribe,
    Stop,
    Act {
        lan: String,
        /// Frame (`Reply.frame`) di uno `snap` fatto dall'agente: richiesto per ✕ (guardrail F2.9).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        look: Option<u64>,
        /// Conseguenza attesa dichiarata dall'agente (≥ 3 caratteri), richiesta per ✕.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expect: Option<String>,
    },
    /// Console sveglia e stream su (ARCHITETTURA §3).
    Up,
    /// Stream chiuso e console a riposo.
    Down,
    /// Salva l'ultimo frame dello stream come PNG in `path` (scrive il demone, sulla stessa macchina).
    Snap { path: String },
    /// Registra in `path` (cartella nuova, ARCHITETTURA §10) fino a `RecStop`.
    Rec { path: String },
    RecStop,
    /// Rifiuta `act` fino a `Resume` (pausa dal proprietario, traccia C).
    Pause,
    Resume,
    /// Obiettivo corrente dell'agente, in linguaggio naturale; sostituisce il precedente.
    Goal { text: String },
    /// Approvazione del proprietario: per `ttl_ms` il guardrail degli acquisti lascia passare ✕.
    Approve { ttl_ms: u64 },
    /// Modalità `assist` (ARCHITETTURA §4, Modalità): solo il proprietario la accende; con `on: false` si spegne.
    Assist {
        on: bool,
        /// Regole `owner: "owner"` con `assist: true` da attivare; assente = quelle già caricate.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rules: Option<Vec<String>>,
        /// Ombra: `reflex.fired` con `shadow: true` senza premere.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow: Option<bool>,
        /// Scadenza in secondi (predefinita 7200).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ttl_s: Option<u64>,
    },
    /// Modalità `demo`: gioca il proprietario, ludusd registra i suoi passi in `scope` col nome `name`.
    Demo { scope: String, name: String },
    DemoStop,
    /// Nota del proprietario nella demo in corso.
    DemoMark { text: String },
    /// Un interruttore dell'assistenza di un gioco: si salva e vale subito (risposta in `Reply.status`).
    AssistSet { game: String, action: AssistAction, on: bool },
    /// Regole dei riflessi caricate nel motore (risposta in `Reply.reflexes`).
    ReflexList,
    /// Riaccende la regola `rule` caricata (non toglie una sospensione).
    ReflexEnable { rule: String },
    /// Spegne la regola `rule`: resta caricata ma non scatta.
    ReflexDisable { rule: String },
    /// Le impostazioni che ludusd custodisce (risposta in `Reply.settings`).
    SettingsList {
        /// Chi le legge per usarle.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<Reader>,
        /// Le voci che a lui impone una variabile d'ambiente.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        held: Vec<Held>,
    },
    /// Solo il proprietario, mai l'harness.
    SettingsSet { setting: String, value: serde_json::Value },
    SettingsReset { setting: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub id: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
    /// Risposta a `snap`: numero (`Frame.seq`) del frame salvato.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Risposta a `reflex_list`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reflexes: Option<Vec<ReflexInfo>>,
    /// Risposta a `settings_list`, `settings_set` e `settings_reset`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Box<Settings>>,
}

/// Una regola nel motore dei riflessi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReflexInfo {
    pub id: String,
    pub assist: bool,
    pub fires: u32,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suspended: Option<SuspendReason>,
}

impl Reply {
    pub fn ok(id: u64) -> Self {
        Reply { id, ok: true, status: None, action_id: None, frame: None, error: None, reflexes: None, settings: None }
    }

    pub fn err(id: u64, error: impl Into<String>) -> Self {
        Reply { ok: false, error: Some(error.into()), ..Reply::ok(id) }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub uptime_s: f64,
    pub console: ConsoleState,
    pub stream: StreamState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    /// Frame ricevuti dalla sorgente video dall'avvio; assente se la percezione non è attiva.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<u64>,
    /// Cartella della registrazione in corso.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rec: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub paused: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    /// Ultimo errore di connessione di chiaki-ng (dal suo stderr: non ha schermate d'errore), finché
    /// lo stream non sale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream_error: Option<String>,
    /// Assente = `agent` (demoni prima di K1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
    /// Assente = lettura del DualSense spenta (`LUDUS_OWNER=off`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<OwnerPresence>,
    /// Interruttori dell'assistenza dei giochi che hanno regole; un gioco assente non ne ha.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assist: Vec<GameSwitches>,
}

/// Chi gioca (ARCHITETTURA §4, Modalità).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Agent,
    Demo,
    Assist,
}

/// Il DualSense del proprietario: non trovato, fermo, in uso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnerPresence {
    Absent,
    Idle,
    Active,
}

/// `unknown` finché `life` non ha interrogato la console (F1.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsoleState {
    Unknown,
    Ready,
    Standby,
    Absent,
}

/// Riga che un client legge dal socket: una risposta (ha `id`) o, dopo `subscribe`, un evento.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ServerLine {
    Reply(Reply),
    Event(Event),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn examples() -> impl Iterator<Item = &'static str> {
        include_str!("../../../proto/examples/valid/command.jsonl")
            .lines()
            .filter(|l| !l.trim().is_empty())
    }

    #[test]
    fn valid_examples_round_trip() {
        for line in examples() {
            let original: serde_json::Value = serde_json::from_str(line).unwrap();
            let back = if original.get("cmd").is_some() {
                serde_json::to_value(serde_json::from_str::<Request>(line).unwrap()).unwrap()
            } else {
                serde_json::to_value(serde_json::from_str::<Reply>(line).unwrap()).unwrap()
            };
            assert_eq!(back, original, "{line}");
        }
    }

    #[test]
    fn requests_without_id_or_lan_are_rejected() {
        for bad in [r#"{"id": 1, "cmd": "jump"}"#, r#"{"id": 1, "cmd": "act"}"#, r#"{"id": 1, "cmd": "snap"}"#, r#"{"id": 1, "cmd": "rec"}"#, r#"{"id": 1, "cmd": "goal"}"#, r#"{"cmd": "status"}"#, r#"{"id": 1, "cmd": "assist"}"#, r#"{"id": 1, "cmd": "demo", "scope": "games/hsr"}"#, r#"{"id": 1, "cmd": "demo_mark"}"#, r#"{"id": 1, "cmd": "settings_set", "setting": "agent.turns"}"#] {
            assert!(serde_json::from_str::<Request>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn server_line_tells_reply_from_event() {
        let reply: ServerLine = serde_json::from_str(r#"{"id": 2, "ok": true}"#).unwrap();
        assert_eq!(reply, ServerLine::Reply(Reply::ok(2)));
        let event: ServerLine = serde_json::from_str(r#"{"t": 1.0, "type": "stream", "state": "up"}"#).unwrap();
        assert!(matches!(event, ServerLine::Event(_)));
    }
}
