//! Libreria delle schermate collegata alla sorgente video: `screen.changed` agli iscritti e in `status`.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use ludus_proto::{Command, EventKind, ServerLine};
use ludus_sense::screens::Library;
use ludus_sense::source::{Frame, SourceConfig};
use ludusd::client::Client;
use ludusd::server::{bind, run, Daemon};

const W: u32 = 16;

/// Riga BGRx di grigi crescenti (o decrescenti), ripetuta su 2 righe.
fn ramp(up: bool) -> Vec<u8> {
    (0..2 * W).flat_map(|i| {
        let x = i % W;
        let v = (if up { x } else { W - 1 - x } * 16) as u8;
        [v, v, v, 0]
    })
    .collect()
}

fn printf_arg(px: &[u8]) -> String {
    px.iter().map(|b| format!("\\{b:03o}")).collect()
}

#[test]
fn source_frames_become_screen_events() {
    let mut lib = Library::new(vec![], 0.2);
    for (id, up) in [("ps5.home", true), ("chiaki.idle", false)] {
        let f = Frame { seq: 0, at: Instant::now(), width: W, height: 2, bgrx: Arc::new(ramp(up)) };
        lib.add(id, &f.to_gray_scaled(320, 180));
    }
    let daemon = Daemon::new();
    daemon.attach_screens(lib);
    let (idle, home) = (printf_arg(&ramp(false)), printf_arg(&ramp(true)));
    // 30 frame della vista di chiaki-ng, poi la home per sempre, uno ogni 10 ms.
    let script = format!("i=0; while [ $i -lt 30 ]; do printf '{idle}' || exit; i=$((i+1)); sleep 0.01; done; while :; do printf '{home}' || exit; sleep 0.01; done");
    let path = std::env::temp_dir().join(format!("ludus-test-{}-screens.sock", std::process::id()));
    let listener = bind(&path).unwrap();
    thread::spawn({
        let daemon = Arc::clone(&daemon);
        move || run(daemon, listener)
    });
    let mut client = Client::connect(&path).unwrap();
    assert!(client.call(Command::Subscribe).unwrap().ok);
    daemon.attach_sense(SourceConfig { command: vec!["sh".into(), "-c".into(), script], width: W, height: 2 });

    let mut seen = Vec::new();
    while seen.len() < 2 {
        if let ServerLine::Event(e) = client.read().unwrap() {
            if let EventKind::ScreenChanged { screen, prev, conf } = e.kind {
                assert!(conf > 0.99, "{conf}");
                seen.push((screen, prev));
            }
        }
    }
    assert_eq!(seen[0], ("chiaki.idle".to_string(), None));
    assert_eq!(seen[1], ("ps5.home".to_string(), Some("chiaki.idle".to_string())));
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut client2 = Client::connect(&path).unwrap();
    while client2.call(Command::Status).unwrap().status.unwrap().screen.as_deref() != Some("ps5.home") {
        assert!(Instant::now() < deadline, "status senza schermata");
        thread::sleep(Duration::from_millis(20));
    }
    let _ = std::fs::remove_file(&path);
}

#[test]
fn gray_cost_for_ocr() {
    let f = Frame { seq: 0, at: Instant::now(), width: 1280, height: 720, bgrx: Arc::new(vec![90; 1280 * 720 * 4]) };
    for (w, h) in [(640, 360), (1280, 720)] {
        let t = Instant::now();
        for _ in 0..20 {
            std::hint::black_box(f.to_gray_scaled(w, h));
        }
        eprintln!("to_gray_scaled {w}x{h}: {:.2} ms", t.elapsed().as_secs_f64() * 50.0);
    }
}
