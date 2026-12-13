//! Navigazione verso la home dopo `up`, ad anello chiuso: un pad finto cambia la schermata che la
//! sorgente finta ripete, come farebbe la PS5 (gioco → PS → centro → DN, X → home).

use std::io;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ludus_pad::{NullPad, PadSink, PadState};
use ludus_proto::lan::Button;
use ludus_proto::{Command, EventKind, ServerLine};
use ludus_sense::screens::Library;
use ludus_sense::source::{Frame, SourceConfig};
use ludusd::client::Client;
use ludusd::server::{bind, run, Daemon};

const W: u32 = 16;

/// Tre righe BGRx (ripetute su 2 righe) con dHash ben distinti: rampa su, rampa giù, gradini.
fn picture(kind: usize) -> Vec<u8> {
    (0..2 * W)
        .flat_map(|i| {
            let x = i % W;
            let v = match kind {
                0 => x * 16,
                1 => (W - 1 - x) * 16,
                _ => [0, 200, 60, 255][(x / 4) as usize],
            } as u8;
            [v, v, v, 0]
        })
        .collect()
}

const GAME: usize = 0;
const CENTER: usize = 1;
const HOME: usize = 2;

fn library() -> Library {
    let mut lib = Library::new(vec![], 0.2);
    for (id, kind) in [("game.hsr", GAME), ("ps5.centro_controllo", CENTER), ("ps5.home", HOME)] {
        let f = Frame { seq: 0, at: Instant::now(), width: W, height: 2, bgrx: Arc::new(picture(kind)) };
        lib.add(id, &f.to_gray_scaled(320, 180));
    }
    lib
}

/// Schermo finto: il file che la sorgente ripete; si sostituisce con un rename, mai a metà.
struct Screen(PathBuf);

impl Screen {
    fn show(&self, kind: usize) {
        let tmp = self.0.with_extension("tmp");
        std::fs::write(&tmp, picture(kind)).unwrap();
        std::fs::rename(&tmp, &self.0).unwrap();
    }
}

/// La PS5 finta: PS apre il centro, X dal centro va alla home solo se prima c'è stato DN.
struct FakePs5 {
    screen: Arc<Screen>,
    current: usize,
    prev: u16,
    focus_on_bar: bool,
    presses: Arc<Mutex<Vec<Button>>>,
}

impl PadSink for FakePs5 {
    fn write(&mut self, s: &PadState) -> io::Result<()> {
        for b in [Button::PS, Button::DN, Button::X, Button::O] {
            if !s.pressed(b) || self.prev_pressed(b) {
                continue;
            }
            self.presses.lock().unwrap().push(b);
            match (b, self.current) {
                (Button::PS, _) => (self.current, self.focus_on_bar) = (CENTER, false),
                (Button::DN, CENTER) => self.focus_on_bar = true,
                (Button::X, CENTER) if self.focus_on_bar => self.current = HOME,
                (Button::O, CENTER) => self.current = GAME,
                _ => continue,
            }
            self.screen.show(self.current);
        }
        self.prev = s.buttons;
        Ok(())
    }
}

impl FakePs5 {
    fn prev_pressed(&self, b: Button) -> bool {
        PadState { buttons: self.prev, ..Default::default() }.pressed(b)
    }
}

fn notif(rx: &Receiver<ServerLine>) -> (String, bool) {
    loop {
        if let ServerLine::Event(e) = rx.recv_timeout(Duration::from_secs(20)).expect("nessuna notif") {
            if let EventKind::Notif { text } = e.kind {
                return (text, e.wake_agent);
            }
        }
    }
}

/// Demone con schermate e sorgente sul file `screen`, iscritto al socket; gli eventi arrivano su `rx`.
fn start(name: &str, pad: Box<dyn PadSink>, screen: &Screen) -> (Arc<Daemon>, Receiver<ServerLine>, PathBuf) {
    let daemon = Daemon::with_pad(pad);
    daemon.attach_screens(library());
    let path = std::env::temp_dir().join(format!("ludus-test-{}-{name}.sock", std::process::id()));
    let listener = bind(&path).unwrap();
    thread::spawn({
        let daemon = Arc::clone(&daemon);
        move || run(daemon, listener)
    });
    let mut client = Client::connect(&path).unwrap();
    assert!(client.call(Command::Subscribe).unwrap().ok);
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        while let Ok(line) = client.read() {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let script = format!("while :; do cat '{}' || exit; sleep 0.01; done", screen.0.display());
    daemon.attach_sense(SourceConfig { command: vec!["sh".into(), "-c".into(), script], width: W, height: 2 });
    (daemon, rx, path)
}

#[test]
fn from_game_to_home() {
    let screen = Arc::new(Screen(std::env::temp_dir().join(format!("ludus-test-{}-nav.raw", std::process::id()))));
    screen.show(GAME);
    let presses = Arc::new(Mutex::new(Vec::new()));
    let pad = FakePs5 { screen: Arc::clone(&screen), current: GAME, prev: 0, focus_on_bar: false, presses: Arc::clone(&presses) };
    let (daemon, rx, path) = start("nav", Box::new(pad), &screen);

    daemon.go_home(Duration::from_secs(20), &AtomicBool::new(false));
    let (text, wake) = notif(&rx);
    assert!(text.starts_with("up: home raggiunta"), "{text}");
    assert!(!wake);
    assert_eq!(*presses.lock().unwrap(), [Button::PS, Button::DN, Button::X]);
    assert_eq!(daemon.status().screen.as_deref(), Some("ps5.home"));
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&screen.0);
}

#[test]
fn stuck_screen_times_out_and_wakes_agent() {
    let screen = Screen(std::env::temp_dir().join(format!("ludus-test-{}-navstuck.raw", std::process::id())));
    screen.show(CENTER);
    let (daemon, rx, path) = start("navstuck", Box::new(NullPad), &screen);

    daemon.go_home(Duration::from_secs(3), &AtomicBool::new(false));
    let (text, wake) = notif(&rx);
    assert_eq!(text, "up: home non raggiunta: timeout di 3 s, ultima schermata ps5.centro_controllo");
    assert!(wake);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&screen.0);
}
