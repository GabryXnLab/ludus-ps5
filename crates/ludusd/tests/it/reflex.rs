//! Riflessi in ludusd (DB.6): `assist on --rules` carica le regole, l'audio di una sessione sintetica entra da
//! `Daemon::on_audio` a blocchi da 10 ms come da `attach_audio`, il pad registra le pressioni.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::common;

use common::{session, tmp, START_MS};
use ludus_pad::{PadSink, PadState};
use ludus_proto::command::Mode;
use ludus_proto::event::SafetyReason;
use ludus_proto::lan::Button;
use ludus_proto::{Command, EventKind, Reply, ServerLine};
use ludus_sense::audio::{CHANNELS, CHUNK_FRAMES, RATE};
use ludus_sense::cascade::OcrResult;
use ludusd::client::Client;
use ludusd::server::{bind, run, Daemon};
use ludusd::sound_cli::{cut, Session};

const ONSET_MS: u64 = 1000;

/// Pad nullo che annota i fronti di pressione (istante, tasto).
#[derive(Clone, Default)]
struct RecPad {
    presses: Arc<Mutex<Vec<(Instant, Button)>>>,
    prev: PadState,
}

impl PadSink for RecPad {
    fn write(&mut self, s: &PadState) -> std::io::Result<()> {
        for b in Button::ALL {
            if s.pressed(b) && !self.prev.pressed(b) {
                self.presses.lock().unwrap().push((Instant::now(), b));
            }
        }
        self.prev = *s;
        Ok(())
    }
}

struct Fixture {
    daemon: Arc<Daemon>,
    client: Client,
    pad: RecPad,
    session: PathBuf,
    triggers: PathBuf,
}

/// Sessione di 3 s col suono a `ONSET_MS`, campione tagliato da lì in `games/zzz/sounds`, demone col pad che annota.
fn fixture(name: &str) -> Fixture {
    let session = session(&format!("reflexd-{name}"), 3, &[ONSET_MS as f64]);
    let zzz = tmp(&format!("reflexd-ws-{name}")).join("games/zzz");
    std::fs::create_dir_all(zzz.join("sounds")).unwrap();
    std::fs::create_dir_all(zzz.join("triggers")).unwrap();
    cut(&session, START_MS + ONSET_MS, &zzz.join("sounds/zzz_attack_cue"), 400).unwrap();
    let pad = RecPad::default();
    let daemon = Daemon::with_pad(Box::new(pad.clone()));
    let path = tmp(&format!("reflexd-sock-{name}")).join("s.sock");
    let listener = bind(&path).unwrap();
    let server = Arc::clone(&daemon);
    thread::spawn(move || run(server, listener));
    let mut client = Client::connect(&path).unwrap();
    assert!(client.call(Command::Subscribe).unwrap().ok);
    Fixture { daemon, client, pad, session, triggers: zzz.join("triggers") }
}

/// La regola d'esempio `zzz_dodge` con la soglia dei campioni sintetici, modificata da `edit`; restituisce il percorso.
fn rule(triggers: &Path, file: &str, edit: impl FnOnce(&mut serde_json::Value)) -> String {
    let mut r = serde_json::json!({"id": "zzz_dodge", "owner": "owner", "assist": true, "scope": "game.zzz",
        "when": {"audio": "zzz_attack_cue", "threshold": 0.6}, "do": "R1", "cooldown_ms": 400, "max_fires": 2000,
        "rate_limit": {"count": 4, "per_ms": 2000}});
    edit(&mut r);
    let p = triggers.join(format!("{file}.json"));
    std::fs::write(&p, r.to_string()).unwrap();
    p.to_string_lossy().into_owned()
}

fn assist(client: &mut Client, rules: Vec<String>, shadow: bool, ttl_s: Option<u64>) -> Reply {
    client.call(Command::Assist { on: true, rules: Some(rules), shadow: Some(shadow), ttl_s }).unwrap()
}

