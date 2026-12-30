//! Cosa si sa di ludusd. Il client sta in `ludus-tour`, che lo usa per leggere dal gioco.

pub use ludus_tour::Ludusd;

use ludus_proto::{Command, Reply, Status};

/// «Non raggiungibile» non dice nulla su cosa ludusd stia facendo.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Daemon {
    /// Non ancora chiesto.
    #[default]
    Unknown,
    Unreachable(String),
    Up(Box<Status>),
}

impl Daemon {
    pub fn ask(ludusd: &Ludusd) -> Self {
        match ludusd.call(Command::Status) {
            Ok(Reply { status: Some(status), .. }) => Daemon::Up(Box::new(status)),
            Ok(_) => Daemon::Unreachable("ludusd ha risposto senza stato".into()),
            Err(error) => Daemon::Unreachable(error),
        }
    }

    pub fn status(&self) -> Option<&Status> {
        match self {
            Daemon::Up(status) => Some(status),
            _ => None,
        }
    }
}
