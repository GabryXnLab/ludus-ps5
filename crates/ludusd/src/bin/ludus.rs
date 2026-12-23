//! CLI di Ludus (ARCHITETTURA §2).

use std::process::ExitCode;

use ludus_proto::{socket_path, to_line, Command, ServerLine};
use ludusd::client::Client;

const USAGE: &str = "uso: ludus <status [--json] | events | act \"<lan>\" [--look <frame> --expect \"<testo>\"] | snap <file.png> | rec <cartella> | rec-stop | up | down | stop | pause | resume | goal \"<testo>\" | assist on [--rules <r1,r2>] [--shadow] [--ttl <s>] | assist off | demo <scope> <nome> | demo-stop | demo-mark \"<testo>\" | screen learn <etichetta> [<file.png>] | sound cut <sessione> <t_ms> <nome> [--ms 2000] | sound scan <campione> <sessione> | sound tune <campione> <sessione>... [--marks t1,t2,…] | reflex test <regola> <sessione> [--marks t1,t2,…] | reflex list | reflex enable <id> | reflex disable <id> | version>";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["version"] | ["--version"] => {
            println!("ludus {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["status"] => status(false),
        ["status", "--json"] => status(true),
        ["events"] => events(),
        ["act", lan] => act(lan, None, None),
        ["act", lan, "--look", look, "--expect", expect] if look.parse::<u64>().is_ok() => act(lan, look.parse().ok(), Some(expect)),
        ["snap", path] => snap(path),
        ["rec", dir] => simple(Command::Rec { path: absolute(dir) }),
        ["rec-stop"] => simple(Command::RecStop),
        ["up"] => simple(Command::Up),
        ["down"] => simple(Command::Down),
        ["stop"] => simple(Command::Stop),
        ["pause"] => simple(Command::Pause),
        ["resume"] => simple(Command::Resume),
        ["goal", text] => simple(Command::Goal { text: text.to_string() }),
        ["assist", "on", rest @ ..] => match assist_on(rest) {
            Some(cmd) => simple(cmd),
            None => {
                eprintln!("{USAGE}");
                ExitCode::from(2)
            }
        },
        ["assist", "off"] => simple(Command::Assist { on: false, rules: None, shadow: None, ttl_s: None }),
        ["demo", scope, name] => simple(Command::Demo { scope: scope.to_string(), name: name.to_string() }),
        ["demo-stop"] => simple(Command::DemoStop),
        ["demo-mark", text] => simple(Command::DemoMark { text: text.to_string() }),
        ["screen", "learn", class] => learn(class, None),
        ["screen", "learn", class, png] => learn(class, Some(png)),
        ["sound", rest @ ..] => sound(rest),
        ["reflex", "list"] => reflex_list(),
        ["reflex", "enable", id] => simple(Command::ReflexEnable { rule: id.to_string() }),
        ["reflex", "disable", id] => simple(Command::ReflexDisable { rule: id.to_string() }),
        ["reflex", "test", rule, session, rest @ ..] => reflex_test(rule, session, rest),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// `--marks t1,t2,…` (ms della sessione).
fn parse_marks(v: &str) -> Result<Vec<f64>, String> {
    v.split(',').filter(|m| !m.is_empty()).map(|m| m.parse::<f64>().map_err(|_| format!("segno «{m}» non numerico"))).collect()
}

/// `reflex test`: offline su una sessione registrata (logica in `ludusd::reflex_cli`).
fn reflex_test(rule: &str, session: &str, rest: &[&str]) -> ExitCode {
    use std::path::Path;
    let marks = match rest {
        [] => Ok(Vec::new()),
        ["--marks", v] => parse_marks(v),
        _ => Err(USAGE.to_string()),
    };
    match marks.and_then(|m| ludusd::reflex_cli::test(Path::new(rule), Path::new(session), &m)) {
        Ok(r) => {
            print!("{}", ludusd::reflex_cli::format(&r));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

/// `reflex list`: una riga per regola nel motore del demone.
fn reflex_list() -> ExitCode {
    let Some(mut client) = connect() else { return ExitCode::FAILURE };
    match client.call(Command::ReflexList) {
        Ok(reply) if reply.ok => {
            for r in reply.reflexes.unwrap_or_default() {
                let state = match (r.suspended, r.enabled) {
                    (Some(why), _) => format!("sospesa ({why:?})"),
                    (None, true) => "abilitata".into(),
                    (None, false) => "disabilitata".into(),
                };
                println!("{}  {}  scatti {}  {state}", r.id, if r.assist { "assist" } else { "-" }, r.fires);
            }
            ExitCode::SUCCESS
        }
        Ok(reply) => {
            eprintln!("ludus: {}", reply.error.unwrap_or_default());
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("ludus: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `sound cut|scan|tune`: lavorano offline su una sessione registrata, senza demone (logica in `ludusd::sound_cli`).
fn sound(args: &[&str]) -> ExitCode {
    use ludusd::sound_cli as sc;
    use std::path::{Path, PathBuf};
    let res: Result<(), String> = match args {
        ["cut", session, t, name, rest @ ..] => (|| {
            let ms = match rest {
                [] => 2000,
                ["--ms", v] => v.parse().map_err(|_| format!("--ms {v}"))?,
                _ => return Err(USAGE.to_string()),
            };
            let t_ms = t.parse().map_err(|_| format!("t_ms «{t}» non è un intero"))?;
            let (wav, json) = sc::cut(Path::new(session), t_ms, Path::new(name), ms)?;
            println!("{}\n{}", wav.display(), json.display());
            Ok(())
        })(),
        ["scan", sample, session] => sc::scan(Path::new(sample), Path::new(session)).map(|hits| {
            hits.iter().for_each(|h| println!("{:.0} ms  punteggio {:.3}", h.onset_ms, h.score));
            println!("{} scatti", hits.len());
        }),
        ["tune", sample, rest @ ..] => (|| {
            let (mut sessions, mut marks) = (Vec::new(), Vec::new());
            let mut it = rest.iter();
            while let Some(a) = it.next() {
                if *a == "--marks" {
                    marks.extend(parse_marks(it.next().ok_or("--marks senza valori")?)?);
                } else {
                    sessions.push(PathBuf::from(a));
                }
            }
            if sessions.is_empty() {
                return Err(USAGE.to_string());
            }
            print!("{}", sc::format_tune(&sc::tune(Path::new(sample), &sessions, &marks)?));
            Ok(())
        })(),
        _ => Err(USAGE.to_string()),
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

/// `assist on [--rules a,b] [--shadow] [--ttl <s>]`; `None` se gli argomenti non tornano.
fn assist_on(mut rest: &[&str]) -> Option<Command> {
    let (mut rules, mut shadow, mut ttl_s) = (None, None, None);
    while let Some((flag, tail)) = rest.split_first() {
        rest = match (*flag, tail) {
            ("--shadow", t) => {
                shadow = Some(true);
                t
            }
            ("--rules", [v, t @ ..]) => {
                rules = Some(v.split(',').filter(|r| !r.is_empty()).map(String::from).collect());
                t
            }
            ("--ttl", [v, t @ ..]) => {
                ttl_s = Some(v.parse().ok()?);
                t
            }
            _ => return None,
        };
    }
    Some(Command::Assist { on: true, rules, shadow, ttl_s })
}

/// Il demone scrive il file: un percorso relativo andrebbe letto rispetto alla sua cartella, non alla nostra.
fn absolute(path: &str) -> String {
    std::path::absolute(path).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| path.to_string())
}

fn connect() -> Option<Client> {
    let path = socket_path();
    match Client::connect(&path) {
        Ok(c) => Some(c),
        Err(e) => {
            eprintln!("ludus: ludusd non raggiunto su {}: {e}", path.display());
            None
        }
    }
}

fn status(json: bool) -> ExitCode {
    let Some(mut client) = connect() else { return ExitCode::FAILURE };
    match client.call(Command::Status) {
        Ok(reply) if reply.ok => {
            let s = reply.status.expect("status ok porta sempre lo stato");
            if json {
                println!("{}", to_line(&s));
            } else {
                let screen = s.screen.as_deref().unwrap_or("-");
                let frames = s.frames.map_or("-".to_string(), |n| n.to_string());
                let rec = s.rec.as_deref().unwrap_or("-");
                let paused = if s.paused { " · IN PAUSA" } else { "" };
                let goal = s.goal.as_deref().unwrap_or("-");
                let mode = s.mode.map_or(String::new(), |m| format!(" · modalità {m:?}"));
                let owner = s.owner.map_or(String::new(), |o| format!(" · proprietario {o:?}"));
                let err = s.stream_error.as_deref().map_or(String::new(), |e| format!(" · errore stream: {e}"));
                println!(
                    "ludusd {} · attivo da {:.0} s · console {:?} · stream {:?} · schermata {screen} · frame {frames} · rec {rec} · obiettivo {goal}{mode}{owner}{paused}{err}",
                    s.version, s.uptime_s, s.console, s.stream
                );
            }
            ExitCode::SUCCESS
        }
        Ok(reply) => {
            eprintln!("ludus: {}", reply.error.unwrap_or_default());
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("ludus: {e}");
            ExitCode::FAILURE
        }
    }
}

fn act(lan: &str, look: Option<u64>, expect: Option<&str>) -> ExitCode {
    let Some(mut client) = connect() else { return ExitCode::FAILURE };
    match client.call(Command::Act { lan: lan.to_string(), look, expect: expect.map(str::to_string) }) {
        Ok(reply) if reply.ok => {
            println!("{}", reply.action_id.expect("act ok porta sempre action_id"));
            ExitCode::SUCCESS
        }
        Ok(reply) => {
            eprintln!("ludus: {}", reply.error.unwrap_or_default());
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("ludus: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Stampa il numero del frame salvato: è il `look` che un ✕ successivo deve citare.
fn snap(path: &str) -> ExitCode {
    let Some(mut client) = connect() else { return ExitCode::FAILURE };
    match client.call(Command::Snap { path: absolute(path) }) {
        Ok(reply) if reply.ok => {
            println!("{}", reply.frame.expect("snap ok porta sempre frame"));
            ExitCode::SUCCESS
        }
        Ok(reply) => {
            eprintln!("ludus: {}", reply.error.unwrap_or_default());
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("ludus: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Cartella della libreria: `LUDUS_SCREENS` se è una cartella (quella che ludusd carica), altrimenti
/// `$LUDUS_WORKSPACE/ps5/screens` (default `~/ludus-workspace`, come l'harness).
fn screens_dir() -> std::path::PathBuf {
    if let Some(p) = std::env::var_os("LUDUS_SCREENS").map(std::path::PathBuf::from).filter(|p| p.is_dir()) {
        return p;
    }
    let ws = std::env::var_os("LUDUS_WORKSPACE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            // Windows non definisce `HOME`: lì la cartella dell'utente è `USERPROFILE`.
            let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
            std::path::PathBuf::from(home.unwrap_or_default()).join("ludus-workspace")
        });
    ws.join("ps5/screens")
}

/// Senza file etichetta il frame corrente dello stream (`snap` del demone). ludusd carica la libreria
/// all'avvio: la schermata nuova vale dal prossimo riavvio.
fn learn(class: &str, png: Option<&str>) -> ExitCode {
    let dir = screens_dir();
    let snap_path = dir.join(".learn-snap.png");
    let png = match png {
        Some(p) => std::path::PathBuf::from(p),
        None => {
            if let Err(e) = std::fs::create_dir_all(&dir) {
                eprintln!("ludus: {}: {e}", dir.display());
                return ExitCode::FAILURE;
            }
            if snap(&snap_path.to_string_lossy()) != ExitCode::SUCCESS {
                return ExitCode::FAILURE;
            }
            snap_path.clone()
        }
    };
    let res = ludus_sense::screens::learn(&dir, class, &png);
    let _ = std::fs::remove_file(&snap_path);
    match res {
        Ok(name) => {
            println!("{} (riavvia ludusd per usarla)", dir.join(name).display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("ludus: {e}");
            ExitCode::FAILURE
        }
    }
}

fn simple(cmd: Command) -> ExitCode {
    let Some(mut client) = connect() else { return ExitCode::FAILURE };
    match client.call(cmd) {
        Ok(reply) if reply.ok => ExitCode::SUCCESS,
        Ok(reply) => {
            eprintln!("ludus: {}", reply.error.unwrap_or_default());
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("ludus: {e}");
            ExitCode::FAILURE
        }
    }
}

fn events() -> ExitCode {
    let Some(mut client) = connect() else { return ExitCode::FAILURE };
    if let Err(e) = client.call(Command::Subscribe) {
        eprintln!("ludus: {e}");
        return ExitCode::FAILURE;
    }
    loop {
        match client.read() {
            Ok(ServerLine::Event(event)) => println!("{}", to_line(&event)),
            Ok(ServerLine::Reply(_)) => {}
            Err(e) => {
                eprintln!("ludus: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
}
