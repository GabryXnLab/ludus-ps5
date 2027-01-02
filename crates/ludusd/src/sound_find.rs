//! `ludus sound find`: cerca da solo il suono che precede i segni del proprietario in una o più sessioni.
//!
//! Il segno (tasto premuto) arriva dopo il suono con un ritardo variabile, qualcuno manca e qualcuno è di troppo. Ogni
//! finestra d'audio prima di un segno è un candidato: vale quanto più spesso scatta prima dei segni e quanto meno
//! scatta altrove, con lo stesso punteggio e lo stesso scatto del rilevatore dal vivo (`ludus_sense::sound`). Un terzo
//! dei segni resta fuori dalla ricerca e dice se il suono trovato è vero o pescato a caso.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use ludus_proto::lan::Button;
use ludus_rec::Replay;
use ludus_sense::audio::RATE;
use ludus_sense::sound::{fires, Columns, Method, SoundParams, Template};

use crate::sound_cli::{sample_id, write_sample, Session, DEFAULT_BANDS};

pub const MIN_MARKS: usize = 12;
pub const MAX_RESULTS: usize = 5;
/// Due segni più vicini di così sono la stessa reazione.
const MERGE_MS: f64 = 400.0;
/// Nessuno reagisce prima: il suono comincia almeno così prima del segno.
const MIN_REACTION_MS: f64 = 50.0;
/// Passo delle colonne del rilevatore.
const COL_MS: f64 = 10.0;
/// Durata di una finestra del frontend (1024 campioni).
const WINDOW_MS: f64 = 1024.0 * 1000.0 / RATE as f64;
/// Quanti segni danno candidati e quante finestre si guardano nella prima scrematura: un suono vero sta in molti
/// segni, e il costo cresce col prodotto dei due.
const SEED_MARKS: usize = 40;
const SCREEN_WINDOWS: usize = 120;
/// Dopo la scrematura resta un candidato ogni tanti ms dello stesso segno.
const SEED_SPACING_MS: f64 = 60.0;
/// Intorno ai segni in cui si misura la frequenza degli scatti «in combattimento».
const LOCAL_MS: f64 = 10_000.0;
/// Sfasamento massimo fra gli scatti di due candidati sullo stesso suono.
const SAME_SOUND_JITTER_MS: f64 = 25.0;
/// Quanto indietro si cerca l'attacco, e quanti esempi si mediano.
const ATTACK_BACK_MS: f64 = 500.0;
const ATTACK_HOP: usize = 240;
const MAX_INSTANCES: usize = 16;
/// Inizi provati rispetto al punto trovato da `attack`, che sta una decina di ms prima del suono: in un suono che parte a
/// pieno volume e resta uguale la sola struttura è il gradino, in uno che cresce il gradino somiglia a ogni altro.
const LEAD_MS: [i64; 2] = [0, 12];
/// Soglie provate. Un suono quasi stazionario somiglia poco anche a se stesso (0,25-0,6 sui suoni veri di Zenless) e a
/// 0,25 non scatta comunque su altro.
const MIN_THRESHOLD: f32 = 0.2;
const MAX_THRESHOLD: f32 = 0.95;
/// Probabilità massima che i segni tenuti da parte siano coperti per caso, e minimo di segni coperti.
const MAX_LUCK: f64 = 0.002;
const MIN_HELD: usize = 3;

#[derive(Clone, Debug)]
pub struct Options {
    /// Testo dato a `ludus demo-mark`.
    pub mark_text: String,
    /// Anche la pressione di questi tasti del proprietario è un segno.
    pub buttons: Vec<Button>,
    pub before_ms: u32,
    /// Durata del campione scritto: ci si correla tutto, quindi lo scatto arriva circa `len_ms` dopo l'inizio.
    pub len_ms: u32,
}

impl Default for Options {
    fn default() -> Options {
        Options { mark_text: "barra".into(), buttons: vec![Button::R1], before_ms: 1200, len_ms: 150 }
    }
}

/// `--buttons R1,O`; vuoto = solo i segni col testo.
pub fn parse_buttons(v: &str) -> Result<Vec<Button>, String> {
    v.split(',')
        .filter(|b| !b.is_empty())
        .map(|b| Button::ALL.into_iter().find(|x| x.name() == b).ok_or_else(|| format!("tasto «{b}» sconosciuto")))
        .collect()
}

