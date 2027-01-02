//! Ascolto passivo per imparare (handoff/traccia-d/IMPARA.md, voce I3): un secondo motore dei riflessi, sempre in ombra, e
//! il numero del danno su ogni immagine, scritti in un diario accanto ai ritagli. Gira nel filo a priorità minima di
//! `clips`: non vede l'assistenza, non preme, non emette eventi.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ludus_rec::Replay;
use ludus_reflex::{Engine, Outcome};
use ludus_sense::audio::{CHANNELS, CHUNK_FRAMES, RATE};
use ludus_sense::face::{face, FaceSpec};
use ludus_sense::source::Frame;
use ludus_sense::spots::{spots, Births, Spot, SpotSpec};
use serde::{Deserialize, Serialize};

use crate::clips::{HEIGHT, WIDTH};
use crate::learned::{Current, UseConfig, Watch};
use crate::reflex_cli::{frames, load_rule};
use crate::sound_cli::{load_sample, Session};

/// Percorsi assoluti o dal workspace, come quelli di `assist on --rules`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListenConfig {
    #[serde(default)]
    pub rules: Vec<PathBuf>,
    /// Soglie del numero del danno ricevuto (`SpotSpec`).
    pub number: Option<PathBuf>,
    /// Barra e ritratto del capo (`FaceSpec`).
    pub face: Option<PathBuf>,
    /// Piani imparati da cercare col ritratto.
    #[serde(rename = "use")]
    pub usage: Option<UseConfig>,
}

/// Una riga del diario; `t` è sull'orologio del demone.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Note {
    Spots { t: u64, spots: Vec<Spot> },
    /// Ritratto del capo, ridotto: due cifre esadecimali a grigio.
    Face { t: u64, face: String },
    /// Da qui vale il piano `n` di `plan`, o nessuno; `live`: le regole lo usano davvero.
    Plan { t: u64, plan: Option<String>, n: u64, live: bool },
    /// `onset`: inizio stimato del suono, se la regola ne ascolta uno.
    Rule { t: u64, rule: String, #[serde(skip_serializing_if = "Option::is_none")] onset: Option<u64> },
    /// Da qui in poi la regola tace.
    Suspended { t: u64, suspended: String },
    Fact { t: u64, fact: String },
    /// Immagini, blocchi audio e fatti persi dall'avvio.
    Lost { t: u64, lost: u64 },
}

pub struct Ear {
    engine: Engine,
    number: Option<SpotSpec>,
    births: Births,
    face: Option<FaceSpec>,
    next_face: u64,
    watch: Option<Watch>,
}

