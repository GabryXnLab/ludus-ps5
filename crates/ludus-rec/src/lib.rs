//! Registrazione e dataset (ARCHITETTURA §10): formato di una sessione su disco e replay.
//!
//! Una sessione è una cartella con un solo orologio (millisecondi monotoni di `ludusd`):
//! `meta.json` (versione 2), `inputs.jsonl` (stato completo del pad a ogni cambio), `owner.jsonl`
//! (il DualSense del proprietario, stesso formato) ed `events.jsonl` (eventi del demone, JSON
//! libero in `event`; le sessioni di versione 1 non li hanno), `frames/` (raw RGB
//! ridotti, indice `frames.jsonl`), `audio.wav` (PCM s16) con indice `audio.jsonl`.
//! `finish` scrive per ultimo `end.json`, il marcatore di chiusura con il numero di righe di ogni
//! jsonl: `meta.json` lo annuncia con `declares_end`, e senza quel campo (sessioni precedenti) non si
//! controlla. Il lettore non segue collegamenti che portano fuori dalla cartella della sessione.
//! I frame sono raw e non PNG: il ridimensionamento sta a monte e il raw si legge senza decoder.

use ludus_pad::PadState;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Config {
    pub clock: String,
    pub start_ms: u64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub sample_rate: u32,
    pub channels: u16,
}

/// Versione del formato su disco: la 2 aggiunge `owner.jsonl` ed `events.jsonl`.
const VERSION: u32 = 2;

#[derive(Serialize)]
struct MetaOut<'a> {
    version: u32,
    declares_end: bool,
    #[serde(flatten)]
    cfg: &'a Config,
}

#[derive(Deserialize)]
struct MetaIn {
    #[serde(default = "v1")]
    version: u32,
    #[serde(default)]
    declares_end: bool,
    #[serde(flatten)]
    cfg: Config,
}

/// `end.json`: righe scritte in ogni jsonl alla chiusura.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Lines {
    inputs: u64,
    owner: u64,
    events: u64,
    frames: u64,
    audio: u64,
}

fn v1() -> u32 {
    1
}

#[derive(Serialize, Deserialize)]
struct InputRec {
    t_ms: u64,
    buttons: u16,
    lx: i16,
    ly: i16,
    rx: i16,
    ry: i16,
    l2: u8,
    r2: u8,
}

impl InputRec {
    fn new(t_ms: u64, s: &PadState) -> Self {
        Self { t_ms, buttons: s.buttons, lx: s.lx, ly: s.ly, rx: s.rx, ry: s.ry, l2: s.l2, r2: s.r2 }
    }
    fn state(&self) -> PadState {
        PadState { buttons: self.buttons, lx: self.lx, ly: self.ly, rx: self.rx, ry: self.ry, l2: self.l2, r2: self.r2 }
    }
}

#[derive(Serialize, Deserialize)]
struct EventRec {
    t_ms: u64,
    event: serde_json::Value,
}

#[derive(Serialize, Deserialize)]
struct FrameRec {
    t_ms: u64,
    file: String,
}

#[derive(Serialize, Deserialize)]
struct AudioRec {
    t_ms: u64,
    offset: u64,
    len: u64,
}

fn line<T: Serialize>(w: &mut impl Write, v: &T) -> io::Result<()> {
    serde_json::to_writer(&mut *w, v).map_err(io::Error::other)?;
    w.write_all(b"\n")
}

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

