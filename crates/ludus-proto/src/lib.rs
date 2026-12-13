//! Tipi condivisi tra i processi: rispecchiano `proto/schemas/` (contratti: ARCHITETTURA §2, §4, §6).
//! La validazione completa resta agli schemi; qui serde basta ad andata e ritorno.

use std::path::PathBuf;

use serde::Serialize;

pub mod command;
pub mod event;
pub mod lan;
pub mod observation;

pub use command::{Command, ConsoleState, Reply, Request, ServerLine, Status};
pub use event::{Event, EventKind, Priority, StreamState};
pub use observation::{ActResult, Element, LastAction, Observation, Role, ScreenId};

/// `$LUDUS_SOCK`, altrimenti `$XDG_RUNTIME_DIR/ludus.sock` (ARCHITETTURA §2).
pub fn socket_path() -> PathBuf {
    if let Some(p) = std::env::var_os("LUDUS_SOCK") {
        return PathBuf::from(p);
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into());
    PathBuf::from(dir).join("ludus.sock")
}

/// Una riga JSON Lines senza il `\n` finale.
pub fn to_line<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("i tipi di ludus-proto si serializzano sempre")
}

