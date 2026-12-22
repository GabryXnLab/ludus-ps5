//! Modalità e cancello del proprietario (traccia D, D0.5) con una sorgente finta: i campioni del DualSense
//! entrano da `Daemon::owner_sample`, l'orologio da `owner_poll`.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use ludus_pad::PadState;
use ludus_proto::command::{Mode, OwnerPresence};
use ludus_proto::event::{OwnerState, SafetyReason};
use ludus_proto::lan::Button;
use ludus_proto::{Command, EventKind, Priority, ServerLine};
use ludusd::client::Client;
use ludusd::owner::Policy;
use ludusd::server::{bind, run, Daemon};

fn tmp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("ludus-test-{}-owner-{name}", std::process::id()))
}

fn start(name: &str, policy: Policy) -> (Arc<Daemon>, Client) {
    let daemon = Daemon::new();
    daemon.set_owner_policy(policy);
    let path = tmp(&format!("{name}.sock"));
    let listener = bind(&path).unwrap();
    let server = Arc::clone(&daemon);
    thread::spawn(move || run(server, listener));
    let mut client = Client::connect(&path).unwrap();
    assert!(client.call(Command::Subscribe).unwrap().ok);
    (daemon, client)
}

fn x() -> PadState {
    PadState { buttons: 1 << Button::ALL.iter().position(|b| *b == Button::X).unwrap(), ..Default::default() }
}

/// Primo evento che soddisfa `pred`; gli altri si scartano.
fn wait_for(client: &mut Client, pred: impl Fn(&EventKind) -> bool) -> EventKind {
    loop {
        if let ServerLine::Event(e) = client.read().unwrap() {
            if pred(&e.kind) {
                return e.kind;
            }
        }
    }
}

fn act(client: &mut Client, lan: &str) -> ludus_proto::Reply {
    client.call(Command::Act { lan: lan.into(), look: None, expect: None }).unwrap()
}

fn status(client: &mut Client) -> ludus_proto::Status {
    client.call(Command::Status).unwrap().status.unwrap()
}

#[test]
fn precedence_preempts_agent_and_refuses_act_until_idle() {
    let (daemon, mut client) = start("prec", Policy::Precedence);
    let reply = act(&mut client, "L 90 1 5000");
    assert!(reply.ok, "{reply:?}");
    let id = reply.action_id.unwrap();

    daemon.owner_sample(0, &x());
    assert_eq!(wait_for(&mut client, |k| matches!(k, EventKind::OwnerInput { .. })), EventKind::OwnerInput { state: OwnerState::Active });
    match wait_for(&mut client, |k| matches!(k, EventKind::ActionPreempted(_))) {
        EventKind::ActionPreempted(a) => assert_eq!((a.action_id, a.by), (id, Some(Priority::Owner))),
        _ => unreachable!(),
    }
    assert_eq!(status(&mut client).owner, Some(OwnerPresence::Active));
    assert!(!act(&mut client, "O").ok);
    assert!(matches!(wait_for(&mut client, |k| matches!(k, EventKind::Safety { .. })), EventKind::Safety { reason: SafetyReason::Owner, .. }));

    daemon.owner_sample(10, &PadState::default());
    daemon.owner_poll(5000);
    assert_eq!(wait_for(&mut client, |k| matches!(k, EventKind::OwnerInput { .. })), EventKind::OwnerInput { state: OwnerState::Idle });
    assert!(act(&mut client, "O").ok, "a riposo l'agente riprende");
}

#[test]
fn observe_only_reports() {
    let (daemon, mut client) = start("obs", Policy::Observe);
    daemon.owner_sample(0, &x());
    assert_eq!(wait_for(&mut client, |k| matches!(k, EventKind::OwnerInput { .. })), EventKind::OwnerInput { state: OwnerState::Active });
    let r = act(&mut client, "O");
    assert!(r.ok, "observe non ferma l'agente: {r:?}");
    assert_eq!(status(&mut client).mode, Some(Mode::Agent));
}

#[test]
fn demo_and_assist_refuse_act() {
    let (_daemon, mut client) = start("modi", Policy::Off);
    assert_eq!(status(&mut client).owner, None, "off non guarda il DualSense");
    assert!(client.call(Command::Demo { scope: "games/hsr".into(), name: "build".into() }).unwrap().ok);
    assert_eq!(status(&mut client).mode, Some(Mode::Demo));
    assert!(!act(&mut client, "O").ok);
    assert!(client.call(Command::DemoMark { text: "qui i relic".into() }).unwrap().ok);
    // le regole vere le prova tests/reflex.rs: qui un percorso inesistente farebbe fallire il carico
    let assist = Command::Assist { on: true, rules: None, shadow: Some(true), ttl_s: None };
    assert!(!client.call(assist.clone()).unwrap().ok, "assist non si accende sopra una demo");
    assert!(client.call(Command::DemoStop).unwrap().ok);
    assert!(!client.call(Command::DemoStop).unwrap().ok);

    assert!(client.call(assist).unwrap().ok);
    assert_eq!(status(&mut client).mode, Some(Mode::Assist));
    assert!(!act(&mut client, "O").ok);
    assert!(client.call(Command::Stop).unwrap().ok, "stop spegne anche l'assistenza");
    assert_eq!(status(&mut client).mode, Some(Mode::Agent));
    assert!(act(&mut client, "O").ok);
}

#[test]
fn owner_samples_are_recorded() {
    let (daemon, mut client) = start("rec", Policy::Observe);
    let dir = tmp("rec-session");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(client.call(Command::Rec { path: dir.to_string_lossy().into_owned() }).unwrap().ok);
    daemon.owner_sample(100, &x());
    daemon.owner_sample(250, &PadState::default());
    assert!(client.call(Command::RecStop).unwrap().ok);
    let replay = ludus_rec::Replay::open(&dir).unwrap();
    assert_eq!(replay.owner_state_at(200), Some(x()));
    assert_eq!(replay.owner_state_at(300), Some(PadState::default()));
    let _ = std::fs::remove_dir_all(&dir);
}