/// Passa l'audio della sessione; con `stop_at_fire` si ferma al primo scatto e dà l'istante in cui il blocco che
/// l'ha causato è arrivato. Restituisce anche gli scatti contati.
fn feed(daemon: &Daemon, session: &Path, stop_at_fire: bool) -> (Option<Instant>, usize) {
    let s = Session::open(session).unwrap();
    let mut block = Vec::with_capacity(CHUNK_FRAMES * CHANNELS as usize);
    let mut fires = 0;
    for (b, chunk) in s.mono.chunks(CHUNK_FRAMES).enumerate() {
        block.clear();
        chunk.iter().for_each(|&x| block.extend(std::iter::repeat_n(x, CHANNELS as usize)));
        let t = s.t0_ms + (b * CHUNK_FRAMES + chunk.len()) as f64 * 1000.0 / RATE as f64;
        let arrived = Instant::now();
        let n = daemon.on_audio(t.round() as u64, &block);
        fires += n;
        if n > 0 && stop_at_fire {
            return (Some(arrived), fires);
        }
    }
    (None, fires)
}

/// Eventi fino al primo che soddisfa `pred` (compreso).
fn until(client: &mut Client, pred: impl Fn(&EventKind) -> bool) -> Vec<EventKind> {
    let mut seen = Vec::new();
    loop {
        if let ServerLine::Event(e) = client.read().unwrap() {
            let hit = pred(&e.kind);
            seen.push(e.kind);
            if hit {
                return seen;
            }
        }
    }
}

fn presses(pad: &RecPad) -> Vec<(Instant, Button)> {
    pad.presses.lock().unwrap().clone()
}

#[test]
fn press_reaches_the_pad_within_30_ms_of_the_block() {
    let mut f = fixture("press");
    let r = rule(&f.triggers, "dodge", |_| {});
    let reply = assist(&mut f.client, vec![r], false, None);
    assert!(reply.ok, "{reply:?}");
    let (arrived, fires) = feed(&f.daemon, &f.session, true);
    let arrived = arrived.expect("nessuno scatto sul suono");
    assert_eq!(fires, 1);
    let deadline = Instant::now() + Duration::from_millis(500);
    while presses(&f.pad).is_empty() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(1));
    }
    let p = presses(&f.pad);
    assert_eq!(p.iter().map(|x| x.1).collect::<Vec<_>>(), vec![Button::R1]);
    let ms = p[0].0.duration_since(arrived).as_secs_f64() * 1000.0;
    assert!(ms <= 30.0, "pressione {ms:.1} ms dopo il blocco");

    let seen = until(&mut f.client, |k| matches!(k, EventKind::ReflexFired { .. }));
    assert!(seen.iter().any(|k| matches!(k, EventKind::ActionStarted(a) if a.lan.as_deref() == Some("R1"))), "{seen:?}");
    let EventKind::ReflexFired { rule, count, lat_ms, shadow } = seen.last().unwrap() else { unreachable!() };
    assert_eq!((rule.as_str(), *count, *shadow), ("zzz_dodge", Some(1), false));
    // prefisso di 100 ms + conferma (come in `ludus reflex test`): il suono è iniziato 100-160 ms prima
    let lat = lat_ms.unwrap();
    assert!((100.0..=200.0).contains(&lat), "lat_ms {lat}");
}

#[test]
fn shadow_only_reports() {
    let mut f = fixture("shadow");
    let r = rule(&f.triggers, "dodge", |_| {});
    assert!(assist(&mut f.client, vec![r], true, None).ok);
    assert_eq!(feed(&f.daemon, &f.session, false).1, 1);
    let seen = until(&mut f.client, |k| matches!(k, EventKind::ReflexFired { .. }));
    assert!(matches!(seen.last(), Some(EventKind::ReflexFired { shadow: true, lat_ms: Some(_), .. })), "{seen:?}");
    assert!(!seen.iter().any(|k| matches!(k, EventKind::ActionStarted(_))), "{seen:?}");
    thread::sleep(Duration::from_millis(100));
    assert!(presses(&f.pad).is_empty());
}