impl Ear {
    pub fn load(cfg: &ListenConfig, ws: &Path, t_ms: u64, current: &Current) -> Result<Ear, String> {
        let mut engine = Engine::new();
        for path in &cfg.rules {
            let (rule, sounds) = load_rule(&ws.join(path))?;
            let mut resolve = |name: &str| load_sample(&sounds.join(name)).map(|x| (x.pcm, x.params));
            engine.add(rule, t_ms, &mut resolve).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        if let Some(id) = engine.unknown_fired().first() {
            return Err(format!("una condizione `fired` nomina «{id}», che non è fra le regole d'ascolto"));
        }
        let number = cfg.number.as_ref().map(|p| spec(&ws.join(p))).transpose()?;
        let face = cfg.face.as_ref().map(|p| spec::<FaceSpec>(&ws.join(p))).transpose()?;
        if let Some(f) = &face {
            f.check(WIDTH as usize, HEIGHT as usize).map_err(|e| format!("ritratto del capo: {e}"))?;
        }
        if cfg.usage.is_some() && face.is_none() {
            return Err("`use` senza `face`: i piani imparati si scelgono dal ritratto".into());
        }
        let watch = cfg.usage.clone().map(|u| Watch::new(u, Arc::clone(current)));
        Ok(Ear { engine, number, births: Births::default(), face, next_face: 0, watch })
    }

    pub fn audio(&mut self, t_ms: u64, pcm: &[i16]) -> Vec<Note> {
        notes(self.engine.on_audio(t_ms, pcm))
    }

    /// `rgb` è la stessa immagine ridotta, larga `w`. Il secondo valore dice se nasce un numero del danno.
    pub fn frame(&mut self, t_ms: u64, f: &Frame, rgb: &[u8], w: usize) -> (Vec<Note>, bool) {
        let mut out = notes(self.engine.on_frame(t_ms, f.width, f.height, &f.bgrx));
        out.extend(self.watch.as_mut().and_then(|w| w.tick(t_ms)));
        if let Some(spec) = self.face.as_ref().filter(|_| t_ms >= self.next_face) {
            if let Some(grays) = face(spec, rgb, w) {
                self.next_face = t_ms + spec.every_ms;
                out.extend(self.watch.as_mut().and_then(|w| w.face(t_ms, &grays)));
                out.push(Note::Face { t: t_ms, face: grays.iter().map(|g| format!("{g:02x}")).collect() });
            }
        }
        let Some(spec) = &self.number else { return (out, false) };
        let spots = spots(spec, rgb, w);
        if spots.is_empty() {
            return (out, false);
        }
        let born = self.births.push(&spec.born, t_ms, &spots);
        out.push(Note::Spots { t: t_ms, spots });
        (out, born)
    }
}

fn spec<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn notes(outcomes: Vec<Outcome>) -> Vec<Note> {
    let note = |o| match o {
        Outcome::Fired(f) => Note::Rule { t: f.t_ms, rule: f.rule, onset: f.signal_ago_ms.map(|a| f.t_ms.saturating_sub(a as u64)) },
        Outcome::Suspended { rule, t_ms, .. } => Note::Suspended { t: t_ms, suspended: rule },
    };
    outcomes.into_iter().map(note).collect()
}

/// Costo di `replay`, in ms di CPU di questo filo.
#[derive(Debug, Default)]
pub struct Cost {
    pub frames: u64,
    pub frame_ms: f64,
    pub audio_s: f64,
    pub audio_ms: f64,
}

/// Una sessione registrata attraverso l'ascolto, come dal vivo: le righe del diario, coi tempi della sessione.
pub fn replay(cfg: &ListenConfig, ws: &Path, session: &Path, mut note: impl FnMut(Note)) -> Result<Cost, String> {
    let r = Replay::open(session).map_err(|e| format!("{}: {e}", session.display()))?;
    let s = Session::of(&r, session)?;
    let mut ear = Ear::load(cfg, ws, s.t0_ms as u64, &Current::default())?;
    let mut cost = Cost { audio_s: s.duration_ms() / 1000.0, ..Cost::default() };
    let mut images = frames(&r, session).peekable();
    let mut blocks = s.mono.chunks(CHUNK_FRAMES).enumerate();
    loop {
        let block = blocks.next();
        // come in `reflex test`: prima le immagini arrivate entro la fine del blocco
        let end = block.as_ref().map_or(f64::MAX, |(i, b)| s.t0_ms + (i * CHUNK_FRAMES + b.len()) as f64 * 1000.0 / f64::from(RATE));
        while let Some(f) = images.next_if(|f| f.as_ref().map_or(true, |f| f.0 as f64 <= end)) {
            let (t, width, height, bgrx) = f?;
            let f = Frame { seq: 0, at: Instant::now(), width, height, bgrx: Arc::new(bgrx) };
            let from = cpu_ms();
            ear.frame(t, &f, &f.to_rgb_scaled(WIDTH, HEIGHT), WIDTH as usize).0.into_iter().for_each(&mut note);
            cost.frame_ms += cpu_ms() - from;
            cost.frames += 1;
        }
        let Some((_, b)) = block else { return Ok(cost) };
        let pcm: Vec<i16> = b.iter().flat_map(|&x| std::iter::repeat_n(x, CHANNELS as usize)).collect();
        let from = cpu_ms();
        ear.audio(end.round() as u64, &pcm).into_iter().for_each(&mut note);
        cost.audio_ms += cpu_ms() - from;
    }
}

fn cpu_ms() -> f64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `t` è valido e grande quanto serve.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    t.tv_sec as f64 * 1000.0 + t.tv_nsec as f64 / 1e6
}

