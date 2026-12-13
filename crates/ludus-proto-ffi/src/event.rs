//! Specchio uniffi di `ludus_proto::event`. uniffi non ha array fissi: le zone `[u32; 4]`
//! diventano `Vec<u32>` di 4 elementi.

use ludus_proto::event as p;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Event {
    pub t: f64,
    pub wake_agent: bool,
    pub kind: EventKind,
}

impl From<p::Event> for Event {
    fn from(e: p::Event) -> Self {
        Event { t: e.t, wake_agent: e.wake_agent, kind: e.kind.into() }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum EventKind {
    ActionStarted { action: ActionEvent },
    ActionDone { action: ActionEvent },
    ActionCancelled { action: ActionEvent },
    ActionPreempted { action: ActionEvent },
    ActionEffect { effect: EffectEvent },
    GoalProgress { goal: GoalEvent },
    GoalDone { goal: GoalEvent },
    GoalFailed { goal: GoalEvent },
    ScreenChanged { screen: String, conf: f64, prev: Option<String> },
    UnknownScreen { best: Option<String>, conf: Option<f64> },
    ReflexFired { rule: String, count: Option<u32>, lat_ms: Option<f64>, shadow: bool },
    RuleSuspended { rule: String, reason: SuspendReason },
    Audio { label: String, conf: Option<f64> },
    Notif { text: String },
    OwnerInput { state: OwnerState },
    Safety { reason: SafetyReason, detail: Option<String> },
    Stream { state: StreamState },
}

impl From<p::EventKind> for EventKind {
    fn from(k: p::EventKind) -> Self {
        use p::EventKind as K;
        match k {
            K::ActionStarted(a) => EventKind::ActionStarted { action: a.into() },
            K::ActionDone(a) => EventKind::ActionDone { action: a.into() },
            K::ActionCancelled(a) => EventKind::ActionCancelled { action: a.into() },
            K::ActionPreempted(a) => EventKind::ActionPreempted { action: a.into() },
            K::ActionEffect(e) => EventKind::ActionEffect { effect: e.into() },
            K::GoalProgress(g) => EventKind::GoalProgress { goal: g.into() },
            K::GoalDone(g) => EventKind::GoalDone { goal: g.into() },
            K::GoalFailed(g) => EventKind::GoalFailed { goal: g.into() },
            K::ScreenChanged { screen, conf, prev } => EventKind::ScreenChanged { screen, conf, prev },
            K::UnknownScreen { best, conf } => EventKind::UnknownScreen { best, conf },
            K::ReflexFired { rule, count, lat_ms, shadow } => EventKind::ReflexFired { rule, count, lat_ms, shadow },
            K::RuleSuspended { rule, reason } => EventKind::RuleSuspended { rule, reason: reason.into() },
            K::Audio { label, conf } => EventKind::Audio { label, conf },
            K::Notif { text } => EventKind::Notif { text },
            K::OwnerInput { state } => EventKind::OwnerInput { state: state.into() },
            K::Safety { reason, detail } => EventKind::Safety { reason: reason.into(), detail },
            K::Stream { state } => EventKind::Stream { state: state.into() },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ActionEvent {
    pub action_id: String,
    pub priority: Priority,
    pub channels: Vec<String>,
    pub by: Option<Priority>,
    pub lan: Option<String>,
}

impl From<p::ActionEvent> for ActionEvent {
    fn from(a: p::ActionEvent) -> Self {
        let p::ActionEvent { action_id, priority, channels, by, lan } = a;
        ActionEvent { action_id, priority: priority.into(), channels, by: by.map(Into::into), lan }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EffectEvent {
    pub action_id: String,
    pub effect: VisibleEffect,
    pub frac: f64,
    pub to: Option<Vec<u32>>,
    pub from: Option<Vec<u32>>,
    pub settled: bool,
}

impl From<p::EffectEvent> for EffectEvent {
    fn from(e: p::EffectEvent) -> Self {
        let p::EffectEvent { action_id, effect, frac, to, from, settled } = e;
        EffectEvent { action_id, effect: effect.into(), frac, to: to.map(Vec::from), from: from.map(Vec::from), settled }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GoalEvent {
    pub goal_id: String,
    pub d: Option<f64>,
    pub reason: Option<GoalFailReason>,
}

impl From<p::GoalEvent> for GoalEvent {
    fn from(g: p::GoalEvent) -> Self {
        GoalEvent { goal_id: g.goal_id, d: g.d, reason: g.reason.map(Into::into) }
    }
}

/// Enum senza dati: specchio con conversione variante per variante, esaustiva.
macro_rules! mirror {
    ($name:ident { $($v:ident),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
        pub enum $name { $($v),+ }

        impl From<p::$name> for $name {
            fn from(x: p::$name) -> Self {
                match x { $(p::$name::$v => $name::$v),+ }
            }
        }
    };
}

mirror!(Priority { Safety, Owner, Reflex, Skill, Plan });
mirror!(VisibleEffect { None, Focus, Screen, Other });
mirror!(GoalFailReason { Stuck, LostTarget, Timeout, Preempted });
mirror!(SuspendReason { MaxFires, Burst, Ttl, Error });
mirror!(OwnerState { Active, Idle });
mirror!(SafetyReason { RateLimit, ForbiddenInput, Stop, SessionTime, SessionBudget, LowConfidence, GoalFailures, Owner });
mirror!(StreamState { Connecting, Up, Down, Reconnecting });