/// Un suono candidato, misurato su tutte le sessioni.
pub struct Candidate {
    pub pcm: Vec<i16>,
    pub params: SoundParams,
    /// Quota dei segni di ricerca coperti meno la quota attesa per caso.
    pub score: f64,
    pub search: (usize, usize),
    pub held: (usize, usize),
    /// Quota di finestre senza segno che uno scatto coprirebbe comunque.
    pub chance: f64,
    pub far: usize,
    pub far_per_hour: f64,
    /// Ritardo suono → segno: p10, p50, p90 (ms).
    pub delay: [f64; 3],
    pub reliable: bool,
    /// Inizi (ms della sessione) per sessione: prima di un segno, e lontani da ogni segno.
    pub near_onsets: Vec<Vec<f64>>,
    pub far_onsets: Vec<Vec<f64>>,
}

pub struct Report {
    pub marks: usize,
    /// Dal migliore; gli affidabili prima degli altri.
    pub found: Vec<Candidate>,
}

impl Report {
    /// Il migliore, se regge sui segni tenuti da parte.
    pub fn best(&self) -> Option<&Candidate> {
        self.found.first().filter(|c| c.reliable)
    }
}

/// Un segno: istante in ms dall'inizio dell'audio.
#[derive(Clone, Copy)]
struct Mark {
    at: f64,
    held: bool,
}

struct Clip {
    audio: Session,
    cols: Columns,
    norms: Vec<f32>,
    marks: Vec<Mark>,
}

impl Clip {
    /// Inizio (ms dall'inizio dell'audio) della finestra `i`.
    fn onset(i: usize) -> f64 {
        Columns::start_sample(i) as f64 * 1000.0 / RATE as f64
    }

    /// Finestre che cominciano in `[from, to]` ms.
    fn windows(&self, from: f64, to: f64) -> Range<usize> {
        let first = |t: f64| ((t - Self::onset(0)) / COL_MS).ceil().max(0.0) as usize;
        let end = (first(to + 1e-6)).min(self.norms.len());
        first(from).min(end)..end
    }

    fn duration(&self) -> f64 {
        self.audio.duration_ms()
    }

    /// `[segno − margin, segno]` uniti e dentro l'audio, in ordine.
    fn zones(&self, margin: f64, after: f64) -> Vec<(f64, f64)> {
        let mut out: Vec<(f64, f64)> = Vec::new();
        for m in &self.marks {
            let (a, b) = ((m.at - margin).max(0.0), (m.at + after).min(self.duration()));
            match out.last_mut() {
                Some(l) if a <= l.1 => l.1 = l.1.max(b),
                _ => out.push((a, b)),
            }
        }
        out
    }
}

fn inside(zones: &[(f64, f64)], t: f64) -> bool {
    let i = zones.partition_point(|z| z.1 < t);
    zones.get(i).is_some_and(|z| z.0 <= t)
}

fn total(zones: &[(f64, f64)]) -> f64 {
    zones.iter().map(|z| z.1 - z.0).sum()
}

/// Segni di una sessione in ms dall'inizio dell'audio.
fn session_marks(r: &Replay, o: &Options) -> Vec<f64> {
    let text = format!("demo: {}", o.mark_text);
    let mut times: Vec<u64> =
        r.daemon_events().filter(|(_, e)| e["ev"] == "notif" && e["text"] == text.as_str()).map(|(t, _)| t).collect();
    for &b in &o.buttons {
        let mut down = false;
        for (t, s) in r.owner_states() {
            if s.pressed(b) && !down {
                times.push(t);
            }
            down = s.pressed(b);
        }
    }
    times.sort_unstable();
    let mut out: Vec<f64> = Vec::new();
    for s in times.into_iter().filter_map(|t| r.audio_written_at(t)) {
        let at = s as f64 * 1000.0 / RATE as f64;
        if out.last().is_none_or(|l| at - l > MERGE_MS) {
            out.push(at);
        }
    }
    out
}

/// `f` su ogni elemento, su tutti i processori; l'ordine dell'uscita è quello dell'ingresso.
fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut done: Vec<(usize, R)> = std::thread::scope(|s| {
        let work = || {
            let mut out = Vec::new();
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(x) = items.get(i) else { return out };
                out.push((i, f(x)));
            }
        };
        let handles: Vec<_> = (0..workers).map(|_| s.spawn(work)).collect();
        handles.into_iter().flat_map(|h| h.join().expect("ricerca interrotta")).collect()
    });
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

