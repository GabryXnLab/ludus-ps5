//! `ludus status` e il flusso di eventi contro un `ludusd` vivo.

use std::path::PathBuf;
use std::process::{Child, Command as Proc};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use ludus_proto::event::SafetyReason;
use ludus_proto::{Command, EventKind, ServerLine, StreamState};
use ludusd::client::Client;
use ludusd::server::{bind, run, Daemon};

fn sock(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("ludus-test-{}-{name}.sock", std::process::id()))
}

struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn status_answers_with_daemon_alive() {
    let path = sock("cli");
    let _daemon = Killed(Proc::new(env!("CARGO_BIN_EXE_ludusd")).env("LUDUS_SOCK", &path).spawn().unwrap());
    let deadline = Instant::now() + Duration::from_secs(5);
    while Client::connect(&path).is_err() {
        assert!(Instant::now() < deadline, "ludusd non è salito");
        thread::sleep(Duration::from_millis(20));
    }

    let out = Proc::new(env!("CARGO_BIN_EXE_ludus")).args(["status", "--json"]).env("LUDUS_SOCK", &path).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let status: ludus_proto::Status = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(status.stream, StreamState::Down);

    // Un secondo demone sullo stesso socket non lo ruba al primo.
    let second = Proc::new(env!("CARGO_BIN_EXE_ludusd")).env("LUDUS_SOCK", &path).output().unwrap();
    assert!(!second.status.success());
    drop(_daemon);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn status_fails_without_daemon() {
    let out = Proc::new(env!("CARGO_BIN_EXE_ludus")).arg("status").env("LUDUS_SOCK", sock("assente")).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("ludusd non raggiunto"));
}

#[test]
fn subscriber_receives_events() {
    let path = sock("eventi");
    let daemon = Daemon::new();
    let listener = bind(&path).unwrap();
    let server = Arc::clone(&daemon);
    thread::spawn(move || run(server, listener));

    let mut client = Client::connect(&path).unwrap();
    assert!(client.call(Command::Subscribe).unwrap().ok);
    daemon.emit(EventKind::Stream { state: StreamState::Up }, false);
    match client.read().unwrap() {
        ServerLine::Event(e) => assert_eq!(e.kind, EventKind::Stream { state: StreamState::Up }),
        other => panic!("atteso un evento, arrivato {other:?}"),
    }
    let _ = std::fs::remove_file(&path);
}

fn next_event(client: &mut Client) -> EventKind {
    loop {
        if let ServerLine::Event(e) = client.read().unwrap() {
            return e.kind;
        }
    }
}