/// Un file del diario dura al più tanto, in ms del demone: chi impara prende solo quelli chiusi (`.facts`).
const ROTATE_MS: u64 = 600_000;
/// Senza righe nuove per tanto il file si chiude: la partita è finita.
const IDLE: Duration = Duration::from_secs(60);
const OPEN: &str = "facts.part";

/// Scrive il diario finché chi manda non chiude. `room` dice se c'è posto: senza, le righe si perdono fino al file dopo.
pub fn write_diary(rx: &Receiver<(u64, Note)>, dir: &Path, epoch_ms: u64, room: impl Fn() -> bool) {
    write_diary_idle(rx, dir, epoch_ms, room, IDLE);
}

fn write_diary_idle(rx: &Receiver<(u64, Note)>, dir: &Path, epoch_ms: u64, room: impl Fn() -> bool, idle: Duration) {
    close_leftovers(dir);
    // (fine, file aperto); senza posto il file non c'è e si riprova alla fine
    let mut open: Option<(u64, Option<(PathBuf, File)>)> = None;
    loop {
        let (t, note) = match rx.recv_timeout(idle) {
            Ok(n) => n,
            Err(e) => {
                open.take().and_then(|o| o.1).into_iter().for_each(|o| close(&o.0));
                if e == RecvTimeoutError::Disconnected {
                    return;
                }
                continue;
            }
        };
        if open.as_ref().is_some_and(|o| t >= o.0) {
            open.take().and_then(|o| o.1).into_iter().for_each(|o| close(&o.0));
        }
        let (_, file) = open.get_or_insert_with(|| (t + ROTATE_MS, room().then(|| start(dir, epoch_ms, t)).transpose().unwrap_or_else(told)));
        let Some((path, f)) = file else { continue };
        let wrote = serde_json::to_string(&note).map_err(io::Error::other).and_then(|line| writeln!(f, "{line}"));
        if let Err(e) = wrote {
            close(path);
            *file = told(e);
        }
    }
}

fn told<T>(e: io::Error) -> Option<T> {
    eprintln!("ludusd: diario: {e}");
    None
}

fn start(dir: &Path, epoch_ms: u64, t: u64) -> io::Result<(PathBuf, File)> {
    let path = dir.join(format!("{:013}.{OPEN}", epoch_ms + t));
    let mut f = File::create(&path)?;
    writeln!(f, "{}", serde_json::json!({"v": 1, "epoch_ms": epoch_ms}))?;
    Ok((path, f))
}

fn close(part: &Path) {
    if let Err(e) = fs::rename(part, part.with_extension("")) {
        eprintln!("ludusd: diario: {}: {e}", part.display());
    }
}