/// `n` elementi sparsi in modo uniforme.
fn spread<T: Copy>(v: &[T], n: usize) -> Vec<T> {
    if v.len() <= n {
        return v.to_vec();
    }
    (0..n).map(|i| v[i * v.len() / n]).collect()
}

/// P(X ≥ k) con X binomiale.
fn luck(n: usize, k: usize, p: f64) -> f64 {
    // con p = 1 il passo sotto è 0·∞
    if p >= 1.0 {
        return 1.0;
    }
    let mut term = (1.0 - p).powi(n as i32);
    let mut below = 0.0;
    for i in 0..k {
        below += term;
        term *= (n - i) as f64 / (i + 1) as f64 * p / (1.0 - p);
    }
    (1.0 - below).max(0.0)
}

struct Finder {
    clips: Vec<Clip>,
    before: f64,
    len_ms: u32,
    prefix_ms: u32,
}

/// Esito di un campione a una soglia.
struct Eval {
    threshold: f32,
    score: f64,
    chance: f64,
    /// Scatti per sessione (indice della finestra).
    hits: Vec<Vec<usize>>,
}

/// Un campione con il suo esito sui segni di ricerca.
struct Scored {
    pcm: Vec<i16>,
    eval: Eval,
    scores: Vec<Vec<f32>>,
}

impl Finder {
    fn params(&self, threshold: f32) -> SoundParams {
        SoundParams { prefix_ms: self.prefix_ms, threshold, bands: DEFAULT_BANDS, method: Method::Mel }
    }

    fn mark_windows(&self, clip: usize, at: f64) -> Range<usize> {
        self.clips[clip].windows(at - self.before, at - MIN_REACTION_MS)
    }

    fn search_marks(&self) -> Vec<(usize, usize)> {
        let all = self.clips.iter().enumerate().flat_map(|(c, clip)| (0..clip.marks.len()).map(move |m| (c, m)));
        all.filter(|&(c, m)| !self.clips[c].marks[m].held).collect()
    }

    /// Scrematura: ogni finestra prima dei segni contro le finestre degli altri segni e altrettante lontane da tutti.
    fn seeds(&self) -> Vec<(usize, usize, usize)> {
        let marks = self.search_marks();
        let near: Vec<_> =
            spread(&marks, SCREEN_WINDOWS).into_iter().map(|(c, m)| (c, m, self.mark_windows(c, self.clips[c].marks[m].at))).collect();
        let mut free = Vec::new();
        for (c, clip) in self.clips.iter().enumerate() {
            let zones = clip.zones(self.before, self.before);
            let mut t = self.before;
            while t < clip.duration() {
                if !inside(&zones, t) {
                    free.push((c, t));
                }
                t += 250.0;
            }
        }
        let far: Vec<_> = spread(&free, SCREEN_WINDOWS).into_iter().map(|(c, t)| (c, self.mark_windows(c, t))).collect();
        let items: Vec<(usize, usize, usize)> =
            spread(&marks, SEED_MARKS).into_iter().flat_map(|(c, m)| self.mark_windows(c, self.clips[c].marks[m].at).map(move |i| (c, m, i))).collect();
        let peak = |t: &Template, c: usize, w: &Range<usize>| {
            let s = self.clips[c].cols.scores(t, &self.clips[c].norms, w.clone());
            s.windows(2).map(|p| p[0].min(p[1])).fold(f32::MIN, f32::max)
        };
        let value = parallel(&items, |&(c, m, i)| {
            let Ok(t) = self.clips[c].cols.template(i, self.prefix_ms) else { return f64::MIN };
            let mut on: Vec<f32> = near.iter().filter(|n| (n.0, n.1) != (c, m)).map(|n| peak(&t, n.0, &n.2)).collect();
            let off: Vec<f32> = far.iter().map(|f| peak(&t, f.0, &f.1)).collect();
            on.sort_by(|a, b| b.total_cmp(a));
            let share = |v: &[f32], th: f32| v.iter().filter(|&&x| x >= th).count() as f64 / v.len().max(1) as f64;
            on.iter().enumerate().map(|(k, &th)| (k + 1) as f64 / on.len() as f64 - share(&off, th)).fold(f64::MIN, f64::max)
        });
        let mut order: Vec<usize> = (0..items.len()).collect();
        order.sort_by(|&a, &b| value[b].total_cmp(&value[a]).then(a.cmp(&b)));
        let mut kept: Vec<(usize, usize, usize)> = Vec::new();
        for i in order {
            let (c, m, w) = items[i];
            if value[i] > f64::MIN && !kept.iter().any(|k| (k.0, k.1) == (c, m) && (k.2.abs_diff(w) as f64) * COL_MS < SEED_SPACING_MS) {
                kept.push(items[i]);
            }
        }
        kept
    }

