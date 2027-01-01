//! Client del socket di `ludusd`, usato dalla CLI.

use std::collections::VecDeque;
use std::io::{self, BufReader, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream as Stream;
use std::path::Path;
// Su Windows non c'è un ludusd da raggiungere: il tipo serve solo a compilare `Client`, che non si crea mai.
#[cfg(not(unix))]
use std::net::TcpStream as Stream;

use ludus_proto::{read_line_max, to_line, Command, Reply, Request, ServerLine, MAX_DAEMON_LINE};

pub struct Client {
    writer: Stream,
    reader: BufReader<Stream>,
    next_id: u64,
    pending: VecDeque<ServerLine>,
}

impl Client {
    pub fn connect(path: &Path) -> io::Result<Self> {
        let stream = open(path)?;
        Ok(Client { writer: stream.try_clone()?, reader: BufReader::new(stream), next_id: 1, pending: VecDeque::new() })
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
        let line = read_line_max(&mut self.reader, MAX_DAEMON_LINE)?
            .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "ludusd ha chiuso il socket"))?;
        serde_json::from_str(&line).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e}: {line}")))
    }
}

#[cfg(unix)]
fn open(path: &Path) -> io::Result<Stream> {
    Stream::connect(path)
}

#[cfg(not(unix))]
fn open(_: &Path) -> io::Result<Stream> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "il demone ludusd è solo Linux"))
}