#[test]
fn assist_takes_only_assist_rules_without_sticks_and_refuses_act() {
    let mut f = fixture("rules");
    let ok = rule(&f.triggers, "dodge", |_| {});
    let plain = rule(&f.triggers, "plain", |r| {
        r["id"] = "zzz_plain".into();
        r["assist"] = false.into();
    });
    let stick = rule(&f.triggers, "stick", |r| {
        r["id"] = "zzz_stick".into();
        r["do"] = "L 90 1 200".into();
    });
    let reply = assist(&mut f.client, vec![ok.clone(), plain], false, None);
    assert!(!reply.ok && reply.error.as_deref().unwrap_or_default().contains("non è assist"), "{reply:?}");
    let reply = assist(&mut f.client, vec![stick], false, None);
    assert!(!reply.ok && reply.error.as_deref().unwrap_or_default().contains("levette"), "{reply:?}");
    let status = f.client.call(Command::Status).unwrap().status.unwrap();
    assert_eq!(status.mode, Some(Mode::Agent), "un carico fallito non accende l'assistenza");
    assert_eq!(feed(&f.daemon, &f.session, false).1, 0, "senza assistenza nessuna regola gira");

    assert!(assist(&mut f.client, vec![ok], false, None).ok);
    assert!(!f.client.call(Command::Act { lan: "O".into(), look: None, expect: None }).unwrap().ok);
    assert_eq!(feed(&f.daemon, &f.session, false).1, 1, "solo la regola assist");
}

#[test]
fn cross_is_refused_on_a_payment_screen() {
    let mut f = fixture("pay");
    let r = rule(&f.triggers, "cross", |r| r["do"] = "X".into());
    assert!(assist(&mut f.client, vec![r], false, None).ok);
    f.daemon.observe_ocr(&OcrResult { name: "centro".into(), frame: 0, lines: vec!["Conferma l'acquisto".into()], ms: 0.0 });
    // l'approvazione non vale per i riflessi
    assert!(f.client.call(Command::Approve { ttl_ms: 60_000 }).unwrap().ok);
    assert_eq!(feed(&f.daemon, &f.session, false).1, 1);
    // anche `reflex.fired` chiude l'attesa: se il guardrail lasciasse passare, il test fallisce invece di restare appeso
    let seen = until(&mut f.client, |k| matches!(k, EventKind::Safety { .. } | EventKind::ReflexFired { .. }));
    let Some(EventKind::Safety { reason, detail }) = seen.last() else { panic!("✕ passato: {seen:?}") };
    assert_eq!(*reason, SafetyReason::ForbiddenInput);
    assert!(detail.as_deref().unwrap_or_default().contains("pagamento"), "{detail:?}");
    thread::sleep(Duration::from_millis(100));
    assert!(presses(&f.pad).is_empty());
}

/// La decisione di aspettare la lettura vale per schermata e colore: un suono non aspetta, nemmeno con l'OCR spento.
#[test]
fn cross_from_a_sound_does_not_wait_for_the_ocr() {
    let mut f = fixture("cross-audio");
    let r = rule(&f.triggers, "cross", |r| r["do"] = "X".into());
    assert!(assist(&mut f.client, vec![r], false, None).ok);
    assert_eq!(feed(&f.daemon, &f.session, false).1, 1);
    let seen = until(&mut f.client, |k| matches!(k, EventKind::Safety { .. } | EventKind::ReflexFired { .. }));
    assert!(matches!(seen.last(), Some(EventKind::ReflexFired { shadow: false, .. })), "{seen:?}");
}

#[test]
fn ttl_turns_assistance_and_reflexes_off() {
    let mut f = fixture("ttl");
    let r = rule(&f.triggers, "dodge", |_| {});
    assert!(assist(&mut f.client, vec![r], false, Some(1)).ok);
    until(&mut f.client, |k| matches!(k, EventKind::Notif { text } if text == "assistenza scaduta"));
    let status = f.client.call(Command::Status).unwrap().status.unwrap();
    assert_eq!(status.mode, Some(Mode::Agent));
    assert_eq!(feed(&f.daemon, &f.session, false).1, 0);
    thread::sleep(Duration::from_millis(100));
    assert!(presses(&f.pad).is_empty());
}

