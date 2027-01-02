//! Tipi condivisi tra i processi: rispecchiano `proto/schemas/` (contratti: ARCHITETTURA §2, §4, §6).
//! La validazione completa resta agli schemi; qui serde basta ad andata e ritorno.

use std::io::{self, BufRead, Read};
use std::path::PathBuf;

use serde::Serialize;

pub mod assist;
pub mod command;
pub mod event;
pub mod lan;
pub mod observation;
pub mod settings;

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


/// Tetto di una riga letta da `ludusd`: largo per risposte ed eventi, ma un processo che non va mai a capo
/// non riempie la memoria di chi legge.
pub const MAX_DAEMON_LINE: u64 = 16 << 20;

/// Come `lines().next()`, ma una riga oltre `max` byte (a capo escluso) è un errore `InvalidData`.
pub fn read_line_max(reader: &mut impl BufRead, max: u64) -> io::Result<Option<String>> {
    let mut buf = Vec::new();
    if Read::take(reader, max + 1).read_until(b'\n', &mut buf)? == 0 {
        return Ok(None);
    }
    if buf.ends_with(b"\n") {
        buf.pop();
        if buf.ends_with(b"\r") {
            buf.pop();
        }
    } else if buf.len() as u64 > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("riga troppo lunga: più di {max} byte")));
    }
    String::from_utf8(buf).map(Some).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod line_tests {
    use super::*;

    #[test]
    fn una_riga_oltre_il_tetto_e_un_errore() {
        let mut r: &[u8] = b"abcd\r\nabcd\nfine";
        assert_eq!(read_line_max(&mut r, 5).unwrap().as_deref(), Some("abcd"));
        assert_eq!(read_line_max(&mut r, 4).unwrap().as_deref(), Some("abcd"));
        assert_eq!(read_line_max(&mut r, 4).unwrap().as_deref(), Some("fine"));
        assert_eq!(read_line_max(&mut r, 4).unwrap(), None);
        let mut r: &[u8] = b"abcde\n";
        assert_eq!(read_line_max(&mut r, 4).unwrap_err().kind(), io::ErrorKind::InvalidData);
    }
}