    /// Frazione delle finestre senza segno coperte da uno scatto: la più alta fra tutto l'audio e i dintorni dei segni,
    /// dove si combatte e ogni suono è più fitto.
    fn chance(&self, hits: &[Vec<usize>]) -> f64 {
        let width = self.before - MIN_REACTION_MS;
        let share = |local: bool| {
            // uno scatto in più: zero scatti in poco audio non provano che non ce ne siano
            let (mut covered, mut free) = (width, width);
            for (clip, hits) in self.clips.iter().zip(hits) {
                let zones = clip.zones(self.before, 0.0);
                let wide = clip.zones(LOCAL_MS, LOCAL_MS);
                free += if local { total(&wide) } else { clip.duration() } - total(&zones);
                let far: Vec<f64> = hits
                    .iter()
                    .map(|&i| Clip::onset(i))
                    .filter(|&t| !inside(&zones, t) && (!local || inside(&wide, t)))
                    .collect();
                covered += far.iter().enumerate().map(|(k, t)| far.get(k + 1).map_or(width, |n| (n - t).min(width))).sum::<f64>();
            }
            (free > 10.0 * width).then(|| (covered / free).min(1.0))
        };
        share(false).unwrap_or(1.0).max(share(true).unwrap_or(0.0))
    }

    fn covered(&self, hits: &[Vec<usize>], c: usize, m: usize) -> bool {
        let w = self.mark_windows(c, self.clips[c].marks[m].at);
        let h = &hits[c];
        h.get(h.partition_point(|&i| i < w.start)).is_some_and(|&i| i < w.end)
    }

    /// La soglia migliore sui segni di ricerca, meno quello da cui viene il campione (coprirlo non prova niente); a
    /// parità, il centro dell'altopiano.
    fn evaluate(&self, scores: &[Vec<f32>], own: (usize, usize), step: f32) -> Eval {
        let marks: Vec<_> = self.search_marks().into_iter().filter(|&m| m != own).collect();
        let n = ((MAX_THRESHOLD - MIN_THRESHOLD) / step).round() as usize;
        let mut all: Vec<Eval> = (0..=n)
            .map(|k| {
                let threshold = ((MIN_THRESHOLD + k as f32 * step) * 100.0).round() / 100.0;
                let hits: Vec<Vec<usize>> = scores.iter().map(|s| fires(s, threshold)).collect();
                let share = marks.iter().filter(|&&(c, m)| self.covered(&hits, c, m)).count() as f64 / marks.len() as f64;
                let chance = self.chance(&hits);
                Eval { threshold, score: share - chance, chance, hits }
            })
            .collect();
        let top = all.iter().map(|e| e.score).fold(f64::MIN, f64::max);
        let best: Vec<usize> = (0..all.len()).filter(|&i| all[i].score >= top - 1e-9).collect();
        all.swap_remove(best[best.len() / 2])
    }

    fn cut(&self, c: usize, start: i64) -> Option<Vec<i16>> {
        let a = usize::try_from(start).ok()?;
        self.clips[c].audio.mono.get(a..a + self.len_ms as usize * RATE as usize / 1000).map(<[i16]>::to_vec)
    }

    fn score_at(&self, c: usize, m: usize, start: i64, step: f32) -> Option<Scored> {
        let pcm = self.cut(c, start)?;
        let t = Template::new(&pcm, self.params(0.0)).ok()?;
        let scores: Vec<Vec<f32>> = self.clips.iter().map(|k| k.cols.scores(&t, &k.norms, 0..k.norms.len())).collect();
        let eval = self.evaluate(&scores, (c, m), step);
        Some(Scored { pcm, eval, scores })
    }

    /// Per ogni segno coperto, lo scatto più convinto prima di lui.
    fn matched(&self, s: &Scored) -> Vec<(usize, usize, usize)> {
        let mut out = Vec::new();
        for (c, clip) in self.clips.iter().enumerate() {
            for (m, mark) in clip.marks.iter().enumerate() {
                let w = self.mark_windows(c, mark.at);
                let best = s.eval.hits[c].iter().filter(|i| w.contains(i)).max_by(|a, b| s.scores[c][**a].total_cmp(&s.scores[c][**b]));
                out.extend(best.map(|&i| (c, m, i)));
            }
        }
        out
    }

