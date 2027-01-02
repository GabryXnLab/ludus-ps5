//! `rec`/`rec_stop`: una sessione registrata da `ludusd` si riapre in un replay sincronizzato.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ludus_pad::{PadSink, PadState};
use ludus_proto::lan::Button;
use ludus_proto::{Command, EventKind, ServerLine};
use ludus_rec::{Event, Replay};
use ludus_sense::source::SourceConfig;
use ludusd::client::Client;
use ludusd::server::{bind, run, Daemon, RecLimits, RecVideo};

/// Quante volte di fila, all'ultimo giro, il mixer ha scritto ✕ premuto (`true`) o no.
#[derive(Clone, Default)]
struct Pad(Arc<Mutex<(bool, usize)>>);

impl PadSink for Pad {
    fn write(&mut self, s: &PadState) -> std::io::Result<()> {
        let mut last = self.0.lock().unwrap();
        let on = s.pressed(Button::X);
        *last = (on, if last.0 == on { last.1 + 1 } else { 1 });
        Ok(())
    }
}

impl Pad {
    fn runs(&self, on: bool) -> usize {
        let last = self.0.lock().unwrap();
        if last.0 == on { last.1 } else { 0 }
    }
}

fn tmp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("ludus-test-{}-{name}", std::process::id()))
}

