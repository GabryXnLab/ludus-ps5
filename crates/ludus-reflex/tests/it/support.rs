use ludus_reflex::{Engine, Fire, Outcome, Rule};
use ludus_sense::sound::SoundParams;

pub fn no_sounds(name: &str) -> Result<(Vec<i16>, SoundParams), String> {
    Err(format!("nessun campione «{name}»"))
}

/// Regola di sistema `r` con la condizione `when`, che al posto di premere emette un evento.
pub fn rule(when: &str, extra: &str) -> Rule {
    Rule::parse(&format!(r#"{{"id":"r","owner":"system","scope":"ps5","when":{when},"do":{{"emit":"x"}}{extra}}}"#)).unwrap()
}

pub fn engine(when: &str) -> Engine {
    let mut e = Engine::new();
    e.add(rule(when, ""), 0, &mut no_sounds).unwrap();
    e
}

pub fn fires(out: Vec<Outcome>) -> Vec<Fire> {
    out.into_iter().filter_map(|o| if let Outcome::Fired(f) = o { Some(f) } else { None }).collect()
}

pub const RED: &str = r#"{"color":[200,30,30],"roi":[0,0,1280,720]}"#;

/// Frame BGRx 16×9 di un solo colore.
pub fn frame(red: bool) -> Vec<u8> {
    let px: [u8; 4] = if red { [30, 30, 200, 255] } else { [0, 0, 0, 255] };
    px.repeat(16 * 9)
}

pub fn chirp() -> Vec<i16> {
    (0..48_000 * 300 / 1000)
        .map(|i| {
            let t = i as f64 / 48_000.0;
            let env = (t / 0.005).min(1.0) * ((0.3 - t) / 0.03).min(1.0);
            (9000.0 * env * (2.0 * std::f64::consts::PI * (600.0 * t + 4000.0 * t * t)).sin()) as i16
        })
        .collect()
}

pub fn chirp_sounds(_: &str) -> Result<(Vec<i16>, SoundParams), String> {
    Ok((chirp(), SoundParams { prefix_ms: 100, threshold: 0.6, bands: [200.0, 8000.0], method: ludus_sense::sound::Method::Mel }))
}

/// Blocchi stereo da 10 ms: mezzo secondo di silenzio, il chirp, mezzo secondo di silenzio.
pub fn chirp_blocks() -> Vec<Vec<i16>> {
    let mut mono = vec![0i16; 24_000];
    mono.extend(chirp());
    mono.extend(std::iter::repeat_n(0, 24_000));
    mono.chunks(480).map(|c| c.iter().flat_map(|&x| [x, x]).collect()).collect()
}