    /// Porta l'inizio sull'attacco: si mediano gli esempi trovati prima dei segni di ricerca, si confronta con il livello
    /// tipico di quei tratti e si torna indietro finché il suono ne esce. Poi vince l'esempio che riconosce meglio gli altri.
    fn refine(&self, s: Scored) -> Scored {
        let mut inst = self.matched(&s);
        inst.retain(|&(c, m, _)| !self.clips[c].marks[m].held);
        inst.sort_by(|a, b| s.scores[b.0][b.2].total_cmp(&s.scores[a.0][a.2]));
        inst.truncate(MAX_INSTANCES);
        let Some(shift) = self.attack(&inst) else { return s };
        let tried = inst.iter().flat_map(|&(c, m, i)| {
            LEAD_MS.into_iter().filter_map(move |lead| self.score_at(c, m, Columns::start_sample(i) + shift + lead * RATE as i64 / 1000, 0.05))
        });
        // un attacco generico può distinguere meno del seguito: si anticipa solo se costa poco
        let best = tried.max_by(|a, b| a.eval.score.total_cmp(&b.eval.score));
        match best {
            Some(b) if b.eval.score >= s.eval.score - 0.1 => b,
            _ => s,
        }
    }

    /// Campioni fra l'inizio degli scatti e l'attacco del suono; `None` se non si vede.
    fn attack(&self, inst: &[(usize, usize, usize)]) -> Option<i64> {
        if inst.len() < 3 {
            return None;
        }
        let bands = self.clips[0].cols.column(0).len();
        let mut base = vec![0f64; bands];
        let mut count = 0.0;
        for &(c, m) in &self.search_marks() {
            for i in self.mark_windows(c, self.clips[c].marks[m].at) {
                base.iter_mut().zip(self.clips[c].cols.column(i)).for_each(|(b, x)| *b += *x as f64);
                count += 1.0;
            }
        }
        base.iter_mut().for_each(|b| *b /= count);
        let hop_ms = ATTACK_HOP as f64 * 1000.0 / RATE as f64;
        let back = (ATTACK_BACK_MS / hop_ms) as usize;
        let n = back + (self.prefix_ms as f64 / hop_ms) as usize;
        let mut mean = vec![vec![0f64; bands]; n];
        for &(c, _, i) in inst {
            let first = Columns::start_sample(i) - (back * ATTACK_HOP) as i64;
            let part = Columns::spaced(&self.clips[c].audio.mono, DEFAULT_BANDS, first, ATTACK_HOP, n).ok()?;
            for (k, col) in mean.iter_mut().enumerate() {
                col.iter_mut().zip(part.column(k)).for_each(|(a, x)| *a += *x as f64 / inst.len() as f64);
            }
        }
        let lift: Vec<f64> = mean
            .iter()
            .map(|col| (col.iter().zip(&base).map(|(x, b)| (x - b).max(0.0).powi(2)).sum::<f64>() / bands as f64).sqrt())
            .collect();
        let peak = lift[back..].iter().copied().fold(0.0, f64::max);
        let strong = (back..n).find(|&k| lift[k] >= 0.5 * peak)?;
        let start = (0..strong).rev().find(|&k| lift[k] < 0.3 * peak)? + 1;
        // la finestra comincia a sentire il suono quando ne copre la coda: l'attacco sta verso la sua fine
        let lead = (WINDOW_MS * 0.6 * RATE as f64 / 1000.0) as i64;
        Some((start as i64 - back as i64) * ATTACK_HOP as i64 + lead)
    }

    /// Stesso suono: gli scatti dell'uno cadono a distanza costante da quelli dell'altro.
    fn same_sound(&self, a: &Scored, b: &Scored) -> bool {
        let onsets = |s: &Scored| -> Vec<(usize, f64)> { self.matched(s).into_iter().map(|(c, _, i)| (c, Clip::onset(i))).collect() };
        let (mut x, mut y) = (onsets(a), onsets(b));
        if x.len() > y.len() {
            std::mem::swap(&mut x, &mut y);
        }
        let lags: Vec<f64> = x
            .iter()
            .flat_map(|&(c, t)| y.iter().filter(move |o| o.0 == c).map(move |o| o.1 - t))
            .filter(|l| l.abs() <= self.before)
            .collect();
        let together = lags.iter().map(|l| lags.iter().filter(|k| (*k - l).abs() <= SAME_SOUND_JITTER_MS).count()).max().unwrap_or(0);
        together as f64 >= 0.5 * x.len() as f64
    }

