//! Le impostazioni dal socket di un demone vero. La sua risposta è anche un esempio di `proto/`, che le prove di Python confrontano con lo schema.

use std::sync::Arc;
use std::thread;

use ludus_proto::command::OwnerPresence;
use ludus_proto::settings::SettingRow;
use ludus_proto::{to_line, Command, Reply};
use ludusd::client::Client;
use ludusd::config::LifeConfig;
use ludusd::server::{bind, run, Daemon};
use ludusd::settings::Desk;
use serde_json::{json, Value};

struct Bench {
    dir: tempfile::TempDir,
    daemon: Arc<Daemon>,
    client: Client,
}

impl Bench {
    fn new(before: Option<&str>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        if let Some(text) = before {
            std::fs::write(&file, text).unwrap();
        }
        let life: LifeConfig = serde_json::from_value(json!({ "host": "ps5.test", "nick": "Salotto", "key_file": "/manca" })).unwrap();
        let daemon = Daemon::new();
        let attached = daemon.attach_settings(Desk::new(file, Some(&life), None, &|_| None).unwrap());
        assert_eq!(attached.is_err(), before.is_some());
        let sock = dir.path().join("s");
        let listener = bind(&sock).unwrap();
        let server = Arc::clone(&daemon);
        thread::spawn(move || run(server, listener));
        Self { dir, daemon, client: Client::connect(&sock).unwrap() }
    }

    fn list(&mut self) -> Reply {
        self.client.call(Command::SettingsList { by: None, held: vec![] }).unwrap()
    }

    fn set(&mut self, setting: &str, value: Value) -> Reply {
        self.client.call(Command::SettingsSet { setting: setting.into(), value }).unwrap()
    }
}

fn row(reply: Reply, id: &str) -> SettingRow {
    reply.settings.unwrap().rows.into_iter().find(|r| r.setting == id).unwrap()
}

#[test]
fn the_real_answer_is_the_example_in_proto() {
    let said = serde_json::from_str::<Value>(&to_line(&Bench::new(None).list())).unwrap();
    let examples = include_str!("../../../../proto/examples/valid/command.jsonl");
    let known = examples.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).any(|e| e == said);
    assert!(known, "proto/examples/valid/command.jsonl non ha più la risposta vera, che adesso è:\n{said}");
}

#[test]
fn a_choice_is_written_answers_back_and_goes_away() {
    let mut b = Bench::new(None);
    let turns = row(b.set("agent.turns", json!(40)), "agent.turns");
    assert_eq!((turns.value, turns.start, turns.mine), (json!(40), Some(json!(25)), true));
    assert!(std::fs::read_to_string(b.dir.path().join("settings.json")).unwrap().contains("agent.turns"));
    assert!(b.set("agent.turns", json!(0)).error.unwrap().contains("da 1 a 500"));
    assert_eq!(row(b.list(), "agent.turns").value, json!(40), "un rifiuto non cambia niente");
    let back = b.client.call(Command::SettingsReset { setting: "agent.turns".into() }).unwrap();
    assert_eq!(row(back, "agent.turns").value, json!(25));
    assert!(!b.set("key_file", json!("/altra")).ok);
}

#[test]
fn the_controller_choice_acts_at_once() {
    let mut b = Bench::new(None);
    assert_eq!(b.daemon.status().owner, Some(OwnerPresence::Absent));
    b.set("owner.policy", json!("off"));
    assert_eq!(b.daemon.status().owner, None);
    b.set("owner.policy", json!("precedence"));
    assert_eq!(b.daemon.status().owner, Some(OwnerPresence::Absent));
}

/// La dimostrazione registra i tasti del controller: smettere di leggerlo a metà la lascerebbe vuota.
#[test]
fn the_controller_choice_waits_for_a_demo_to_end() {
    let mut b = Bench::new(None);
    b.daemon.set_demo_dir(b.dir.path().join("demo"));
    let started = b.client.call(Command::Demo { scope: "games/hsr".into(), name: "prova".into() }).unwrap();
    assert!(started.ok, "{started:?}");
    assert!(b.set("owner.policy", json!("off")).error.unwrap().contains("dimostrazione"));
    assert!(b.client.call(Command::DemoStop).unwrap().ok);
    assert!(b.set("owner.policy", json!("off")).ok);
}

#[test]
fn a_broken_file_answers_with_an_error_and_the_daemon_still_runs() {
    let mut b = Bench::new(Some("{rotto"));
    assert!(b.list().error.unwrap().contains("settings.json"));
    assert!(b.client.call(Command::Status).unwrap().ok);
    assert!(!b.set("agent.turns", json!(40)).ok);
}
