//! Una riga del flusso di eventi (`proto/schemas/event.schema.json`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// Secondi dall'avvio della sessione (orologio monotono).
    pub t: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wake_agent: bool,
    #[serde(flatten)]
    pub kind: EventKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum EventKind {
    #[serde(rename = "action.started")]
    ActionStarted(ActionEvent),
    #[serde(rename = "action.done")]
    ActionDone(ActionEvent),
    #[serde(rename = "action.cancelled")]
    ActionCancelled(ActionEvent),
    #[serde(rename = "action.preempted")]
    ActionPreempted(ActionEvent),
    #[serde(rename = "action.effect")]
    ActionEffect(EffectEvent),
    #[serde(rename = "goal.progress")]
    GoalProgress(GoalEvent),
    #[serde(rename = "goal.done")]
    GoalDone(GoalEvent),
    #[serde(rename = "goal.failed")]
    GoalFailed(GoalEvent),
    #[serde(rename = "screen.changed")]
    ScreenChanged {
        screen: String,
        conf: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prev: Option<String>,
    },
    #[serde(rename = "unknown_screen")]
    UnknownScreen {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        best: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        conf: Option<f64>,
    },
    #[serde(rename = "reflex.fired")]
    ReflexFired {
        rule: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count: Option<u32>,
        /// Inizio del segnale (es. del suono) → submit al mixer, in ms.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lat_ms: Option<f64>,
        /// Ombra: lo scatto è stato solo annotato, nessun input.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        shadow: bool,
    },
    #[serde(rename = "rule_suspended")]
    RuleSuspended { rule: String, reason: SuspendReason },
    #[serde(rename = "audio")]
    Audio {
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        conf: Option<f64>,
    },
    #[serde(rename = "notif")]
    Notif { text: String },
    #[serde(rename = "owner_input")]
    OwnerInput { state: OwnerState },
    #[serde(rename = "safety")]
    Safety {
        reason: SafetyReason,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    #[serde(rename = "stream")]
    Stream { state: StreamState },
}

/// Priorità delle tracce del mixer, dalla più alta (ARCHITETTURA §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Safety,
    Owner,
    Reflex,
    Skill,
    Plan,
}

/// Cosa si è visto cambiare dopo un'azione (`ludus_sense::effect`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisibleEffect {
    None,
    Focus,
    Screen,
    Other,
}

/// Effetto visibile di un'azione: frame prima contro frame dopo, a schermo fermo (F2.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectEvent {
    pub action_id: String,
    pub effect: VisibleEffect,
    pub frac: f64,
    /// Zona dove arriva il fuoco, x y w h logici 1280×720.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<[u32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<[u32; 4]>,
    /// Falso se lo schermo non si è fermato entro l'attesa massima.
    pub settled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionEvent {
    pub action_id: String,
    pub priority: Priority,
    /// `btn:X`, `stick:L`, `trig:R2`… (pattern nello schema).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channels: Vec<String>,
    /// Solo per `preempted`: chi ha preso il canale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<Priority>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lan: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoalEvent {
    pub goal_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<GoalFailReason>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalFailReason {
    Stuck,
    LostTarget,
    Timeout,
    Preempted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuspendReason {
    MaxFires,
    Burst,
    Ttl,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnerState {
    Active,
    Idle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafetyReason {
    RateLimit,
    ForbiddenInput,
    Stop,
    SessionTime,
    SessionBudget,
    LowConfidence,
    GoalFailures,
    /// `act` rifiutato perché gioca il proprietario (attività in `agent` con precedenza, `demo`, `assist`).
    Owner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamState {
    Connecting,
    Up,
    Down,
    Reconnecting,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_examples_round_trip() {
        let text = include_str!("../../../proto/examples/valid/event.jsonl");
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let original: serde_json::Value = serde_json::from_str(line).unwrap();
            let event: Event = serde_json::from_str(line).unwrap_or_else(|e| panic!("{line}: {e}"));
            assert_eq!(serde_json::to_value(&event).unwrap(), original, "{line}");
        }
    }

    #[test]
    fn unknown_type_is_rejected() {
        assert!(serde_json::from_str::<Event>(r#"{"t": 1, "type": "boom"}"#).is_err());
    }

    #[test]
    fn priority_orders_safety_first() {
        assert!(Priority::Safety < Priority::Owner && Priority::Skill < Priority::Plan);
    }
}
