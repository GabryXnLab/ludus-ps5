//! Ciò che il motore ha visto prima di un buco (regola spenta, schermata cambiata nel frattempo) non vale dopo.

use ludus_reflex::{Engine, Outcome};
use ludus_sense::sound::SoundParams;

use crate::support::*;

#[test]
fn screen_changed_while_disabled_is_seen() {
    let mut e = engine(&format!(r#"{{"all":[{{"screen":"game.a.play"}},{RED}]}}"#));
    e.on_screen(0, Some("game.a.play"));
    e.set_enabled("r", false);
    e.on_screen(10, Some("game.a.shop"));
    e.set_enabled("r", true);
    assert_eq!(fires(e.on_frame(20, 16, 9, &frame(true))), [], "la schermata è il negozio, non quella di gioco");

    // e al contrario: la schermata giusta arrivata a regola spenta conta
    let mut e = engine(&format!(r#"{{"all":[{{"screen":"game.a.play"}},{RED}]}}"#));
    e.set_enabled("r", false);
    e.on_screen(0, Some("game.a.play"));
    e.set_enabled("r", true);
    assert_eq!(fires(e.on_frame(10, 16, 9, &frame(true))).len(), 1);
}

#[test]
fn hysteresis_restarts_after_enable() {
    for extra in [r#""stable_ms":100"#, r#""hold_frames":2"#] {
        let mut e = engine(&format!(r#"{{"color":[200,30,30],"roi":[0,0,1280,720],{extra}}}"#));
        assert_eq!(fires(e.on_frame(0, 16, 9, &frame(true))), []);
        e.set_enabled("r", false);
        e.set_enabled("r", true);
        assert_eq!(fires(e.on_frame(10_000, 16, 9, &frame(true))), [], "{extra}: un solo frame osservato dopo il riarmo");
        assert_eq!(fires(e.on_frame(10_100, 16, 9, &frame(true))).len(), 1, "{extra}");
    }
}

#[test]
fn off_seen_only_while_disabled_rearms() {
    let mut e = engine(RED);
    assert_eq!(fires(e.on_frame(0, 16, 9, &frame(true))).len(), 1);
    e.set_enabled("r", false);
    e.on_frame(10, 16, 9, &frame(false));
    e.set_enabled("r", true);
    assert_eq!(fires(e.on_frame(20, 16, 9, &frame(true))).len(), 1, "riarmata: il colore è un fronte nuovo");
    // abilitare una regola già abilitata non la riarma
    e.set_enabled("r", true);
    assert_eq!(fires(e.on_frame(30, 16, 9, &frame(true))), []);
}

#[test]
fn colour_seen_before_disable_is_forgotten() {
    let mut e = engine(&format!(r#"{{"all":[{RED},{{"not":{{"screen":"a"}}}}]}}"#));
    e.on_screen(0, Some("a"));
    e.on_frame(1, 16, 9, &frame(true));
    e.set_enabled("r", false);
    e.set_enabled("r", true);
    assert_eq!(fires(e.on_screen(10, Some("b"))), [], "nessun frame visto dopo il riarmo");
    assert_eq!(fires(e.on_frame(20, 16, 9, &frame(true))).len(), 1);
}

#[test]
fn fire_from_a_frame_has_no_signal_delay() {
    let mut e = Engine::new();
    e.add(rule(&format!(r#"{{"any":[{{"audio":"c"}},{RED}]}}"#), ""), 0, &mut chirp_sounds).unwrap();
    for (b, block) in chirp_blocks().iter().enumerate() {
        let t = (b as u64 + 1) * 10;
        if let Some(f) = fires(e.on_audio(t, block)).pop() {
            assert!(f.signal_ago_ms.is_some(), "questo viene dal suono");
            let f = fires(e.on_frame(t + 5, 16, 9, &frame(true))).pop().expect("il frame rosso è un fronte nuovo");
            assert_eq!(f.signal_ago_ms, None, "questo viene dal colore");
            return;
        }
    }
    panic!("il campione non è stato rilevato");
}

#[test]
fn threshold_outside_the_sidecar_schema_is_rejected() {
    for threshold in [f32::NAN, f32::NEG_INFINITY, -1.0, 1.5] {
        let mut sounds = |_: &str| Ok((chirp(), SoundParams { prefix_ms: 100, threshold, bands: [200.0, 8000.0], method: ludus_sense::sound::Method::Mel }));
        let got = Engine::new().add(rule(r#"{"audio":"c"}"#, ""), 0, &mut sounds);
        assert!(got.is_err(), "soglia {threshold} accettata");
    }
    // la soglia della regola vince: quella del sidecar non si usa
    let mut sounds = |_: &str| Ok((chirp(), SoundParams { prefix_ms: 100, threshold: f32::NAN, bands: [200.0, 8000.0], method: ludus_sense::sound::Method::Mel }));
    Engine::new().add(rule(r#"{"audio":"c","threshold":0.8}"#, ""), 0, &mut sounds).unwrap();
}

#[test]
fn audio_heard_before_disable_is_forgotten() {
    let mut e = Engine::new();
    e.add(rule(r#"{"audio":"c"}"#, ""), 0, &mut chirp_sounds).unwrap();
    let blocks = chirp_blocks();
    // mezzo secondo di silenzio e i primi 50 ms del suono, poi spenta e riaccesa: la coda da sola non è il campione
    for (b, block) in blocks[..55].iter().enumerate() {
        assert_eq!(fires(e.on_audio(b as u64 * 10, block)), []);
    }
    e.set_enabled("r", false);
    e.set_enabled("r", true);
    for (b, block) in blocks[55..].iter().enumerate() {
        assert_eq!(fires(e.on_audio(10_000 + b as u64 * 10, block)), [], "blocco {b}");
    }
    // e il suono intero, dopo, si riconosce ancora
    let again: usize = blocks.iter().enumerate().map(|(b, block)| fires(e.on_audio(20_000 + b as u64 * 10, block)).len()).sum();
    assert_eq!(again, 1);
}

#[test]
fn a_fire_says_if_the_rule_looks_at_the_screen() {
    let visual = |out: Vec<Outcome>| out.into_iter().map(|o| matches!(o, Outcome::Fired(f) if f.visual)).collect::<Vec<_>>();
    assert_eq!(visual(engine(RED).on_frame(0, 16, 9, &frame(true))), [true]);
    assert_eq!(visual(engine(r#"{"screen":"a"}"#).on_screen(0, Some("a"))), [true]);
    assert_eq!(visual(engine(r#"{"event":"e"}"#).on_event(0, "e")), [false]);
    let mut e = engine(r#"{"all":[{"screen":"a"},{"event":"e"}]}"#);
    assert!(e.on_screen(0, Some("a")).is_empty());
    assert_eq!(visual(e.on_event(0, "e")), [true], "l'evento la fa scattare, ma guarda la schermata");
}
