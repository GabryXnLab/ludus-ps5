//! `ludus sound find`: sessioni sintetiche con segni in ritardo, mancanti e di troppo.

use std::path::PathBuf;
use std::process::Command;

use crate::common;

use common::{chirp, tmp, Rng, RATE, START_MS};
use ludus_pad::PadState;
use ludus_rec::{Config, Recorder};
use ludusd::sound_cli::{scan, tune};
use ludusd::sound_find::{find, format, write, Options};

const SECS: usize = 200;

/// Un colpo di rumore filtrato che decade: il distrattore fitto del combattimento.
fn thump(rng: &mut Rng) -> Vec<f64> {
    let mut low = 0.0;
    (0..RATE / 8)
        .map(|i| {
            low += 0.15 * (rng.gauss() - low);
            0.5 * low * (-(i as f64) / (RATE as f64 * 0.03)).exp()
        })
        .collect()
}

/// Una nota corta con armoniche.
fn note(f: f64) -> Vec<f64> {
    (0..RATE / 5)
        .map(|i| {
            let t = i as f64 / RATE as f64;
            let w = 2.0 * std::f64::consts::PI * f * t;
            0.12 * (t / 0.005).min(1.0) * (-t / 0.06).exp() * (w.sin() + 0.5 * (2.0 * w).sin() + 0.3 * (5.0 * w).sin())
        })
        .collect()
}

fn add(x: &mut [f64], at_ms: f64, s: &[f64], gain: f64) {
    let at = (at_ms * RATE as f64 / 1000.0).round() as usize;
    x[at..].iter_mut().zip(s).for_each(|(a, b)| *a += gain * b);
}

/// Rumore, colpi e note a caso, il suono a `onsets`, un segno a ogni tempo di `marks` (ms dall'inizio; uno su quattro è
/// R1, gli altri la barra, e ogni quinto è doppio).
fn session(name: &str, seed: u64, onsets: &[f64], marks: &[f64]) -> PathBuf {
    let dir = tmp(name);
    let mut rng = Rng(seed);
    let mut x: Vec<f64> = (0..RATE * SECS).map(|_| 0.012 * rng.gauss()).collect();
    let mut t = 100.0;
    while t < SECS as f64 * 1000.0 - 500.0 {
        let s = if rng.unit() < 0.6 { thump(&mut rng) } else { note(300.0 * (1.0 + (rng.unit() * 8.0).floor() / 4.0)) };
        add(&mut x, t, &s, 0.5 + rng.unit());
        t += 200.0 + 900.0 * rng.unit();
    }
    for &o in onsets {
        add(&mut x, o, &chirp(), 0.25 + 0.75 * rng.unit());
    }
    let cfg = Config { clock: "test".into(), start_ms: START_MS, width: 2, height: 2, fps: 10, sample_rate: RATE as u32, channels: 2 };
    let mut rec = Recorder::start(&dir, cfg).unwrap();
    for (b, chunk) in x.chunks(480).enumerate() {
        let pcm: Vec<i16> = chunk.iter().flat_map(|&v| [(v * 32767.0) as i16; 2]).collect();
        rec.push_audio(START_MS + b as u64 * 10, &pcm).unwrap();
    }
    for (i, &m) in marks.iter().enumerate() {
        let t = START_MS + m as u64;
        if i % 4 == 1 {
            let pad = PadState { buttons: 1 << 5, ..Default::default() }; // R1
            rec.push_owner(t, &pad).unwrap();
            rec.push_owner(t + 80, &PadState::default()).unwrap();
        } else {
            rec.push_event(t, &serde_json::json!({"ev": "notif", "text": "demo: barra"})).unwrap();
        }
        if i % 5 == 0 {
            rec.push_event(t + 200, &serde_json::json!({"ev": "notif", "text": "demo: barra"})).unwrap();
        }
        rec.push_event(t + 210, &serde_json::json!({"ev": "notif", "text": "demo: altro"})).unwrap();
    }
    rec.finish().unwrap();
    dir
}

