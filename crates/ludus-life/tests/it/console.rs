use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use ludus_life::{Console, ConsoleConfig, LifeError};
use ludus_proto::ConsoleState;

fn script(dir: &Path, body: &str) -> String {
    let p = dir.join("chiaki.sh");
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p.to_string_lossy().into_owned()
}

fn cfg(dir: &Path, sh: String) -> ConsoleConfig {
    std::fs::write(dir.join("key"), "SEGRETO1\n").unwrap();
    let mut c = ConsoleConfig::new("192.0.2.1", dir.join("key"));
    c.base_cmd = vec!["/bin/sh".into(), sh];
    c.poll_interval = Duration::from_millis(50);
    c.discover_timeout = Duration::from_millis(500);
    c
}

#[test]
fn standby_poi_ready_dopo_wakeup() {
    let d = tempdir("life-wake");
    let flag = d.join("woken");
    let sh = script(
        &d,
        &format!(
            r#"case "$1" in
discover) if [ -f {f} ]; then echo "State: Ready"; else echo "State: standby"; fi;;
wakeup) [ "$2 $3 $4 $5 $6" = "-5 -h 192.0.2.1 -r SEGRETO1" ] && touch {f};;
esac"#,
            f = flag.display()
        ),
    );
    Console::new(cfg(&d, sh)).wake_until_ready(Duration::from_secs(5)).unwrap();
    assert!(flag.exists());
}

#[test]
fn riposo_atteso_attraverso_il_silenzio() {
    let d = tempdir("life-sleep");
    let n = d.join("n");
    // Prima ready, poi due giri senza risposta (si addormenta), poi standby.
    let sh = script(
        &d,
        &format!(
            r#"echo x >> {n}; case $(wc -l < {n}) in 1) echo "State: ready";; 2|3) exit 1;; *) echo "State: standby";; esac"#,
            n = n.display()
        ),
    );
    Console::new(cfg(&d, sh.clone())).wait_standby(Duration::from_secs(5)).unwrap();
    std::fs::remove_file(&n).unwrap();
    assert!(matches!(
        Console::new(cfg(&d, sh)).wait_standby(Duration::from_millis(120)),
        Err(LifeError::Timeout(ConsoleState::Ready | ConsoleState::Absent))
    ));
}

#[test]
fn nessuna_risposta_e_assente() {
    let d = tempdir("life-absent");
    let sh = script(&d, "sleep 5");
    let c = Console::new(cfg(&d, sh));
    assert_eq!(c.discover(), ConsoleState::Absent);
    assert!(matches!(c.wake_until_ready(Duration::from_millis(300)), Err(LifeError::Timeout(ConsoleState::Absent))));
}

#[test]
fn errore_chiave_non_la_rivela() {
    let d = tempdir("life-key");
    let sh = script(&d, "echo 'State: standby'");
    let mut c = cfg(&d, sh);
    std::fs::write(d.join("key"), "").unwrap();
    let err = Console::new(c.clone()).wakeup().unwrap_err().to_string();
    assert!(err.contains("vuota"));
    c.key_file = d.join("manca");
    let err = Console::new(c).wakeup().unwrap_err().to_string();
    assert!(!err.contains("SEGRETO1"));
}

/// Il nome della console è libero: un byte non UTF-8 non deve far passare per assente una PS5 che risponde.
#[test]
fn risposta_con_byte_non_utf8_si_legge() {
    let d = tempdir("life-latin1");
    let sh = script(&d, r"printf '[I] Host Name: PS5 di Nicol\362\n[I] State: ready\n'");
    assert_eq!(Console::new(cfg(&d, sh)).discover(), ConsoleState::Ready);
}

/// Un `wakeup` che non torna (rete giù) non deve bloccare `up` oltre il suo timeout.
#[test]
fn wakeup_appeso_rispetta_il_timeout() {
    let d = tempdir("life-wake-hang");
    let sh = script(&d, r#"case "$1" in discover) echo "State: standby";; wakeup) exec sleep 4;; esac"#);
    let t = std::time::Instant::now();
    let r = Console::new(cfg(&d, sh)).wake_until_ready(Duration::from_millis(300));
    assert!(matches!(r, Err(LifeError::Timeout(ConsoleState::Standby))), "{r:?}");
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
}

fn tempdir(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}