    fn distinct(&self, mut v: Vec<Scored>, max: usize) -> Vec<Scored> {
        v.sort_by(|a, b| b.eval.score.total_cmp(&a.eval.score));
        let mut out: Vec<Scored> = Vec::new();
        for s in v {
            if out.len() < max && s.eval.score > 0.0 && !out.iter().any(|o| self.same_sound(o, &s)) {
                out.push(s);
            }
        }
        out
    }

    fn measure(&self, s: Scored) -> Candidate {
        let hits = &s.eval.hits;
        let count = |held: bool| {
            let (mut k, mut n) = (0, 0);
            for (c, clip) in self.clips.iter().enumerate() {
                for m in (0..clip.marks.len()).filter(|&m| clip.marks[m].held == held) {
                    n += 1;
                    k += self.covered(hits, c, m) as usize;
                }
            }
            (k, n)
        };
        let matched = self.matched(&s);
        let mut delay: Vec<f64> = matched.iter().map(|&(c, m, i)| self.clips[c].marks[m].at - Clip::onset(i)).collect();
        delay.sort_by(f64::total_cmp);
        let q = |p: f64| delay.get(((delay.len().max(1) - 1) as f64 * p).round() as usize).copied().unwrap_or(f64::NAN);
        let (mut near_onsets, mut far_onsets) = (Vec::new(), Vec::new());
        for (c, clip) in self.clips.iter().enumerate() {
            let zones = clip.zones(self.before, 0.0);
            let at = |i: usize| clip.audio.time_of(Columns::start_sample(i).max(0) as f64);
            let mut near: Vec<usize> = matched.iter().filter(|h| h.0 == c).map(|h| h.2).collect();
            near.dedup();
            near_onsets.push(near.into_iter().map(at).collect());
            far_onsets.push(hits[c].iter().filter(|&&i| !inside(&zones, Clip::onset(i))).map(|&i| at(i)).collect::<Vec<f64>>());
        }
        let hours = self.clips.iter().map(Clip::duration).sum::<f64>() / 3_600_000.0;
        let (search, held) = (count(false), count(true));
        let far = far_onsets.iter().map(Vec::len).sum();
        Candidate {
            params: self.params(s.eval.threshold),
            score: s.eval.score,
            search,
            held,
            chance: s.eval.chance,
            far,
            far_per_hour: far as f64 / hours,
            delay: [q(0.1), q(0.5), q(0.9)],
            reliable: held.0 >= MIN_HELD && luck(held.1, held.0, s.eval.chance) < MAX_LUCK,
            near_onsets,
            far_onsets,
            pcm: s.pcm,
        }
    }
}

