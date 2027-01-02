//! Il piano imparato del capo che si ha davanti (handoff/traccia-d/IMPARA.md, voce I7): il ritratto dice chi è, il file
//! d'uso scritto da chi impara (`proto/schemas/dodge_use.schema.json`) dice quando premere. Gira nel filo d'ascolto.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::Deserialize;

use crate::listen::Note;

/// Senza ritratto da tanto il capo non c'è più: l'ascolto ne legge uno ogni 5 s.
const GONE_MS: u64 = 10_000;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UseConfig {
    pub file: PathBuf,
    /// Falso: si riconosce e si scrive nel diario, ma le regole restano quelle di tutti.
    #[serde(default)]
    pub live: bool,
}

/// Tempi in ms dall'inizio del suono; vuoto = lì non si preme.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub cue: Vec<u32>,
    pub perfect: Vec<u32>,
    pub again: Vec<u32>,
}

/// Un piano promosso e di chi è.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Learned {
    pub enemy: String,
    pub n: u64,
    pub plan: Plan,
}

/// Il piano da usare adesso, per chi arma le regole. Resta vuoto senza `live`.
pub type Current = Arc<Mutex<Option<Arc<Learned>>>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UseFile {
    v: u32,
    same: f64,
    enemies: BTreeMap<String, Enemy>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Enemy {
    face: String,
    n: u64,
    plan: Option<Plan>,
}

struct Facing {
    face: Vec<u8>,
    same: f64,
    seen_ms: u64,
    learned: Option<Arc<Learned>>,
}

pub struct Watch {
    cfg: UseConfig,
    facing: Option<Facing>,
    current: Current,
}

impl Watch {
    pub fn new(cfg: UseConfig, current: Current) -> Watch {
        Watch { cfg, facing: None, current }
    }

    /// Un ritratto letto adesso. Il file si rilegge solo se non è chi si aveva davanti: a battaglia in corso il piano resta.
    pub fn face(&mut self, t_ms: u64, grays: &[u8]) -> Option<Note> {
        if let Some(f) = self.facing.as_mut().filter(|f| likeness(&f.face, grays) >= f.same) {
            f.seen_ms = t_ms;
            return None;
        }
        let new = recognize(&self.cfg, grays, t_ms).unwrap_or_else(|e| {
            eprintln!("ludusd: schivate imparate: {e}");
            None
        });
        self.turn(t_ms, new)
    }

    /// Da chiamare su ogni immagine.
    pub fn tick(&mut self, t_ms: u64) -> Option<Note> {
        let gone = self.facing.as_ref().is_some_and(|f| t_ms.saturating_sub(f.seen_ms) > GONE_MS);
        gone.then(|| self.turn(t_ms, None)).flatten()
    }

    fn turn(&mut self, t_ms: u64, new: Option<Facing>) -> Option<Note> {
        let old = std::mem::replace(&mut self.facing, new).and_then(|f| f.learned);
        let now = self.facing.as_ref().and_then(|f| f.learned.clone());
        if self.cfg.live {
            self.current.lock().unwrap().clone_from(&now);
        }
        (old != now).then(|| note(t_ms, now.as_deref(), false))
    }
}

/// `live`: le regole lo stanno usando davvero.
pub fn note(t: u64, l: Option<&Learned>, live: bool) -> Note {
    Note::Plan { t, plan: l.map(|l| l.enemy.clone()), n: l.map_or(0, |l| l.n), live }
}

/// Il noto più simile, se lo è abbastanza. Il file che manca è «nessun capo noto»; uno illeggibile è un errore.
fn recognize(cfg: &UseConfig, grays: &[u8], t_ms: u64) -> Result<Option<Facing>, String> {
    let at = |e: &dyn std::fmt::Display| format!("{}: {e}", cfg.file.display());
    let text = match std::fs::read_to_string(&cfg.file) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(at(&e)),
    };
    let file: UseFile = serde_json::from_str(&text).map_err(|e| at(&e))?;
    if file.v != 1 {
        return Err(at(&format!("versione {} sconosciuta", file.v)));
    }
    let mut best: Option<(f64, Facing)> = None;
    for (name, e) in file.enemies {
        let face = unhex(&e.face).ok_or_else(|| at(&format!("{name}: ritratto illeggibile")))?;
        let like = likeness(&face, grays);
        if like >= file.same && best.as_ref().is_none_or(|b| like > b.0) {
            let learned = e.plan.map(|plan| Arc::new(Learned { enemy: name, n: e.n, plan }));
            best = Some((like, Facing { face, same: file.same, seen_ms: t_ms, learned }));
        }
    }
    Ok(best.map(|b| b.1))
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let pairs = s.as_bytes().chunks(2).map(|p| std::str::from_utf8(p).ok().filter(|p| p.len() == 2));
    pairs.map(|p| u8::from_str_radix(p?, 16).ok()).collect()
}

