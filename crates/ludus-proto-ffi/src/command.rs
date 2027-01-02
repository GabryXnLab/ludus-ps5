//! Specchio uniffi di `ludus_proto::command`. I `match` non hanno `_`: una variante nuova nel
//! contratto rompe la compilazione qui invece di sparire in silenzio dall'app.

use ludus_proto::command as p;

use crate::event::StreamState;

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum Command {
    Status,
    Subscribe,
    Stop,
    Act { lan: String, look: Option<u64>, expect: Option<String> },
    Up,
    Down,
    Snap { path: String },
    Rec { path: String },
    RecStop,
    Pause,
    Resume,
    Goal { text: String },
    Approve { ttl_ms: u64 },
    Assist { on: bool, rules: Option<Vec<String>>, shadow: Option<bool>, ttl_s: Option<u64> },
    Demo { scope: String, name: String },
    DemoStop,
    DemoMark { text: String },
}

impl From<Command> for p::Command {
    fn from(c: Command) -> Self {
        match c {
            Command::Status => p::Command::Status,
            Command::Subscribe => p::Command::Subscribe,
            Command::Stop => p::Command::Stop,
            Command::Act { lan, look, expect } => p::Command::Act { lan, look, expect },
            Command::Up => p::Command::Up,
            Command::Down => p::Command::Down,
            Command::Snap { path } => p::Command::Snap { path },
            Command::Rec { path } => p::Command::Rec { path },
            Command::RecStop => p::Command::RecStop,
            Command::Pause => p::Command::Pause,
            Command::Resume => p::Command::Resume,
            Command::Goal { text } => p::Command::Goal { text },
            Command::Approve { ttl_ms } => p::Command::Approve { ttl_ms },
            Command::Assist { on, rules, shadow, ttl_s } => p::Command::Assist { on, rules, shadow, ttl_s },
            Command::Demo { scope, name } => p::Command::Demo { scope, name },
            Command::DemoStop => p::Command::DemoStop,
            Command::DemoMark { text } => p::Command::DemoMark { text },
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Reply {
    pub id: u64,
    pub ok: bool,
    pub status: Option<Status>,
    pub action_id: Option<String>,
    pub frame: Option<u64>,
    pub error: Option<String>,
}

impl From<p::Reply> for Reply {
    fn from(r: p::Reply) -> Self {
        let p::Reply { id, ok, status, action_id, frame, error, .. } = r;
        Reply { id, ok, status: status.map(Into::into), action_id, frame, error }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Status {
    pub version: String,
    pub uptime_s: f64,
    pub console: ConsoleState,
    pub stream: StreamState,
    pub screen: Option<String>,
    pub frames: Option<u64>,
    pub rec: Option<String>,
    pub paused: bool,
    pub goal: Option<String>,
    pub stream_error: Option<String>,
    pub mode: Option<Mode>,
    pub owner: Option<OwnerPresence>,
}

impl From<p::Status> for Status {
    fn from(s: p::Status) -> Self {
        let p::Status { version, uptime_s, console, stream, screen, frames, rec, paused, goal, stream_error, mode, owner, assist: _ } = s;
        Status {
            version,
            uptime_s,
            console: console.into(),
            stream: stream.into(),
            screen,
            frames,
            rec,
            paused,
            goal,
            stream_error,
            mode: mode.map(Into::into),
            owner: owner.map(Into::into),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ConsoleState {
    Unknown,
    Ready,
    Standby,
    Absent,
}

impl From<p::ConsoleState> for ConsoleState {
    fn from(c: p::ConsoleState) -> Self {
        match c {
            p::ConsoleState::Unknown => ConsoleState::Unknown,
            p::ConsoleState::Ready => ConsoleState::Ready,
            p::ConsoleState::Standby => ConsoleState::Standby,
            p::ConsoleState::Absent => ConsoleState::Absent,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Mode {
    Agent,
    Demo,
    Assist,
}

impl From<p::Mode> for Mode {
    fn from(m: p::Mode) -> Self {
        match m {
            p::Mode::Agent => Mode::Agent,
            p::Mode::Demo => Mode::Demo,
            p::Mode::Assist => Mode::Assist,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum OwnerPresence {
    Absent,
    Idle,
    Active,
}

impl From<p::OwnerPresence> for OwnerPresence {
    fn from(o: p::OwnerPresence) -> Self {
        match o {
            p::OwnerPresence::Absent => OwnerPresence::Absent,
            p::OwnerPresence::Idle => OwnerPresence::Idle,
            p::OwnerPresence::Active => OwnerPresence::Active,
        }
    }
}