/// Cerca il suono comune prima dei segni delle sessioni. Errore se i segni sono meno di `MIN_MARKS`.
pub fn find(sessions: &[PathBuf], o: &Options) -> Result<Report, String> {
    let min_len = (30.0 + WINDOW_MS).ceil() as u32;
    if !(min_len..=2000).contains(&o.len_ms) {
        return Err(format!("--len deve stare in {min_len}-2000"));
    }
    if !(200..=5000).contains(&o.before_ms) {
        return Err("--before deve stare in 200-5000".into());
    }
    let prefix_ms = ((o.len_ms as f64 - WINDOW_MS) as u32 / 10 * 10 + 10).min(500);
    let mut clips = Vec::new();
    let mut n = 0;
    for dir in sessions {
        let r = Replay::open(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let audio = Session::of(&r, dir)?;
        let marks = session_marks(&r, o).into_iter().enumerate().map(|(i, at)| Mark { at, held: (n + i) % 3 == 2 }).collect::<Vec<_>>();
        drop(r);
        n += marks.len();
        let cols = Columns::new(&audio.mono, DEFAULT_BANDS)?;
        clips.push(Clip { norms: cols.norms(prefix_ms), audio, cols, marks });
    }
    if n < MIN_MARKS {
        let keys: Vec<&str> = o.buttons.iter().map(|b| b.name()).collect();
        return Err(format!(
            "solo {n} segni (testo «demo: {}», tasti {}): ne servono almeno {MIN_MARKS}. Registra ancora combattimenti con `ludus demo` e passa tutte le sessioni insieme.",
            o.mark_text,
            if keys.is_empty() { "nessuno".into() } else { keys.join(",") },
        ));
    }
    let f = Finder { clips, before: o.before_ms as f64, len_ms: o.len_ms, prefix_ms };
    let scored = parallel(&f.seeds(), |&(c, m, i)| f.score_at(c, m, Columns::start_sample(i), 0.05));
    let rough = f.distinct(scored.into_iter().flatten().collect(), 2 * MAX_RESULTS);
    let slots: Vec<std::sync::Mutex<Option<Scored>>> = rough.into_iter().map(|s| std::sync::Mutex::new(Some(s))).collect();
    let refined = parallel(&slots, |s| f.refine(s.lock().unwrap().take().expect("preso una volta")));
    let mut found: Vec<Candidate> = f.distinct(refined, MAX_RESULTS).into_iter().map(|s| f.measure(s)).collect();
    found.sort_by_key(|c| !c.reliable);
    Ok(Report { marks: n, found })
}

/// Scrive i campioni trovati: il migliore come `<out>`, gli altri come `<out>_2`, `<out>_3`… Niente se nessuno regge.
pub fn write(report: &Report, out: &Path) -> Result<Vec<PathBuf>, String> {
    let id = sample_id(out)?;
    if report.best().is_none() {
        return Ok(Vec::new());
    }
    let one = |(k, c): (usize, &Candidate)| {
        let name = if k == 0 { out.to_path_buf() } else { out.with_file_name(format!("{id}_{}", k + 1)) };
        write_sample(&name, &c.pcm, c.params).map(|p| p.0)
    };
    report.found.iter().enumerate().map(one).collect()
}

pub fn format(report: &Report, sessions: &[PathBuf]) -> String {
    let mut s = format!("{} segni: 2 su 3 per cercare, 1 su 3 tenuto da parte per la prova\n", report.marks);
    if !report.found.is_empty() {
        s += "n  ricerca  da parte  attesi a caso  soglia  lontani (/ora)  ritardo p10/p50/p90 ms  esito\n";
    }
    for (k, c) in report.found.iter().enumerate() {
        s += &format!(
            "{}  {:>3}/{:<3}  {:>3}/{:<4}  {:>11.0} %  {:>6.2}  {:>5} ({:>5.0})  {:>6.0}/{:.0}/{:.0}{:12}{}\n",
            k + 1,
            c.search.0,
            c.search.1,
            c.held.0,
            c.held.1,
            c.chance * 100.0,
            c.params.threshold,
            c.far,
            c.far_per_hour,
            c.delay[0],
            c.delay[1],
            c.delay[2],
            "",
            if c.reliable { "affidabile" } else { "non provato" },
        );
    }
    let Some(best) = report.best() else {
        s += "nessun suono affidabile: nessun candidato regge sui segni tenuti da parte. Servono più segni, o il suono non c'è.\n";
        return s;
    };
    s += "Un ritardo stabile (p10 e p90 vicini) è un buon indizio. Gli scatti lontani dai segni non sono per forza falsi: il\n\
          proprietario può non aver premuto. Conviene riascoltarli prima di alzare la soglia.\n";
    let list = |v: &[f64]| v.iter().map(|t| format!("{t:.0}")).collect::<Vec<_>>().join(",");
    for (dir, (near, far)) in sessions.iter().zip(best.near_onsets.iter().zip(&best.far_onsets)) {
        s += &format!("{}\n  inizi prima di un segno (per --marks): {}\n  inizi lontani dai segni: {}\n", dir.display(), list(near), list(far));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luck_is_the_binomial_tail() {
        assert!((luck(4, 3, 0.1) - 0.0037).abs() < 1e-9);
        assert!((luck(3, 1, 0.5) - 0.875).abs() < 1e-9);
        assert_eq!(luck(5, 2, 1.0), 1.0);
        assert_eq!(luck(5, 0, 0.3), 1.0);
    }

    #[test]
    fn buttons_are_parsed_or_refused() {
        assert_eq!(parse_buttons("R1,O").unwrap(), [Button::R1, Button::O]);
        assert!(parse_buttons("").unwrap().is_empty());
        assert!(parse_buttons("R9").is_err());
    }
}
