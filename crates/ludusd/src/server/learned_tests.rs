//! I tempi imparati dentro le regole degli interruttori.

use super::*;

use ludus_proto::lan::{self, Action};

use crate::clips::Clips;
use crate::learned::Plan;
use crate::listen::Note;

/// Silenzio col suono di una perfetta che comincia a ognuno di questi ms.
fn perfects_at(at_ms: &[usize], len_ms: usize) -> Vec<i16> {
    let mut pcm = vec![0; len_ms * RATE as usize / 1000];
    for at in at_ms {
        let from = at * RATE as usize / 1000;
        pcm[from..from + perfect().len()].copy_from_slice(&perfect());
    }
    pcm
}

/// Ora e regola di ogni scatto, in battaglia.
fn fires(b: &Bench, rules: &[&str], pcm: &[i16]) -> Vec<(u64, String)> {
    let rules: Vec<String> = rules.iter().map(|r| format!("triggers/{r}")).collect();
    let mut e = crate::reflex::load(&b.dir.join("games/zzz"), &rules, 0).unwrap();
    (0..3).for_each(|i| drop(e.on_frame(i * 40, 1280, 720, &image(true, &[]))));
    let mut out = Vec::new();
    for (i, chunk) in pcm.chunks(CHUNK_FRAMES).enumerate() {
        let block: Vec<i16> = chunk.iter().flat_map(|x| std::iter::repeat_n(*x, CHANNELS as usize)).collect();
        for o in e.on_audio(200 + i as u64 * 10, &block) {
            let ludus_reflex::Outcome::Fired(f) = o else { panic!("{o:?}") };
            out.push((f.t_ms, f.rule));
        }
    }
    out
}

/// Le regole della prova di Ambusher (`games/zzz/analisi/duello.sh`): i due bracci si caricano e ogni suono sveglia la
/// sua. Un suono riconosciuto due volte entro 400 ms resta uno, come per `dodge_chain`: altrimenti `again` annulla il tasto di `perfect`.
#[test]
fn both_arms_of_the_ambusher_duel_load_and_hear() {
    let b = Bench::new("duel");
    for (name, text) in [
        ("ambusher_cue", include_str!("../../../../games/zzz/triggers/ambusher_cue.json")),
        ("ambusher_perfect", include_str!("../../../../games/zzz/triggers/ambusher_perfect.json")),
        ("ambusher_again", include_str!("../../../../games/zzz/triggers/ambusher_again.json")),
        ("ambusher_live_cue", include_str!("../../../../games/zzz/triggers/ambusher_live_cue.json")),
    ] {
        // soglie come in `Bench::new`
        let text = text.replace("\"threshold\": 0.18", "\"threshold\": 0.5").replace("\"threshold\": 0.17", "\"threshold\": 0.5");
        std::fs::write(b.dir.join(format!("games/zzz/triggers/{name}.json")), text).unwrap();
    }
    let mut pcm = perfects_at(&[1500, 1850, 2600], 3800);
    let from = 500 * RATE as usize / 1000;
    pcm[from..from + attack().len()].copy_from_slice(&attack());
    let heard = |rules: &[&str]| fires(&b, rules, &pcm).into_iter().map(|(_, r)| r).collect::<Vec<_>>();
    assert_eq!(heard(&["ambusher_live_cue", "dodge_chain"]), ["zzz_ambusher_live_cue", "zzz_dodge_chain", "zzz_dodge_chain"]);
    assert_eq!(heard(&["ambusher_cue", "ambusher_perfect", "ambusher_again"]), ["zzz_ambusher_cue", "zzz_ambusher_perfect", "zzz_ambusher_again"]);
}

