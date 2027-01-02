//! Flusso di eventi verso gli iscritti al socket.

use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::thread;

use ludus_proto::{to_line, Event, EventKind, Reply};

use super::Daemon;
use super::recording::record;
use super::socket::write_line;

/// Eventi in attesa per un iscritto, oltre ciò che sta già nel buffer del socket.
/// Politica per chi resta indietro: la sua connessione si chiude. Scartare eventi in silenzio lascerebbe il client
/// ad aspettare un `action.done` mai arrivato; chiuso, se ne accorge, si ricollega e rilegge `status`.
pub(super) const EVENT_QUEUE: usize = 1024;

pub(super) struct Subscriber {
    pub(super) tx: SyncSender<String>,
    /// Copia del socket per chiuderlo senza il lock del writer: con un client fermo lo tiene chi sta scrivendo.
    pub(super) socket: UnixStream,
}

impl Daemon {
    /// Manda l'evento a tutti gli iscritti senza mai aspettarli; chi ha chiuso il socket o ha la coda piena
    /// esce dall'elenco.
    pub fn emit(&self, kind: EventKind, wake_agent: bool) {
        // L'ora si prende sotto il lock della registrazione: presa prima, due thread la scriverebbero all'indietro e
        // `push_event` chiuderebbe la registrazione.
        let mut line = None;
        let failed = record(&self.rec, |r| {
            let e = self.event_now(wake_agent, &kind);
            line = Some(to_line(&e));
            r.push_event((e.t * 1000.0) as u64, &serde_json::to_value(&e)?)
        });
        if let Some(msg) = failed {
            eprintln!("ludusd: {msg}");
        }
        let line = line.unwrap_or_else(|| to_line(&self.event_now(wake_agent, &kind)));
        self.subscribers.lock().unwrap().retain(|s| match s.tx.try_send(line.clone()) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                eprintln!("ludusd: iscritto indietro di {EVENT_QUEUE} eventi: connessione chiusa");
                let _ = s.socket.shutdown(Shutdown::Both);
                false
            }
            Err(TrySendError::Disconnected(_)) => false,
        });
    }

    fn event_now(&self, wake_agent: bool, kind: &EventKind) -> Event {
        Event { t: self.started.elapsed().as_secs_f64(), wake_agent, kind: kind.clone() }
    }

    pub(super) fn subscribe(&self, id: u64, writer: &Arc<Mutex<UnixStream>>) -> Reply {
        let socket = match writer.lock().unwrap().try_clone() {
            Ok(s) => s,
            Err(e) => return Reply::err(id, format!("subscribe: {e}")),
        };
        let (tx, rx) = mpsc::sync_channel::<String>(EVENT_QUEUE);
        self.subscribers.lock().unwrap().push(Subscriber { tx, socket });
        let writer = Arc::clone(writer);
        thread::spawn(move || {
            for line in rx {
                if write_line(&writer, &line).is_err() {
                    break;
                }
            }
        });
        Reply::ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::time::Duration;

    use ludus_proto::{Command, Request};

    use super::super::test_support::call;

    #[test]
    fn events_end_up_in_the_recording_with_their_time() {
        let dir = std::env::temp_dir().join(format!("ludus-test-{}-recevents", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let d = Daemon::new();
        d.set_demo_dir(dir.clone());
        assert!(call(&d, Command::Demo { scope: "s".into(), name: "n".into() }).ok);
        let before = d.now_ms();
        assert!(call(&d, Command::DemoMark { text: "barra".into() }).ok);
        let after = d.now_ms();
        // emissioni da più thread: nessuna deve tornare indietro nel tempo e chiudere la registrazione
        thread::scope(|s| (0..4).for_each(|_| drop(s.spawn(|| (0..200).for_each(|_| d.emit(EventKind::Notif { text: "x".into() }, false))))));
        assert!(call(&d, Command::DemoMark { text: "ultimo".into() }).ok);
        assert!(call(&d, Command::DemoStop).ok);
        let session = std::fs::read_dir(dir.join("s")).unwrap().next().unwrap().unwrap().path();
        let rows: Vec<serde_json::Value> =
            std::fs::read_to_string(session.join("events.jsonl")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let at = |text: &str| rows.iter().find(|r| r["event"]["text"] == text).unwrap_or_else(|| panic!("manca {text}"))["t_ms"].as_u64().unwrap();
        assert!((before.saturating_sub(1)..=after + 1).contains(&at("demo: barra")));
        assert!(at("demo: ultimo") >= at("demo: barra"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_subscriber_that_does_not_read_is_disconnected() {
        let d = Daemon::new();
        let (server, mut client) = UnixStream::pair().unwrap();
        let writer = Arc::new(Mutex::new(server));
        assert!(d.handle(Request { id: 1, cmd: Command::Subscribe }, &writer).ok);
        let text = "x".repeat(1024);
        // Il client non legge: si riempiono il buffer del socket e poi la coda.
        for _ in 0..20 * EVENT_QUEUE {
            d.emit(EventKind::Notif { text: text.clone() }, false);
            if d.subscribers.lock().unwrap().is_empty() {
                break;
            }
        }
        assert!(d.subscribers.lock().unwrap().is_empty(), "la coda cresce senza limite");
        // Il client trova ciò che era già partito e poi la fine, non un silenzio.
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut read = Vec::new();
        client.read_to_end(&mut read).expect("connessione rimasta aperta");
    }
}