/// Aspetta un fatto, non un tempo: sotto carico i produttori finti rallentano. Il limite serve solo a non restare appesi.
fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    while !ok() {
        assert!(Instant::now() < end, "{what}");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn recorded_session_replays_inputs_and_frames_on_one_clock() {
    let pad = Pad::default();
    let daemon = Daemon::with_pad(Box::new(pad.clone()));
    // 4x2 BGRx con B=1 G=2 R=3, un frame ogni 20 ms.
    let px = r"\001\002\003\000".repeat(8);
    let script = format!("while :; do printf '{px}' || exit; sleep 0.02; done");
    daemon.attach_sense(SourceConfig { command: vec!["sh".into(), "-c".into(), script], width: 4, height: 2 });
    // PCM costante 0x0101 = 257, un blocco da 10 ms ogni ~10 ms.
    daemon.attach_audio(vec!["sh".into(), "-c".into(), "while :; do head -c 1920 /dev/zero | tr '\\0' '\\1' || exit; sleep 0.01; done".into()]);
    let sock = tmp("rec.sock");
    let listener = bind(&sock).unwrap();
    thread::spawn({
        let daemon = Arc::clone(&daemon);
        move || run(daemon, listener)
    });
    let dir = tmp("rec-session");
    let _ = std::fs::remove_dir_all(&dir);
    let dir_s = dir.to_string_lossy().into_owned();
    let mut client = Client::connect(&sock).unwrap();

    let reply = client.call(Command::RecStop).unwrap();
    assert!(!reply.ok, "rec_stop senza registrazione deve fallire");
    let reply = client.call(Command::Rec { path: dir_s.clone() }).unwrap();
    assert!(reply.ok, "{reply:?}");
    assert_eq!(client.call(Command::Status).unwrap().status.unwrap().rec.as_deref(), Some(dir_s.as_str()));
    assert!(!client.call(Command::Rec { path: tmp("altra").to_string_lossy().into() }).unwrap().ok);
    let frames_on_disk = || std::fs::read_dir(dir.join("frames")).unwrap().count();
    // Il WAV passa da un buffer: i blocchi già su disco sono al più quelli registrati.
    let blocks_on_disk = || std::fs::metadata(dir.join("audio.wav")).unwrap().len().saturating_sub(44) / (960 * 2);
    wait_until("nessun frame prima della pressione", || frames_on_disk() >= 2);
    assert!(client.call(Command::Subscribe).unwrap().ok);
    // Senza percezione la schermata è sconosciuta e ✕ resta bloccato dal guardrail finché il proprietario non approva.
    assert!(client.call(Command::Approve { ttl_ms: 60_000 }).unwrap().ok);
    // Tenuto finché non è arrivato un frame: con una durata fissa, a macchina carica, poteva finire prima.
    assert!(client.call(Command::Act { lan: "X:60000".into(), look: None, expect: None }).unwrap().ok);
    let started = loop {
        match client.read().unwrap() {
            ServerLine::Event(e) if matches!(e.kind, EventKind::ActionStarted(_)) => break (e.t * 1000.0) as u64,
            _ => {}
        }
    };
    // Al secondo giro con lo stesso stato il primo è già nella registrazione.
    wait_until("✕ mai premuto", || pad.runs(true) >= 2);
    let held = frames_on_disk();
    wait_until("nessun frame durante la pressione", || frames_on_disk() >= held + 2);
    assert!(client.call(Command::Stop).unwrap().ok);
    wait_until("✕ mai rilasciato", || pad.runs(false) >= 2);
    wait_until("meno di 20 blocchi audio", || blocks_on_disk() >= 20);
    // Per ultimi due frame nuovi: la sessione finisce con un frame dopo il rilascio e accanto all'ultimo audio.
    let seen = frames_on_disk();
    wait_until("meno di 5 frame, o nessuno dopo il rilascio", || frames_on_disk() >= 5.max(seen + 2));
    let reply = client.call(Command::RecStop).unwrap();
    assert!(reply.ok, "{reply:?}");
    let status = client.call(Command::Status).unwrap().status.unwrap();
    assert_eq!(status.rec, None);
    let stopped = (status.uptime_s * 1000.0) as u64;
    // La stessa cartella non si riusa: sovrascriverebbe la sessione.
    assert!(!client.call(Command::Rec { path: dir_s.clone() }).unwrap().ok);

    let replay = Replay::open(&dir).unwrap();
    assert_eq!((replay.meta.width, replay.meta.height), (320, 180));
    let events: Vec<Event> = replay.events().collect::<Result<_, _>>().unwrap();
    let presses: Vec<(u64, bool)> = events
        .iter()
        .filter_map(|e| match e {
            Event::Input { t_ms, state } => Some((*t_ms, state.pressed(Button::X))),
            _ => None,
        })
        .collect();
    let down = presses.iter().find(|p| p.1).expect("pressione di X registrata").0;
    let up = presses.iter().find(|p| p.0 > down && !p.1).expect("rilascio di X registrato").0;
    // Lo stesso orologio degli eventi e dello stato. Quanto dura una pressione lo prova `server.rs`, con i giri del mixer dati a mano.
    assert!((started..=stopped).contains(&down) && up <= stopped, "X da {down} a {up} ms, fra {started} e {stopped}");

    let frames: Vec<u64> = events
        .iter()
        .filter_map(|e| match e {
            Event::Frame { t_ms, rgb, .. } => {
                assert_eq!(rgb.len(), 320 * 180 * 3);
                assert_eq!(&rgb[..3], &[3, 2, 1]);
                Some(*t_ms)
            }
            _ => None,
        })
        .collect();
    // 10 fps, con frame prima, durante e dopo la pressione sullo stesso orologio.
    assert!(frames.len() >= 5, "solo {} frame", frames.len());
    assert!(frames.iter().any(|&t| t < down));
    assert!(frames.iter().any(|&t| (down..up).contains(&t)));
    assert!(frames.iter().any(|&t| t > up));
    assert!(frames.windows(2).all(|w| w[1] - w[0] >= 100));
    let audio: Vec<(u64, usize)> = events
        .iter()
        .filter_map(|e| match e {
            Event::Audio { t_ms, samples, .. } => {
                assert!(samples.iter().all(|&s| s == 257));
                Some((*t_ms, samples.len()))
            }
            _ => None,
        })
        .collect();
    // Blocchi da 960 campioni dentro la sessione, sullo stesso orologio dei frame.
    assert!(audio.len() >= 20, "solo {} blocchi audio", audio.len());
    assert!(audio.iter().all(|&(_, n)| n == 960));
    assert!(audio.first().unwrap().0 + 20 >= replay.meta.start_ms && audio.last().unwrap().0 <= stopped);
    assert!(*frames.last().unwrap() <= stopped);
    assert_eq!(replay.state_at((down + up) / 2).map(|s| s.pressed(Button::X)), Some(true));

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&sock);
}

