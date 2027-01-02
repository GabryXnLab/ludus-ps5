//! Interruttori dell'assistenza, per gioco (ARCHITETTURA §4, «Interruttori»): schivata, parata, assist.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssistAction {
    Dodge,
    Parry,
    Assist,
}

impl AssistAction {
    pub const ALL: [AssistAction; 3] = [AssistAction::Dodge, AssistAction::Parry, AssistAction::Assist];
}

/// Ciò che l'azione fa adesso, non ciò che si è chiesto (quello è [`Switch::on`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwitchState {
    Off,
    On,
    /// Acceso, ma adesso non preme: il perché è in `reason`.
    Paused,
    /// Su questo gioco o su questa macchina non può funzionare, acceso o spento che sia.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwitchReason {
    /// Stream giù, o su ma senza immagini.
    NoStream,
    /// Su, ma senza audio: le azioni che ascoltano non possono scattare.
    NoAudio,
    /// Si vede una schermata della PS5.
    NotPlaying,
    OtherGame,
    /// Nessuna prova di quale gioco sia: basta riaccendere l'interruttore.
    UnknownGame,
    OutOfBattle,
    /// Troppi scatti di fila: riprende da solo.
    TooManyFires,
    /// `stop` o `assist off`: riprende quando si riaccende un interruttore.
    Stopped,
    /// Demo o `assist on --rules` in corso.
    Busy,
    /// Il gioco non ha regole per quest'azione.
    NoRules,
    Fault,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Switch {
    pub action: AssistAction,
    /// La scelta salvata.
    pub on: bool,
    pub state: SwitchState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<SwitchReason>,
    /// Il guasto in chiaro, per `fault`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameSwitches {
    /// Scope del gioco, es. `game.zzz`.
    pub game: String,
    pub switches: Vec<Switch>,
}
