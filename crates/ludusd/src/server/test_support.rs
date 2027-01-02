//! Aiuti comuni alle prove dei moduli di `server`.

use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use ludus_proto::{Command, Reply, Request};
use ludus_sense::cascade::OcrResult;

use super::Daemon;
use super::events::{Subscriber, EVENT_QUEUE};

pub(super) fn call(d: &Arc<Daemon>, cmd: Command) -> Reply {
    let (a, _b) = UnixStream::pair().unwrap();
    d.handle(Request { id: 1, cmd }, &Arc::new(Mutex::new(a)))
}

/// Iscritto senza socket vero: le righe degli eventi si leggono dal canale.
pub(super) fn listen(d: &Daemon) -> Receiver<String> {
    let (tx, rx) = mpsc::sync_channel(EVENT_QUEUE);
    let (socket, _) = UnixStream::pair().unwrap();
    d.subscribers.lock().unwrap().push(Subscriber { tx, socket });
    rx
}

pub(super) fn act(lan: &str) -> Command {
    Command::Act { lan: lan.into(), look: None, expect: None }
}

/// ✕ con uno snap fresco e la conseguenza dichiarata: lo ferma solo il testo della schermata.
pub(super) fn press_x(d: &Arc<Daemon>, frame: u64) -> Reply {
    d.observe_snap(frame);
    call(d, Command::Act { lan: "X".into(), look: Some(frame), expect: Some("apre il menu".into()) })
}

pub(super) fn ocr(name: &str, frame: u64, lines: &[&str]) -> OcrResult {
    OcrResult { name: name.into(), frame, lines: lines.iter().map(|l| l.to_string()).collect(), ms: 1.0 }
}

pub(super) fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
    // 5 s non bastavano a macchina carica; in un test verde l'attesa lunga non si consuma
    let end = Instant::now() + Duration::from_secs(60);
    while !ok() {
        assert!(Instant::now() < end, "{what}");
        thread::sleep(Duration::from_millis(2));
    }
}