/// `File::create` e `fs::write` seguono i collegamenti: in una cartella riusata sovrascriverebbero file altrui.
fn not_a_link(p: &Path) -> io::Result<()> {
    match fs::symlink_metadata(p) {
        Ok(m) if m.file_type().is_symlink() => Err(bad(format!("{}: collegamento simbolico nella sessione", p.display()))),
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

pub struct Recorder {
    dir: PathBuf,
    cfg: Config,
    inputs: BufWriter<File>,
    owner: BufWriter<File>,
    events: BufWriter<File>,
    frames: BufWriter<File>,
    audio: BufWriter<File>,
    audio_idx: BufWriter<File>,
    last_input: Option<(u64, PadState)>,
    last_owner: Option<(u64, PadState)>,
    last_event_t: Option<u64>,
    last_frame_t: Option<u64>,
    n_frames: u64,
    /// Prima di quando il prossimo frame si scarta, e di quanto un frame può anticiparlo.
    next_frame_us: u64,
    steady: bool,
    audio_samples: u64,
    lines: Lines,
    max_bytes: Option<u64>,
}

impl Recorder {
    pub fn start(dir: &Path, cfg: Config) -> io::Result<Self> {
        if cfg.fps == 0 || cfg.channels == 0 || cfg.sample_rate == 0 {
            return Err(bad("fps, channels e sample_rate devono essere > 0"));
        }
        for name in ["meta.json", "inputs.jsonl", "owner.jsonl", "events.jsonl", "frames", "frames.jsonl", "audio.wav", "audio.jsonl", "end.json"] {
            not_a_link(&dir.join(name))?;
        }
        fs::create_dir_all(dir.join("frames"))?;
        // Il marcatore di una registrazione precedente nella stessa cartella non deve valere per questa.
        match fs::remove_file(dir.join("end.json")) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        fs::write(dir.join("meta.json"), serde_json::to_vec_pretty(&MetaOut { version: VERSION, declares_end: true, cfg: &cfg }).map_err(io::Error::other)?)?;
        let mut audio = BufWriter::new(File::create(dir.join("audio.wav"))?);
        audio.write_all(&wav_header(&cfg, 0))?;
        Ok(Self {
            dir: dir.to_path_buf(),
            inputs: BufWriter::new(File::create(dir.join("inputs.jsonl"))?),
            owner: BufWriter::new(File::create(dir.join("owner.jsonl"))?),
            events: BufWriter::new(File::create(dir.join("events.jsonl"))?),
            frames: BufWriter::new(File::create(dir.join("frames.jsonl"))?),
            audio,
            audio_idx: BufWriter::new(File::create(dir.join("audio.jsonl"))?),
            cfg,
            last_input: None,
            last_owner: None,
            last_event_t: None,
            last_frame_t: None,
            n_frames: 0,
            next_frame_us: 0,
            steady: false,
            audio_samples: 0,
            lines: Lines::default(),
            max_bytes: None,
        })
    }

    /// Tetto in byte di frame e audio (il grosso della sessione): oltre, `push_frame` e `push_audio`
    /// falliscono senza scrivere, così il chiamante chiude la sessione invece di riempire il disco.
    pub fn with_max_bytes(mut self, max: u64) -> Self {
        self.max_bytes = Some(max);
        self
    }

    /// Cadenza che regge gli arrivi irregolari: senza, con la sorgente alla stessa frequenza della sessione ogni
    /// frame in anticipo di 1 ms si perde. Un frame può anticipare di un quarto di periodo; in media non si supera
    /// `fps`.
    pub fn with_steady_fps(mut self) -> Self {
        self.steady = true;
        self
    }

    /// Larghezza e altezza che `push_frame` si aspetta.
    pub fn frame_size(&self) -> (u32, u32) {
        (self.cfg.width, self.cfg.height)
    }

    fn check_room(&self, extra: u64) -> io::Result<()> {
        let Some(max) = self.max_bytes else { return Ok(()) };
        let used = self.n_frames * (self.cfg.width * self.cfg.height * 3) as u64 + self.audio_samples * 2;
        if used + extra > max {
            return Err(io::Error::new(io::ErrorKind::StorageFull, format!("tetto di disco della sessione raggiunto ({max} byte)")));
        }
        Ok(())
    }

    /// Scrive solo se lo stato cambia; `t_ms` deve essere non decrescente.
    pub fn push_input(&mut self, t_ms: u64, s: &PadState) -> io::Result<()> {
        if let Some((t, last)) = &self.last_input {
            if t_ms < *t {
                return Err(bad("input con tempo decrescente"));
            }
            if last == s {
                return Ok(());
            }
        }
        line(&mut self.inputs, &InputRec::new(t_ms, s))?;
        self.lines.inputs += 1;
        self.last_input = Some((t_ms, *s));
        Ok(())
    }

    /// Il pad del proprietario: come `push_input` (solo i cambi, tempo non decrescente), in `owner.jsonl`.
    pub fn push_owner(&mut self, t_ms: u64, s: &PadState) -> io::Result<()> {
        if let Some((t, last)) = &self.last_owner {
            if t_ms < *t {
                return Err(bad("input del proprietario con tempo decrescente"));
            }
            if last == s {
                return Ok(());
            }
        }
        line(&mut self.owner, &InputRec::new(t_ms, s))?;
        self.lines.owner += 1;
        self.last_owner = Some((t_ms, *s));
        Ok(())
    }

    /// Un evento del demone (già serializzato, es. `ludus_proto::event::Event`), in `events.jsonl`
    /// come `{"t_ms":…,"event":…}`; `t_ms` non decrescente.
    pub fn push_event(&mut self, t_ms: u64, ev: &serde_json::Value) -> io::Result<()> {
        if self.last_event_t.is_some_and(|t| t_ms < t) {
            return Err(bad("evento con tempo decrescente"));
        }
        line(&mut self.events, &EventRec { t_ms, event: ev.clone() })?;
        self.lines.events += 1;
        self.last_event_t = Some(t_ms);
        Ok(())
    }

    /// Campiona a `cfg.fps`: scarta i frame arrivati prima del periodo (vedi `with_steady_fps`). Ritorna se è stato
    /// scritto.
    pub fn push_frame(&mut self, t_ms: u64, w: u32, h: u32, rgb: &[u8]) -> io::Result<bool> {
        if (w, h) != (self.cfg.width, self.cfg.height) || rgb.len() != (w * h * 3) as usize {
            return Err(bad("frame di dimensione diversa dalla sessione (RGB 8 bit)"));
        }
        if self.last_frame_t.is_some_and(|last| t_ms < last) {
            return Err(bad("frame con tempo decrescente"));
        }
        let (now, fps) = (t_ms.saturating_mul(1000), u64::from(self.cfg.fps));
        let (period, slack) = if self.steady { (1_000_000 / fps, 250_000 / fps) } else { (1000 / fps * 1000, 0) };
        if now.saturating_add(slack) < self.next_frame_us {
            return Ok(false);
        }
        self.check_room(rgb.len() as u64)?;
        let file = format!("frames/{:06}.rgb", self.n_frames);
        not_a_link(&self.dir.join(&file))?;
        fs::write(self.dir.join(&file), rgb)?;
        line(&mut self.frames, &FrameRec { t_ms, file })?;
        self.lines.frames += 1;
        self.n_frames += 1;
        self.last_frame_t = Some(t_ms);
        self.next_frame_us = self.next_frame_us.saturating_add(period).max(now.saturating_add(period).saturating_sub(slack));
        Ok(true)
    }

    pub fn push_audio(&mut self, t_ms: u64, pcm: &[i16]) -> io::Result<()> {
        self.check_room(pcm.len() as u64 * 2)?;
        for s in pcm {
            self.audio.write_all(&s.to_le_bytes())?;
        }
        line(&mut self.audio_idx, &AudioRec { t_ms, offset: self.audio_samples, len: pcm.len() as u64 })?;
        self.lines.audio += 1;
        self.audio_samples += pcm.len() as u64;
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<()> {
        self.inputs.flush()?;
        self.owner.flush()?;
        self.events.flush()?;
        self.frames.flush()?;
        self.audio_idx.flush()?;
        self.audio.flush()?;
        let f = self.audio.get_mut();
        f.seek(SeekFrom::Start(0))?;
        f.write_all(&wav_header(&self.cfg, self.audio_samples * 2))?;
        f.sync_all()?;
        // Per ultimo: c'è solo se tutto il resto è arrivato su disco.
        let mut end = File::create(self.dir.join("end.json"))?;
        line(&mut end, &self.lines)?;
        end.sync_all()
    }
}

fn dir_size(dir: &Path) -> io::Result<u64> {
    let mut total = 0;
    for e in fs::read_dir(dir)? {
        let e = e?;
        let m = fs::symlink_metadata(e.path())?;
        total += if m.is_dir() { dir_size(&e.path())? } else { m.len() };
    }
    Ok(total)
}

/// Cancella le sessioni più vecchie (per data di `meta.json`) di `parent` finché il totale delle
/// sessioni sta entro `max_total` byte; ritorna le cartelle cancellate. Sono sessioni solo le
/// sottocartelle con un `meta.json` valido: tutto il resto non si misura e non si tocca. Se una
/// misura o una lettura fallisce non si cancella nulla (un errore non è «spazio libero»).
pub fn rotate(parent: &Path, max_total: u64) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(parent) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut sessions = Vec::new();
    for e in entries {
        let path = e?.path();
        if !fs::symlink_metadata(&path)?.is_dir() {
            continue;
        }
        let meta = path.join("meta.json");
        let bytes = match fs::read(&meta) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if serde_json::from_slice::<Config>(&bytes).is_err() {
            continue;
        }
        sessions.push((fs::metadata(&meta)?.modified()?, dir_size(&path)?, path));
    }
    sessions.sort();
    let mut total: u64 = sessions.iter().map(|s| s.1).sum();
    let mut removed = Vec::new();
    for (_, size, path) in sessions {
        if total <= max_total {
            break;
        }
        remove_session(&path, remove)?;
        total -= size;
        removed.push(path);
    }
    Ok(removed)
}

fn remove(p: &Path) -> io::Result<()> {
    if fs::symlink_metadata(p)?.is_dir() {
        fs::remove_dir_all(p)
    } else {
        fs::remove_file(p)
    }
}

/// Cancella una sessione con `meta.json` per ultimo: se ci si ferma a metà (errore, processo ucciso) la cartella resta
/// una sessione, che la rotazione seguente conta e finisce di togliere. Senza, i suoi GB non li vedrebbe più nessuno.
fn remove_session(dir: &Path, rm: impl Fn(&Path) -> io::Result<()>) -> io::Result<()> {
    let mut entries = fs::read_dir(dir)?.map(|e| e.map(|e| e.path())).collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(|p| p.file_name().is_some_and(|n| n == "meta.json"));
    for p in &entries {
        rm(p)?;
    }
    fs::remove_dir(dir)
}

fn wav_header(cfg: &Config, data_bytes: u64) -> [u8; 44] {
    let mut h = [0u8; 44];
    let block = cfg.channels as u32 * 2;
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&((36 + data_bytes) as u32).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&cfg.channels.to_le_bytes());
    h[24..28].copy_from_slice(&cfg.sample_rate.to_le_bytes());
    h[28..32].copy_from_slice(&cfg.sample_rate.saturating_mul(block).to_le_bytes());
    h[32..34].copy_from_slice(&(block as u16).to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&(data_bytes as u32).to_le_bytes());
    h
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Input { t_ms: u64, state: PadState },
    /// Stato del DualSense del proprietario.
    Owner { t_ms: u64, state: PadState },
    /// Evento di `ludusd` durante la registrazione.
    Daemon { t_ms: u64, event: serde_json::Value },
    Frame { t_ms: u64, width: u32, height: u32, rgb: Vec<u8> },
    /// `offset` è l'indice del primo campione interleaved nel file audio.
    Audio { t_ms: u64, offset: u64, samples: Vec<i16> },
}

impl Event {
    pub fn t_ms(&self) -> u64 {
        match self {
            Event::Input { t_ms, .. } | Event::Owner { t_ms, .. } | Event::Daemon { t_ms, .. } | Event::Frame { t_ms, .. } | Event::Audio { t_ms, .. } => *t_ms,
        }
    }
    // A parità di tempo: input, proprietario, eventi del demone, frame, audio.
    fn rank(&self) -> u8 {
        match self {
            Event::Input { .. } => 0,
            Event::Owner { .. } => 1,
            Event::Daemon { .. } => 2,
            Event::Frame { .. } => 3,
            Event::Audio { .. } => 4,
        }
    }
}

pub struct Replay {
    dir: PathBuf,
    pub meta: Config,
    /// Versione del formato della sessione (1 = senza `owner.jsonl` ed `events.jsonl`).
    pub version: u32,
    inputs: Vec<InputRec>,
    owner: Vec<InputRec>,
    daemon: Vec<EventRec>,
    frames: Vec<FrameRec>,
    audio_idx: Vec<AudioRec>,
    pcm: Vec<i16>,
}

/// Il percorso vero di `rel` nella sessione `root` (già canonica). Un collegamento o un `..` che porta fuori,
/// o un bersaglio che non è un file regolare (una pipe bloccherebbe la lettura), è un errore.
fn inside(root: &Path, rel: &str) -> io::Result<PathBuf> {
    let p = fs::canonicalize(root.join(rel))?;
    if !p.starts_with(root) || !fs::metadata(&p)?.is_file() {
        return Err(bad(format!("{rel}: non è un file della sessione")));
    }
    Ok(p)
}

/// I tempi dei pad (`inputs`, `owner`) devono essere non decrescenti, come li scrive `Recorder`: `state_at` ci fa una
/// ricerca binaria. Frame, eventi e audio no: `events()` li ordina per tempo e nessuno li cerca per bisezione, quindi
/// un tempo fuori posto lì non rompe nulla e non è un motivo per rifiutare la sessione.
fn ordered<T>(name: &str, v: Vec<T>, t: impl Fn(&T) -> u64) -> io::Result<Vec<T>> {
    if !v.is_sorted_by_key(t) {
        return Err(bad(format!("{name}: tempi decrescenti")));
    }
    Ok(v)
}

fn read_jsonl<T: for<'de> Deserialize<'de>>(root: &Path, name: &str) -> io::Result<Vec<T>> {
    let mut out = Vec::new();
    for l in BufReader::new(File::open(inside(root, name)?)?).lines() {
        let l = l?;
        if !l.trim().is_empty() {
            out.push(serde_json::from_str(&l).map_err(|e| bad(format!("{name}: {e}")))?);
        }
    }
    Ok(out)
}

/// Come `read_jsonl`, ma un file assente è vuoto (sessioni di versione 1); ogni altro errore resta.
/// Un collegamento pendente non è un file assente.
fn read_jsonl_opt<T: for<'de> Deserialize<'de>>(root: &Path, name: &str) -> io::Result<Vec<T>> {
    match fs::symlink_metadata(root.join(name)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        _ => read_jsonl(root, name),
    }
}

impl Replay {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let root = fs::canonicalize(dir)?;
        let MetaIn { version, declares_end, cfg: meta } = serde_json::from_slice(&fs::read(inside(&root, "meta.json")?)?)
            .map_err(|e| bad(format!("meta.json: {e}")))?;
        if meta.fps == 0 || meta.channels == 0 || meta.sample_rate == 0 {
            return Err(bad("meta.json: fps, channels e sample_rate devono essere > 0"));
        }
        let mut wav = Vec::new();
        File::open(inside(&root, "audio.wav")?)?.read_to_end(&mut wav)?;
        if wav.len() < 44 {
            return Err(bad("audio.wav non valido"));
        }
        let declared = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
        let data = &wav[44..];
        if declared != data.len() || data.len() % 2 != 0 {
            return Err(bad("audio.wav troncato: sessione non chiusa con finish()"));
        }
        // Tutto il resto dell'header (formato, canali, frequenza) deve essere quello che `finish` scrive per `meta`.
        if wav[..44] != wav_header(&meta, declared as u64) {
            return Err(bad("audio.wav: header non valido o diverso da meta.json"));
        }
        let pcm: Vec<i16> = data.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
        let inputs = read_jsonl(&root, "inputs.jsonl")?;
        let owner = read_jsonl_opt(&root, "owner.jsonl")?;
        let daemon = read_jsonl_opt(&root, "events.jsonl")?;
        let frames: Vec<FrameRec> = read_jsonl(&root, "frames.jsonl")?;
        let audio_idx = read_jsonl(&root, "audio.jsonl")?;
        // Un percorso assoluto o con `..` farebbe leggere come frame un file qualsiasi fuori dalla sessione.
        if let Some(f) = frames.iter().find(|f| !Path::new(&f.file).components().all(|c| matches!(c, Component::Normal(_)))) {
            return Err(bad(format!("frames.jsonl: «{}» esce dalla sessione", f.file)));
        }
        if declares_end {
            let end = inside(&root, "end.json").and_then(fs::read).map_err(|e| match e.kind() {
                io::ErrorKind::NotFound => bad("end.json assente: sessione non chiusa con finish()"),
                _ => e,
            })?;
            let want: Lines = serde_json::from_slice(&end).map_err(|e| bad(format!("end.json: {e}")))?;
            let got = Lines {
                inputs: inputs.len() as u64,
                owner: owner.len() as u64,
                events: daemon.len() as u64,
                frames: frames.len() as u64,
                audio: audio_idx.len() as u64,
            };
            if got != want {
                return Err(bad(format!("sessione incompleta o modificata: righe {got:?}, dichiarate {want:?}")));
            }
        }
        Ok(Self {
            version,
            inputs: ordered("inputs.jsonl", inputs, |r: &InputRec| r.t_ms)?,
            owner: ordered("owner.jsonl", owner, |r: &InputRec| r.t_ms)?,
            daemon,
            frames,
            audio_idx,
            pcm,
            meta,
            dir: root,
        })
    }

    /// Ultimo stato del pad con `t <= t_ms`; `None` prima del primo input.
    pub fn state_at(&self, t_ms: u64) -> Option<PadState> {
        let i = self.inputs.partition_point(|r| r.t_ms <= t_ms);
        i.checked_sub(1).map(|i| self.inputs[i].state())
    }

    /// Ultimo stato del pad del proprietario con `t <= t_ms`; `None` prima del primo o se non registrato.
    pub fn owner_state_at(&self, t_ms: u64) -> Option<PadState> {
        let i = self.owner.partition_point(|r| r.t_ms <= t_ms);
        i.checked_sub(1).map(|i| self.owner[i].state())
    }

    /// Indice del campione audio (per canale) corrispondente a `t_ms`, rispetto al primo blocco.
    pub fn audio_sample_at(&self, t_ms: u64) -> Option<u64> {
        let t0 = self.audio_idx.first()?.t_ms;
        Some(t_ms.saturating_sub(t0).saturating_mul(self.meta.sample_rate as u64) / 1000)
    }

    /// Campione audio (per canale) scritto all'istante `t_ms` secondo `audio.jsonl`: a differenza di `audio_sample_at`
    /// regge i buchi dello stream. `None` prima del primo blocco.
    pub fn audio_written_at(&self, t_ms: u64) -> Option<u64> {
        let i = self.audio_idx.partition_point(|a| a.t_ms <= t_ms).checked_sub(1)?;
        let a = &self.audio_idx[i];
        let c = self.meta.channels as u64;
        let into = (t_ms - a.t_ms).saturating_mul(self.meta.sample_rate as u64) / 1000;
        Some((a.offset / c).saturating_add(into.min(a.len / c)))
    }

    /// Stati del pad del proprietario, in ordine di tempo (senza leggere i frame, come farebbe `events`).
    pub fn owner_states(&self) -> impl Iterator<Item = (u64, PadState)> + '_ {
        self.owner.iter().map(|r| (r.t_ms, r.state()))
    }

    /// Eventi di `ludusd`, in ordine di tempo (senza leggere i frame, come farebbe `events`).
    pub fn daemon_events(&self) -> impl Iterator<Item = (u64, &serde_json::Value)> + '_ {
        self.daemon.iter().map(|r| (r.t_ms, &r.event))
    }

    /// Istante (ms della sessione) del primo campione audio; `None` senza audio.
    pub fn audio_start_ms(&self) -> Option<u64> {
        self.audio_idx.first().map(|a| a.t_ms)
    }

    /// I campioni audio (tutti i canali interleaved) da `offset` per `len` frame audio.
    pub fn audio_slice(&self, sample: u64, len: u64) -> &[i16] {
        let c = self.meta.channels as u64;
        let at = |frame: u64| usize::try_from(frame.saturating_mul(c)).map_or(self.pcm.len(), |i| i.min(self.pcm.len()));
        let (a, b) = (at(sample), at(sample.saturating_add(len)));
        &self.pcm[a..b]
    }

    pub fn events(&self) -> impl Iterator<Item = io::Result<Event>> + '_ {
        let mut keys: Vec<(u64, u8, usize)> = Vec::new();
        keys.extend(self.inputs.iter().enumerate().map(|(i, r)| (r.t_ms, 0, i)));
        keys.extend(self.owner.iter().enumerate().map(|(i, r)| (r.t_ms, 1, i)));
        keys.extend(self.daemon.iter().enumerate().map(|(i, r)| (r.t_ms, 2, i)));
        keys.extend(self.frames.iter().enumerate().map(|(i, r)| (r.t_ms, 3, i)));
        keys.extend(self.audio_idx.iter().enumerate().map(|(i, r)| (r.t_ms, 4, i)));
        keys.sort();
        keys.into_iter().map(move |(_, kind, i)| self.event(kind, i))
    }

    fn event(&self, kind: u8, i: usize) -> io::Result<Event> {
        let ev = match kind {
            0 => Event::Input { t_ms: self.inputs[i].t_ms, state: self.inputs[i].state() },
            1 => Event::Owner { t_ms: self.owner[i].t_ms, state: self.owner[i].state() },
            2 => Event::Daemon { t_ms: self.daemon[i].t_ms, event: self.daemon[i].event.clone() },
            3 => {
                let f = &self.frames[i];
                let rgb = fs::read(inside(&self.dir, &f.file)?)?;
                // Chi legge il frame lo indicizza con `width` e `height`: un file di altra misura è un errore qui.
                let want = (self.meta.width as u64 * self.meta.height as u64).checked_mul(3);
                if want != Some(rgb.len() as u64) {
                    return Err(bad(format!("{}: {} byte, non un frame {}x{} RGB", f.file, rgb.len(), self.meta.width, self.meta.height)));
                }
                Event::Frame { t_ms: f.t_ms, width: self.meta.width, height: self.meta.height, rgb }
            }
            _ => {
                let a = &self.audio_idx[i];
                let samples = a.offset.checked_add(a.len).and_then(|end| self.pcm.get(a.offset.try_into().ok()?..end.try_into().ok()?));
                let samples = samples.ok_or_else(|| {
                    bad(format!("audio.jsonl: blocco {i} (offset {}, len {}) oltre i {} campioni di audio.wav", a.offset, a.len, self.pcm.len()))
                })?;
                let samples = samples.to_vec();
                Event::Audio { t_ms: a.t_ms, offset: a.offset, samples }
            }
        };
        debug_assert_eq!(ev.rank(), kind);
        Ok(ev)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: u64 = 8;
    const RATE: u32 = 8000;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("ludus-rec-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn pad(n: u16) -> PadState {
        PadState { buttons: n, lx: n as i16 * 100, ..Default::default() }
    }

    #[test]
    fn steady_fps_keeps_every_frame_of_a_jittery_source_and_caps_a_faster_one() {
        // Frame scritti in 10 s da una sorgente a `source` fps con arrivi a ±2 ms, in una sessione a 30 fps.
        let kept = |name: &str, source: u64, steady: bool| {
            let dir = tmp().join(name);
            let cfg = Config { clock: "x".into(), start_ms: 0, width: 2, height: 2, fps: 30, sample_rate: RATE, channels: 1 };
            let r = Recorder::start(&dir, cfg).unwrap();
            let mut r = if steady { r.with_steady_fps() } else { r };
            let n = (0..source * 10).filter(|i| r.push_frame(1000 + i * 1000 / source + [0, 2, 1, 0, 2][*i as usize % 5], 2, 2, &[0; 12]).unwrap()).count();
            r.finish().unwrap();
            fs::remove_dir_all(dir).unwrap();
            n
        };
        assert_eq!(kept("uguale", 30, true), 300);
        assert!(kept("senza", 30, false) < 300, "la regola predefinita non cambia");
        let fast = kept("doppia", 60, true);
        assert!((290..=301).contains(&fast), "{fast}");
    }

    #[test]
    fn audio_written_at_regge_un_buco_dello_stream() {
        let dir = tmp();
        let cfg = Config { clock: "test".into(), start_ms: 1000, width: 2, height: 2, fps: 10, sample_rate: RATE, channels: 2 };
        let mut r = Recorder::start(&dir, cfg).unwrap();
        // 100 ms per blocco, due secondi persi fra il primo e il secondo
        r.push_audio(1000, &[0; 1600]).unwrap();
        r.push_audio(3100, &[0; 1600]).unwrap();
        r.push_owner(1200, &pad(1)).unwrap();
        r.push_event(1300, &serde_json::json!({"ev": "x"})).unwrap();
        r.finish().unwrap();
        let p = Replay::open(&dir).unwrap();
        assert_eq!([999, 1050, 2000, 3150].map(|t| p.audio_written_at(t)), [None, Some(400), Some(800), Some(1200)]);
        assert_eq!(p.owner_states().collect::<Vec<_>>(), [(1200, pad(1))]);
        assert_eq!(p.daemon_events().map(|e| e.0).collect::<Vec<_>>(), [1300]);
        let _ = fs::remove_dir_all(&dir);
    }

    // Il numero del frame sta nei pixel; l'input al tempo t porta lo stesso numero di 100 ms.
    #[test]
    fn sessione_sintetica_si_riapre_sincronizzata() {
        let dir = tmp();
        let cfg = Config { clock: "ludusd-monotonic-ms".into(), start_ms: 5000, width: 32, height: 18, fps: 10, sample_rate: RATE, channels: 1 };
        let mut r = Recorder::start(&dir, cfg).unwrap();
        let mut kept = 0;
        for t in (0..1000u64).step_by(4) {
            // input: cambia ogni 100 ms
            r.push_input(5000 + t, &pad((t / 100) as u16 + 1)).unwrap();
            // frame a 50 fps in ingresso, campionati a 10
            let n = (t / 100) as u8;
            if r.push_frame(5000 + t, 32, 18, &vec![n; 32 * 18 * 3]).unwrap() {
                kept += 1;
            }
            // audio: blocchi da 4 ms (32 campioni), seno a 440 Hz
            let base = t * RATE as u64 / 1000;
            let pcm: Vec<i16> = (0..32).map(|i| (((base + i) as f64 * 440.0 * std::f64::consts::TAU / RATE as f64).sin() * 10000.0) as i16).collect();
            r.push_audio(5000 + t, &pcm).unwrap();
        }
        r.finish().unwrap();
        assert_eq!(kept, 10);

        let rp = Replay::open(&dir).unwrap();
        assert_eq!(rp.meta.width, 32);
        let ev: Vec<Event> = rp.events().collect::<Result<_, _>>().unwrap();
        assert!(ev.windows(2).all(|w| w[0].t_ms() <= w[1].t_ms()));

        let mut frames = 0;
        let mut audio_total = 0;
        for e in &ev {
            match e {
                Event::Frame { t_ms, rgb, .. } => {
                    frames += 1;
                    let n = rgb[0] as u64;
                    assert!(rgb.iter().all(|&p| p as u64 == n));
                    let st = rp.state_at(*t_ms).unwrap();
                    assert_eq!(st.buttons as u64, n + 1, "pad al frame {n}");
                    // la posizione audio è quella del tempo del frame, entro un tick
                    let pos = rp.audio_sample_at(*t_ms).unwrap();
                    let expect = (t_ms - 5000) * RATE as u64 / 1000;
                    assert!(pos.abs_diff(expect) <= TICK * RATE as u64 / 1000);
                    let s = rp.audio_slice(pos, 1)[0];
                    let want = ((pos as f64) * 440.0 * std::f64::consts::TAU / RATE as f64).sin() * 10000.0;
                    assert!((s as f64 - want).abs() <= 1.0);
                }
                Event::Audio { samples, .. } => audio_total += samples.len(),
                _ => {}
            }
        }
        assert_eq!(frames, 10);
        assert_eq!(audio_total, 250 * 32);
        assert_eq!(rp.state_at(4999), None);
        assert_eq!(rp.state_at(5000).unwrap().buttons, 1);
        assert_eq!(rp.state_at(5999).unwrap().buttons, 10);
        let _ = fs::remove_dir_all(&dir);
    }

    fn finta_sessione(parent: &Path, name: &str, bytes: usize, age_s: u64) -> PathBuf {
        let dir = parent.join(name);
        let cfg = Config { clock: "x".into(), start_ms: 0, width: 2, height: 2, fps: 10, sample_rate: RATE, channels: 1 };
        fs::create_dir_all(dir.join("frames")).unwrap();
        fs::write(dir.join("meta.json"), serde_json::to_vec(&cfg).unwrap()).unwrap();
        fs::write(dir.join("frames/000000.rgb"), vec![0u8; bytes]).unwrap();
        let t = std::time::SystemTime::now() - std::time::Duration::from_secs(age_s);
        fs::File::options().write(true).open(dir.join("meta.json")).unwrap().set_modified(t).unwrap();
        dir
    }

    fn tmp_parent(tag: &str) -> PathBuf {
        let p = tmp().with_extension(tag);
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn rotazione_cancella_le_piu_vecchie_fino_al_tetto() {
        let parent = tmp_parent("rot");
        let vecchia = finta_sessione(&parent, "a", 1000, 300);
        let media = finta_sessione(&parent, "b", 1000, 200);
        let nuova = finta_sessione(&parent, "c", 1000, 100);
        let removed = rotate(&parent, 2500).unwrap();
        assert_eq!(removed, vec![vecchia.clone()]);
        assert!(!vecchia.exists() && media.exists() && nuova.exists());
        assert!(rotate(&parent, 2500).unwrap().is_empty());
        let _ = fs::remove_dir_all(&parent);
    }

    #[test]
    fn rotazione_lascia_stare_cio_che_non_e_una_sessione() {
        let parent = tmp_parent("rotaltro");
        let estranea = parent.join("documenti");
        fs::create_dir_all(&estranea).unwrap();
        fs::write(estranea.join("grosso.bin"), vec![0u8; 5000]).unwrap();
        let rotta = parent.join("rotta");
        fs::create_dir_all(&rotta).unwrap();
        fs::write(rotta.join("meta.json"), b"non json").unwrap();
        fs::write(parent.join("file.txt"), vec![0u8; 5000]).unwrap();
        let sessione = finta_sessione(&parent, "s", 1000, 10);
        assert_eq!(rotate(&parent, 0).unwrap(), vec![sessione]);
        assert!(estranea.join("grosso.bin").exists() && rotta.exists() && parent.join("file.txt").exists());
        let _ = fs::remove_dir_all(&parent);
    }

    #[cfg(unix)]
    #[test]
    fn rotazione_con_errore_di_lettura_non_cancella_nulla() {
        use std::os::unix::fs::PermissionsExt;
        let parent = tmp_parent("roterr");
        let vecchia = finta_sessione(&parent, "a", 1000, 300);
        let illeggibile = finta_sessione(&parent, "b", 1000, 100);
        fs::set_permissions(illeggibile.join("frames"), fs::Permissions::from_mode(0o000)).unwrap();
        // Prima di ruotare: con i permessi ignorati `rotate` cancella la cartella e il ripristino qui sotto fallisce.
        if fs::read_dir(illeggibile.join("frames")).is_ok() {
            // permessi ignorati (root): il caso non si può provocare
            let _ = fs::remove_dir_all(&parent);
            return;
        }
        let res = rotate(&parent, 0);
        fs::set_permissions(illeggibile.join("frames"), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(res.is_err());
        assert!(vecchia.exists() && illeggibile.exists());
        let _ = fs::remove_dir_all(&parent);
    }

    #[test]
    fn cancellazione_interrotta_lascia_una_sessione_da_ritentare() {
        let parent = tmp_parent("rotmeta");
        let sessione = finta_sessione(&parent, "a", 1000, 300);
        // Molti nomi: `read_dir` dà un ordine qualunque e la cancellazione può fermarsi su ognuno.
        let nomi: Vec<String> = (0..20).map(|i| format!("{i}.jsonl")).chain(["frames".into()]).collect();
        for bloccato in &nomi {
            fs::create_dir_all(sessione.join("frames")).unwrap();
            nomi[..20].iter().for_each(|n| fs::write(sessione.join(n), b"x").unwrap());
            let rm = |p: &Path| if p.ends_with(bloccato) { Err(io::Error::other("occupato")) } else { remove(p) };
            assert!(remove_session(&sessione, rm).is_err());
            assert!(sessione.join("meta.json").exists(), "{bloccato}: la cartella non conta più come sessione");
        }
        assert_eq!(rotate(&parent, 0).unwrap(), vec![sessione.clone()]);
        assert!(!sessione.exists());
        let _ = fs::remove_dir_all(&parent);
    }

    #[test]
    fn tetto_della_sessione_ferma_frame_e_audio() {
        let dir = tmp().with_extension("tetto");
        let cfg = Config { clock: "x".into(), start_ms: 0, width: 2, height: 2, fps: 10, sample_rate: RATE, channels: 1 };
        let mut r = Recorder::start(&dir, cfg).unwrap().with_max_bytes(12 + 8);
        assert!(r.push_frame(0, 2, 2, &[0; 12]).unwrap());
        r.push_audio(0, &[1, 2, 3, 4]).unwrap();
        assert_eq!(r.push_audio(1, &[1]).unwrap_err().kind(), io::ErrorKind::StorageFull);
        assert_eq!(r.push_frame(200, 2, 2, &[0; 12]).unwrap_err().kind(), io::ErrorKind::StorageFull);
        r.finish().unwrap();
        assert!(Replay::open(&dir).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    fn cfg2() -> Config {
        Config { clock: "x".into(), start_ms: 0, width: 2, height: 2, fps: 10, sample_rate: RATE, channels: 1 }
    }

    #[test]
    fn proprietario_ed_eventi_si_rileggono_in_ordine() {
        let dir = tmp().with_extension("owner");
        let mut r = Recorder::start(&dir, cfg2()).unwrap();
        r.push_audio(10, &[1, 2]).unwrap();
        r.push_event(20, &serde_json::json!({"kind": "b"})).unwrap();
        r.push_owner(10, &pad(1)).unwrap();
        r.push_owner(15, &pad(1)).unwrap(); // invariato: non scritto
        r.push_owner(20, &pad(2)).unwrap();
        r.push_owner(5, &pad(1)).unwrap_err();
        r.push_input(20, &pad(7)).unwrap();
        r.push_event(5, &serde_json::json!({})).unwrap_err();
        r.finish().unwrap();
        let rp = Replay::open(&dir).unwrap();
        assert_eq!(rp.version, 2);
        assert_eq!(rp.owner_state_at(9), None);
        assert_eq!(rp.owner_state_at(19).unwrap().buttons, 1);
        assert_eq!(rp.owner_state_at(20).unwrap().buttons, 2);
        let ev: Vec<Event> = rp.events().collect::<Result<_, _>>().unwrap();
        assert!(ev.windows(2).all(|w| w[0].t_ms() <= w[1].t_ms()));
        let kinds: Vec<String> = ev
            .iter()
            .map(|e| match e {
                Event::Input { .. } => "input".into(),
                Event::Owner { state, .. } => format!("owner{}", state.buttons),
                Event::Daemon { event, .. } => event["kind"].as_str().unwrap().into(),
                Event::Audio { .. } => "audio".into(),
                Event::Frame { .. } => "frame".into(),
            })
            .collect();
        // a parità di tempo: input, proprietario, demone
        assert_eq!(kinds, ["owner1", "audio", "input", "owner2", "b"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sessione_v1_senza_owner_si_apre_ma_file_illeggibile_no() {
        let dir = tmp().with_extension("v1");
        let mut r = Recorder::start(&dir, cfg2()).unwrap();
        r.push_input(0, &pad(1)).unwrap();
        r.finish().unwrap();
        let cfg = fs::read(dir.join("meta.json")).unwrap();
        assert!(String::from_utf8_lossy(&cfg).contains("\"version\": 2"));
        fs::write(dir.join("meta.json"), serde_json::to_vec(&cfg2()).unwrap()).unwrap();
        fs::remove_file(dir.join("owner.jsonl")).unwrap();
        fs::remove_file(dir.join("events.jsonl")).unwrap();
        let rp = Replay::open(&dir).unwrap();
        assert_eq!(rp.version, 1);
        assert_eq!(rp.owner_state_at(100), None);
        assert_eq!(rp.events().count(), 1);
        fs::write(dir.join("owner.jsonl"), b"non json\n").unwrap();
        assert!(Replay::open(&dir).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn indice_audio_oltre_il_wav_e_un_errore() {
        let dir = tmp().with_extension("indice");
        let mut r = Recorder::start(&dir, cfg2()).unwrap();
        r.push_audio(0, &[1, 2, 3]).unwrap();
        r.finish().unwrap();
        for (offset, len) in [(0, 4), (4, 0), (u64::MAX, 1)] {
            fs::write(dir.join("audio.jsonl"), format!("{{\"t_ms\":0,\"offset\":{offset},\"len\":{len}}}\n")).unwrap();
            let rp = Replay::open(&dir).unwrap();
            let e = rp.events().next().unwrap().unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::InvalidData, "{e}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sessione_non_chiusa_e_rifiutata() {
        let dir = tmp().with_extension("aperta");
        let cfg = Config { clock: "x".into(), start_ms: 0, width: 2, height: 2, fps: 10, sample_rate: RATE, channels: 1 };
        let mut r = Recorder::start(&dir, cfg).unwrap();
        r.push_audio(0, &[1, 2, 3]).unwrap();
        drop(r);
        assert!(Replay::open(&dir).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Una sessione chiusa bene, poi guastata da `rompi`.
    fn guasta(tag: &str, rompi: impl FnOnce(&Path)) -> (PathBuf, io::Result<Replay>) {
        let dir = tmp().with_extension(tag);
        let _ = fs::remove_dir_all(&dir);
        let mut r = Recorder::start(&dir, cfg2()).unwrap();
        r.push_input(0, &pad(1)).unwrap();
        r.push_frame(0, 2, 2, &[0; 12]).unwrap();
        r.push_audio(0, &[1, 2, 3, 4]).unwrap();
        r.finish().unwrap();
        rompi(&dir);
        let rp = Replay::open(&dir);
        (dir, rp)
    }

    fn errore_di_dati(tag: &str, rompi: impl FnOnce(&Path)) {
        let (dir, rp) = guasta(tag, rompi);
        assert_eq!(rp.err().map(|e| e.kind()), Some(io::ErrorKind::InvalidData), "{tag}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn jsonl_troncato_e_un_errore() {
        for name in ["inputs.jsonl", "owner.jsonl", "events.jsonl", "frames.jsonl", "audio.jsonl"] {
            errore_di_dati(name, |d| fs::write(d.join(name), b"{\"t_ms\":0,\"off").unwrap());
        }
    }

    #[test]
    fn header_wav_falso_e_un_errore() {
        // RIFF, WAVE, formato, canali, frequenza, bit, "data", lunghezza
        for at in [0, 8, 20, 22, 24, 34, 36, 40] {
            errore_di_dati(&format!("wav{at}"), |d| {
                let mut b = fs::read(d.join("audio.wav")).unwrap();
                b[at] ^= 0xff;
                fs::write(d.join("audio.wav"), b).unwrap();
            });
        }
        errore_di_dati("wavcorto", |d| fs::write(d.join("audio.wav"), b"RIFF").unwrap());
    }

    #[test]
    fn meta_senza_canali_o_frequenza_e_un_errore() {
        // l'ultimo: una frequenza che fa traboccare il calcolo dei byte al secondo
        for caso in 0..4 {
            errore_di_dati(&format!("meta{caso}"), |d| {
                let mut c = cfg2();
                match caso {
                    0 => c.channels = 0,
                    1 => c.sample_rate = 0,
                    2 => c.fps = 0,
                    _ => c.sample_rate = u32::MAX,
                }
                fs::write(d.join("meta.json"), serde_json::to_vec(&c).unwrap()).unwrap();
            });
        }
    }

    #[test]
    fn frame_di_altra_misura_e_un_errore() {
        let corto: fn(&Path) = |d| fs::write(d.join("frames/000000.rgb"), [0u8; 11]).unwrap();
        let meta_enorme: fn(&Path) = |d| {
            let c = Config { width: u32::MAX, height: u32::MAX, ..cfg2() };
            fs::write(d.join("meta.json"), serde_json::to_vec(&c).unwrap()).unwrap();
        };
        for (tag, rompi) in [("framecorto", corto), ("metaenorme", meta_enorme)] {
            let (dir, rp) = guasta(tag, rompi);
            let err = rp.unwrap().events().find_map(Result::err).map(|e| e.kind());
            assert_eq!(err, Some(io::ErrorKind::InvalidData), "{tag}");
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn frame_fuori_dalla_sessione_e_un_errore() {
        // Un file della misura giusta fuori dalla sessione: senza controllo si leggeva come un frame.
        let fuori = tmp().with_extension("fuori.rgb");
        fs::write(&fuori, [7u8; 12]).unwrap();
        let assoluto = fuori.to_str().unwrap().to_owned();
        let relativo = format!("../{}", fuori.file_name().unwrap().to_str().unwrap());
        for (tag, file) in [("assoluto", assoluto), ("punti", relativo), ("punti_dentro", "frames/../frames/000000.rgb".into())] {
            errore_di_dati(tag, |d| fs::write(d.join("frames.jsonl"), format!("{}\n", serde_json::json!({"t_ms": 0, "file": file}))).unwrap());
        }
        let _ = fs::remove_file(&fuori);
    }

    #[test]
    fn tempi_e_posizioni_enormi_non_vanno_in_panico() {
        let (dir, rp) = guasta("enormi", |_| {});
        let rp = rp.unwrap();
        assert!(rp.audio_sample_at(u64::MAX).is_some());
        assert!(rp.audio_slice(u64::MAX, u64::MAX).is_empty());
        assert_eq!(rp.audio_slice(1, u64::MAX), [2, 3, 4]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn jsonl_accorciato_a_fine_riga_e_un_errore() {
        for name in ["inputs.jsonl", "owner.jsonl", "events.jsonl", "frames.jsonl", "audio.jsonl"] {
            let dir = tmp().with_extension(format!("righe-{name}"));
            let _ = fs::remove_dir_all(&dir);
            let mut r = Recorder::start(&dir, cfg2()).unwrap();
            for t in [0, 100] {
                r.push_input(t, &pad(t as u16)).unwrap();
                r.push_owner(t, &pad(t as u16)).unwrap();
                r.push_event(t, &serde_json::json!({})).unwrap();
                r.push_frame(t, 2, 2, &[0; 12]).unwrap();
                r.push_audio(t, &[1, 2]).unwrap();
            }
            r.finish().unwrap();
            assert!(Replay::open(&dir).is_ok());
            let text = fs::read_to_string(dir.join(name)).unwrap();
            fs::write(dir.join(name), format!("{}\n", text.lines().next().unwrap())).unwrap();
            assert_eq!(Replay::open(&dir).err().map(|e| e.kind()), Some(io::ErrorKind::InvalidData), "{name}");
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn senza_marcatore_di_chiusura_e_un_errore_ma_le_sessioni_vecchie_si_aprono() {
        for (tag, rompi) in [("senzaend", None), ("endtronco", Some(b"{\"inputs\":1".as_slice()))] {
            errore_di_dati(tag, |d| match rompi {
                None => fs::remove_file(d.join("end.json")).unwrap(),
                Some(b) => fs::write(d.join("end.json"), b).unwrap(),
            });
        }
        let (dir, rp) = guasta("vecchia", |d| {
            fs::remove_file(d.join("end.json")).unwrap();
            fs::write(d.join("meta.json"), serde_json::to_vec(&cfg2()).unwrap()).unwrap();
        });
        assert_eq!(rp.unwrap().events().count(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn una_nuova_registrazione_toglie_il_marcatore_della_precedente() {
        let (dir, rp) = guasta("riuso", |_| {});
        rp.unwrap();
        drop(Recorder::start(&dir, cfg2()).unwrap());
        assert!(!dir.join("end.json").exists());
        assert!(Replay::open(&dir).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Sposta `name` fuori dalla sessione e lascia al suo posto un collegamento.
    #[cfg(unix)]
    fn porta_fuori(dir: &Path, name: &str) -> PathBuf {
        let fuori = dir.with_extension("fuori");
        let _ = fs::remove_dir_all(&fuori);
        let _ = fs::remove_file(&fuori);
        fs::rename(dir.join(name), &fuori).unwrap();
        std::os::unix::fs::symlink(&fuori, dir.join(name)).unwrap();
        fuori
    }

    #[cfg(unix)]
    #[test]
    fn un_file_fisso_che_porta_fuori_dalla_sessione_e_un_errore() {
        for name in ["meta.json", "audio.wav", "inputs.jsonl", "owner.jsonl", "events.jsonl", "frames.jsonl", "audio.jsonl", "end.json"] {
            let mut fuori = PathBuf::new();
            let (dir, rp) = guasta(&format!("link-{name}"), |d| fuori = porta_fuori(d, name));
            assert_eq!(rp.err().map(|e| e.kind()), Some(io::ErrorKind::InvalidData), "{name}");
            let _ = fs::remove_file(&fuori);
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[cfg(unix)]
    #[test]
    fn un_frame_che_porta_fuori_dalla_sessione_e_un_errore() {
        // il file, la cartella `frames`, e i percorsi scritti in `frames.jsonl`
        for caso in ["file", "cartella", "puntini", "assoluto"] {
            let mut fuori = PathBuf::new();
            let (dir, rp) = guasta(&format!("frame-{caso}"), |d| match caso {
                "file" => fuori = porta_fuori(d, "frames/000000.rgb"),
                "cartella" => fuori = porta_fuori(d, "frames"),
                _ => {
                    fuori = d.with_extension("fuori");
                    fs::write(&fuori, [0u8; 12]).unwrap();
                    let file = if caso == "assoluto" { fuori.clone() } else { Path::new("..").join(fuori.file_name().unwrap()) };
                    fs::write(d.join("frames.jsonl"), format!("{}\n", serde_json::json!({"t_ms": 0, "file": file}))).unwrap();
                }
            });
            // un percorso che esce dalla sessione è rifiutato già all'apertura, un collegamento alla lettura del frame
            let err = match rp {
                Err(e) => Some(e.kind()),
                Ok(r) => r.events().find_map(Result::err).map(|e| e.kind()),
            };
            assert_eq!(err, Some(io::ErrorKind::InvalidData), "{caso}");
            let _ = fs::remove_file(&fuori);
            let _ = fs::remove_dir_all(&fuori);
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[cfg(unix)]
    #[test]
    fn la_sessione_aperta_tramite_un_collegamento_resta_leggibile() {
        let (dir, rp) = guasta("vera", |_| {});
        rp.unwrap();
        let link = dir.with_extension("scorciatoia");
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        let rp = Replay::open(&link).unwrap();
        assert_eq!(rp.events().collect::<Result<Vec<_>, _>>().unwrap().len(), 3);
        let _ = fs::remove_file(&link);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tempi_decrescenti_sono_un_errore() {
        for name in ["inputs.jsonl", "owner.jsonl"] {
            errore_di_dati(&format!("ordine-{name}"), |d| {
                let riga = |t: u64| format!("{{\"t_ms\":{t},\"buttons\":0,\"lx\":0,\"ly\":0,\"rx\":0,\"ry\":0,\"l2\":0,\"r2\":0}}\n");
                fs::write(d.join(name), riga(9) + &riga(1)).unwrap();
                fs::write(d.join("meta.json"), serde_json::to_vec(&cfg2()).unwrap()).unwrap();
            });
        }
    }

    #[test]
    fn frame_ed_eventi_fuori_ordine_si_leggono_in_ordine_di_tempo() {
        // Nessuno li cerca per bisezione: `events()` li ordina, quindi un tempo fuori posto non è un errore.
        let dir = tmp().with_extension("fuori-ordine");
        let mut r = Recorder::start(&dir, cfg2()).unwrap();
        r.push_frame(0, 2, 2, &[0; 12]).unwrap();
        r.finish().unwrap();
        let frame = |t: u64| format!("{{\"t_ms\":{t},\"file\":\"frames/000000.rgb\"}}\n");
        let evento = |t: u64| format!("{{\"t_ms\":{t},\"event\":\"x\"}}\n");
        fs::write(dir.join("frames.jsonl"), frame(u64::MAX) + &frame(1)).unwrap();
        fs::write(dir.join("events.jsonl"), evento(9) + &evento(1)).unwrap();
        fs::write(dir.join("end.json"), br#"{"inputs":0,"owner":0,"events":2,"frames":2,"audio":0}"#).unwrap();
        let rp = Replay::open(&dir).unwrap();
        let tempi: Vec<u64> = rp.events().map(|e| e.unwrap().t_ms()).collect();
        assert_eq!(tempi, [1, 1, 9, u64::MAX]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn la_registrazione_non_scrive_attraverso_un_collegamento() {
        for name in ["meta.json", "inputs.jsonl", "owner.jsonl", "events.jsonl", "frames", "frames.jsonl", "audio.wav", "audio.jsonl", "end.json"] {
            let dir = tmp().with_extension(format!("scrive-{name}"));
            let fuori = dir.with_extension("altrui");
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            fs::write(&fuori, b"altrui").unwrap();
            std::os::unix::fs::symlink(&fuori, dir.join(name)).unwrap();
            assert!(Recorder::start(&dir, cfg2()).is_err(), "{name}");
            assert_eq!(fs::read(&fuori).unwrap(), b"altrui", "{name}");
            let _ = fs::remove_file(&fuori);
            let _ = fs::remove_dir_all(&dir);
        }
        // il file di un frame, che nasce dopo l'avvio
        let dir = tmp().with_extension("scrive-frame");
        let fuori = dir.with_extension("altrui");
        let _ = fs::remove_dir_all(&dir);
        let mut r = Recorder::start(&dir, cfg2()).unwrap();
        fs::write(&fuori, b"altrui").unwrap();
        std::os::unix::fs::symlink(&fuori, dir.join("frames/000000.rgb")).unwrap();
        assert!(r.push_frame(0, 2, 2, &[0; 12]).is_err());
        assert_eq!(fs::read(&fuori).unwrap(), b"altrui");
        let _ = fs::remove_file(&fuori);
        let _ = fs::remove_dir_all(&dir);
    }
}
