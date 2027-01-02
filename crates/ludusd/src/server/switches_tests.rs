//! Il gioco vero (`games/zzz/assist.json` e le sue regole) su immagini e suoni sintetici: le otto combinazioni, lo
//! spegnimento e il motivo di ogni pausa. Il demone è fermo: giri e ora li dà la prova.

use super::*;

use std::collections::BTreeSet;
use std::sync::mpsc::Receiver;

use ludus_proto::{Command, Event};
use ludus_sense::audio::{CHANNELS, CHUNK_FRAMES, RATE};
use ludus_sense::sound::{Method, SoundParams};

use crate::sound_cli::write_sample;
use super::super::test_support::{call, listen};
use AssistAction::{Assist, Dodge, Parry};

const GAME: &str = "game.zzz";
const FILES: [(&str, &str); 9] = [
    ("assist", include_str!("../../../../games/zzz/assist.json")),
    ("triggers/battle", include_str!("../../../../games/zzz/triggers/battle.json")),
    ("triggers/parry_gold", include_str!("../../../../games/zzz/triggers/parry_gold.json")),
    ("triggers/dodge_else", include_str!("../../../../games/zzz/triggers/dodge_else.json")),
    ("triggers/dodge_all", include_str!("../../../../games/zzz/triggers/dodge_all.json")),
    ("triggers/dodge_first", include_str!("../../../../games/zzz/triggers/dodge_first.json")),
    ("triggers/dodge_again", include_str!("../../../../games/zzz/triggers/dodge_again.json")),
    ("triggers/dodge_chain", include_str!("../../../../games/zzz/triggers/dodge_chain.json")),
    ("triggers/assist_quick", include_str!("../../../../games/zzz/triggers/assist_quick.json")),
];

/// Glissando di 300 ms con due armoniche: all'insù e all'ingiù non si somigliano.
fn sound(from: f32, to: f32) -> Vec<i16> {
    let wave = |i: u32| {
        let t = i as f32 / RATE as f32;
        let phase = std::f32::consts::TAU * (from * t + (to - from) * t * t / 0.6);
        ((phase.sin() + 0.5 * (2.0 * phase).sin() + 0.25 * (3.0 * phase).sin()) * 6000.0) as i16
    };
    (0..RATE * 300 / 1000).map(wave).collect()
}

fn attack() -> Vec<i16> {
    sound(500.0, 3000.0)
}

fn perfect() -> Vec<i16> {
    sound(3000.0, 500.0)
}

/// 1280×720 con la barra in alto della battaglia, e sopra le zone date.
fn image(battle: bool, extra: &[([usize; 4], [u8; 3])]) -> Vec<u8> {
    let mut px = [120, 120, 120, 255].repeat(1280 * 720);
    let mut fill = |[x, y, w, h]: [usize; 4], [r, g, b]: [u8; 3]| {
        for row in y..y + h {
            for p in px[(row * 1280 + x) * 4..(row * 1280 + x + w) * 4].as_chunks_mut::<4>().0 {
                p.copy_from_slice(&[b, g, r, 255]);
            }
        }
    };
    if battle {
        fill([50, 35, 14, 32], [15; 3]);
        fill([170, 30, 180, 40], [15; 3]);
    }
    extra.iter().for_each(|(roi, rgb)| fill(*roi, *rgb));
    px
}

const GOLD: ([usize; 4], [u8; 3]) = ([1170, 630, 30, 30], [215, 175, 30]);
const RED: ([usize; 4], [u8; 3]) = ([600, 300, 80, 80], [230, 50, 70]);
const PROMPT: [([usize; 4], [u8; 3]); 2] = [([1224, 626, 52, 40], [22; 3]), ([1230, 640, 20, 10], [205; 3])];

#[path = "learned_tests.rs"]
mod learned;

struct Bench {
    d: Arc<Daemon>,
    rx: Receiver<String>,
    dir: PathBuf,
    t: u64,
}

