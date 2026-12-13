//! Client del socket di `ludusd`, usato dalla CLI.

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Lines, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

use ludus_proto::{to_line, Command, Reply, Request, ServerLine};

pub struct Client {
    writer: UnixStream,
    lines: Lines<BufReader<UnixStream>>,
    next_id: u64,
    pending: VecDeque<ServerLine>,
}

impl Client {
    pub fn connect(path: &Path) -> io::Result<Self> {
        let stream = UnixStream::connect(path)?;
        Ok(Client { writer: stream.try_clone()?, lines: BufReader::new(stream).lines(), next_id: 1, pending: VecDeque::new() })
    }

    /// Manda un comando e aspetta la sua risposta. Le righe arrivate nel frattempo restano per `read`:
    /// `ludusd` emette un evento (es. `action.started`) prima della risposta che lo ha causato.
    pub fn call(&mut self, cmd: Command) -> io::Result<Reply> {
        let id = self.next_id;
        self.next_id += 1;
        writeln!(self.writer, "{}", to_line(&Request { id, cmd }))?;
        loop {
            match self.next_line()? {
                ServerLine::Reply(reply) if reply.id == id => return Ok(reply),
                other => self.pending.push_back(other),
            }
        }
    }

    pub fn read(&mut self) -> io::Result<ServerLine> {
        match self.pending.pop_front() {
            Some(line) => Ok(line),
            None => self.next_line(),
        }
    }

    fn next_line(&mut self) -> io::Result<ServerLine> {
        let line = self
            .lines
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "ludusd ha chiuso il socket"))??;
        serde_json::from_str(&line).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e}: {line}")))
    }
}
