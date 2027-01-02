//! Anello in memoria degli ultimi secondi di stream e ritagli su disco attorno a un fatto (un tasto, una schivata
//! riuscita): handoff/traccia-d/IMPARA.md, voce I1. Spento senza configurazione.
//!
//! Chi consegna le immagini è il filo dei riflessi: lascia un riferimento in una coda corta e non aspetta mai. Un filo
//! riduce e tiene l'anello, un altro comprime e scrive; tutti e due a priorità minima, e a coda piena si perde il dato.
//! Con `listen` il primo filo ascolta anche (`crate::listen`), e allora gli servono tutte le immagini e l'audio.

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::Arc;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;
use ludus_proto::lan::Button;
use ludus_sense::source::Frame;
use serde::{Deserialize, Serialize};

use crate::learned::{self, Current, Learned};
use crate::listen::{self, Ear, ListenConfig, Note};

pub(crate) const WIDTH: u32 = 640;
pub(crate) const HEIGHT: u32 = 360;
/// 20 immagini al secondo, contate sul tempo.
const EVERY_MS: u64 = 50;
/// Quanto indietro arriva l'anello, e quanto è lungo al più un ritaglio.
const KEEP_MS: u64 = 4000;
const BEFORE_MS: u64 = 2200;
const AFTER_MS: u64 = 800;
/// Immagini in attesa del filo dell'anello: una intera pesa 3,7 MB.
const QUEUE: usize = 4;
/// Tutto ciò che aspetta quel filo: con un blocco audio ogni 10 ms sono circa 3 s, 0,6 MB.
const WAITING: usize = 300;
const QUALITY: u8 = 85;
const MARK: &str = ".ludus-clips";

/// `~/.config/ludus/clips.json` (o `LUDUS_CLIPS`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipConfig {
    /// Cartella di passaggio, solo nostra: la svuota il servizio che impara.
    pub dir: PathBuf,
    /// Tasti, del proprietario o del demone, attorno a cui si tiene un ritaglio.
    #[serde(default)]
    pub buttons: Vec<Button>,
    /// Regole il cui scatto, anche in ombra, vale un ritaglio (es. il suono della schivata perfetta).
    #[serde(default)]
    pub rules: Vec<String>,
    /// Segnali cercati mentre si gioca, anche ad assistenza spenta. Un `rules` di sopra vale anche per queste regole.
    pub listen: Option<ListenConfig>,
    #[serde(default = "default_cap")]
    pub cap_bytes: u64,
    /// Sotto questo spazio libero non si scrive.
    #[serde(default = "default_keep_free")]
    pub keep_free_bytes: u64,
}

fn default_cap() -> u64 {
    500_000_000
}

fn default_keep_free() -> u64 {
    8_000_000_000
}

/// `Ok(None)` se il file non c'è: la raccolta resta spenta.
pub fn load(path: &Path) -> Result<Option<ClipConfig>, String> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map(Some).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

#[derive(Clone)]
struct Still {
    t_ms: u64,
    rgb: Arc<[u8]>,
}

/// Immagini di fila e i fatti che le hanno fatte tenere.
pub struct Clip {
    stills: Vec<Still>,
    why: Vec<(u64, String)>,
    /// Ora di calendario dello zero dell'orologio del demone.
    epoch_ms: u64,
    lost: u64,
}

/// Le immagini di un ritaglio chiuso e i suoi fatti.
type Closed = (Vec<Still>, Vec<(u64, String)>);

struct Open {
    from: u64,
    until: u64,
    why: Vec<(u64, String)>,
}

/// L'anello e il ritaglio in corso. Fatti vicini finiscono nello stesso ritaglio; due ritagli di fila non ripetono immagini.
#[derive(Default)]
struct Ring {
    stills: VecDeque<Still>,
    open: Option<Open>,
    /// Da qui in poi le immagini non sono ancora state scritte.
    fresh: u64,
}

impl Ring {
    fn mark(&mut self, t_ms: u64, why: String) {
        let until = t_ms + AFTER_MS;
        match self.open.as_mut() {
            Some(o) => {
                o.until = o.until.max(until);
                o.why.push((t_ms, why));
            }
            None => self.open = Some(Open { from: t_ms.saturating_sub(BEFORE_MS).max(self.fresh), until, why: vec![(t_ms, why)] }),
        }
    }