/// `dodge_chain` è divisa in due solo per imparare tempi diversi: scatta sugli stessi suoni.
#[test]
fn first_and_again_fire_when_the_chain_did() {
    let b = Bench::new("chain");
    let pcm = perfects_at(&[500, 1500, 1850, 2600, 4400, 4750, 5500], 6500);
    let path = b.dir.join("games/zzz/triggers/dodge_chain.json");
    let eager = std::fs::read_to_string(&path).unwrap().replace("\"cooldown_ms\": 400", "\"cooldown_ms\": 1");
    std::fs::write(path.with_file_name("eager.json"), eager).unwrap();
    assert_eq!(fires(&b, &["eager"], &pcm).len(), 7, "i suoni ravvicinati si sentono tutti");

    let chain = fires(&b, &["dodge_chain"], &pcm);
    let split = fires(&b, &["dodge_first", "dodge_again"], &pcm);
    let times = |f: &[(u64, String)]| f.iter().map(|x| x.0).collect::<Vec<_>>();
    assert_eq!(times(&split), times(&chain));
    let who: Vec<&str> = split.iter().map(|x| x.1.as_str()).collect();
    assert_eq!(who, ["zzz_dodge_first", "zzz_dodge_again", "zzz_dodge_again", "zzz_dodge_first", "zzz_dodge_again"]);
}

struct Taught {
    b: Bench,
    clips: Arc<Clips>,
    notes: Box<dyn Fn() -> Vec<Note>>,
}

/// Quel che è partito verso il pad: i testi LAN, e quante azioni sono state annullate.
#[derive(Debug, PartialEq)]
struct Sent(Vec<String>, usize);

impl Taught {
    fn new(name: &str, on: &[AssistAction]) -> Taught {
        let mut b = Bench::new(name);
        let (clips, notes) = Clips::noted();
        let clips = Arc::new(clips);
        assert!(b.d.clips.set(Arc::clone(&clips)).is_ok());
        on.iter().for_each(|a| assert!(b.set(*a, true).ok));
        b.frames(&image(true, &[]));
        Taught { b, clips, notes: Box::new(notes) }
    }

    /// Il capo davanti, e un giro degli interruttori.
    fn facing(&self, plan: Option<Plan>) {
        *self.clips.learned.lock().unwrap() = plan.map(|plan| Arc::new(Learned { enemy: "capo-1".into(), n: 3, plan }));
        self.b.d.switches_poll(self.b.t);
    }

    fn sent(&self) -> Sent {
        let mut out = Sent(Vec::new(), 0);
        for e in self.b.rx.try_iter().filter_map(|l| serde_json::from_str::<Event>(&l).ok()) {
            match e.kind {
                EventKind::ActionStarted(a) => out.0.push(a.lan.unwrap()),
                EventKind::ActionCancelled(_) => out.1 += 1,
                _ => {}
            }
        }
        out
    }

    fn hear(&mut self, pcm: &[i16]) -> Sent {
        self.sent();
        self.b.play(pcm);
        self.sent()
    }
}

fn plan() -> Plan {
    Plan { cue: vec![250, 710], perfect: vec![470], again: vec![] }
}

fn row(t: u64, live: bool) -> Note {
    Note::Plan { t, plan: Some("capo-1".into()), n: 3, live }
}

fn starts(text: &str) -> Vec<u32> {
    let Action::Parallel { tracks } = lan::parse(text).unwrap() else { panic!("{text}") };
    assert!(tracks.iter().all(|t| t.action == lan::parse("R1").unwrap()), "{text}");
    tracks.iter().map(|t| t.at_ms).collect()
}

const WRITTEN: &str = "[R1; +350 R1]";

#[test]
fn a_learned_plan_moves_the_dodges_and_goes_with_its_boss() {
    let mut t = Taught::new("plan", &[Dodge]);
    assert_eq!(t.hear(&attack()).0, [WRITTEN]);
    assert!((t.notes)().is_empty());

    t.facing(Some(plan()));
    assert_eq!((t.notes)(), [row(t.b.t, true)]);
    t.facing(Some(plan()));
    assert!((t.notes)().is_empty(), "una riga a cambio");
    let cue = starts(&t.hear(&attack()).0[0]);
    assert!(cue.len() == 2 && cue[1] - cue[0] == 460 && cue[0] < 250, "contati dall'inizio del suono: {cue:?}");
    let Sent(next, cancelled) = t.hear(&perfect());
    assert_eq!((starts(&next[0]).len(), cancelled), (1, 1), "un segnale nuovo annulla i tasti rimasti");

    // una perfetta che segue: lì ha imparato a non premere, e toglie anche il tasto che aspettava
    assert_eq!(t.hear(&perfect()), Sent(vec!["[]".into()], 1));

    t.facing(None);
    assert!((t.notes)().is_empty(), "la riga la scrive chi ascolta");
    t.b.t += 3000;
    assert_eq!(t.hear(&attack()).0, [WRITTEN]);
}