#[test]
fn act_runs_through_mixer_and_safety_events_reach_subscribers() {
    let path = sock("pad");
    let daemon = Daemon::new();
    daemon.observe_screen(Some("ps5.home"));
    let listener = bind(&path).unwrap();
    let observer = Arc::clone(&daemon);
    thread::spawn(move || run(daemon, listener));

    let mut client = Client::connect(&path).unwrap();
    assert!(client.call(Command::Subscribe).unwrap().ok);

    observer.observe_snap(1);
    let reply = client.call(Command::Act { lan: "X".into(), look: Some(1), expect: Some("il cursore si sposta".into()) }).unwrap();
    assert!(reply.ok, "{reply:?}");
    let action_id = reply.action_id.unwrap();
    match next_event(&mut client) {
        EventKind::ActionStarted(a) => assert_eq!(a.action_id, action_id),
        other => panic!("atteso action.started, arrivato {other:?}"),
    }
    match next_event(&mut client) {
        EventKind::ActionDone(a) => assert_eq!(a.action_id, action_id),
        other => panic!("atteso action.done, arrivato {other:?}"),
    }

    let reply = client.call(Command::Act { lan: "PS:1000".into(), look: None, expect: None }).unwrap();
    assert!(!reply.ok && reply.error.is_some() && reply.action_id.is_none());
    assert!(matches!(next_event(&mut client), EventKind::Safety { reason: SafetyReason::ForbiddenInput, .. }));

    let reply = client.call(Command::Act { lan: "???".into(), look: None, expect: None }).unwrap();
    assert!(!reply.ok);

    assert!(client.call(Command::Stop).unwrap().ok);
    assert!(matches!(next_event(&mut client), EventKind::Safety { reason: SafetyReason::Stop, .. }));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn snap_writes_latest_frame_as_png() {
    let path = sock("snap");
    let png = std::env::temp_dir().join(format!("ludus-test-{}-snap.png", std::process::id()));
    let px = r"\001\002\003\000".repeat(8);
    let script = format!("while :; do printf '{px}' || exit; sleep 0.02; done");
    let _daemon = Killed(
        Proc::new(env!("CARGO_BIN_EXE_ludusd"))
            .env("LUDUS_SOCK", &path)
            .env("LUDUS_SENSE", "cmd")
            .env("LUDUS_SENSE_SIZE", "4x2")
            .env("LUDUS_SENSE_CMD", script)
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while Client::connect(&path).is_err() {
        assert!(Instant::now() < deadline, "ludusd non è salito");
        thread::sleep(Duration::from_millis(20));
    }
    let mut client = Client::connect(&path).unwrap();
    loop {
        let status = client.call(Command::Status).unwrap().status.unwrap();
        if status.frames.unwrap_or(0) >= 3 {
            break;
        }
        assert!(Instant::now() < deadline, "nessun frame ricevuto");
        thread::sleep(Duration::from_millis(20));
    }

    let out = Proc::new(env!("CARGO_BIN_EXE_ludus")).args(["snap"]).arg(&png).env("LUDUS_SOCK", &path).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let img = image::open(&png).unwrap().to_rgb8();
    assert_eq!((img.width(), img.height()), (4, 2));
    assert_eq!(img.get_pixel(1, 1).0, [3, 2, 1]);
    let _ = std::fs::remove_file(&png);
}

#[test]
fn snap_without_sense_is_an_error() {
    let daemon = Daemon::new();
    let path = sock("snap-off");
    let listener = bind(&path).unwrap();
    thread::spawn({
        let daemon = Arc::clone(&daemon);
        move || run(daemon, listener)
    });
    let mut client = Client::connect(&path).unwrap();
    let reply = client.call(Command::Snap { path: "/tmp/ludus-mai.png".into() }).unwrap();
    assert!(!reply.ok);
    assert!(reply.error.unwrap().contains("percezione spenta"));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn pause_rejects_act_until_resume_and_goal_shows_in_status() {
    let path = sock("pause");
    let daemon = Daemon::new();
    daemon.observe_screen(Some("ps5.home"));
    let listener = bind(&path).unwrap();
    let observer = Arc::clone(&daemon);
    thread::spawn(move || run(daemon, listener));

    let mut client = Client::connect(&path).unwrap();
    assert!(client.call(Command::Subscribe).unwrap().ok);
    assert!(client.call(Command::Pause).unwrap().ok);
    assert!(matches!(next_event(&mut client), EventKind::Notif { text } if text.contains("pausa")));
    let reply = client.call(Command::Act { lan: "X".into(), look: None, expect: None }).unwrap();
    assert!(!reply.ok && reply.error.unwrap().contains("pausa"));

    assert!(client.call(Command::Goal { text: "home".into() }).unwrap().ok);
    assert!(matches!(next_event(&mut client), EventKind::Notif { text } if text == "obiettivo: home"));
    let status = client.call(Command::Status).unwrap().status.unwrap();
    assert!(status.paused);
    assert_eq!(status.goal.as_deref(), Some("home"));

    assert!(client.call(Command::Resume).unwrap().ok);
    assert!(matches!(next_event(&mut client), EventKind::Notif { text } if text.contains("ripreso")));
    observer.observe_snap(2);
    assert!(client.call(Command::Act { lan: "X".into(), look: Some(2), expect: Some("il cursore si sposta".into()) }).unwrap().ok);
    assert!(!client.call(Command::Status).unwrap().status.unwrap().paused);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn purchase_guard_wants_look_and_expect_for_x_until_approved() {
    let path = sock("guard");
    let daemon = Daemon::new();
    let listener = bind(&path).unwrap();
    thread::spawn({
        let daemon = Arc::clone(&daemon);
        move || run(daemon, listener)
    });
    let mut client = Client::connect(&path).unwrap();
    assert!(client.call(Command::Subscribe).unwrap().ok);
    let x = |look, expect: Option<&str>| Command::Act { lan: "X".into(), look, expect: expect.map(str::to_string) };

    daemon.observe_screen_at(Some("ps5.store"), 100);
    let reply = client.call(x(None, None)).unwrap();
    assert!(!reply.ok && reply.action_id.is_none(), "{reply:?}");
    assert!(matches!(next_event(&mut client), EventKind::Safety { reason: SafetyReason::ForbiddenInput, .. }));

    // Le altre levette non sono toccate dal guardrail.
    assert!(client.call(Command::Act { lan: "DN".into(), look: None, expect: None }).unwrap().ok);

    // Uno snap di prima del cambio di schermata, o mai consegnato, non vale.
    daemon.observe_snap(90);
    assert!(!client.call(x(Some(90), Some("apre il riepilogo"))).unwrap().ok);
    assert!(!client.call(x(Some(150), Some("apre il riepilogo"))).unwrap().ok);

    daemon.observe_snap(110);
    assert!(!client.call(x(Some(110), None)).unwrap().ok, "manca expect");
    let reply = client.call(x(Some(110), Some("apre il riepilogo"))).unwrap();
    assert!(reply.ok, "{reply:?}");
    assert!(!client.call(x(Some(110), Some("apre il riepilogo"))).unwrap().ok, "ogni ✕ consuma il suo snap");

    daemon.observe_snap(120);
    daemon.observe_ocr(&ludus_sense::cascade::OcrResult { name: "r".into(), frame: 0, lines: vec!["Conferma l'acquisto".into()], ms: 1.0 });
    assert!(!client.call(x(Some(120), Some("conferma"))).unwrap().ok, "pagamento: blocco anche con look");

    assert!(client.call(Command::Approve { ttl_ms: 5000 }).unwrap().ok);
    let reply = client.call(x(None, None)).unwrap();
    assert!(reply.ok, "{reply:?}");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn purchase_guard_reads_ocr_of_current_screen_only() {
    use ludus_sense::cascade::OcrResult;
    let path = sock("guard-ocr");
    let daemon = Daemon::new();
    let listener = bind(&path).unwrap();
    thread::spawn({
        let daemon = Arc::clone(&daemon);
        move || run(daemon, listener)
    });
    let mut client = Client::connect(&path).unwrap();
    let ocr = |frame, lines: &[&str]| OcrResult { name: "r".into(), frame, lines: lines.iter().map(|l| l.to_string()).collect(), ms: 1.0 };

    daemon.observe_screen(Some("ps5.store"));
    daemon.observe_ocr(&ocr(5, &["Giochi"]));
    assert_eq!(daemon.status().screen.as_deref(), Some("ps5.store"));
    daemon.observe_snap(7);
    assert!(client.call(Command::Act { lan: "X".into(), look: Some(7), expect: Some("scorre il menu".into()) }).unwrap().ok, "store senza pagamento, con look");

    // ROI diverse dello stesso frame arrivano in poll diversi: il testo di pagamento della prima resta.
    daemon.observe_ocr(&ocr(9, &["Conferma l'acquisto"]));
    daemon.observe_ocr(&ocr(9, &["Titolo"]));
    daemon.observe_snap(8);
    let reply = client.call(Command::Act { lan: "X".into(), look: Some(8), expect: Some("scorre il menu".into()) }).unwrap();
    assert!(!reply.ok && reply.error.unwrap().contains("pagamento"));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_second_subscribe_does_not_double_the_events() {
    let path = sock("iscritto-due-volte");
    let daemon = Daemon::new();
    let listener = bind(&path).unwrap();
    let server = Arc::clone(&daemon);
    thread::spawn(move || run(server, listener));

    let mut client = Client::connect(&path).unwrap();
    assert!(client.call(Command::Subscribe).unwrap().ok);
    assert!(client.call(Command::Subscribe).unwrap().ok);
    daemon.emit(EventKind::Stream { state: StreamState::Up }, false);
    daemon.emit(EventKind::Stream { state: StreamState::Down }, false);
    assert_eq!(next_event(&mut client), EventKind::Stream { state: StreamState::Up });
    assert_eq!(next_event(&mut client), EventKind::Stream { state: StreamState::Down });
    let _ = std::fs::remove_file(&path);
}
