//! `rec`/`rec_stop`: una sessione registrata da `ludusd` si riapre in un replay sincronizzato.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use ludus_proto::lan::Button;
use ludus_proto::{Command, EventKind, ServerLine};
use ludus_rec::{Event, Replay};
use ludus_sense::source::SourceConfig;
use ludusd::client::Client;
use ludusd::server::{bind, run, Daemon, RecLimits};

// Il test di replay misura durate a ±8 ms: non deve girare accanto all'altro.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let daemon = Daemon::new();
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
    assert!(client.call(Command::Act { lan: "X:200".into(), look: None, expect: None }).unwrap().ok);
    while !matches!(client.read().unwrap(), ServerLine::Event(e) if matches!(e.kind, EventKind::ActionDone(_))) {}
    wait_until("meno di 20 blocchi audio", || blocks_on_disk() >= 20);
    // Per ultimi due frame nuovi: la sessione finisce con un frame dopo il rilascio e accanto all'ultimo audio.
    let seen = frames_on_disk();
    wait_until("meno di 5 frame, o nessuno dopo il rilascio", || frames_on_disk() >= 5.max(seen + 2));
    let reply = client.call(Command::RecStop).unwrap();
    assert!(reply.ok, "{reply:?}");
    assert_eq!(client.call(Command::Status).unwrap().status.unwrap().rec, None);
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
    // Il mixer va a 8 ms: la durata registrata è quella chiesta, a meno di un tick per lato.
    assert!((200..=216).contains(&(up - down)), "X tenuto {} ms", up - down);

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
    // Blocchi da 960 campioni dentro lo stesso intervallo dei frame.
    assert!(audio.len() >= 20, "solo {} blocchi audio", audio.len());
    assert!(audio.iter().all(|&(_, n)| n == 960));
    assert!(audio.first().unwrap().0 + 20 >= replay.meta.start_ms && audio.last().unwrap().0 <= *frames.last().unwrap() + 200);
    assert_eq!(replay.state_at(down + 100).map(|s| s.pressed(Button::X)), Some(true));

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&sock);
}

#[test]
fn recording_stops_at_session_cap_and_start_rotates_old_sessions() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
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

    thread::sleep(Duration::from_millis(800));
    assert_eq!(client.call(Command::Status).unwrap().status.unwrap().rec, None, "la registrazione si ferma al tetto");
    assert!(!client.call(Command::RecStop).unwrap().ok);
    let replay = Replay::open(&dir).unwrap();
    let frames = replay.events().filter(|e| matches!(e, Ok(Event::Frame { .. }))).count();
    assert_eq!(frames, 2);

    let _ = std::fs::remove_dir_all(&parent);
    let _ = std::fs::remove_file(&sock);
}