/// 30 suoni; segni dopo 150-900 ms, il 15 % manca, altrettanti cadono a caso.
fn reactions(seed: u64) -> (Vec<f64>, Vec<f64>) {
    let mut rng = Rng(seed);
    let onsets: Vec<f64> = (0..30).map(|i| 2000.0 + i as f64 * 6400.0 + 3000.0 * rng.unit()).collect();
    let mut marks: Vec<f64> = Vec::new();
    for (i, o) in onsets.iter().enumerate() {
        if i % 7 != 3 {
            marks.push(o + 150.0 + 750.0 * rng.unit());
        }
        if i % 7 == 5 {
            marks.push(o + 2500.0 + 500.0 * rng.unit());
        }
    }
    (onsets, marks)
}

#[test]
fn finds_the_sound_that_precedes_the_marks() {
    let (onsets, marks) = reactions(0x5eed_f1d0);
    let dir = session("find", 0x5eed_f1d1, &onsets, &marks);
    let sessions = [dir.clone()];
    let report = find(&sessions, &Options::default()).unwrap();
    println!("{}", format(&report, &sessions));
    assert_eq!(report.marks, marks.len(), "i segni doppi valgono uno, quelli con un altro testo niente");
    let best = report.best().expect("il suono c'è");
    let truth: Vec<f64> = onsets.iter().map(|o| START_MS as f64 + o).collect();
    let off = |t: f64| truth.iter().map(|o| t - o).min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap();
    let wrong = best.near_onsets[0].iter().filter(|&&t| off(t).abs() > 20.0).count();
    assert!(wrong <= 1 && best.near_onsets[0].len() >= 22, "{:?}", best.near_onsets[0].iter().map(|&t| off(t)).collect::<Vec<_>>());
    assert!(best.held.0 * 10 >= best.held.1 * 7, "{:?}", best.held);
    assert!(best.far <= 8, "{}", best.far);

    // il campione scritto vale per il rilevatore dal vivo, e gli inizi valgono come segni di `tune`
    let out = tmp("find-out").join("zzz_cue");
    let files = write(&report, &out).unwrap();
    assert_eq!(files[0], out.with_extension("wav"));
    assert_eq!(files.len(), report.found.len());
    let hits = scan(&out, &dir).unwrap();
    let good = truth.iter().filter(|o| hits.iter().any(|h| (h.onset_ms - **o).abs() <= 20.0)).count();
    assert!(good >= 27, "{good}/30");
    let rows = tune(&out, &sessions, &best.near_onsets[0]).unwrap();
    assert!(rows.iter().any(|r| r.detected == r.marks), "gli inizi stampati valgono come --marks");
}

#[test]
fn a_session_without_a_common_sound_invents_nothing() {
    for seed in [0x0dd2, 0x0dd3] {
        let (_, marks) = reactions(seed);
        let dir = session(&format!("find-none-{seed}"), seed ^ 0xffff, &[], &marks);
        let sessions = [dir.clone()];
        let report = find(&sessions, &Options::default()).unwrap();
        println!("{}", format(&report, &sessions));
        assert!(report.best().is_none());
        let out = tmp(&format!("find-none-out-{seed}")).join("cue");
        assert!(write(&report, &out).unwrap().is_empty());
        assert!(!out.with_extension("wav").exists());
        assert!(format(&report, &sessions).contains("nessun suono affidabile"));
    }
}

#[test]
fn few_marks_are_a_clear_error_from_the_cli() {
    let dir = session("find-few", 0xfe3, &[], &[5000.0, 9000.0, 15000.0]);
    let out = tmp("find-few-out").join("cue");
    let run = Command::new(env!("CARGO_BIN_EXE_ludus")).args(["sound", "find"]).arg(&dir).arg("--out").arg(&out).output().unwrap();
    assert!(!run.status.success());
    let err = String::from_utf8_lossy(&run.stderr);
    assert!(err.contains("solo 3 segni") && err.contains("almeno 12"), "{err}");
}
