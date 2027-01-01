use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ludus_life::{Clock, SharedFrames, StreamConfig, Supervisor, SystemClock};
use ludus_proto::StreamState::{self, *};

fn tempdir(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn script(dir: &Path, body: &str) -> String {
    let p = dir.join("chiaki.sh");
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p.to_string_lossy().into_owned()
}

fn cfg(sh: String) -> StreamConfig {
    let mut c = StreamConfig::new("ps5", "192.0.2.1");
    c.base_cmd = vec!["/bin/sh".into(), sh];
    c.frame_timeout = Duration::from_millis(400);
    c.connect_timeout = Duration::from_secs(5);
    c.term_grace = Duration::from_millis(200);
    c.backoff_initial = Duration::from_millis(100);
    c.backoff_max = Duration::from_millis(400);
    c.stable_after = Duration::from_secs(60);
    c.in_use_wait = Duration::from_millis(100);
    c
}

type Sup = Supervisor<Arc<SystemClock>, SharedFrames>;

fn setup(sh: String) -> (Sup, SharedFrames, Arc<SystemClock>) {
    let frames = SharedFrames::new();
    let clock = Arc::new(SystemClock::new());
    (Supervisor::new(cfg(sh), clock.clone(), frames.clone()), frames, clock)
}

/// Gira finché la sequenza vista non finisce con `want`; `feed` simula sense (frame se true).
fn drive(sup: &mut Sup, frames: &SharedFrames, clock: &SystemClock, want: &[StreamState], mut feed: impl FnMut(&[StreamState]) -> bool) -> Vec<StreamState> {
    let mut seen = vec![];
    let end = Instant::now() + Duration::from_secs(15);
    while Instant::now() < end && !seen.ends_with(want) {
        if feed(&seen) {
            frames.mark(clock.now());
        }
        if let Some(s) = sup.tick() {
            seen.push(s);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    seen
}

#[test]
fn processo_che_muore_riparte_e_torna_up() {
    let d = tempdir("life-die");
    let runs = d.join("runs");
    let sh = script(&d, &format!("echo x >> {r}\nif [ $(wc -l < {r}) -ge 2 ]; then exec sleep 30; fi\nexit 1", r = runs.display()));
    let (mut sup, frames, clock) = setup(sh);
    let seen = drive(&mut sup, &frames, &clock, &[Down, Reconnecting, Up], |_| true);
    assert_eq!(seen.first(), Some(&Connecting), "{seen:?}");
    assert!(seen.ends_with(&[Down, Reconnecting, Up]), "{seen:?}");
}

fn frames_stop_case(body: &str, name: &str) {
    let d = tempdir(name);
    let pids = d.join("pids");
    let sh = script(&d, &format!("echo $$ >> {p}\n{body}", p = pids.display()));
    let (mut sup, frames, clock) = setup(sh);
    // frame finché non si è visto il primo Up, poi silenzio fino alla caduta, poi di nuovo frame
    let seen = drive(&mut sup, &frames, &clock, &[Up, Down, Reconnecting, Up], |seen| !seen.contains(&Up) || seen.contains(&Reconnecting));
    assert!(seen.ends_with(&[Up, Down, Reconnecting, Up]), "{seen:?}");
    let first: i32 = std::fs::read_to_string(&pids).unwrap().lines().next().unwrap().parse().unwrap();
    // SAFETY: segnale 0 = solo verifica di esistenza
    assert_ne!(unsafe { libc::kill(first, 0) }, 0, "il primo processo è ancora vivo");
}

#[test]
fn frame_fermi_chiudono_e_riavviano() {
    frames_stop_case("exec sleep 30", "life-frames");
}

#[test]
fn processo_che_ignora_sigterm_viene_ucciso() {
    frames_stop_case("trap '' TERM\nwhile :; do sleep 0.1; done", "life-term");
}

/// `ludusd` ucciso non passa da `stop`. Il segnale di morte del padre è del thread che avvia il figlio: lo si simula
/// chiudendo quel thread senza far girare il `Drop` del supervisore.
#[test]
#[cfg(target_os = "linux")]
fn chiaki_muore_col_padre() {
    let d = tempdir("life-orphan");
    let pids = d.join("pids");
    let sh = script(&d, &format!("echo $$ > {}\nexec sleep 30", pids.display()));
    let pid = std::thread::spawn(move || {
        let (mut sup, _frames, _clock) = setup(sh);
        sup.tick();
        let end = Instant::now() + Duration::from_secs(10);
        let pid = loop {
            let text = std::fs::read_to_string(&pids).unwrap_or_default();
            if let Some(line) = text.strip_suffix('\n') {
                break line.parse::<i32>().unwrap();
            }
            assert!(Instant::now() < end, "il finto chiaki non è partito");
            std::thread::sleep(Duration::from_millis(10));
        };
        std::mem::forget(sup);
        pid
    })
    .join()
    .unwrap();
    let mut status = 0;
    let end = Instant::now() + Duration::from_secs(5);
    // SAFETY: pid è un figlio di questo processo, e il suo `Child` è stato dimenticato: nessun altro lo attende.
    while unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) } == 0 {
        if Instant::now() >= end {
            // SAFETY: stesso figlio di sopra, ancora vivo.
            unsafe { libc::kill(pid, libc::SIGKILL) };
            panic!("chiaki è sopravvissuto al padre");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(libc::WIFSIGNALED(status) && libc::WTERMSIG(status) == libc::SIGTERM, "stato {status}");
}

/// F1.9: chiaki-ng in modalità `stream` non mostra schermate d'errore (spinner e uscita, misurato su
/// ludus-pc il 31/10): la causa sta solo nel log di sessione, su stdout e con i colori ANSI.
#[test]
fn errore_di_connessione_dal_log_e_azzerato_quando_sale() {
    let dir = tempdir("ludus-life-err");
    let flag = dir.join("secondo");
    let sh = script(
        &dir,
        &format!(
            "if [ -e {f} ]; then sleep 30; fi\ntouch {f}\nprintf '[I] Trying to request session\\n\\033[38;5;31m[E] \\033[0mSession request connect failed: No route to host\\n\\033[38;5;31m[E] \\033[0mSession request connect failed eventually.\\n[I] Session has quit\\n'\necho 'chiaki.gui: rumore' >&2\nexit 0",
            f = flag.display()
        ),
    );
    let (mut sup, frames, clock) = setup(sh);
    let err = sup.last_error();
    let seen = drive(&mut sup, &frames, &clock, &[Down], |_| false);
    assert_eq!(seen, vec![Connecting, Down]);
    assert_eq!(err.lock().unwrap().as_deref(), Some("Session request connect failed: No route to host"));
    let seen = drive(&mut sup, &frames, &clock, &[Up], |s| s.last() == Some(&Reconnecting));
    assert_eq!(seen, vec![Reconnecting, Up]);
    assert_eq!(*err.lock().unwrap(), None);
}

/// Un errore senza `[E]` (es. nick non configurato: «No configuration found for 'X'», exit 1) vale
/// come causa solo se il processo esce con errore.
#[test]
fn uscita_con_errore_senza_riga_e_usa_l_ultima_riga() {
    let dir = tempdir("ludus-life-err2");
    let sh = script(&dir, "echo 'qt: rumore' >&2\necho \"No configuration found for 'ps5'\" >&2\nexit 1");
    let (mut sup, frames, clock) = setup(sh);
    let err = sup.last_error();
    let seen = drive(&mut sup, &frames, &clock, &[Down], |_| false);
    assert_eq!(seen, vec![Connecting, Down]);
    assert_eq!(err.lock().unwrap().as_deref(), Some("No configuration found for 'ps5'"));
}

#[test]
fn schermo_scuro_con_frame_letti_non_fa_cadere_lo_stream() {
    let d = tempdir("life-dark");
    let sh = script(&d, "exec sleep 30");
    let (mut sup, frames, clock) = setup(sh);
    let mut seen = vec![];
    let end = Instant::now() + Duration::from_millis(2500);
    while Instant::now() < end {
        // frame con immagine finché non è Up, poi solo frame letti senza immagine (menu scuro)
        if seen.contains(&Up) {
            frames.mark_read(clock.now());
        } else {
            frames.mark(clock.now());
        }
        if let Some(s) = sup.tick() {
            seen.push(s);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(seen, vec![Connecting, Up], "{seen:?}");
}

/// PS5 in uso da un'altra sessione Remote Play (il proprietario): riprovare apre ogni volta una finestra
/// sul suo desktop. Un solo avvio, poi il supervisore si ferma finché non lo si ricrea con un nuovo `up`.
#[test]
fn ps5_in_uso_non_si_riprova() {
    let dir = tempdir("ludus-life-inuse");
    let runs = dir.join("runs");
    let sh = script(
        &dir,
        &format!("echo x >> {r}\nprintf '[E] Reported Application Reason: 0x80108b10 (Remote is already in use)\\n'\nexit 0", r = runs.display()),
    );
    let (mut sup, frames, clock) = setup(sh);
    let err = sup.last_error();
    let seen = drive(&mut sup, &frames, &clock, &[Down], |_| false);
    assert_eq!(seen, vec![Connecting, Down]);
    assert!(err.lock().unwrap().as_deref().unwrap().contains("Remote is already in use"));
    assert!(sup.halted());
    // oltre il backoff massimo: nessun rilancio
    let end = Instant::now() + Duration::from_millis(800);
    while Instant::now() < end {
        assert_eq!(sup.tick(), None);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(std::fs::read_to_string(&runs).unwrap().lines().count(), 1);
}

/// Una riga non UTF-8 non deve chiudere il lettore: l'errore che segue è la causa da mostrare.
#[test]
fn errore_dopo_una_riga_non_utf8_si_vede() {
    let d = tempdir("life-latin1-out");
    let sh = script(&d, r"printf '[I] console Nicol\362\n'; sleep 0.2; echo '[E] connect failed: No route to host'; exit 1");
    let (mut sup, frames, clock) = setup(sh);
    let last_error = sup.last_error();
    drive(&mut sup, &frames, &clock, &[Down], |_| false);
    assert_eq!(last_error.lock().unwrap().as_deref(), Some("connect failed: No route to host"));
}

/// Finita una sessione nostra, la console può dire «già in uso» perché non l'ha ancora rilasciata (2026-12-30).
#[test]
fn in_uso_dopo_una_sessione_nostra_si_riprova_poche_volte() {
    for (free_at, last, runs_expected) in [(3, Up, 3), (99, Down, 5)] {
        let dir = tempdir(&format!("ludus-life-own-{free_at}"));
        let runs = dir.join("runs");
        // La prima corsa dà immagini ed esce; le seguenti trovano la console occupata, fino alla corsa `free_at`.
        let sh = script(
            &dir,
            &format!(
                "echo x >> {r}\nn=$(wc -l < {r})\n[ $n = 1 ] && {{ sleep 0.4; exit 0; }}\n[ $n -ge {free_at} ] && exec sleep 30\nprintf '[E] Remote is already in use\\n'",
                r = runs.display()
            ),
        );
        let (mut sup, frames, clock) = setup(sh);
        let count = || std::fs::read_to_string(&runs).map_or(0, |t| t.lines().count());
        let mut seen = vec![];
        let end = Instant::now() + Duration::from_secs(15);
        while Instant::now() < end && !sup.halted() && !(count() >= free_at && seen.last() == Some(&Up)) {
            if [1, free_at].contains(&count()) {
                frames.mark(clock.now());
            }
            seen.extend(sup.tick());
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!((seen.last(), count()), (Some(&last), runs_expected), "{seen:?}");
        assert_eq!(sup.halted(), last == Down);
        sup.stop();
    }
}
