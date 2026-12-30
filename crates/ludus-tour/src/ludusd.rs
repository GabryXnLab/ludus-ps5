//! Client minimo di ludusd: una connessione per domanda, sempre con una scadenza. Quello della CLI
//! (`crates/ludusd/src/client.rs`) aspetta senza limite e si porta dietro tutto il demone.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use ludus_proto::{to_line, Command, Reply, Request};

/// Oltre, ludusd è muto: chi gioca deve saperlo subito.
const PATIENCE: Duration = Duration::from_secs(2);

#[derive(Clone, Debug)]
pub struct Ludusd {
    pub socket: PathBuf,
}

impl Ludusd {
    pub fn call(&self, cmd: Command) -> Result<Reply, String> {
        let io = |e: std::io::Error| match e.kind() {
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => "ludusd non risponde".to_owned(),
            std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused => "ludusd non è avviato".to_owned(),
            _ => e.to_string(),
        };
        let mut stream = UnixStream::connect(&self.socket).map_err(io)?;
        stream.set_write_timeout(Some(PATIENCE)).map_err(io)?;
        writeln!(stream, "{}", to_line(&Request { id: 1, cmd })).map_err(io)?;
        stream.set_read_timeout(Some(PATIENCE)).map_err(io)?;
        let mut line = String::new();
        // Senza `subscribe` ludusd manda solo la risposta.
        if BufReader::new(stream).read_line(&mut line).map_err(io)? == 0 {
            return Err("ludusd ha chiuso la connessione".into());
        }
        let reply: Reply = serde_json::from_str(&line).map_err(|e| format!("risposta illeggibile: {e}"))?;
        if reply.ok { Ok(reply) } else { Err(reply.error.unwrap_or_else(|| "ludusd ha rifiutato".into())) }
    }
}