    /// Il ritaglio finito, se questa immagine ne è la prima fuori.
    fn push(&mut self, s: Still) -> Option<Closed> {
        let t = s.t_ms;
        let done = self.open.as_ref().is_some_and(|o| t > o.until || t >= o.from + KEEP_MS).then(|| self.close(t)).flatten();
        self.stills.push_back(s);
        while self.stills.front().is_some_and(|f| f.t_ms + KEEP_MS < t) {
            self.stills.pop_front();
        }
        done
    }

    /// Chiude il ritaglio a `now`; se i fatti chiedono immagini successive, ne comincia subito un altro.
    fn close(&mut self, now: u64) -> Option<Closed> {
        let Open { from, until, why } = self.open.take()?;
        let stills: Vec<Still> = self.stills.iter().filter(|s| s.t_ms >= from && s.t_ms <= until).cloned().collect();
        self.fresh = now;
        if until >= now {
            let rest = why.iter().filter(|(t, _)| t + AFTER_MS >= now).cloned().collect();
            self.open = Some(Open { from: now, until, why: rest });
        }
        (!stills.is_empty()).then_some((stills, why))
    }
}

enum Input {
    /// `true`: va anche nell'anello.
    Frame(u64, Frame, bool),
    Audio(u64, Vec<i16>),
    Fact(u64, String),
    /// Una riga per il solo diario.
    Note(u64, Note),
}

/// La parte che sta nel demone: `frame` e `fact` non aspettano mai.
pub struct Clips {
    tx: SyncSender<Input>,
    next_ms: AtomicU64,
    /// Immagini in coda.
    frames: Arc<AtomicUsize>,
    listening: bool,
    lost: Arc<AtomicU64>,
    pub buttons: Vec<Button>,
    pub rules: Vec<String>,
    /// Tasti dell'ultimo stato mandato al pad (`PadState::buttons`).
    pub output: AtomicU16,
    /// Il piano imparato di chi si ha davanti, se va usato.
    pub learned: Current,
}

impl Clips {
    /// Errore se la cartella contiene già altro (vi si cancella per far posto) o se non si carica ciò che si deve ascoltare.
    pub fn start(cfg: ClipConfig, epoch_ms: u64, now_ms: u64) -> Result<Clips, String> {
        let store = Store::open(cfg.dir.clone(), cfg.cap_bytes, cfg.keep_free_bytes, free_bytes)?;
        let learned = Current::default();
        let ear = cfg.listen.as_ref().map(|l| Ear::load(l, &crate::reflex::workspace(), now_ms, &learned)).transpose()?;
        let (notes, diary) = mpsc::sync_channel(WAITING);
        if ear.is_some() {
            thread::spawn(move || {
                lowest_priority();
                let room = || free_bytes(&cfg.dir).is_ok_and(|f| f >= cfg.keep_free_bytes);
                listen::write_diary(&diary, &cfg.dir, epoch_ms, room);
            });
        }
        let mut told = false;
        let clips = Self::with_sink(cfg.buttons, cfg.rules, ear.map(|e| (e, notes)), epoch_ms, move |clip| {
            // una riga sola finché dura: un disco pieno fallirebbe a ogni ritaglio
            match store.save(&clip) {
                Ok(_) => told = false,
                Err(e) if !told => {
                    eprintln!("ludusd: ritagli: {e}");
                    told = true;
                }
                Err(_) => {}
            }
        });
        Ok(Clips { learned, ..clips })
    }