#[test]
fn list_enable_disable_control_the_loaded_rules() {
    let mut f = fixture("control");
    // senza assistenza: elenco vuoto, enable/disable rifiutati
    let reply = f.client.call(Command::ReflexList).unwrap();
    assert!(reply.ok && reply.reflexes.unwrap().is_empty());
    assert!(!f.client.call(Command::ReflexDisable { rule: "zzz_dodge".into() }).unwrap().ok);

    let r = rule(&f.triggers, "dodge", |_| {});
    assert!(assist(&mut f.client, vec![r], false, None).ok);
    let list = f.client.call(Command::ReflexList).unwrap().reflexes.unwrap();
    assert_eq!((list.len(), list[0].id.as_str(), list[0].assist, list[0].fires, list[0].enabled, list[0].suspended), (1, "zzz_dodge", true, 0, true, None));

    // disabilitata: resta in elenco ma non scatta
    assert!(f.client.call(Command::ReflexDisable { rule: "zzz_dodge".into() }).unwrap().ok);
    assert!(!f.client.call(Command::ReflexList).unwrap().reflexes.unwrap()[0].enabled);
    assert_eq!(feed(&f.daemon, &f.session, false).1, 0);
    thread::sleep(Duration::from_millis(100));
    assert!(presses(&f.pad).is_empty());

    // riabilitata: scatta e il contatore sale
    assert!(f.client.call(Command::ReflexEnable { rule: "zzz_dodge".into() }).unwrap().ok);
    assert_eq!(feed(&f.daemon, &f.session, false).1, 1);
    let list = f.client.call(Command::ReflexList).unwrap().reflexes.unwrap();
    assert_eq!((list[0].fires, list[0].enabled), (1, true));

    let bad = f.client.call(Command::ReflexEnable { rule: "nessuna".into() }).unwrap();
    assert!(!bad.ok && bad.error.unwrap().contains("non caricata"));
}

/// Il motore conta la durata del `do` come la esegue il mixer: le due pause devono restare uguali.
#[test]
fn step_gap_is_the_same_in_engine_and_mixer() {
    assert_eq!(u64::from(ludus_reflex::engine::STEP_GAP_MS), ludus_pad::mixer::STEP_GAP_MS);
}

/// Due scatti dello stesso gruppo: il secondo toglie dal mixer ciò che il primo non ha ancora premuto.
#[test]
fn a_new_fire_cancels_what_its_group_still_has_to_press() {
    let mut f = fixture("group");
    let r = rule(&f.triggers, "dodge", |r| {
        r["do"] = "[O; +600 R1]".into();
        r["group"] = "dodge".into();
        r["cooldown_ms"] = 0.into();
    });
    assert!(assist(&mut f.client, vec![r], false, None).ok);
    assert_eq!(feed(&f.daemon, &f.session, false).1 + feed(&f.daemon, &f.session, false).1, 2);
    let seen = until(&mut f.client, |k| matches!(k, EventKind::ActionCancelled(_)));
    let first = seen.iter().find_map(|k| if let EventKind::ActionStarted(a) = k { Some(&a.action_id) } else { None });
    let Some(EventKind::ActionCancelled(c)) = seen.last() else { unreachable!() };
    assert_eq!(Some(&c.action_id), first, "si annulla la prima, non la seconda");
    until(&mut f.client, |k| matches!(k, EventKind::ActionDone(_)));
    assert_eq!(presses(&f.pad).iter().filter(|p| p.1 == Button::R1).count(), 1);
}

/// Come sopra fra regole diverse: il segnale d'attacco e poi la perfetta (piano di schivata imparato).
#[test]
fn another_rule_of_the_group_cancels_too() {
    let mut f = fixture("group-two");
    let of = |id: &str, lan: &str| {
        rule(&f.triggers, id, |r| {
            r["id"] = id.into();
            r["do"] = lan.into();
            r["group"] = "dodge".into();
        })
    };
    let rules = vec![of("cue", "[+50 O; +510 R1]"), of("perfect", "[+265 L1]")];
    assert!(assist(&mut f.client, rules, false, None).ok);
    assert_eq!(feed(&f.daemon, &f.session, false).1, 2, "lo stesso suono fa scattare tutte e due");
    until(&mut f.client, |k| matches!(k, EventKind::ActionDone(_)));
    thread::sleep(Duration::from_millis(600));
    assert_eq!(presses(&f.pad).iter().map(|p| p.1).collect::<Vec<_>>(), [Button::L1], "resta solo l'ultima");
}

#[test]
fn a_fired_condition_on_a_rule_not_loaded_is_refused() {
    let mut f = fixture("fired");
    let r = rule(&f.triggers, "dodge", |r| r["when"] = serde_json::json!({"all": [r["when"].clone(), {"fired": "zzz_dogde", "within_ms": 1500}]}));
    let reply = assist(&mut f.client, vec![r], false, None);
    assert!(!reply.ok && reply.error.as_deref().unwrap_or_default().contains("zzz_dogde"), "{reply:?}");
}