#[test]
fn recording_stops_at_session_cap_and_start_rotates_old_sessions() {
    let daemon = Daemon::new();
    let px = r"\001\002\003\000".repeat(8);
    let script = format!("while :; do printf '{px}' || exit; sleep 0.02; done");
    daemon.attach_sense(SourceConfig { command: vec!["sh".into(), "-c".into(), script], width: 4, height: 2 });
    // Un frame ridotto pesa 172800 byte: il tetto ne ammette due.
    daemon.set_rec_limits(RecLimits { session_bytes: 400_000, total_bytes: 1000 });
    let sock = tmp("cap.sock");
    let listener = bind(&sock).unwrap();
    thread::spawn({
        let daemon = Arc::clone(&daemon);
        move || run(daemon, listener)
    });
    let parent = tmp("cap-parent");
    let _ = std::fs::remove_dir_all(&parent);
    let old = parent.join("vecchia");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(
        old.join("meta.json"),
        r#"{"clock":"x","start_ms":0,"width":2,"height":2,"fps":10,"sample_rate":48000,"channels":2}"#,
    )
    .unwrap();
    std::fs::write(old.join("grosso.bin"), vec![0u8; 5000]).unwrap();
    let altro = parent.join("altro");
    std::fs::create_dir_all(&altro).unwrap();
    std::fs::write(altro.join("dati.bin"), vec![0u8; 5000]).unwrap();

    let dir = parent.join("nuova");
    let mut client = Client::connect(&sock).unwrap();
    let reply = client.call(Command::Rec { path: dir.to_string_lossy().into_owned() }).unwrap();
    assert!(reply.ok, "{reply:?}");
    assert!(!old.exists(), "la sessione vecchia va ruotata via");
    assert!(altro.join("dati.bin").exists(), "una cartella senza meta.json non si tocca");

    wait_until("la registrazione si ferma al tetto", || client.call(Command::Status).unwrap().status.unwrap().rec.is_none());
    assert!(!client.call(Command::RecStop).unwrap().ok);
    let replay = Replay::open(&dir).unwrap();
    let frames = replay.events().filter(|e| matches!(e, Ok(Event::Frame { .. }))).count();
    assert_eq!(frames, 2);

    let _ = std::fs::remove_dir_all(&parent);
    let _ = std::fs::remove_file(&sock);
}

#[test]
fn rec_video_sets_the_size_and_rate_of_the_session() {
    let daemon = Daemon::new();
    daemon.set_rec_video("8x4@50".parse::<RecVideo>().unwrap());
    let px = r"\001\002\003\000".repeat(8);
    let script = format!("while :; do printf '{px}' || exit; sleep 0.02; done");
    daemon.attach_sense(SourceConfig { command: vec!["sh".into(), "-c".into(), script], width: 4, height: 2 });
    let sock = tmp("recv.sock");
    let listener = bind(&sock).unwrap();
    thread::spawn({
        let daemon = Arc::clone(&daemon);
        move || run(daemon, listener)
    });
    let dir = tmp("recv-session");
    let _ = std::fs::remove_dir_all(&dir);
    let mut client = Client::connect(&sock).unwrap();
    assert!(client.call(Command::Rec { path: dir.to_string_lossy().into_owned() }).unwrap().ok);
    wait_until("meno di 3 frame", || std::fs::read_dir(dir.join("frames")).is_ok_and(|d| d.count() >= 3));
    assert!(client.call(Command::RecStop).unwrap().ok);

    let replay = Replay::open(&dir).unwrap();
    assert_eq!((replay.meta.width, replay.meta.height, replay.meta.fps), (8, 4, 50));
    let frames: Vec<usize> = replay.events().filter_map(|e| if let Event::Frame { rgb, .. } = e.unwrap() { Some(rgb.len()) } else { None }).collect();
    assert!(frames.len() >= 3 && frames.iter().all(|&n| n == 8 * 4 * 3), "{frames:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
