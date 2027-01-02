//! Strumenti offline sui campioni audio (`ludus sound cut|scan|tune`, FASE-B §K3 e §Rilevatore):
//! lavorano su una sessione di `ludus-rec`, senza demone.

use std::fs;
use std::path::{Path, PathBuf};

use ludus_rec::Replay;
use ludus_sense::audio::{CHANNELS, CHUNK_FRAMES, RATE};
use ludus_sense::sound::{Matcher, Method, SoundParams};

pub const DEFAULT_PREFIX_MS: u32 = 100;
/// Di partenza: sui campioni sintetici il punteggio sul picco sta fra 0,65 e 0,7; la soglia vera la dà `tune`.
pub const DEFAULT_THRESHOLD: f32 = 0.65;
pub const DEFAULT_BANDS: [f32; 2] = [200.0, 8000.0];
/// Un'occorrenza segnata è rilevata se l'inizio stimato cade entro questa distanza dal segno.
pub const MARK_TOLERANCE_MS: f64 = 50.0;
pub const TUNE_GRID: [f32; 10] = [0.5, 0.55, 0.6, 0.65, 0.7, 0.75, 0.8, 0.85, 0.9, 0.95];
/// Col metodo wave il fondo sta sotto 0,25 e un suono sotto musica e colpi fra 0,3 e 0,8.
pub const WAVE_GRID: [f32; 10] = [0.2, 0.225, 0.25, 0.275, 0.3, 0.325, 0.35, 0.4, 0.45, 0.5];

/// Audio di una sessione in mono 48 kHz.
pub struct Session {
    pub mono: Vec<i16>,
    /// Istante (ms della sessione) del primo campione.
    pub t0_ms: f64,
}

impl Session {
    pub fn open(dir: &Path) -> Result<Session, String> {
        Self::of(&Replay::open(dir).map_err(|e| format!("{}: {e}", dir.display()))?, dir)
    }