/// Dopo un'ancora senza tasti il pad non riceve più niente, nemmeno quelli di prima.
#[test]
fn an_anchor_without_times_leaves_nothing_to_press() {
    let mut t = Taught::new("empty", &[Dodge]);
    t.facing(Some(Plan { again: vec![], ..plan() }));
    t.hear(&perfect());
    t.hear(&perfect());
    let (mut mixer, now) = (t.b.d.mixer.lock().unwrap(), t.b.d.now_ms());
    for i in 0..200 {
        let (pad, _) = mixer.tick(now + i * 8);
        assert!(!pad.pressed(ludus_proto::lan::Button::R1), "premuto dopo {} ms", i * 8);
    }
    assert!(mixer.is_idle());
}

#[test]
fn parry_keeps_the_gold_and_the_switch_keeps_the_last_word() {
    let mut t = Taught::new("gold", &[Dodge, Parry]);
    t.facing(Some(plan()));
    t.b.frames(&image(true, &[GOLD]));
    assert_eq!(t.hear(&attack()).0, ["[L1; +170 L1]"]);
    t.b.t += 3000;
    t.b.frames(&image(true, &[GOLD, RED]));
    assert_eq!(starts(&t.hear(&attack()).0[0]).len(), 2, "dodge_else coi tempi imparati");
    (t.notes)();

    assert!(t.b.set(Dodge, false).ok);
    assert!(matches!(&(t.notes)()[..], [Note::Plan { live: false, .. }]));
    t.b.t += 3000;
    t.b.frames(&image(true, &[GOLD, RED]));
    assert_eq!(t.hear(&attack()), Sent(vec![], 0));
    // motore nuovo, stesso capo: il piano torna subito
    assert!(t.b.set(Dodge, true).ok);
    assert!(matches!(&(t.notes)()[..], [Note::Plan { live: true, .. }]));
    t.b.frames(&image(true, &[]));
    assert_ne!(t.hear(&attack()).0, [WRITTEN]);
}

#[test]
fn a_plan_refused_by_one_rule_changes_none() {
    let mut t = Taught::new("refused", &[Dodge]);
    t.facing(Some(Plan { again: vec![900, 910], ..plan() }));
    assert!((t.notes)().is_empty());
    assert_eq!(t.hear(&attack()).0, [WRITTEN]);
    assert_eq!(t.hear(&perfect()).0, ["[+120 R1; +470 R1]"]);
}

/// Chi ascolta gira a priorità minima: se ha il piano in mano non si aspetta, le regole restano come sono fino al giro dopo.
#[test]
fn a_busy_listener_never_holds_the_switches() {
    let t = Taught::new("busy", &[Dodge]);
    let held = t.clips.learned.lock().unwrap();
    t.b.d.switches_poll(t.b.t);
    drop(held);
    t.facing(Some(plan()));
    assert_eq!((t.notes)(), [row(t.b.t, true)]);
}

#[test]
fn a_trial_with_rules_keeps_its_times() {
    let mut t = Taught::new("rules", &[]);
    t.facing(Some(plan()));
    let rules = vec!["triggers/dodge_all".to_string()];
    let engine = crate::reflex::load(&t.b.dir.join("games/zzz"), &rules, 0).unwrap();
    t.b.d.assist_arm(Some(engine), rules, false, Some(60)).unwrap();
    t.b.d.switches_poll(t.b.t);
    t.b.frames(&image(true, &[]));
    assert_eq!(t.hear(&attack()).0, [WRITTEN]);
    assert!((t.notes)().is_empty());
}

#[test]
fn only_the_dodge_learns() {
    let b = Bench::new("learns");
    let path = b.dir.join("games/zzz/assist.json");
    let text = std::fs::read_to_string(&path).unwrap().replace("\"action\": \"parry\"}", "\"action\": \"parry\", \"learns\": \"cue\"}");
    std::fs::write(&path, text).unwrap();
    b.d.load_switches(&b.dir, b.dir.join("config/assist.json"));
    assert_eq!(b.state(Parry), (SwitchState::Unavailable, Some(SwitchReason::Fault)));
}
