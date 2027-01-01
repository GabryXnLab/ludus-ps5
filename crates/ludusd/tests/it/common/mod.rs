//! Sessione sintetica comune ai test offline (`sound`, `reflex`): rumore con un chirp a tempi noti, scritta con
//! ludus-rec.
#![allow(dead_code)]

use std::path::PathBuf;

use ludus_rec::{Config, Recorder};

pub const RATE: usize = 48_000;
/// Tempo (ms della sessione) del primo blocco audio.
pub const START_MS: u64 = 10_000;

pub fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ludus-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub struct Rng(pub u64);
impl Rng {
    pub fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
    pub fn gauss(&mut self) -> f64 {
        (-2.0 * self.unit().ln()).sqrt() * (2.0 * std::f64::consts::PI * self.unit()).cos()
    }
}

pub fn chirp() -> Vec<f64> {
    let n = RATE * 400 / 1000;
    let dur = n as f64 / RATE as f64;
    (0..n)
        .map(|i| {
            let t = i as f64 / RATE as f64;
            let phase = 2.0 * std::f64::consts::PI * (500.0 * t + 2500.0 * t * t / (2.0 * dur));
            let env = (t / 0.005).min(1.0) * ((dur - t) / 0.03).min(1.0);
            0.3 * env * (phase.sin() + 0.5 * (2.0 * phase).sin() + 0.25 * (3.0 * phase).sin()) / 1.75
        })
        .collect()
}

/// Sessione di `secs` secondi: rumore a 25 dB sotto il campione, il campione a `onsets` (stereo, blocchi da 10 ms).
pub fn session(name: &str, secs: usize, onsets: &[f64]) -> PathBuf {
    let dir = tmp(name);
    let clean = chirp();
    let sigma = (clean.iter().map(|v| v * v).sum::<f64>() / clean.len() as f64 / 10f64.powf(2.5)).sqrt();
    let mut rng = Rng(0x5eed_d003);
    let mut x: Vec<f64> = (0..RATE * secs).map(|_| sigma * rng.gauss()).collect();
    for &o in onsets {
        let at = (o * RATE as f64 / 1000.0).round() as usize;
        x[at..at + clean.len()].iter_mut().zip(&clean).for_each(|(a, b)| *a += b);
    }
    let cfg = Config { clock: "test".into(), start_ms: START_MS, width: 2, height: 2, fps: 10, sample_rate: RATE as u32, channels: 2 };
    let mut rec = Recorder::start(&dir, cfg).unwrap();
    for (b, chunk) in x.chunks(480).enumerate() {
        let pcm: Vec<i16> = chunk.iter().flat_map(|&v| [(v * 32767.0) as i16; 2]).collect();
        rec.push_audio(START_MS + b as u64 * 10, &pcm).unwrap();
    }
    rec.finish().unwrap();
    dir
}

/// Frame (RGB) della sessione con frame: 128×72, un decimo del frame logico 1280×720.
pub const FRAME_W: u32 = 128;
pub const FRAME_H: u32 = 72;
/// Periodo dei frame della sessione con frame.
pub const FRAME_MS: u64 = 20;

/// Sessione di `secs` secondi con frame piccoli ogni `FRAME_MS`, scuri salvo la roi logica [40,660,120,20]
/// (nel frame 128×72: [4,66,12,2]) che è rossa (205,35,25) negli intervalli `red` (ms dall'inizio); audio muto.
pub fn frame_session(name: &str, secs: usize, red: &[(u64, u64)]) -> PathBuf {
    let dir = tmp(name);
    let cfg = Config { clock: "test".into(), start_ms: START_MS, width: FRAME_W, height: FRAME_H, fps: 1000 / FRAME_MS as u32, sample_rate: RATE as u32, channels: 2 };
    let mut rec = Recorder::start(&dir, cfg).unwrap();
    let silence = vec![0i16; 480 * 2];
    for b in 0..secs as u64 * 100 {
        rec.push_audio(START_MS + b * 10, &silence).unwrap();
    }
    for k in 0..secs as u64 * 1000 / FRAME_MS {
        let t = k * FRAME_MS;
        let on = red.iter().any(|&(a, b)| (a..b).contains(&t));
        let mut rgb = vec![10u8; (FRAME_W * FRAME_H * 3) as usize];
        if on {
            for y in 66..68 {
                for x in 4..16 {
                    let i = ((y * FRAME_W + x) * 3) as usize;
                    rgb[i..i + 3].copy_from_slice(&[205, 35, 25]);
                }
            }
        }
        assert!(rec.push_frame(START_MS + t, FRAME_W, FRAME_H, &rgb).unwrap());
    }
    rec.finish().unwrap();
    dir
}

/// Dopo aver riscritto a mano i jsonl di una sessione chiusa: aggiorna `end.json` alle righe vere, così il test
/// prova il tempo ostile e non il controllo di completezza (quello ha i suoi test in `ludus-rec`).
pub fn redeclare_lines(dir: &std::path::Path) {
    let n = |f: &str| std::fs::read_to_string(dir.join(f)).map(|t| t.lines().count()).unwrap_or(0);
    let end = serde_json::json!({"inputs": n("inputs.jsonl"), "owner": n("owner.jsonl"), "events": n("events.jsonl"), "frames": n("frames.jsonl"), "audio": n("audio.jsonl")});
    std::fs::write(dir.join("end.json"), end.to_string()).unwrap();
}
