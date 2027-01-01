//! Modalità demo (traccia D, DA.2): una sequenza finta del proprietario su frame sintetici passa dallo stesso
//! `EffectTracker` delle azioni dell'agente e dà `steps.jsonl` con keyframe prima/dopo.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use image::{GrayImage, Luma};
use ludus_pad::PadState;
use ludus_proto::lan::Button;
use ludus_proto::Command;
use ludusd::client::Client;
use ludusd::demo::{DemoRec, Edge};
use ludusd::effect::{EffectTracker, STILL_FRAMES};
use ludusd::server::{bind, run, Daemon};

fn tmp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("ludus-test-{}-demo-{name}", std::process::id()))
}

fn press(b: Button) -> PadState {
    PadState { buttons: 1 << Button::ALL.iter().position(|x| *x == b).unwrap(), ..Default::default() }
}

fn frame(v: u8) -> GrayImage {
    GrayImage::from_pixel(640, 360, Luma([v]))
}

fn with_box(y: u32) -> GrayImage {
    let mut f = frame(40);
    for x in 50..250 {
        for t in 0..3 {
            f.put_pixel(x, y + t, Luma([230]));
            f.put_pixel(x, y + 30 - t, Luma([230]));
        }
    }
    f
}

/// Il cablaggio di `server/` (`demo_edge` in `demo_session.rs`, `on_screen_frame` in `screens.rs`) su un tracker e un registratore.
struct Rig {
    rec: DemoRec,
    tracker: EffectTracker,
    pad: PadState,
}

impl Rig {
    fn pad(&mut self, t: u64, next: PadState) {
        let prev = std::mem::replace(&mut self.pad, next);
        match self.rec.edge(t, &prev, &next, Some("game.hsr")).unwrap() {
            Edge::Started(id) => {
                if let Some(e) = self.tracker.on_started(&id) {
                    self.rec.on_effect(&e, Some("game.hsr")).unwrap();
                }
            }
            Edge::Ended(id) => self.tracker.on_end(&id, t),
            Edge::Nothing => {}
        }
    }

    fn show(&mut self, t: u64, img: &GrayImage, stable: u32) {
        let e = self.tracker.on_frame(img, stable, t);
        self.rec.on_frame(img);
        if let Some(e) = e {
            self.rec.on_effect(&e, Some("game.hsr")).unwrap();
        }
    }
}