    /// L'audio di una sessione già aperta; `dir` serve ai messaggi.
    pub fn of(r: &Replay, dir: &Path) -> Result<Session, String> {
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

    pub fn time_of(&self, sample: f64) -> f64 {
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
    Ok(b[44..].as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect())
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
    let params = sidecar_params(&side).map_err(|e| format!("{}: {e}", json.display()))?;
    let pcm = read_wav(&wav)?;
    if pcm.len() > 2 * RATE as usize {
        return Err(format!("{}: campione oltre 2 s", wav.display()));
    }
    Ok(Sample { pcm, params })
}

/// Il sidecar secondo `proto/schemas/sound.schema.json`, a mano (nessun validatore JSON Schema nel workspace).
/// I campi fuori posto si rifiutano: un refuso non deve passare per un valore predefinito.
fn sidecar_params(side: &serde_json::Value) -> Result<SoundParams, String> {
    const KEYS: [&str; 7] = ["method", "id", "duration_ms", "prefix_ms", "threshold", "bands", "calibrated"];
    let o = side.as_object().ok_or("non è un oggetto")?;
    if let Some(k) = o.keys().find(|k| !KEYS.contains(&k.as_str())) {
        return Err(format!("campo sconosciuto «{k}»"));
    }
    let num = |v: &serde_json::Value, name: &str, min: f64, max: f64| {
        v.as_f64().filter(|x| (min..=max).contains(x)).ok_or_else(|| format!("{name}: serve un numero in {min}-{max}"))
    };
    let int = |name: &str, min: f64, max: f64| {
        let x = num(&side[name], name, min, max)?;
        if x.fract() != 0.0 {
            return Err(format!("{name}: serve un intero"));
        }
        Ok(x as u32)
    };
    let id_ok = side["id"].as_str().is_some_and(|id| {
        id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
            && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    });
    if !id_ok {
        return Err("id: servono minuscole, cifre e «_»".into());
    }
    int("duration_ms", 1.0, 2000.0)?;
    let bands = side["bands"].as_array().filter(|b| b.len() == 2).ok_or("bands: servono due numeri")?;
    if let Some(c) = o.get("calibrated") {
        let ok = c.as_object().is_some_and(|c| c.len() == 3)
            && c["occurrences"].as_u64().is_some()
            && c["false_per_hour"].as_f64().is_some_and(|x| x >= 0.0)
            && c["at"].is_string();
        if !ok {
            return Err("calibrated: servono occurrences, false_per_hour e at".into());
        }
    }
    let method = match o.get("method").map(|m| m.as_str()) {
        None | Some(Some("mel")) => Method::Mel,
        Some(Some("wave")) => Method::Wave,
        _ => return Err("method: serve «mel» o «wave»".into()),
    };
    Ok(SoundParams {
        method,
        prefix_ms: int("prefix_ms", 40.0, 500.0)?,
        threshold: num(&side["threshold"], "threshold", 0.0, 1.0)? as f32,
        bands: [num(&bands[0], "bands", 0.0, 24000.0)? as f32, num(&bands[1], "bands", 0.0, 24000.0)? as f32],
    })
}

/// Taglia `ms` di audio da `t_ms`; scrive `<name>.wav` e `<name>.json` (soglia e bande di partenza, da tarare con `tune`).
pub fn cut(session: &Path, t_ms: u64, name: &Path, ms: u32) -> Result<(PathBuf, PathBuf), String> {
    sample_id(name)?;
    if !(1..=2000).contains(&ms) {
        return Err("--ms deve stare in 1-2000".into());
    }
    let s = Session::open(session)?;
    let from = ((t_ms as f64 - s.t0_ms) * RATE as f64 / 1000.0).round();
    let len = (ms as usize) * RATE as usize / 1000;
    // in f64: con un tempo enorme `from as usize + len` traboccherebbe
    if from < 0.0 || from + len as f64 > s.mono.len() as f64 {
        return Err(format!("{t_ms} ms + {ms} ms fuori dall'audio ({:.0}-{:.0} ms)", s.t0_ms, s.time_of(s.mono.len() as f64)));
    }
    let params = SoundParams { prefix_ms: DEFAULT_PREFIX_MS, threshold: DEFAULT_THRESHOLD, bands: DEFAULT_BANDS, method: Method::Mel };
    write_sample(name, &s.mono[from as usize..from as usize + len], params)
}

/// L'id del sidecar: il nome del file, secondo lo schema.
pub fn sample_id(name: &Path) -> Result<&str, String> {
    let id = name.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let id_ok = id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !id_ok {
        return Err(format!("nome «{id}»: servono minuscole, cifre e «_» (proto/schemas/sound.schema.json)"));
    }
    Ok(id)
}

/// Scrive `<name>.wav` e `<name>.json`.
pub fn write_sample(name: &Path, pcm: &[i16], params: SoundParams) -> Result<(PathBuf, PathBuf), String> {
    let id = sample_id(name)?;
    let (wav, json) = sample_paths(name);
    write_wav(&wav, pcm)?;
    let side = serde_json::json!({
        "id": id,
        "duration_ms": pcm.len() * 1000 / RATE as usize,
        "prefix_ms": params.prefix_ms,
        "threshold": params.threshold.to_string().parse::<f64>().unwrap(),
        "bands": params.bands,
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
    let grid = match s.params.method {
        Method::Mel => TUNE_GRID,
        Method::Wave => WAVE_GRID,
    };
    grid.iter()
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
        out += &format!("{:<7.3} {:>3}/{:<4} {:>6} {:>10.1}\n", r.threshold, r.detected, r.marks, r.false_hits, r.false_per_hour);
    }
    out
}

#[cfg(test)]
mod sidecar_tests {
    use super::sidecar_params;

    #[test]
    fn il_sidecar_segue_gli_esempi_dello_schema() {
        let lines = |t: &'static str| t.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap());
        for doc in lines(include_str!("../../../proto/examples/valid/sound.jsonl")) {
            sidecar_params(&doc).unwrap();
        }
        for case in lines(include_str!("../../../proto/examples/invalid/sound.jsonl")) {
            assert!(sidecar_params(&case["doc"]).is_err(), "accettato: {}", case["why"]);
        }
    }
}