impl Bench {
    fn new(name: &str) -> Bench {
        let dir = std::env::temp_dir().join(format!("ludus-test-{}-switch-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let zzz = dir.join("games/zzz");
        std::fs::create_dir_all(zzz.join("triggers")).unwrap();
        std::fs::create_dir_all(zzz.join("sounds")).unwrap();
        for (file, text) in FILES {
            // le soglie vere sono tarate sui suoni del gioco, questi sono glissandi nel silenzio
            let text = text.replace("\"threshold\": 0.18", "\"threshold\": 0.5").replace("\"threshold\": 0.17", "\"threshold\": 0.5");
            std::fs::write(zzz.join(format!("{file}.json")), text).unwrap();
        }
        let params = SoundParams { prefix_ms: 100, threshold: 0.5, bands: [200.0, 8000.0], method: Method::Mel };
        write_sample(&zzz.join("sounds/attacco_medio"), &attack(), params).unwrap();
        write_sample(&zzz.join("sounds/perfetta"), &perfect(), params).unwrap();
        let d = Daemon::still(None);
        d.state.lock().unwrap().stream = StreamState::Up;
        d.load_switches(&dir, dir.join("config/assist.json"));
        let rx = listen(&d);
        Bench { d, rx, dir, t: 1000 }
    }

    fn set(&self, action: AssistAction, on: bool) -> Reply {
        call(&self.d, Command::AssistSet { game: GAME.into(), action, on })
    }

    fn state(&self, action: AssistAction) -> (SwitchState, Option<SwitchReason>) {
        let s = self.d.status().assist.remove(0).switches.into_iter().find(|s| s.action == action).unwrap();
        (s.state, s.reason)
    }

    fn frames(&mut self, px: &[u8]) {
        for _ in 0..3 {
            self.t += 40;
            self.d.reflex_frame(self.t, 1280, 720, px);
        }
    }

    fn play(&mut self, pcm: &[i16]) {
        let quiet = vec![0; RATE as usize / 5];
        for chunk in [&quiet[..], pcm, &quiet[..]].concat().chunks(CHUNK_FRAMES) {
            self.t += 10;
            let block: Vec<i16> = chunk.iter().flat_map(|x| std::iter::repeat_n(*x, CHANNELS as usize)).collect();
            self.d.on_audio(self.t, &block);
        }
    }

    /// Le regole che hanno premuto dall'ultima volta; poi si lascia passare il loro cooldown.
    fn pressed(&mut self) -> BTreeSet<String> {
        self.t += 3000;
        let kinds = self.rx.try_iter().filter_map(|l| serde_json::from_str::<Event>(&l).ok());
        kinds.filter_map(|e| if let EventKind::ReflexFired { rule, shadow: false, .. } = e.kind { Some(rule) } else { None }).collect()
    }

    fn idle(&self) -> bool {
        self.d.mixer.lock().unwrap().is_idle()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn every_combination_presses_only_what_is_on() {
    for bits in 0..8 {
        let on: Vec<AssistAction> = AssistAction::ALL.into_iter().enumerate().filter(|(i, _)| bits >> i & 1 == 1).map(|x| x.1).collect();
        let has = |a| on.contains(&a);
        let mut b = Bench::new(&format!("combo{bits}"));
        on.iter().for_each(|a| assert!(b.set(*a, true).ok));
        let expect = |rule: Option<&str>| rule.map(String::from).into_iter().collect::<BTreeSet<_>>();
        let dodge = if has(Parry) { "zzz_dodge_else" } else { "zzz_dodge_all" };

        b.frames(&image(true, &[GOLD]));
        b.play(&attack());
        let want = if has(Parry) { Some("zzz_parry_gold") } else { has(Dodge).then_some(dodge) };
        assert_eq!(b.pressed(), expect(want), "{on:?}: attacco che si può parare");

        b.frames(&image(true, &[]));
        b.play(&attack());
        assert_eq!(b.pressed(), expect(has(Dodge).then_some(dodge)), "{on:?}: punti finiti");

        b.frames(&image(true, &[GOLD, RED]));
        b.play(&attack());
        assert_eq!(b.pressed(), expect(has(Dodge).then_some(dodge)), "{on:?}: attacco rosso");

        b.frames(&image(true, &[]));
        b.play(&perfect());
        assert_eq!(b.pressed(), expect(has(Dodge).then_some("zzz_dodge_first")), "{on:?}: dopo una perfetta");

        b.frames(&image(true, &PROMPT));
        assert_eq!(b.pressed(), expect(has(Assist).then_some("zzz_assist")), "{on:?}: invito all'assist");

        b.frames(&image(false, &[GOLD]));
        b.play(&attack());
        assert_eq!(b.pressed(), expect(None), "{on:?}: fuori battaglia");
    }
}

#[test]
fn switching_off_drops_the_presses_still_to_come() {
    type Off = fn(&Bench);
    let ways: [(&str, Off); 4] = [
        ("interruttore", |b| assert!(b.set(Dodge, false).ok)),
        ("stop", |b| assert!(call(&b.d, Command::Stop).ok)),
        ("assist off", |b| assert!(call(&b.d, Command::Assist { on: false, rules: None, shadow: None, ttl_s: None }).ok)),
        ("stream giù", |b| b.d.set_stream(StreamState::Down)),
    ];
    for (how, off) in ways {
        let mut b = Bench::new("off");
        assert!(b.set(Dodge, true).ok && b.set(Assist, true).ok);
        b.frames(&image(true, &[]));
        b.play(&attack());
        assert!(!b.idle(), "{how}: la schivata non era partita");
        off(&b);
        assert!(b.idle(), "{how}: restano tasti in attesa");
        // uno scatto uscito dal motore prima dello spegnimento arriva adesso
        b.d.reflex_press("zzz_dodge_all".into(), 1, &ludus_proto::lan::parse("R1").unwrap(), "R1", 0.0, std::time::Instant::now(), None);
        assert!(b.idle(), "{how}: preme dopo la risposta");
    }
}

#[test]
fn switching_one_off_leaves_the_others() {
    let mut b = Bench::new("one");
    assert!(b.set(Dodge, true).ok && b.set(Assist, true).ok && b.set(Dodge, false).ok);
    b.frames(&image(true, &PROMPT));
    assert_eq!(b.pressed(), BTreeSet::from(["zzz_assist".into()]));
    assert_eq!((b.state(Dodge).0, b.state(Assist).0), (SwitchState::Off, SwitchState::On));
}

#[test]
fn the_state_is_what_happens_and_says_why() {
    use SwitchReason as R;
    let mut b = Bench::new("state");
    let paused = |r| (SwitchState::Paused, Some(r));
    assert_eq!(b.state(Dodge), (SwitchState::Off, None));
    assert!(b.set(Dodge, true).ok && b.set(Assist, true).ok);
    assert_eq!(b.state(Dodge), paused(R::NoStream), "nessuna immagine");
    b.frames(&image(false, &[]));
    assert_eq!((b.state(Dodge), b.state(Assist)), (paused(R::NoAudio), paused(R::OutOfBattle)));
    b.play(&[]);
    b.frames(&image(true, &[]));
    assert_eq!(b.state(Dodge), (SwitchState::On, None));

    for (screen, reason) in [("ps5.home", R::NotPlaying), ("game.wuwa.mappa", R::OtherGame)] {
        b.d.observe_screen(Some(screen));
        b.d.switches_poll(b.t);
        assert_eq!(b.state(Dodge), paused(reason), "{screen}");
        assert_eq!(b.d.status().mode, Some(Mode::Agent), "{screen}: in pausa l'agente può agire");
        b.d.observe_screen(None);
        b.d.observe_screen(Some("game.zzz"));
        b.d.switches_poll(b.t);
        b.frames(&image(true, &[]));
        assert_eq!(b.state(Dodge), (SwitchState::On, None), "dopo {screen}");
    }

    b.d.observe_screen(None);
    b.d.set_stream(StreamState::Down);
    b.d.switches_poll(b.t);
    assert_eq!(b.state(Dodge), paused(R::NoStream));
    b.d.state.lock().unwrap().stream = StreamState::Up;
    b.d.switches_poll(b.t + 5000);
    b.frames(&image(true, &[]));
    assert_eq!(b.state(Dodge), (SwitchState::On, None), "una caduta breve riprende da sola");
    b.d.set_stream(StreamState::Down);
    b.d.switches_poll(b.t);
    b.d.switches_poll(b.t + GAME_KNOWN_MS);
    b.d.state.lock().unwrap().stream = StreamState::Up;
    b.d.switches_poll(b.t + GAME_KNOWN_MS);
    assert_eq!(b.state(Dodge), paused(R::UnknownGame), "dopo una caduta lunga può essere un altro gioco");

    assert!(b.set(Dodge, true).ok);
    assert!(call(&b.d, Command::Stop).ok);
    b.d.switches_poll(b.t);
    assert_eq!(b.state(Dodge), paused(R::Stopped));
    assert!(b.set(Parry, false).ok);
    assert_eq!(b.state(Dodge), paused(R::Stopped), "spegnere la parata non fa ripartire la schivata");
    assert!(b.set(Dodge, true).ok);
    // il motore è nuovo: la battaglia la vede dalla prossima immagine
    b.frames(&image(true, &[]));
    assert_eq!(b.state(Dodge), (SwitchState::On, None));
}

#[test]
fn it_stays_on_for_hours() {
    let b = Bench::new("hours");
    assert!(b.set(Dodge, true).ok);
    b.d.owner_poll(48 * 3600 * 1000);
    assert_eq!(b.d.status().mode, Some(Mode::Assist));
}

#[test]
fn a_rule_that_fired_in_a_burst_rests_and_comes_back() {
    let mut b = Bench::new("burst");
    assert!(b.set(Assist, true).ok);
    b.frames(&image(true, &[]));
    {
        let mut slot = b.d.reflex.lock().unwrap();
        let engine = &mut slot.as_mut().unwrap().engine;
        // cooldown di 1 s e 4 scatti in 2 s: a raffica non ci arriva da sola, qui l'orologio resta fermo
        *engine = Engine::new();
        let rule = r#"{"id":"zzz_assist","owner":"owner","assist":true,"scope":"game.zzz","when":{"event":"x"},"do":"L1","cooldown_ms":1,"max_fires":1}"#;
        engine.add(ludus_reflex::Rule::parse(rule).unwrap(), 0, &mut |_| Err(String::new())).unwrap();
        engine.on_event(5, "x");
        assert!(engine.suspended("zzz_assist").is_some());
    }
    assert_eq!(b.state(Assist), (SwitchState::Paused, Some(SwitchReason::TooManyFires)));
    b.d.switches_poll(b.t);
    b.d.switches_poll(b.t + REARM_MS - 1);
    assert_eq!(b.state(Assist).0, SwitchState::Paused);
    b.d.switches_poll(b.t + REARM_MS);
    assert_eq!(b.state(Assist), (SwitchState::On, None));
}

#[test]
fn choices_survive_a_restart_without_pressing_before_the_game_is_known() {
    let b = Bench::new("saved");
    assert!(b.set(Parry, true).ok);
    b.d.load_switches(&b.dir, b.dir.join("config/assist.json"));
    b.d.switches_poll(b.t);
    assert_eq!(b.state(Parry), (SwitchState::Paused, Some(SwitchReason::UnknownGame)));
    b.d.observe_screen(Some("game.zzz"));
    b.d.switches_poll(b.t);
    assert_eq!(b.d.status().mode, Some(Mode::Assist));
}

#[test]
fn an_unreadable_file_is_not_overwritten() {
    let b = Bench::new("broken");
    let path = b.dir.join("config/assist.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{rotto").unwrap();
    b.d.load_switches(&b.dir, path.clone());
    assert_eq!(b.state(Dodge), (SwitchState::Unavailable, Some(SwitchReason::Fault)));
    assert!(!b.set(Dodge, true).ok);
    assert_eq!(std::fs::read_to_string(path).unwrap(), "{rotto");
}

#[test]
fn a_missing_sound_takes_away_only_who_needs_it() {
    let mut b = Bench::new("missing");
    std::fs::remove_file(b.dir.join("games/zzz/sounds/perfetta.wav")).unwrap();
    b.d.load_switches(&b.dir, b.dir.join("config/assist.json"));
    for a in AssistAction::ALL {
        assert!(b.set(a, true).ok);
    }
    assert_eq!(b.state(Dodge), (SwitchState::Unavailable, Some(SwitchReason::Fault)));
    b.frames(&image(true, &[GOLD]));
    b.play(&attack());
    assert_eq!(b.pressed(), BTreeSet::from(["zzz_parry_gold".into()]));
}

#[test]
fn a_rule_pressing_another_button_is_refused() {
    let b = Bench::new("button");
    let rule = b.dir.join("games/zzz/triggers/assist_quick.json");
    std::fs::write(&rule, std::fs::read_to_string(&rule).unwrap().replace("\"do\": \"L1\"", "\"do\": \"X\"")).unwrap();
    b.d.load_switches(&b.dir, b.dir.join("config/assist.json"));
    assert_eq!(b.state(Assist), (SwitchState::Unavailable, Some(SwitchReason::Fault)));
}

#[test]
fn a_trial_with_rules_does_not_replace_the_switches() {
    let b = Bench::new("trial");
    assert!(b.set(Dodge, true).ok);
    let on = Command::Assist { on: true, rules: None, shadow: Some(true), ttl_s: None };
    assert!(!call(&b.d, on.clone()).ok);
    assert!(call(&b.d, Command::Assist { on: false, rules: None, shadow: None, ttl_s: None }).ok);
    assert!(call(&b.d, on).ok);
    b.d.switches_poll(b.t);
    assert!(b.d.owner.lock().unwrap().assist().unwrap().shadow, "la prova non va toccata");
}