    fn with_sink(buttons: Vec<Button>, rules: Vec<String>, ear: Option<(Ear, SyncSender<(u64, Note)>)>, epoch_ms: u64, mut sink: impl FnMut(Clip) + Send + 'static) -> Clips {
        let (tx, rx) = mpsc::sync_channel(WAITING);
        // un ritaglio in attesa tiene in memoria fino a 55 MB
        let (to_disk, clips) = mpsc::sync_channel::<Clip>(1);
        let (lost, frames, listening) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicUsize::new(0)), ear.is_some());
        let work = Loop { ear, rules: rules.clone(), ring: Ring::default(), epoch_ms, to_disk, lost: Arc::clone(&lost), told: 0 };
        let waiting = Arc::clone(&frames);
        thread::spawn(move || {
            lowest_priority();
            work.run(&rx, &waiting);
        });
        thread::spawn(move || {
            lowest_priority();
            clips.into_iter().for_each(&mut sink);
        });
        Clips { tx, next_ms: AtomicU64::new(0), frames, listening, lost, buttons, rules, output: AtomicU16::new(0), learned: Current::default() }
    }

    /// Un'immagine al tempo `t_ms` del demone: se serve, ne passa il riferimento.
    pub fn frame(&self, t_ms: u64, f: &Frame) {
        let next = self.next_ms.load(Ordering::Relaxed);
        let keep = t_ms >= next;
        if keep {
            // la cadenza media resta quella anche se le immagini non cadono sui multipli; dopo un vuoto si riparte da qui
            self.next_ms.store(if t_ms < next + EVERY_MS { next + EVERY_MS } else { t_ms + EVERY_MS }, Ordering::Relaxed);
        }
        if !keep && !self.listening {
            return;
        }
        // contata prima di mandarla: chi la riceve la toglie dal conto
        if self.frames.fetch_add(1, Ordering::Relaxed) >= QUEUE || !self.send(Input::Frame(t_ms, f.clone(), keep)) {
            self.frames.fetch_sub(1, Ordering::Relaxed);
            self.lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Un blocco PCM, coi tempi che riceve il motore dei riflessi.
    pub fn audio(&self, t_ms: u64, pcm: &[i16]) {
        if self.listening && !self.send(Input::Audio(t_ms, pcm.to_vec())) {
            self.lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// È successo qualcosa a `t_ms`: le immagini attorno vanno tenute.
    pub fn fact(&self, t_ms: u64, why: String) {
        if !self.send(Input::Fact(t_ms, why)) {
            self.lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Da `t_ms` le regole usano questo piano (`on`), o non lo usano più.
    pub fn taught(&self, t_ms: u64, l: &Learned, on: bool) {
        if !self.send(Input::Note(t_ms, learned::note(t_ms, Some(l), on))) {
            self.lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn send(&self, i: Input) -> bool {
        self.tx.try_send(i).is_ok()
    }
}

#[cfg(test)]
impl Clips {
    /// Senza fili: la seconda parte dà le righe mandate al diario dall'ultima volta.
    pub(crate) fn noted() -> (Clips, impl Fn() -> Vec<Note>) {
        let (tx, rx) = mpsc::sync_channel(1000);
        let clips = Clips { tx, next_ms: AtomicU64::new(0), frames: Arc::default(), listening: false, lost: Arc::default(), buttons: vec![], rules: vec![], output: AtomicU16::new(0), learned: Current::default() };
        (clips, move || rx.try_iter().filter_map(|i| if let Input::Note(_, n) = i { Some(n) } else { None }).collect())
    }
}

/// Il filo dell'anello.
struct Loop {
    ear: Option<(Ear, SyncSender<(u64, Note)>)>,
    rules: Vec<String>,
    ring: Ring,
    epoch_ms: u64,
    to_disk: SyncSender<Clip>,
    lost: Arc<AtomicU64>,
    /// Persi già scritti nel diario.
    told: u64,
}

impl Loop {
    fn run(mut self, rx: &Receiver<Input>, waiting: &AtomicUsize) {
        for i in rx {
            match i {
                Input::Frame(t_ms, f, keep) => {
                    let rgb: Arc<[u8]> = f.to_rgb_scaled(WIDTH, HEIGHT).into();
                    if let Some((ear, _)) = &mut self.ear {
                        let (notes, born) = ear.frame(t_ms, &f, &rgb, WIDTH as usize);
                        self.heard(notes);
                        if born {
                            self.ring.mark(t_ms, "hit".into());
                        }
                    }
                    drop(f);
                    waiting.fetch_sub(1, Ordering::Relaxed);
                    if keep {
                        let done = self.ring.push(Still { t_ms, rgb });
                        self.save(done);
                    }
                }
                Input::Audio(t_ms, pcm) => {
                    if let Some((ear, _)) = &mut self.ear {
                        let notes = ear.audio(t_ms, &pcm);
                        self.heard(notes);
                    }
                }
                Input::Fact(t_ms, fact) => {
                    self.note(t_ms, Note::Fact { t: t_ms, fact: fact.clone() });
                    self.ring.mark(t_ms, fact);
                }
                Input::Note(t_ms, n) => self.note(t_ms, n),
            }
        }
        let rest = self.ring.close(u64::MAX);
        self.save(rest);
    }

    fn heard(&mut self, notes: Vec<Note>) {
        for n in notes {
            let (Note::Spots { t, .. } | Note::Rule { t, .. } | Note::Suspended { t, .. } | Note::Fact { t, .. } | Note::Lost { t, .. } | Note::Face { t, .. } | Note::Plan { t, .. }) = n;
            if let Note::Rule { rule, .. } = &n {
                if self.rules.contains(rule) {
                    self.ring.mark(t, format!("rule:{rule}"));
                }
            }
            self.note(t, n);
        }
    }

    fn note(&mut self, t: u64, n: Note) {
        let Some((_, diary)) = &self.ear else { return };
        let lost = self.lost.load(Ordering::Relaxed);
        if lost != self.told && diary.try_send((t, Note::Lost { t, lost })).is_ok() {
            self.told = lost;
        }
        if diary.try_send((t, n)).is_err() {
            self.lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn save(&self, clip: Option<Closed>) {
        let Some((stills, why)) = clip else { return };
        let lost = self.lost.load(Ordering::Relaxed);
        if self.to_disk.try_send(Clip { stills, why, epoch_ms: self.epoch_ms, lost }).is_err() {
            self.lost.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Prima riga del file, in JSON; seguono le immagini JPEG una dopo l'altra, lunghe `len`.
#[derive(Serialize)]
struct Header<'a> {
    v: u32,
    width: u32,
    height: u32,
    /// Ora di calendario da cui contano `t` e `why`.
    epoch_ms: u64,
    /// Immagini, fatti e ritagli persi fin qui dall'avvio: se cresce, qualcosa manca.
    lost: u64,
    t: Vec<u64>,
    len: Vec<usize>,
    why: &'a [(u64, String)],
}

fn encode(clip: &Clip) -> io::Result<Vec<u8>> {
    let (mut body, mut len) = (Vec::new(), Vec::new());
    for s in &clip.stills {
        let before = body.len();
        JpegEncoder::new_with_quality(&mut body, QUALITY).encode(&s.rgb, WIDTH, HEIGHT, ExtendedColorType::Rgb8).map_err(io::Error::other)?;
        len.push(body.len() - before);
    }
    let t = clip.stills.iter().map(|s| s.t_ms).collect();
    let mut out = serde_json::to_vec(&Header { v: 1, width: WIDTH, height: HEIGHT, epoch_ms: clip.epoch_ms, lost: clip.lost, t, len, why: &clip.why })?;
    out.push(b'\n');
    out.extend(body);
    Ok(out)
}

struct Store {
    dir: PathBuf,
    cap: u64,
    keep_free: u64,
    free: fn(&Path) -> io::Result<u64>,
}

impl Store {
    fn open(dir: PathBuf, cap: u64, keep_free: u64, free: fn(&Path) -> io::Result<u64>) -> Result<Store, String> {
        let why = |e: io::Error| format!("{}: {e}", dir.display());
        fs::create_dir_all(&dir).map_err(why)?;
        if !dir.join(MARK).is_file() {
            if fs::read_dir(&dir).map_err(why)?.next().is_some() {
                return Err(format!("{} contiene già altro: i ritagli vogliono una cartella loro", dir.display()));
            }
            fs::write(dir.join(MARK), "").map_err(why)?;
        }
        Ok(Store { dir, cap, keep_free, free })
    }

    /// I nostri ritagli e diari chiusi, dal più vecchio; file con altri nomi e collegamenti non si toccano.
    fn clips(&self) -> io::Result<Vec<(PathBuf, u64)>> {
        let mut out = Vec::new();
        for e in fs::read_dir(&self.dir)? {
            let e = e?;
            let name = e.file_name();
            let ours = name.to_str().and_then(|n| n.strip_suffix(".clip").or(n.strip_suffix(".facts"))).is_some_and(|n| n.len() == 13 && n.bytes().all(|b| b.is_ascii_digit()));
            if ours && e.file_type()?.is_file() {
                // il servizio può averlo spostato fra l'elenco e qui
                out.extend(e.metadata().ok().map(|m| (e.path(), m.len())));
            }
        }
        out.sort();
        Ok(out)
    }

    fn save(&self, clip: &Clip) -> io::Result<PathBuf> {
        let free = (self.free)(&self.dir)?;
        // prima di comprimere: a disco pieno non si spende CPU
        if free < self.keep_free {
            return Err(io::Error::other(format!("disco con {} MB liberi, sotto il limite: non scrivo", free / 1_000_000)));
        }
        let data = encode(clip)?;
        let size = data.len() as u64;
        if size > self.cap || free - self.keep_free < size {
            return Err(io::Error::other("il ritaglio non ci sta"));
        }
        let clips = self.clips()?;
        let mut total: u64 = clips.iter().map(|c| c.1).sum();
        for (path, len) in clips {
            if total + size <= self.cap {
                break;
            }
            match fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => total -= len,
            }
        }
        let at = clip.epoch_ms + clip.stills[0].t_ms;
        let path = self.dir.join(format!("{at:013}.clip"));
        // mai un ritaglio a metà se il PC si spegne; il nome fisso non lascia avanzi
        let part = self.dir.join("scrittura.part");
        fs::write(&part, data)?;
        fs::rename(&part, &path)?;
        Ok(path)
    }
}

/// Ora di calendario, in ms, di `now_ms` fa.
pub fn epoch_of(now_ms: u64) -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64).saturating_sub(now_ms)
}

fn free_bytes(dir: &Path) -> io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes())?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` è una stringa C valida e `s` è grande quanto serve.
    if unsafe { libc::statvfs(path.as_ptr(), &mut s) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(s.f_bavail as u64 * s.f_frsize as u64)
}

/// Su Linux il valore `nice` è del singolo filo: 0 è chi chiama.
fn lowest_priority() {
    // SAFETY: nessun puntatore; un errore lascia la priorità di prima.
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 19) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::Instant;

    fn still(t_ms: u64) -> Still {
        Still { t_ms, rgb: vec![(t_ms / 50) as u8; (WIDTH * HEIGHT * 3) as usize].into() }
    }

    fn clip(t_ms: u64) -> Clip {
        Clip { stills: vec![still(t_ms), still(t_ms + 50)], why: vec![(t_ms, "R1".into())], epoch_ms: 1_700_000_000_000, lost: 0 }
    }

    /// Un'immagine ogni 50 ms fino a `end`, coi fatti al loro posto: (tempi, fatti) di ogni ritaglio.
    fn play(facts: &[u64], end: u64) -> Vec<(Vec<u64>, Vec<u64>)> {
        let (mut ring, mut out) = (Ring::default(), Vec::new());
        for t in (0..=end).step_by(50) {
            out.extend(ring.push(Still { t_ms: t, rgb: [].into() }));
            facts.iter().filter(|&&f| f >= t && f < t + 50).for_each(|&f| ring.mark(f, "R1".into()));
            assert!(ring.stills.len() <= 81, "l'anello cresce");
        }
        out.extend(ring.close(u64::MAX));
        out.into_iter().map(|(s, w)| (s.iter().map(|s| s.t_ms).collect(), w.iter().map(|w| w.0).collect())).collect()
    }

    #[test]
    fn one_fact_keeps_the_seconds_around_it() {
        let c = play(&[10_000], 20_000);
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].0[0], *c[0].0.last().unwrap(), c[0].0.len()), (7800, 10_800, 61));
    }

    #[test]
    fn close_facts_share_images_and_none_is_written_twice_or_missed() {
        let facts: Vec<u64> = (0..12).map(|i| 5000 + i * 700).collect();
        let c = play(&facts, 20_000);
        let times: Vec<u64> = c.iter().flat_map(|c| c.0.clone()).collect();
        assert_eq!(times, (2800..=5000 + 11 * 700 + 800).step_by(50).collect::<Vec<_>>());
        assert!(c.iter().all(|c| c.0.len() <= 81), "ritaglio più lungo dell'anello");
        assert!(facts.iter().all(|f| c.iter().any(|c| c.1.contains(f))));
    }

    #[test]
    fn a_stalled_disk_never_holds_who_brings_the_images() {
        let (release, blocked) = mpsc::channel::<()>();
        let clips = Clips::with_sink(vec![], vec![], None, 0, move |_| {
            let _ = blocked.recv();
        });
        let f = Frame { seq: 1, at: Instant::now(), width: 16, height: 9, bgrx: Arc::new(vec![90; 16 * 9 * 4]) };
        // il primo ritaglio blocca il disco; tutto il resto deve tornare lo stesso, e i riferimenti non si accumulano
        for i in 0..4000 {
            clips.frame(i * 50, &f);
            clips.fact(i * 50, "R1".into());
        }
        assert!(clips.lost.load(Ordering::Relaxed) > 0);
        assert!(Arc::strong_count(&f.bgrx) <= QUEUE + 2, "{}", Arc::strong_count(&f.bgrx));
        drop(release);
    }

    #[test]
    fn twenty_images_a_second_from_thirty() {
        let taken = Arc::new(Mutex::new(0));
        let seen = Arc::clone(&taken);
        let (tx, rx) = mpsc::sync_channel(1000);
        let clips = Clips { tx, next_ms: AtomicU64::new(0), frames: Arc::default(), listening: false, lost: Arc::default(), buttons: vec![], rules: vec![], output: AtomicU16::new(0), learned: Current::default() };
        let f = Frame { seq: 1, at: Instant::now(), width: 1, height: 1, bgrx: Arc::new(vec![0; 4]) };
        (0..300).for_each(|i| {
            clips.frame(i * 100 / 3, &f);
            clips.frames.store(0, Ordering::Relaxed);
        });
        drop(clips);
        rx.iter().for_each(|_| *seen.lock().unwrap() += 1);
        assert!((199..=201).contains(&*taken.lock().unwrap()), "{taken:?}");
    }

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn dir(tag: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("ludus-test-{}-clips-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        Dir(d)
    }

    fn names(d: &Dir) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(&d.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    }

    #[test]
    fn a_saved_clip_reads_back() {
        let d = dir("read");
        let s = Store::open(d.0.clone(), 1 << 30, 0, |_| Ok(1 << 40)).unwrap();
        let bytes = fs::read(s.save(&clip(1000)).unwrap()).unwrap();
        let cut = bytes.iter().position(|&b| b == b'\n').unwrap();
        let h: serde_json::Value = serde_json::from_slice(&bytes[..cut]).unwrap();
        assert_eq!((&h["t"], &h["why"]), (&serde_json::json!([1000, 1050]), &serde_json::json!([[1000, "R1"]])));
        let first = h["len"][0].as_u64().unwrap() as usize;
        let img = image::load_from_memory(&bytes[cut + 1..][..first]).unwrap().to_rgb8();
        assert_eq!(img.dimensions(), (WIDTH, HEIGHT));
        assert!(img.as_raw().iter().all(|&p| p.abs_diff(20) <= 2));
    }

    #[test]
    fn the_cap_removes_only_our_oldest_clips() {
        let d = dir("cap");
        let size = encode(&clip(1000)).unwrap().len() as u64;
        let s = Store::open(d.0.clone(), size * 2 + size / 2, 0, |_| Ok(1 << 40)).unwrap();
        for other in ["0000000000001.txt", "sessione.clip"] {
            fs::write(d.0.join(other), vec![0; 100_000]).unwrap();
        }
        [1000, 2000, 3000].iter().for_each(|&t| drop(s.save(&clip(t)).unwrap()));
        assert_eq!(names(&d), [MARK, "0000000000001.txt", "1700000002000.clip", "1700000003000.clip", "sessione.clip"]);
    }

    #[test]
    fn a_full_disk_writes_and_deletes_nothing() {
        let d = dir("full");
        let free = Store::open(d.0.clone(), 1 << 30, 1000, |_| Ok(1 << 40)).unwrap();
        free.save(&clip(1000)).unwrap();
        for full in [(|_: &Path| Ok(999)) as fn(&Path) -> _, |_: &Path| Ok(1001)] {
            assert!(Store { free: full, dir: d.0.clone(), cap: 1, keep_free: 1000 }.save(&clip(2000)).is_err());
        }
        assert_eq!(names(&d), [MARK, "1700000001000.clip"]);
    }

    #[test]
    fn a_folder_with_something_else_is_refused() {
        let d = dir("other");
        fs::create_dir_all(&d.0).unwrap();
        fs::write(d.0.join("registrazione"), "").unwrap();
        assert!(Store::open(d.0.clone(), 1, 0, free_bytes).is_err());
        assert_eq!(names(&d), ["registrazione"]);
    }

    #[test]
    fn free_space_is_read() {
        assert!(free_bytes(&std::env::temp_dir()).unwrap() > 0);
    }
}
