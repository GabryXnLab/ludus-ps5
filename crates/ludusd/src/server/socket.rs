//! Il socket Unix JSON Lines: apertura, ciclo di `accept`, lettura e scrittura delle righe.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use ludus_proto::{to_line, Command, Reply, Request};

use super::Daemon;

/// Con i descrittori finiti `accept` fallisce subito: senza pausa il ciclo occuperebbe un core.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

/// Byte di una richiesta, a capo escluso: senza tetto un client che non va mai a capo riempie la memoria.
/// Oltre, il demone risponde con un errore e chiude la connessione.
const MAX_LINE: u64 = 1 << 20;

pub(super) fn write_line(writer: &Mutex<UnixStream>, line: &str) -> io::Result<()> {
    let mut w = writer.lock().unwrap();
    w.write_all(line.as_bytes())?;
    w.write_all(b"\n")
}

/// Apre il socket. Un file rimasto da un demone morto si rimuove; se un demone risponde ancora,
/// errore: non si ruba il socket a un `ludusd` vivo.
pub fn bind(path: &Path) -> io::Result<UnixListener> {
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            return Err(io::Error::new(io::ErrorKind::AddrInUse, format!("un ludusd risponde già su {}", path.display())));
        }
        std::fs::remove_file(path)?;
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    UnixListener::bind(path)
}

pub fn run(daemon: Arc<Daemon>, listener: UnixListener) -> io::Result<()> {
    for stream in listener.incoming() {
        // Un client già andato o i descrittori finiti (EMFILE) passano: uscire fermerebbe il pad e lo stream di tutti.
        let stream = match stream {
            Ok(s) => s,
            Err(e) => {
                eprintln!("ludusd: accept: {e}");
                thread::sleep(ACCEPT_RETRY);
                continue;
            }
        };
        let daemon = Arc::clone(&daemon);
        thread::spawn(move || {
            if let Err(e) = daemon.serve_client(stream) {
                eprintln!("ludusd: client chiuso con errore: {e}");
            }
        });
    }
    Ok(())
}

impl Daemon {
    fn serve_client(self: Arc<Self>, stream: UnixStream) -> io::Result<()> {
        let writer = Arc::new(Mutex::new(stream.try_clone()?));
        // Un'iscrizione per connessione: con due ogni evento arriverebbe doppio.
        let mut subscribed = false;
        let mut reader = BufReader::new(stream);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            // Un byte oltre il tetto: è l'a capo di una riga lunga esattamente quanto il tetto.
            if (&mut reader).take(MAX_LINE + 1).read_until(b'\n', &mut buf)? == 0 {
                break;
            }
            if buf.len() as u64 > MAX_LINE && !buf.ends_with(b"\n") {
                let reply = Reply::err(0, format!("richiesta troppo lunga: più di {MAX_LINE} byte"));
                write_line(&writer, &to_line(&reply))?;
                // Con un'iscrizione il thread degli eventi tiene il socket aperto: va chiuso qui.
                writer.lock().unwrap().shutdown(Shutdown::Both)?;
                break;
            }
            let line = std::str::from_utf8(&buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            let line = line.trim_end_matches(['\n', '\r']);
            if line.trim().is_empty() {
                continue;
            }
            let reply = match serde_json::from_str::<Request>(line) {
                Ok(request) if subscribed && matches!(request.cmd, Command::Subscribe) => Reply::ok(request.id),
                Ok(request) => {
                    let subscribe = matches!(request.cmd, Command::Subscribe);
                    let reply = self.handle(request, &writer);
                    subscribed |= subscribe && reply.ok;
                    reply
                }
                // L'id si recupera se c'è, così il client abbina comunque l'errore alla richiesta.
                Err(e) => {
                    let id = serde_json::from_str::<serde_json::Value>(line)
                        .ok()
                        .and_then(|v| v.get("id").and_then(|id| id.as_u64()))
                        .unwrap_or(0);
                    Reply::err(id, format!("richiesta non valida: {e}"))
                }
            };
            write_line(&writer, &to_line(&reply))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_accept_error_does_not_end_the_server() {
        let sock = std::env::temp_dir().join(format!("ludus-test-{}-accept.sock", std::process::id()));
        let listener = bind(&sock).unwrap();
        // Non bloccante e senza client: `accept` risponde subito con un errore (`WouldBlock`).
        listener.set_nonblocking(true).unwrap();
        let t = thread::spawn(move || run(Daemon::new(), listener));
        thread::sleep(Duration::from_millis(200));
        assert!(!t.is_finished(), "run() esce al primo errore di accept");
        let reply = crate::client::Client::connect(&sock).unwrap().call(Command::Status).unwrap();
        assert!(reply.ok, "{reply:?}");
        let _ = std::fs::remove_file(&sock);
    }

    #[test]
    fn a_line_over_the_limit_is_refused_and_the_connection_closed() {
        let (server, client) = UnixStream::pair().unwrap();
        let t = thread::spawn(move || Daemon::new().serve_client(server));
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut replies = BufReader::new(client.try_clone().unwrap());
        let mut writer = client;
        // Lunga esattamente quanto il tetto: passa. Con l'iscrizione, per vedere che la chiusura vale anche così.
        for (id, cmd) in [(1, Command::Subscribe), (2, Command::Status)] {
            let mut line = to_line(&Request { id, cmd });
            line.push_str(&" ".repeat(MAX_LINE as usize - line.len()));
            line.push('\n');
            writer.write_all(line.as_bytes()).unwrap();
            let mut reply = String::new();
            replies.read_line(&mut reply).unwrap();
            assert!(reply.contains("\"ok\":true"), "{reply}");
        }
        // Un byte di troppo e nessun a capo.
        writer.write_all(&vec![b' '; MAX_LINE as usize + 1]).unwrap();
        let mut reply = String::new();
        replies.read_line(&mut reply).unwrap();
        assert!(reply.contains("troppo lunga"), "{reply}");
        reply.clear();
        assert_eq!(replies.read_line(&mut reply).unwrap(), 0, "connessione rimasta aperta: {reply}");
        t.join().unwrap().unwrap();
    }
}
