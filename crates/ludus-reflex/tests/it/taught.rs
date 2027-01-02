//! `teach`: gli stessi scatti, lo stesso tasto, altri tempi.

use ludus_proto::lan::{parse, Action};
use ludus_reflex::{Engine, Fire, Rule};

use crate::support::*;

fn dodge(when: &str) -> Engine {
    let mut e = Engine::new();
    let r = format!(r#"{{"id":"r","owner":"owner","assist":true,"scope":"ps5","when":{when},"do":"[+120 R1; +470 R1]","cooldown_ms":400,"max_fires":9}}"#);
    e.add(Rule::parse(&r).unwrap(), 0, &mut chirp_sounds).unwrap();
    e
}

fn hear(e: &mut Engine, from: u64) -> Fire {
    let mut got = chirp_blocks().iter().enumerate().flat_map(|(b, block)| fires(e.on_audio(from + b as u64 * 10, block))).collect::<Vec<_>>();
    assert_eq!(got.len(), 1);
    got.remove(0)
}

fn starts(f: &Fire) -> Vec<u32> {
    let Some(Action::Parallel { tracks }) = &f.lan else { panic!("{f:?}") };
    assert!(tracks.iter().all(|t| t.action == parse("R1").unwrap()), "{f:?}");
    tracks.iter().map(|t| t.at_ms).collect()
}

#[test]
fn learned_times_count_from_the_start_of_the_sound() {
    let mut e = dodge(r#"{"audio":"c"}"#);
    e.teach("r", Some(&[10, 610])).unwrap();
    let f = hear(&mut e, 0);
    let ago = f.signal_ago_ms.unwrap().round() as u32;
    assert!(ago > 10, "il suono si riconosce dopo: {ago}");
    // il primo è già passato: subito
    assert_eq!((starts(&f), f.group.as_deref()), (vec![0, 610 - ago], Some("learned")));
    let ludus_reflex::Do::Lan(text) = &f.act else { panic!() };
    assert_eq!(parse(text).ok(), f.lan);

    e.teach("r", None).unwrap();
    let f = hear(&mut e, 10_000);
    assert_eq!((starts(&f), f.group, f.count), (vec![120, 470], None, 2));
}

/// Con tutti e due i tempi già passati i tasti cadrebbero insieme: se ne preme uno.
#[test]
fn a_sound_heard_late_never_makes_two_keys_touch() {
    let mut e = dodge(r#"{"audio":"c"}"#);
    e.teach("r", Some(&[0, 120])).unwrap();
    let f = hear(&mut e, 0);
    assert!(f.signal_ago_ms.unwrap() > 0.0);
    assert_eq!(starts(&f), [0]);
    let ludus_reflex::Do::Lan(text) = &f.act else { panic!() };
    assert_eq!(parse(text).ok(), f.lan);
}

#[test]
fn nothing_learned_to_press_is_an_action_without_keys() {
    let mut e = dodge(r#"{"event":"x"}"#);
    e.teach("r", Some(&[])).unwrap();
    let f = fires(e.on_event(0, "x")).remove(0);
    assert_eq!((starts(&f), f.group.as_deref()), (vec![], Some("learned")));
}

/// A suono sentito subito: allo scatto il ritardo può solo accorciare.
#[test]
fn times_beyond_an_assist_are_refused_and_change_nothing() {
    let mut e = dodge(r#"{"event":"x"}"#);
    e.teach("r", Some(&[150, 920])).unwrap();
    for bad in [&[921][..], &[150, 200], &[610, 150]] {
        assert!(e.teach("r", Some(bad)).is_err(), "{bad:?}");
    }
    assert_eq!(starts(&fires(e.on_event(0, "x")).remove(0)), [150, 920]);
    assert!(e.teach("altra", Some(&[150])).is_err());
    let mut e = engine(r#"{"event":"x"}"#);
    assert!(e.teach("r", Some(&[150])).is_err(), "una regola che non preme");
}
