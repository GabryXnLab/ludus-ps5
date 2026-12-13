//! `up`/`down` contro un demone con chiaki-ng finto (script shell), senza la PS5.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use ludus_pad::NullPad;
use ludus_proto::{Command, ConsoleState, EventKind, ServerLine, StreamState};
use ludusd::client::Client;
use ludusd::config;
use ludusd::server::{bind, run, Daemon};

fn tempdir(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ludusd-life-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// `discover` stampa ready; qualsiasi altro sottocomando (lo stream) scrive il proprio PID e resta vivo.
fn fake_chiaki(dir: &Path) -> PathBuf {
    let p = dir.join("chiaki.sh");
    let body = format!("#!/bin/sh\ncase \"$*\" in\n*discover*) echo 'State: ready' ;;\n*) echo $$ > {}/pid; exec sleep 60 ;;\nesac\n", dir.display());
    std::fs::write(&p, body).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn start(dir: &Path, cfg_json: Option<String>, name: &str) -> (Arc<Daemon>, Client) {
    let life = cfg_json.map(|j| {
        let f = dir.join("ludusd.json");
        std::fs::write(&f, j).unwrap();
        config::load(&f).unwrap().unwrap()
    });
    let daemon = Daemon::with_config(Box::new(NullPad), life);
    let path = dir.join(format!("{name}.sock"));
    let listener = bind(&path).unwrap();
    let server = Arc::clone(&daemon);
    thread::spawn(move || run(server, listener));
    (daemon, Client::connect(&path).unwrap())
}

fn next_stream(client: &mut Client) -> StreamState {
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        if let ServerLine::Event(e) = client.read().unwrap() {
            if let EventKind::Stream { state } = e.kind {
                return state;
            }
        }
    }
    panic!("nessun evento stream entro 10 s");
}

fn alive(pid: i32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
        && !std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default().contains(") Z ")
}

#[test]
fn up_and_down_drive_the_fake_stream() {
    let dir = tempdir("ok");
    std::fs::write(dir.join("key"), "chiave-finta\n").unwrap();
    let sh = fake_chiaki(&dir);
    let json = format!(
        r#"{{"host":"192.0.2.1","nick":"ps5","key_file":"{}","chiaki_cmd":["/bin/sh","{}"],"wake_timeout_s":10}}"#,
        dir.join("key").display(),
        sh.display()
    );
    let (daemon, mut client) = start(&dir, Some(json), "ok");
    assert!(client.call(Command::Subscribe).unwrap().ok);

    assert!(client.call(Command::Up).unwrap().ok);
    assert_eq!(next_stream(&mut client), StreamState::Connecting);
    daemon.mark_frame();
    assert_eq!(next_stream(&mut client), StreamState::Up);

    let status = client.call(Command::Status).unwrap().status.unwrap();
    assert_eq!(status.console, ConsoleState::Ready);
    assert_eq!(status.stream, StreamState::Up);
    let pid: i32 = std::fs::read_to_string(dir.join("pid")).unwrap().trim().parse().unwrap();
    assert!(alive(pid));

    assert!(client.call(Command::Down).unwrap().ok);
    assert_eq!(next_stream(&mut client), StreamState::Down);
    let status = client.call(Command::Status).unwrap().status.unwrap();
    assert_eq!(status.stream, StreamState::Down);
    assert_eq!(status.console, ConsoleState::Unknown, "dopo down lo stato della console non è più osservato");
    assert!(!alive(pid), "il processo finto doveva essere terminato");
}

/// Con `sleep_cmd`: `down` lo lancia con lo stream ancora vivo e attende `standby` da `discover`.
#[test]
fn down_asks_sleep_before_closing_and_waits_standby() {
    let dir = tempdir("sleep");
    std::fs::write(dir.join("key"), "chiave-finta\n").unwrap();
    let sh = dir.join("chiaki.sh");
    let body = format!(
        "#!/bin/sh\nd={d}\ncase \"$*\" in\n--dormi) [ -d /proc/$(cat $d/pid) ] && touch $d/asleep ;;\n\
         *discover*) if [ -f $d/asleep ]; then echo 'State: standby'; else echo 'State: ready'; fi ;;\n\
         *) echo $$ > $d/pid; exec sleep 60 ;;\nesac\n",
        d = dir.display()
    );
    std::fs::write(&sh, body).unwrap();
    std::fs::set_permissions(&sh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let json = format!(
        r#"{{"host":"192.0.2.1","nick":"ps5","key_file":"{k}","chiaki_cmd":["/bin/sh","{c}"],"sleep_cmd":["/bin/sh","{c}","--dormi"],"power_log":"{p}"}}"#,
        k = dir.join("key").display(),
        c = sh.display(),
        p = dir.join("power.log").display()
    );
    let (daemon, mut client) = start(&dir, Some(json), "sleep");
    assert!(client.call(Command::Subscribe).unwrap().ok);
    assert!(client.call(Command::Up).unwrap().ok);
    assert_eq!(next_stream(&mut client), StreamState::Connecting);
    daemon.mark_frame();
    assert_eq!(next_stream(&mut client), StreamState::Up);

    assert!(client.call(Command::Down).unwrap().ok);
    assert!(dir.join("asleep").exists(), "il riposo va chiesto con lo stream ancora vivo");
    let status = client.call(Command::Status).unwrap().status.unwrap();
    assert_eq!(status.console, ConsoleState::Standby);
    assert_eq!(status.stream, StreamState::Down);

    // Un secondo riposo subito dopo supera il tetto: lo stream si chiude, la PS5 resta accesa.
    std::fs::remove_file(dir.join("asleep")).unwrap();
    assert!(client.call(Command::Up).unwrap().ok);
    let mut s = next_stream(&mut client);
    while s == StreamState::Down {
        s = next_stream(&mut client);
    }
    assert_eq!(s, StreamState::Connecting);
    daemon.mark_frame();
    assert_eq!(next_stream(&mut client), StreamState::Up);
    let reply = client.call(Command::Down).unwrap();
    assert!(!reply.ok);
    assert!(reply.error.unwrap().contains("tetto ai riposi"));
    assert!(!dir.join("asleep").exists(), "oltre il tetto il riposo non va chiesto");
    assert_eq!(client.call(Command::Status).unwrap().status.unwrap().stream, StreamState::Down);
}

/// PS5 occupata dal proprietario: chiaki esce con «Remote is already in use», nessun rilancio (ognuno aprirebbe
/// una finestra sul suo desktop), `stream_error` lo dice e un `up` subito dopo è rifiutato con errore chiaro.
#[test]
fn ps5_in_uso_un_solo_avvio_e_up_rifiutato() {
    let dir = tempdir("inuse");
    std::fs::write(dir.join("key"), "chiave-finta\n").unwrap();
    let sh = dir.join("chiaki.sh");
    let body = format!(
        "#!/bin/sh\ncase \"$*\" in\n*discover*) echo 'State: ready' ;;\n*) echo x >> {d}/runs; echo '[E] Reported Application Reason: 0x80108b10 (Remote is already in use)'; exit 0 ;;\nesac\n",
        d = dir.display()
    );
    std::fs::write(&sh, body).unwrap();
    std::fs::set_permissions(&sh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let json = format!(
        r#"{{"host":"192.0.2.1","nick":"ps5","key_file":"{}","chiaki_cmd":["/bin/sh","{}"],"wake_timeout_s":10}}"#,
        dir.join("key").display(),
        sh.display()
    );
    let (_daemon, mut client) = start(&dir, Some(json), "inuse");
    assert!(client.call(Command::Subscribe).unwrap().ok);
    assert!(client.call(Command::Up).unwrap().ok);
    assert_eq!(next_stream(&mut client), StreamState::Connecting);
    assert_eq!(next_stream(&mut client), StreamState::Down);
    // il backoff iniziale (1 s) e il successivo sono passati: nessun rilancio
    thread::sleep(Duration::from_millis(3500));
    assert_eq!(std::fs::read_to_string(dir.join("runs")).unwrap().lines().count(), 1);
    let status = client.call(Command::Status).unwrap().status.unwrap();
    assert_eq!(status.stream, StreamState::Down);
    assert!(status.stream_error.unwrap().contains("Remote is already in use"));
    let reply = client.call(Command::Up).unwrap();
    assert!(!reply.ok);
    assert!(reply.error.unwrap().contains("in uso"));
    assert_eq!(std::fs::read_to_string(dir.join("runs")).unwrap().lines().count(), 1);
}

#[test]
fn up_and_down_without_config_fail_clearly() {
    let dir = tempdir("nocfg");
    let (_daemon, mut client) = start(&dir, None, "nocfg");
    for cmd in [Command::Up, Command::Down] {
        let reply = client.call(cmd).unwrap();
        assert!(!reply.ok);
        assert!(reply.error.unwrap().contains("configurazione"));
    }
    assert_eq!(client.call(Command::Status).unwrap().status.unwrap().stream, StreamState::Down);
}

#[test]
fn config_missing_is_none_but_invalid_is_error() {
    let dir = tempdir("cfg");
    assert!(config::load(&dir.join("assente.json")).unwrap().is_none());
    std::fs::write(dir.join("rotto.json"), "{").unwrap();
    assert!(config::load(&dir.join("rotto.json")).is_err());
}
