//! Strumenti offline sui campioni audio (`ludus sound cut|scan|tune`, FASE-B §K3 e §Rilevatore):
//! lavorano su una sessione di `ludus-rec`, senza demone.

use std::fs;
use std::path::{Path, PathBuf};

use ludus_rec::Replay;
use ludus_sense::audio::{CHANNELS, CHUNK_FRAMES, RATE};
use ludus_sense::sound::{Matcher, SoundParams};

pub const DEFAULT_PREFIX_MS: u32 = 100;
/// Di partenza: sui campioni sintetici il punteggio sul picco sta fra 0,65 e 0,7; la soglia vera la dà `tune`.
pub const DEFAULT_THRESHOLD: f32 = 0.65;
pub const DEFAULT_BANDS: [f32; 2] = [200.0, 8000.0];
/// Un'occorrenza segnata è rilevata se l'inizio stimato cade entro questa distanza dal segno.
pub const MARK_TOLERANCE_MS: f64 = 50.0;
pub const TUNE_GRID: [f32; 10] = [0.5, 0.55, 0.6, 0.65, 0.7, 0.75, 0.8, 0.85, 0.9, 0.95];

/// Audio di una sessione in mono 48 kHz.
pub struct Session {
    pub mono: Vec<i16>,
    /// Istante (ms della sessione) del primo campione.
    pub t0_ms: f64,
}