#[test]
fn owner_sequence_gives_steps_and_keyframes() {
    let dir = tmp("steps");
    let _ = std::fs::remove_dir_all(&dir);
    let mut r = Rig { rec: DemoRec::create(&dir).unwrap(), tracker: EffectTracker::default(), pad: PadState::default() };
    r.show(0, &with_box(50), 10);
    // DN: il fuoco scende; poi una sosta lunga (si legge)
    r.pad(1000, press(Button::DN));
    r.pad(1090, PadState::default());
    r.show(1800, &with_box(90), STILL_FRAMES);
    // ✕: cambia schermata; mark del proprietario
    r.pad(4000, press(Button::X));
    r.pad(4050, PadState::default());
    r.show(4700, &frame(200), STILL_FRAMES);
    r.rec.mark("qui i relic");
    // O, poi una pressione nuova dopo 250 ms: il passo resta, marcato fast
    r.pad(5000, press(Button::O));
    r.pad(5050, PadState::default());
    r.pad(5300, press(Button::DN));
    r.pad(5600, PadState::default());
    assert_eq!(r.rec.finish().unwrap(), 4);

    let steps: Vec<serde_json::Value> = std::fs::read_to_string(dir.join("steps.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let s = |i: usize, k: &str| steps[i][k].clone();
    assert_eq!((s(0, "n"), s(0, "lan"), s(0, "effect"), s(0, "read")), (serde_json::Value::from(1u32), "DN".into(), "focus".into(), true.into()));
    assert_eq!((s(0, "pre"), s(0, "post")), ("key/0001-pre.png".into(), "key/0001-post.png".into()));
    assert_eq!(s(0, "dwell_ms"), serde_json::Value::from(2910u64));
    assert_eq!((s(1, "lan"), s(1, "effect"), s(1, "mark")), ("X".into(), "screen".into(), "qui i relic".into()));
    assert_eq!(s(1, "pre"), serde_json::Value::from("key/0001-post.png"), "pre uguale al post di prima: non si riscrive");
    assert_eq!((s(2, "lan"), s(2, "fast"), s(2, "read")), ("O".into(), true.into(), false.into()));
    assert!(steps[0].get("fast").is_none());
    assert_eq!(s(3, "lan"), serde_json::Value::from("DN:300"), "tenuto 300 ms");
    for f in ["key/0001-pre.png", "key/0001-post.png", "key/0002-post.png"] {
        assert!(dir.join(f).exists(), "{f}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn demo_command_creates_session_and_refuses_act() {
    let base = tmp("daemon");
    let _ = std::fs::remove_dir_all(&base);
    let daemon = Daemon::new();
    daemon.set_demo_dir(base.clone());
    let path = tmp("daemon.sock");
    let listener = bind(&path).unwrap();
    thread::spawn({
        let d = Arc::clone(&daemon);
        move || run(d, listener)
    });
    let mut client = Client::connect(&path).unwrap();
    assert!(client.call(Command::Demo { scope: "games/hsr".into(), name: "build".into() }).unwrap().ok);
    assert!(!client.call(Command::Act { lan: "O".into(), look: None, expect: None }).unwrap().ok);
    assert!(client.call(Command::DemoMark { text: "qui".into() }).unwrap().ok);
    assert!(client.call(Command::DemoStop).unwrap().ok);
    let sessions: Vec<_> = std::fs::read_dir(base.join("games/hsr")).unwrap().flatten().collect();
    assert_eq!(sessions.len(), 1);
    let d = sessions[0].path();
    assert!(d.file_name().unwrap().to_string_lossy().starts_with("build-"));
    assert!(d.join("steps.jsonl").exists() && d.join("meta.json").exists(), "{d:?}: demo = sessione di ludus-rec");
    let _ = std::fs::remove_dir_all(&base);
}

/// Ambito e nome diventano cartelle: fuori dal pattern di command.schema.json uscirebbero dalla radice delle demo,
/// dove poi la rotazione cancella le sessioni più vecchie.
#[test]
fn demo_names_cannot_leave_the_demo_dir() {
    let root = tmp("fuga");
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("demos");
    let daemon = Daemon::new();
    daemon.set_demo_dir(base.clone());
    let path = tmp("fuga.sock");
    let listener = bind(&path).unwrap();
    thread::spawn({
        let d = Arc::clone(&daemon);
        move || run(d, listener)
    });
    let mut client = Client::connect(&path).unwrap();
    let absolute = root.join("assoluto").display().to_string();
    for (scope, name) in [("../fuori", "x"), (absolute.as_str(), "x"), ("games/..", "x"), ("games", "../../x"), ("", "x"), ("games", "")] {
        let reply = client.call(Command::Demo { scope: scope.into(), name: name.into() }).unwrap();
        let _ = client.call(Command::DemoStop);
        assert!(!reply.ok, "demo {scope:?} {name:?} accettata");
    }
    assert!(!root.exists(), "niente si crea per un nome rifiutato");
}

/// Senza frame (percezione spenta, o prima del primo) l'effetto non arriva mai: i passi restano comunque.
#[test]
fn steps_without_frames_are_all_written() {
    let dir = tmp("noframe");
    let _ = std::fs::remove_dir_all(&dir);
    let mut r = Rig { rec: DemoRec::create(&dir).unwrap(), tracker: EffectTracker::default(), pad: PadState::default() };
    for (i, b) in [Button::DN, Button::X, Button::O, Button::UP].into_iter().enumerate() {
        r.pad(1000 * (i as u64 + 1), press(b));
        r.pad(1000 * (i as u64 + 1) + 80, PadState::default());
    }
    assert_eq!(r.rec.finish().unwrap(), 4);
    let text = std::fs::read_to_string(dir.join("steps.jsonl")).unwrap();
    let lans: Vec<String> = text.lines().map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap()["lan"].as_str().unwrap().into()).collect();
    assert_eq!(lans, ["DN", "X", "O", "UP"]);
    let _ = std::fs::remove_dir_all(&dir);
}
