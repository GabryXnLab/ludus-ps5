use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};

use ludus_panel::command::{BUSY, Live};
use ludus_panel::{Command, Daemon, Executor, Ludusd, Paths, Update};
use ludus_proto::{Reply, Request, to_line};

/// Un ludusd finto: riferisce i comandi ricevuti e risponde con `answer` (`None` = resta muto).
fn fake(dir: &std::path::Path, answer: fn(&Request) -> Option<Reply>) -> (Ludusd, Receiver<ludus_proto::Command>) {
    let socket = dir.join("ludus.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let (seen, commands) = channel();
    std::thread::spawn(move || {
        let mut mute = Vec::new();
        for mut stream in listener.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap()).read_line(&mut line).unwrap();
            let request: Request = serde_json::from_str(&line).unwrap();
            match answer(&request) {
                Some(reply) => writeln!(stream, "{}", to_line(&reply)).unwrap(),
                None => mute.push(stream),
            }
            let _ = seen.send(request.cmd);
        }
    });
    (Ludusd { socket }, commands)
}

fn run(ludusd: Ludusd, command: Command) -> Vec<Update> {
    let nowhere = std::path::PathBuf::from("niente");
    execute(&Live { ludusd, paths: Paths { games: nowhere.clone(), data: nowhere }, reading: Default::default(), halt: Default::default() }, command)
}

fn execute(live: &Live, command: Command) -> Vec<Update> {
    let updates = Mutex::new(Vec::new());
    live.run(command, &|u| updates.lock().unwrap().push(u));
    updates.into_inner().unwrap()
}

#[test]
fn an_absent_or_silent_ludusd_is_unreachable_not_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let absent = Ludusd { socket: dir.path().join("niente.sock") };
    assert_eq!(Daemon::ask(&absent), Daemon::Unreachable("ludusd non è avviato".into()));
    let (mute, _commands) = fake(dir.path(), |_| None);
    assert_eq!(Daemon::ask(&mute), Daemon::Unreachable("ludusd non risponde".into()));
}

#[test]
fn stop_also_closes_the_door_and_goes_out_even_if_the_pause_fails() {
    let dir = tempfile::tempdir().unwrap();
    let (ludusd, commands) = fake(dir.path(), |r| {
        Some(match r.cmd {
            ludus_proto::Command::Pause => Reply::err(r.id, "no"),
            _ => Reply::ok(r.id),
        })
    });
    let updates = run(ludusd, Command::Stop);
    assert_eq!(commands.recv().unwrap(), ludus_proto::Command::Pause);
    assert_eq!(commands.recv().unwrap(), ludus_proto::Command::Stop);
    assert_eq!(updates[0], Update::Refused("Pausa non riuscita: no".into()));
}

#[test]
fn a_stop_that_does_not_arrive_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let updates = run(Ludusd { socket: dir.path().join("niente.sock") }, Command::Stop);
    assert!(updates.contains(&Update::Refused("Stop non riuscito: ludusd non è avviato".into())));
}

#[test]
fn a_reading_that_cannot_start_says_why_and_leaves_room_for_the_next() {
    let nowhere = std::path::PathBuf::from("niente");
    let ludusd = Ludusd { socket: nowhere.join("niente.sock") };
    let live = Live { ludusd, paths: Paths { games: nowhere.clone(), data: nowhere }, reading: Default::default(), halt: Default::default() };
    let read = || Command::ReadAll { game: "prova".into() };
    for _ in 0..2 {
        let updates = execute(&live, read());
        assert!(matches!(updates.last(), Some(Update::Refused(why)) if why.contains("screens.json")), "{updates:?}");
    }
    live.reading.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(execute(&live, read()), [Update::Refused(BUSY.into())]);
}