impl Session {
    pub fn open(dir: &Path) -> Result<Session, String> {
        let r = Replay::open(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let t0 = r.audio_start_ms().ok_or_else(|| format!("{}: sessione senza audio", dir.display()))?;
        if r.meta.sample_rate != RATE {
            return Err(format!("{}: audio a {} Hz, serve {RATE}", dir.display(), r.meta.sample_rate));
        }
        let c = r.meta.channels as usize;
        let mono = r
            .audio_slice(0, 1 << 40)
            .chunks_exact(c)
            .map(|f| (f.iter().map(|&s| s as i32).sum::<i32>() / c as i32) as i16)
            .collect();
        Ok(Session { mono, t0_ms: t0 as f64 })
    }

    pub fn duration_ms(&self) -> f64 {
        self.mono.len() as f64 * 1000.0 / RATE as f64
    }

    fn time_of(&self, sample: f64) -> f64 {
        self.t0_ms + sample * 1000.0 / RATE as f64
    }
}

/// Campione `.wav` (mono s16 48 kHz) con il suo sidecar.
pub struct Sample {
    pub pcm: Vec<i16>,
    pub params: SoundParams,
}

pub fn write_wav(path: &Path, pcm: &[i16]) -> Result<(), String> {
    let data = pcm.len() as u32 * 2;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&RATE.to_le_bytes());
    b.extend_from_slice(&(RATE * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    pcm.iter().for_each(|s| b.extend_from_slice(&s.to_le_bytes()));
    fs::write(path, b).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_wav(path: &Path) -> Result<Vec<i16>, String> {
    let b = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let le16 = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    if b.len() < 44 || &b[0..4] != b"RIFF" || &b[36..40] != b"data" {
        return Err(format!("{}: non è un wav a 44 byte di header", path.display()));
    }
    if le16(20) != 1 || le16(22) != 1 || le16(34) != 16 || u32::from_le_bytes(b[24..28].try_into().unwrap()) != RATE {
        return Err(format!("{}: serve mono, s16, {RATE} Hz", path.display()));
    }
    Ok(b[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect())
}

/// `<campione>.wav` o `<campione>` → (wav, sidecar).
fn sample_paths(sample: &Path) -> (PathBuf, PathBuf) {
    let stem = sample.with_extension("");
    (stem.with_extension("wav"), stem.with_extension("json"))
}

pub fn load_sample(sample: &Path) -> Result<Sample, String> {
    let (wav, json) = sample_paths(sample);
    let side: serde_json::Value =
        serde_json::from_slice(&fs::read(&json).map_err(|e| format!("{}: {e}", json.display()))?).map_err(|e| format!("{}: {e}", json.display()))?;
    let num = |v: &serde_json::Value| v.as_f64().ok_or_else(|| format!("{}: campo non numerico", json.display()));
    let bands = side["bands"].as_array().filter(|b| b.len() == 2).ok_or_else(|| format!("{}: bands", json.display()))?;
    let params = SoundParams {
        prefix_ms: num(&side["prefix_ms"])? as u32,
        threshold: num(&side["threshold"])? as f32,
        bands: [num(&bands[0])? as f32, num(&bands[1])? as f32],
    };
    Ok(Sample { pcm: read_wav(&wav)?, params })
}

/// Taglia `ms` di audio da `t_ms`; scrive `<name>.wav` e `<name>.json` (soglia e bande di partenza, da tarare con `tune`).
pub fn cut(session: &Path, t_ms: u64, name: &Path, ms: u32) -> Result<(PathBuf, PathBuf), String> {
    let id = name.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let id_ok = id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !id_ok {
        return Err(format!("nome «{id}»: servono minuscole, cifre e «_» (proto/schemas/sound.schema.json)"));
    }
    if !(1..=2000).contains(&ms) {
        return Err("--ms deve stare in 1-2000".into());
    }
    let s = Session::open(session)?;
    let from = ((t_ms as f64 - s.t0_ms) * RATE as f64 / 1000.0).round();
    let len = (ms as usize) * RATE as usize / 1000;
    if from < 0.0 || from as usize + len > s.mono.len() {
        return Err(format!("{t_ms} ms + {ms} ms fuori dall'audio ({:.0}-{:.0} ms)", s.t0_ms, s.time_of(s.mono.len() as f64)));
    }
    let pcm = &s.mono[from as usize..from as usize + len];
    let (wav, json) = sample_paths(name);
    write_wav(&wav, pcm)?;
    let side = serde_json::json!({
        "id": id,
        "duration_ms": ms,
        "prefix_ms": DEFAULT_PREFIX_MS,
        "threshold": DEFAULT_THRESHOLD.to_string().parse::<f64>().unwrap(),
        "bands": DEFAULT_BANDS,
    });
    fs::write(&json, serde_json::to_vec_pretty(&side).unwrap()).map_err(|e| format!("{}: {e}", json.display()))?;
    Ok((wav, json))
}

/// Uno scatto sulla sessione: inizio stimato del suono (ms della sessione) e punteggio.
#[derive(Clone, Copy, Debug)]
pub struct Found {
    pub onset_ms: f64,
    pub score: f32,
}

/// Passa l'audio a blocchi da 10 ms nel rilevatore.
pub fn scan_audio(sample: &Sample, threshold: f32, session: &Session) -> Result<Vec<Found>, String> {
    let mut m = Matcher::new(&sample.pcm, SoundParams { threshold, ..sample.params })?;
    let mut out = Vec::new();
    let mut block = Vec::with_capacity(CHUNK_FRAMES * CHANNELS as usize);
    for (b, chunk) in session.mono.chunks(CHUNK_FRAMES).enumerate() {
        block.clear();
        chunk.iter().for_each(|&x| block.extend(std::iter::repeat_n(x, CHANNELS as usize)));
        if let Some(h) = m.push(&block) {
            let end = (b * CHUNK_FRAMES + chunk.len()) as f64;
            out.push(Found { onset_ms: session.time_of(end) - h.onset_ago_ms as f64, score: h.score });
        }
    }
    Ok(out)
}

pub fn scan(sample: &Path, session: &Path) -> Result<Vec<Found>, String> {
    let s = load_sample(sample)?;
    scan_audio(&s, s.params.threshold, &Session::open(session)?)
}

pub struct TuneRow {
    pub threshold: f32,
    pub detected: usize,
    pub marks: usize,
    pub false_hits: usize,
    pub false_per_hour: f64,
}

/// Per ogni soglia della griglia: occorrenze segnate rilevate e scatti fuori da ogni segno, per ora di audio.
/// `marks` (ms della sessione) vale per ogni sessione data.
pub fn tune(sample: &Path, sessions: &[PathBuf], marks: &[f64]) -> Result<Vec<TuneRow>, String> {
    let s = load_sample(sample)?;
    let sessions: Vec<Session> = sessions.iter().map(|p| Session::open(p)).collect::<Result<_, _>>()?;
    let hours: f64 = sessions.iter().map(Session::duration_ms).sum::<f64>() / 3_600_000.0;
    TUNE_GRID
        .iter()
        .map(|&th| {
            let (mut detected, mut false_hits) = (0, 0);
            for ses in &sessions {
                let found = scan_audio(&s, th, ses)?;
                detected += marks.iter().filter(|&&m| found.iter().any(|f| (f.onset_ms - m).abs() <= MARK_TOLERANCE_MS)).count();
                false_hits += found.iter().filter(|f| !marks.iter().any(|&m| (f.onset_ms - m).abs() <= MARK_TOLERANCE_MS)).count();
            }
            Ok(TuneRow { threshold: th, detected, marks: marks.len() * sessions.len(), false_hits, false_per_hour: false_hits as f64 / hours })
        })
        .collect()
}

pub fn format_tune(rows: &[TuneRow]) -> String {
    let mut out = String::from("soglia  rilevati  falsi  falsi/ora\n");
    for r in rows {
        out += &format!("{:<7.2} {:>3}/{:<4} {:>6} {:>10.1}\n", r.threshold, r.detected, r.marks, r.false_hits, r.false_per_hour);
    }
    out
}