/// Un demone caduto lascia il file aperto: le righe già scritte valgono.
fn close_leftovers(dir: &Path) {
    let names = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    names.filter(|p| p.to_str().is_some_and(|p| p.ends_with(OPEN))).for_each(|p| close(&p));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ludus-test-{}-listen-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn names(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    }

    fn fact(t: u64) -> (u64, Note) {
        (t, Note::Fact { t, fact: "owner:R1".into() })
    }

    #[test]
    fn rules_and_numbers_become_notes() {
        let d = dir("ear");
        let rule = r#"{"id":"grigio","owner":"owner","scope":"game.x","when":{"color":[90,90,90],"roi":[0,0,1280,720]},"do":{"emit":"visto"}}"#;
        fs::write(d.join("r.json"), rule).unwrap();
        let spec = r#"{"rows":[0,360],"red_over":110,"red_green_over":85,"red_blue_over":60,"blue_green_over":-12,"green_under":85,"height":[6,34],"width":[3,30],
            "min_area":14,"dark_under":95,"min_dark":0.25,"born":{"height":[15,18],"max_width":26,"min_dark":0.45,"red":[130,162],"green":[5,19],"blue":[26,48],"settle_ms":200}}"#;
        fs::write(d.join("n.json"), spec).unwrap();
        let bar = r#"{"columns":[0,100],"dark_rows":[10],"light_rows":[12],"dark_under":40,"min_dark":0.9,"max_dark":0.5,"rows":[10,12],"cols":[200,204],"grid":[1,2],"every_ms":5000}"#;
        fs::write(d.join("f.json"), bar).unwrap();
        let cfg = ListenConfig { rules: vec!["r.json".into()], number: Some("n.json".into()), face: Some("f.json".into()), usage: None };
        let mut ear = Ear::load(&cfg, &d, 0, &Current::default()).unwrap();
        let frame = |digit: bool| {
            let mut px = vec![[90u8, 90, 90, 255]; 640 * 360];
            if digit {
                (100..116).for_each(|y| px[y * 640 + 300..][..8].fill([42, 14, 149, 255]));
            }
            Frame { seq: 1, at: Instant::now(), width: 640, height: 360, bgrx: Arc::new(px.concat()) }
        };
        let mut see = |t, f: Frame| ear.frame(t, &f, &f.to_rgb_scaled(640, 360), 640);
        assert_eq!(see(10, frame(false)), (vec![Note::Rule { t: 10, rule: "grigio".into(), onset: None }], false));
        let (notes, born) = see(40, frame(true));
        assert!(born);
        assert_eq!(serde_json::to_string(&notes).unwrap(), r#"[{"t":40,"spots":[[100,300,16,8,128,1.0,149,14,42]]}]"#);
        let boss = || {
            let mut px = vec![[90u8, 90, 90, 255]; 640 * 360];
            px[10 * 640..][..100].fill([0, 0, 0, 255]);
            Frame { seq: 1, at: Instant::now(), width: 640, height: 360, bgrx: Arc::new(px.concat()) }
        };
        let line = Note::Face { t: 80, face: "5a5a".into() };
        assert_eq!(serde_json::to_string(&line).unwrap(), r#"{"t":80,"face":"5a5a"}"#);
        assert!(see(80, boss()).0.contains(&line));
        assert!(!see(120, boss()).0.iter().any(|n| matches!(n, Note::Face { .. })));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_missing_rule_is_an_error() {
        let cfg = ListenConfig { rules: vec!["manca".into()], number: None, face: None, usage: None };
        assert!(Ear::load(&cfg, Path::new("/nonesiste"), 0, &Current::default()).is_err()); // ermetico: un file che non c'è
    }

    #[test]
    fn learned_plans_need_the_portrait() {
        let cfg: ListenConfig = serde_json::from_str(r#"{"use": {"file": "zzz.json"}}"#).unwrap();
        assert!(!cfg.usage.as_ref().unwrap().live);
        assert!(Ear::load(&cfg, Path::new(""), 0, &Current::default()).is_err_and(|e| e.contains("face")));
    }

    #[test]
    fn the_diary_rotates_closes_and_keeps_what_a_crash_left() {
        let d = dir("diary");
        fs::write(d.join("0000000000005.facts.part"), "x").unwrap();
        let (tx, rx) = mpsc::channel();
        [1000, 2000, 1000 + ROTATE_MS].into_iter().for_each(|t| tx.send(fact(t)).unwrap());
        drop(tx);
        write_diary(&rx, &d, 7, || true);
        assert_eq!(names(&d), ["0000000000005.facts", "0000000001007.facts", "0000000601007.facts"]);
        let text = fs::read_to_string(d.join("0000000001007.facts")).unwrap();
        assert_eq!(text.lines().collect::<Vec<_>>(), [r#"{"epoch_ms":7,"v":1}"#, r#"{"t":1000,"fact":"owner:R1"}"#, r#"{"t":2000,"fact":"owner:R1"}"#]);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn silence_closes_the_file_and_no_room_writes_nothing() {
        let d = dir("idle");
        let (tx, rx) = mpsc::channel();
        std::thread::scope(|s| {
            let to = &d;
            s.spawn(move || write_diary_idle(&rx, to, 0, || true, Duration::from_millis(20)));
            tx.send(fact(1)).unwrap();
            while names(&d) != ["0000000000001.facts"] {
                std::thread::sleep(Duration::from_millis(5));
            }
            drop(tx);
        });
        let (tx, rx) = mpsc::channel();
        tx.send(fact(2)).unwrap();
        drop(tx);
        write_diary(&rx, &d, 0, || false);
        assert_eq!(names(&d), ["0000000000001.facts"]);
        fs::remove_dir_all(d).unwrap();
    }
}