/// Correlazione fra due ritratti in grigi, come `likeness` in `harness/src/ludus/dodge_enemy.py`; misure diverse non si somigliano.
fn likeness(a: &[u8], b: &[u8]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mean = |x: &[u8]| x.iter().map(|&v| f64::from(v)).sum::<f64>() / x.len() as f64;
    let (ma, mb) = (mean(a), mean(b));
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (&x, &y) in a.iter().zip(b) {
        let (x, y) = (f64::from(x) - ma, f64::from(y) - mb);
        ab += x * y;
        aa += x * x;
        bb += y * y;
    }
    let size = (aa * bb).sqrt();
    if size > 0.0 { ab / size } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(k: usize) -> Vec<u8> {
        (0..165).map(|i| (i * k % 256) as u8).collect()
    }

    fn hex(f: &[u8]) -> String {
        f.iter().map(|g| format!("{g:02x}")).collect()
    }

    /// Lo stesso numero è nel test di `dodge_enemy.py`: i due linguaggi riconoscono allo stesso modo.
    #[test]
    fn likeness_is_the_one_of_the_learner() {
        assert!((likeness(&face(1), &face(3)) - LIKE_1_3).abs() < 1e-6, "{}", likeness(&face(1), &face(3)));
        assert_eq!(likeness(&face(1), &face(1)[1..]), 0.0);
        assert_eq!(likeness(&[7; 9], &[7; 9]), 0.0);
    }
    const LIKE_1_3: f64 = 0.449243226;

    struct Case(PathBuf);

    impl Case {
        fn new(tag: &str) -> Case {
            let dir = std::env::temp_dir().join(format!("ludus-test-{}-learned-{tag}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Case(dir)
        }

        fn write(&self, n: u64) {
            let known = serde_json::json!({
                "capo-1": {"face": hex(&face(1)), "n": n, "plan": {"cue": [150, 610], "perfect": [470], "again": []}},
                "capo-2": {"face": hex(&face(7)), "n": 0},
            });
            std::fs::write(self.0.join("zzz.json"), serde_json::json!({"v": 1, "same": 0.8, "enemies": known}).to_string()).unwrap();
        }

        fn watch(&self, live: bool) -> (Watch, Current) {
            let current = Current::default();
            (Watch::new(UseConfig { file: self.0.join("zzz.json"), live }, Arc::clone(&current)), current)
        }
    }

    impl Drop for Case {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn plan(t: u64, who: Option<&str>, n: u64) -> Option<Note> {
        Some(Note::Plan { t, plan: who.map(String::from), n, live: false })
    }

    #[test]
    fn a_known_boss_brings_its_plan_and_takes_it_away() {
        let c = Case::new("vivo");
        c.write(3);
        let (mut w, now) = c.watch(true);
        assert_eq!(w.face(0, &face(1)), plan(0, Some("capo-1"), 3));
        assert_eq!(now.lock().unwrap().as_ref().unwrap().plan, Plan { cue: vec![150, 610], perfect: vec![470], again: vec![] });
        // a battaglia in corso una versione nuova aspetta
        c.write(4);
        assert_eq!((w.face(5_000, &face(1)), w.tick(15_000)), (None, None));
        assert_eq!(now.lock().unwrap().as_ref().unwrap().n, 3);
        assert_eq!(w.tick(15_001), plan(15_001, None, 0));
        assert!(now.lock().unwrap().is_none());
        assert_eq!(w.face(20_000, &face(1)), plan(20_000, Some("capo-1"), 4));
        // un altro capo, noto ma senza piano
        assert_eq!(w.face(25_000, &face(7)), plan(25_000, None, 0));
        assert_eq!(w.face(30_000, &face(7)), None);
    }

    #[test]
    fn in_shadow_only_the_diary_knows() {
        let c = Case::new("ombra");
        c.write(3);
        let (mut w, now) = c.watch(false);
        assert_eq!(w.face(0, &face(1)), plan(0, Some("capo-1"), 3));
        assert!(now.lock().unwrap().is_none());
    }

    #[test]
    fn nobody_known_or_a_broken_file_is_no_plan() {
        let c = Case::new("guasto");
        let (mut w, now) = c.watch(true);
        assert_eq!(w.face(0, &face(1)), None);
        for bad in ["{", r#"{"v": 2, "same": 0.8, "enemies": {}}"#, r#"{"v": 1, "same": 0.8, "enemies": {"x": {"face": "0", "n": 1}}}"#] {
            std::fs::write(c.0.join("zzz.json"), bad).unwrap();
            assert!(recognize(&w.cfg, &face(1), 0).is_err(), "{bad}");
            assert_eq!(w.face(1, &face(1)), None);
        }
        assert!(now.lock().unwrap().is_none());
    }
}
