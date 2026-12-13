//! Binding uniffi di `ludus-proto` per l'app Compose (voce C3): solo funzioni pure e sincrone,
//! niente rete né tokio nella `.so`. Il WebSocket lo tiene l'app; qui si leggono e scrivono righe.

pub mod command;
pub mod event;

pub use command::{Command, ConsoleState, Mode, OwnerPresence, Reply, Status};
pub use event::*;

uniffi::setup_scaffolding!();

/// Una riga ricevuta dal gateway.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum Line {
    Reply { reply: Reply },
    Event { event: Event },
    /// Fuori da `ludus-proto` (es. `owner_ask` del gateway) o non leggibile: `type_tag` è il campo
    /// `type` se c'è, `raw` la riga intera.
    Other { type_tag: Option<String>, raw: String },
}

/// Non fallisce mai: ciò che non è `Reply` né `Event` finisce in `Line::Other`.
#[uniffi::export]
pub fn parse_line(line: String) -> Line {
    match serde_json::from_str::<ludus_proto::ServerLine>(&line) {
        Ok(ludus_proto::ServerLine::Reply(r)) => Line::Reply { reply: r.into() },
        Ok(ludus_proto::ServerLine::Event(e)) => Line::Event { event: e.into() },
        Err(_) => {
            let type_tag = serde_json::from_str::<serde_json::Value>(&line)
                .ok()
                .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(String::from));
            Line::Other { type_tag, raw: line }
        }
    }
}

/// Riga JSON di una richiesta (senza `\n`).
#[uniffi::export]
pub fn encode_request(id: u64, cmd: Command) -> String {
    ludus_proto::to_line(&ludus_proto::Request { id, cmd: cmd.into() })
}

#[uniffi::export]
pub fn proto_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
