//! Rilevatore di suoni (DB.2, parametri in `handoff/traccia-d/FASE-B.md` §Rilevatore; campione in ARCHITETTURA §6).
//!
//! Puro e deterministico, niente rete né allocazioni nel ciclo: log-mel a 40 bande fra `bands`, finestra di Hann da
//! 1024 campioni, passo 480 (un blocco di `audio.rs`), media tolta per banda; il punteggio è la correlazione
//! normalizzata fra le ultime `prefix_ms / 10` colonne dello stream e le prime del campione. Scatta quando il
//! punteggio resta ≥ soglia per 2 colonne di fila, si riarma quando scende sotto soglia − 0,15.
//!
//! La colonna `k` del campione copre i campioni `[k·480, k·480 + 1024)`: la colonna dello stream allineata all'ultima
//! colonna del prefisso termina `(P − 1)·10 ms + 21,3 ms` dopo l'inizio del suono.

use std::collections::VecDeque;

use crate::audio::{CHANNELS, RATE};
use crate::wave::WaveMatcher;

const WIN: usize = 1024;
const HOP: usize = 480;
const BANDS: usize = 40;
/// Pavimento dell'energia per banda (PCM normalizzato a ±1): il silenzio digitale non domina la correlazione.
const FLOOR: f32 = 1e-7;
/// Gamma dinamica tenuta nel modello: 20 dB sotto il massimo, in log naturale dell'energia.
const TEMPLATE_DR: f32 = 2.0 * std::f32::consts::LN_10;
/// Sotto questa varianza la finestra è piatta (silenzio digitale) e resta solo l'errore di arrotondamento. Un rumore continuo
/// di ±1 su s16 sta sopra: minimo misurato 0,005 col prefisso di 50 ms, 0,016 con 100 ms.
const FLAT: f32 = 1e-3;
const REARM: f32 = 0.15;
const CONFIRM: u32 = 2;

/// Come si confronta il campione con lo stream (`method` nel sidecar).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    /// Spettro log-mel: regge piccole differenze fra un'occorrenza e l'altra, non un fondo forte.
    #[default]
    Mel,
    /// Forma d'onda (`wave.rs`): per suoni che si ripetono identici sotto musica e colpi.
    Wave,
}

/// Parametri del sidecar `<nome>.json` (`proto/schemas/sound.schema.json`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundParams {
    pub prefix_ms: u32,
    pub threshold: f32,
    /// [Hz minimo, Hz massimo] dei filtri mel.
    pub bands: [f32; 2],
    pub method: Method,
}

/// Uno scatto del rilevatore.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Correlazione della colonna che conferma lo scatto (∈ [−1, 1]).
    pub score: f32,
    /// Stima dei ms fra l'inizio del suono e l'ultimo campione passato a `push` (prima colonna sopra soglia presa
    /// come allineata).
    pub onset_ago_ms: f32,
}

/// Log-mel di una finestra: Hann, FFT radice 2, banco di filtri triangolari.
struct Frontend {
    hann: Vec<f32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
    /// Per banda: primo bin e pesi consecutivi.
    filters: Vec<(usize, Vec<f32>)>,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Frontend {
    fn new(lo: f32, hi: f32) -> Frontend {
        let hann = (0..WIN).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / WIN as f32).cos()).collect();
        let cos = (0..WIN / 2).map(|i| (2.0 * std::f64::consts::PI * i as f64 / WIN as f64).cos() as f32).collect();
        let sin = (0..WIN / 2).map(|i| -(2.0 * std::f64::consts::PI * i as f64 / WIN as f64).sin() as f32).collect();
        let mel = |f: f32| 2595.0 * (1.0 + f / 700.0).log10();
        let hz = |m: f32| 700.0 * (10f32.powf(m / 2595.0) - 1.0);
        let (m_lo, m_hi) = (mel(lo), mel(hi));
        let edges: Vec<f32> = (0..BANDS + 2).map(|i| hz(m_lo + (m_hi - m_lo) * i as f32 / (BANDS + 1) as f32)).collect();
        let bin_hz = RATE as f32 / WIN as f32;
        let filters = (0..BANDS)
            .map(|b| {
                let (l, c, r) = (edges[b], edges[b + 1], edges[b + 2]);
                let first = (l / bin_hz).ceil() as usize;
                let last = ((r / bin_hz).floor() as usize).min(WIN / 2);
                let w: Vec<f32> = (first..=last)
                    .map(|k| {
                        let f = k as f32 * bin_hz;
                        (if f <= c { (f - l) / (c - l) } else { (r - f) / (r - c) }).max(0.0)
                    })
                    .collect();
                if w.iter().any(|&x| x > 0.0) {
                    (first, w)
                } else {
                    // banda più stretta di un bin (basse frequenze): il bin più vicino al centro
                    (((c / bin_hz).round() as usize).min(WIN / 2), vec![1.0])
                }
            })
            .collect();
        Frontend { hann, cos, sin, filters, re: vec![0.0; WIN], im: vec![0.0; WIN] }
    }

    /// `frame`: `WIN` campioni normalizzati, in ordine.
    fn column(&mut self, frame: impl Iterator<Item = f32>, out: &mut [f32; BANDS]) {
        let bits = WIN.trailing_zeros();
        for (i, x) in frame.enumerate() {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            self.re[j] = x * self.hann[i];
            self.im[j] = 0.0;
        }
        let mut len = 2;
        while len <= WIN {
            let step = WIN / len;
            for start in (0..WIN).step_by(len) {
                for k in 0..len / 2 {
                    let (wr, wi) = (self.cos[k * step], self.sin[k * step]);
                    let (a, b) = (start + k, start + k + len / 2);
                    let tr = self.re[b] * wr - self.im[b] * wi;
                    let ti = self.re[b] * wi + self.im[b] * wr;
                    self.re[b] = self.re[a] - tr;
                    self.im[b] = self.im[a] - ti;
                    self.re[a] += tr;
                    self.im[a] += ti;
                }
            }
            len *= 2;
        }
        for (o, (first, w)) in out.iter_mut().zip(&self.filters) {
            let e: f32 = w.iter().enumerate().map(|(i, &wi)| wi * (self.re[first + i].powi(2) + self.im[first + i].powi(2))).sum();
            *o = (e / WIN as f32 + FLOOR).ln();
        }
    }
}

fn frontend(bands: [f32; 2]) -> Result<Frontend, String> {
    let [lo, hi] = bands;
    if !(0.0..hi).contains(&lo) || hi > RATE as f32 / 2.0 {
        return Err(format!("bands {lo}-{hi} Hz fuori da 0-{} Hz", RATE / 2));
    }
    Ok(Frontend::new(lo, hi))
}

/// Il prefisso di un campione pronto per la correlazione: `cols × BANDS` per colonna, media tolta per banda e norma 1.
pub struct Template {
    data: Vec<f32>,
    cols: usize,
}

impl Template {
    /// `sample`: PCM s16 mono 48 kHz. Errore come in `Matcher::new`.
    pub fn new(sample: &[i16], params: SoundParams) -> Result<Template, String> {
        Self::with_frontend(&mut frontend(params.bands)?, sample, params.prefix_ms)
    }

    fn with_frontend(fe: &mut Frontend, sample: &[i16], prefix_ms: u32) -> Result<Template, String> {
        let cols = (prefix_ms / 10).max(1) as usize;
        let need = (cols - 1) * HOP + WIN;
        if sample.len() < need {
            return Err(format!("campione di {} campioni, il prefisso di {prefix_ms} ms ne chiede {need}", sample.len()));
        }
        let mut data = vec![0.0; cols * BANDS];
        let mut col = [0.0; BANDS];
        for k in 0..cols {
            fe.column(sample[k * HOP..k * HOP + WIN].iter().map(|&s| s as f32 / 32768.0), &mut col);
            data[k * BANDS..(k + 1) * BANDS].copy_from_slice(&col);
        }
        Self::normalized(data)
    }

    fn normalized(mut data: Vec<f32>) -> Result<Template, String> {
        let cols = data.len() / BANDS;
        // il campione è pulito, lo stream no: la struttura del campione oltre `TEMPLATE_DR` sotto il suo massimo (code della
        // finestra, armoniche deboli) il rumore la copre, e correlarci sopra abbassa il punteggio
        let top = data.iter().copied().fold(f32::MIN, f32::max);
        data.iter_mut().for_each(|x| *x = x.max(top - TEMPLATE_DR));
        for b in 0..BANDS {
            let mean = (0..cols).map(|k| data[k * BANDS + b]).sum::<f32>() / cols as f32;
            (0..cols).for_each(|k| data[k * BANDS + b] -= mean);
        }
        let norm = data.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm < 1e-3 {
            return Err("prefisso del campione piatto: nessuna struttura su cui correlare".into());
        }
        data.iter_mut().for_each(|x| *x /= norm);
        Ok(Template { data, cols })
    }
}

/// Scatto e riarmo sulla sequenza dei punteggi.
struct Trigger {
    threshold: f32,
    armed: bool,
    run: u32,
}

impl Trigger {
    fn new(threshold: f32) -> Trigger {
        Trigger { threshold, armed: true, run: 0 }
    }

    fn step(&mut self, score: f32) -> bool {
        if !self.armed {
            if score < self.threshold - REARM {
                self.armed = true;
            }
            return false;
        }
        if score < self.threshold {
            self.run = 0;
            return false;
        }
        self.run += 1;
        if self.run < CONFIRM {
            return false;
        }
        self.run = 0;
        self.armed = false;
        true
    }
}

/// Un audio intero in colonne log-mel, per correlarci offline molti campioni: stesse colonne, stesso punteggio e stessi
/// scatti di un `Matcher` che riceve lo stesso audio a blocchi.
pub struct Columns {
    data: Vec<f32>,
}

impl Columns {
    pub fn new(mono: &[i16], bands: [f32; 2]) -> Result<Columns, String> {
        Self::spaced(mono, bands, Self::start_sample(0), HOP, mono.len() / HOP)
    }

    /// `n` colonne ogni `hop` campioni, la prima dal campione `first`; fuori dall'audio è silenzio.
    pub fn spaced(mono: &[i16], bands: [f32; 2], first: i64, hop: usize, n: usize) -> Result<Columns, String> {
        let mut fe = frontend(bands)?;
        let mut data = vec![0.0; n * BANDS];
        for (k, out) in data.as_chunks_mut::<BANDS>().0.iter_mut().enumerate() {
            let start = first + (k * hop) as i64;
            let at = |i: i64| usize::try_from(i).ok().and_then(|i| mono.get(i)).map_or(0.0, |&s| s as f32 / 32768.0);
            fe.column((start..start + WIN as i64).map(at), out);
        }
        Ok(Columns { data })
    }

    /// Primo campione coperto dalla colonna `i` dello stream (negativo all'inizio: la finestra parte piena di zeri).
    pub fn start_sample(i: usize) -> i64 {
        ((i + 1) * HOP) as i64 - WIN as i64
    }

    pub fn len(&self) -> usize {
        self.data.len() / BANDS
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// La colonna `i`: log dell'energia per banda.
    pub fn column(&self, i: usize) -> &[f32] {
        &self.data[i * BANDS..(i + 1) * BANDS]
    }

    /// Il campione che comincia alla colonna `i`.
    pub fn template(&self, i: usize, prefix_ms: u32) -> Result<Template, String> {
        let cols = (prefix_ms / 10).max(1) as usize;
        let part = self.data.get(i * BANDS..(i + cols) * BANDS).ok_or("campione oltre la fine dell'audio")?;
        Template::normalized(part.to_vec())
    }

    /// Per ogni finestra di `prefix_ms` (indice = prima colonna) l'inverso della norma, comune a tutti i campioni; 0 se piatta.
    pub fn norms(&self, prefix_ms: u32) -> Vec<f32> {
        let cols = (prefix_ms / 10).max(1) as usize;
        (0..(self.len() + 1).saturating_sub(cols))
            .map(|i| {
                let w = self.data[i * BANDS..(i + cols) * BANDS].as_chunks::<BANDS>().0;
                let mut mean = [0.0; BANDS];
                w.iter().for_each(|c| mean.iter_mut().zip(c).for_each(|(m, x)| *m += x / cols as f32));
                let var: f32 = w.iter().map(|c| c.iter().zip(&mean).map(|(x, m)| (x - m).powi(2)).sum::<f32>()).sum();
                if var > FLAT { var.sqrt().recip() } else { 0.0 }
            })
            .collect()
    }

    /// Punteggi di `t` sulle finestre `range` (indice = prima colonna), `norms` dello stesso prefisso.
    pub fn scores(&self, t: &Template, norms: &[f32], range: std::ops::Range<usize>) -> Vec<f32> {
        range.map(|i| dot(&t.data, &self.data[i * BANDS..(i + t.cols) * BANDS]) * norms[i]).collect()
    }
}

/// A corsie: la somma in ordine di `iter().sum()` non si vettorizza.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut acc = [0f32; 16];
    for (x, y) in a.chunks_exact(16).zip(b.chunks_exact(16)) {
        for i in 0..16 {
            acc[i] += x[i] * y[i];
        }
    }
    let tail = a.len() / 16 * 16;
    acc.iter().sum::<f32>() + a[tail..].iter().zip(&b[tail..]).map(|(x, y)| x * y).sum::<f32>()
}

/// Scatti del rilevatore su una sequenza di punteggi: indice della prima finestra sopra soglia, che comincia
/// all'inizio stimato del suono (come `Hit::onset_ago_ms`).
pub fn fires(scores: &[f32], threshold: f32) -> Vec<usize> {
    let mut t = Trigger::new(threshold);
    (0..scores.len()).filter(|&i| t.step(scores[i])).map(|i| i + 1 - CONFIRM as usize).collect()
}

/// Rilevatore di un campione su uno stream a blocchi, col metodo scelto dal sidecar.
pub enum Matcher {
    Mel(Box<MelMatcher>),
    Wave(WaveMatcher),
}

impl Matcher {
    /// `sample`: PCM s16 mono 48 kHz (il `.wav` del campione).
    pub fn new(sample: &[i16], params: SoundParams) -> Result<Matcher, String> {
        Ok(match params.method {
            Method::Mel => Matcher::Mel(Box::new(MelMatcher::new(sample, params)?)),
            Method::Wave => Matcher::Wave(WaveMatcher::new(sample, params)?),
        })
    }

    /// `pcm`: s16 interleaved a `audio::CHANNELS` canali, mediato in mono; ritorna il primo scatto del blocco.
    pub fn push(&mut self, pcm: &[i16]) -> Option<Hit> {
        match self {
            Matcher::Mel(m) => m.push(pcm),
            Matcher::Wave(m) => m.push(pcm),
        }
    }

    /// Torna come appena costruito, senza allocare.
    pub fn reset(&mut self) {
        match self {
            Matcher::Mel(m) => m.reset(),
            Matcher::Wave(m) => m.reset(),
        }
    }

    pub fn last_score(&self) -> f32 {
        match self {
            Matcher::Mel(m) => m.last_score(),
            Matcher::Wave(m) => m.last_score(),
        }
    }
}

pub struct MelMatcher {
    fe: Frontend,
    template: Vec<f32>,
    cols: usize,
    trigger: Trigger,
    ring: Vec<f32>,
    pos: usize,
    pending: usize,
    history: VecDeque<[f32; BANDS]>,
    last_score: f32,
}

impl MelMatcher {
    /// `sample`: PCM s16 mono 48 kHz (il `.wav` del campione). Errore se i parametri non reggono o se il prefisso è
    /// più lungo del campione o piatto.
    pub fn new(sample: &[i16], params: SoundParams) -> Result<MelMatcher, String> {
        let mut fe = frontend(params.bands)?;
        let Template { data: template, cols } = Template::with_frontend(&mut fe, sample, params.prefix_ms)?;
        Ok(MelMatcher {
            fe,
            template,
            cols,
            trigger: Trigger::new(params.threshold),
            ring: vec![0.0; WIN],
            pos: 0,
            pending: 0,
            history: VecDeque::with_capacity(cols + 1),
            last_score: 0.0,
        })
    }

    /// `pcm`: s16 interleaved a `audio::CHANNELS` canali (il blocco di `AudioSource`, di solito 480 frame), mediato in
    /// mono. Lunghezza qualsiasi purché multipla di `CHANNELS`; ritorna il primo scatto del blocco.
    pub fn push(&mut self, pcm: &[i16]) -> Option<Hit> {
        let frames = pcm.len() / CHANNELS as usize;
        let mut hit = None;
        for (i, f) in pcm.as_chunks::<{ CHANNELS as usize }>().0.iter().enumerate() {
            let mono = f.iter().map(|&s| s as f32).sum::<f32>() / (CHANNELS as f32 * 32768.0);
            self.ring[self.pos] = mono;
            self.pos = (self.pos + 1) % WIN;
            self.pending += 1;
            if self.pending == HOP {
                self.pending = 0;
                if let Some(score) = self.step() {
                    if hit.is_none() {
                        let after = frames - 1 - i;
                        let samples = (self.cols - 1) * HOP + WIN + (CONFIRM as usize - 1) * HOP + after;
                        hit = Some(Hit { score, onset_ago_ms: samples as f32 * 1000.0 / RATE as f32 });
                    }
                }
            }
        }
        hit
    }

    /// Torna come appena costruito, senza allocare: dopo un buco nello stream la storia e il disarmo non valgono più.
    pub fn reset(&mut self) {
        self.ring.fill(0.0);
        self.history.clear();
        (self.pos, self.pending) = (0, 0);
        self.trigger = Trigger::new(self.trigger.threshold);
        self.last_score = 0.0;
    }

    /// Punteggio dell'ultima colonna (0 finché lo stream non ha `prefix_ms` di colonne).
    pub fn last_score(&self) -> f32 {
        self.last_score
    }

    /// Nuova colonna: punteggio e stato dello scatto; `Some(score)` se scatta ora.
    fn step(&mut self) -> Option<f32> {
        let mut col = [0.0; BANDS];
        let (ring, pos) = (&self.ring, self.pos);
        self.fe.column(ring[pos..].iter().chain(&ring[..pos]).copied(), &mut col);
        if self.history.len() == self.cols {
            self.history.pop_front();
        }
        self.history.push_back(col);
        if self.history.len() < self.cols {
            return None;
        }
        // il modello ha media nulla per banda: Σ t·(x − media) = Σ t·x
        let mut dot = 0.0;
        let mut var = 0.0;
        for b in 0..BANDS {
            let mean = self.history.iter().map(|c| c[b]).sum::<f32>() / self.cols as f32;
            for (k, c) in self.history.iter().enumerate() {
                dot += self.template[k * BANDS + b] * c[b];
                var += (c[b] - mean).powi(2);
            }
        }
        let score = if var > FLAT { dot / var.sqrt() } else { 0.0 };
        self.last_score = score;
        self.trigger.step(score).then_some(score)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    const PARAMS: SoundParams = SoundParams { prefix_ms: 100, threshold: 0.5, bands: [200.0, 8000.0], method: Method::Mel };

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn unit(&mut self) -> f64 {
            (self.next() >> 11) as f64 / (1u64 << 53) as f64
        }
        fn gauss(&mut self) -> f64 {
            let u = self.unit().max(1e-300);
            (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * self.unit()).cos()
        }
    }

    /// Chirp lineare `f0 → f1` in 400 ms con due armoniche, attacco 5 ms e coda 30 ms, picco ≈ 0,3 del fondo scala.
    fn chirp(f0: f64, f1: f64) -> Vec<f64> {
        let n = RATE as usize * 400 / 1000;
        let dur = n as f64 / RATE as f64;
        (0..n)
            .map(|i| {
                let t = i as f64 / RATE as f64;
                let phase = 2.0 * std::f64::consts::PI * (f0 * t + (f1 - f0) * t * t / (2.0 * dur));
                let env = (t / 0.005).min(1.0) * ((dur - t) / 0.03).min(1.0);
                0.3 * env * (phase.sin() + 0.5 * (2.0 * phase).sin() + 0.25 * (3.0 * phase).sin()) / 1.75
            })
            .collect()
    }

    fn to_i16(x: f64) -> i16 {
        (x * 32767.0).round().clamp(-32768.0, 32767.0) as i16
    }

    fn power(x: &[f64]) -> f64 {
        x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64
    }

    fn sample() -> Vec<i16> {
        chirp(500.0, 3000.0).into_iter().map(to_i16).collect()
    }

    #[test]
    fn reset_matcher_behaves_like_a_new_one() {
        let mut mono = vec![0.0; 4800];
        mono.extend(chirp(500.0, 3000.0));
        let mut fresh = Matcher::new(&sample(), PARAMS).unwrap();
        let (want, ..) = run(&mut fresh, &mono);
        assert!(!want.is_empty(), "il campione pulito si riconosce");

        // interrotto appena scattato (disarmato, storia piena) e a metà di una colonna
        let mut used = Matcher::new(&sample(), PARAMS).unwrap();
        let (hits, ..) = run(&mut used, &mono[..want[0].0]);
        assert_eq!(hits.len(), 1);
        used.push(&[1000; 100 * CHANNELS as usize]);
        used.reset();
        assert_eq!(used.last_score(), 0.0);
        let (got, ..) = run(&mut used, &mono);
        assert_eq!(got, want);
        assert_eq!(used.last_score(), fresh.last_score());
    }

    /// Spinge `mono` duplicato sui canali a blocchi da 480 frame; ritorna gli scatti (campione dopo il blocco,
    /// `onset_ago_ms`), il punteggio più alto tenuto per 2 colonne di fila e il tempo per blocco.
    fn run(m: &mut Matcher, mono: &[f64]) -> (Vec<(usize, f32)>, f32, Vec<Duration>) {
        let mut hits = Vec::new();
        let mut best = f32::MIN;
        let mut prev = f32::MIN;
        let mut cost = Vec::with_capacity(mono.len() / HOP);
        let mut block = Vec::with_capacity(HOP * CHANNELS as usize);
        for (b, chunk) in mono.chunks(HOP).enumerate() {
            block.clear();
            chunk.iter().for_each(|&x| block.extend(std::iter::repeat_n(to_i16(x), CHANNELS as usize)));
            let t = Instant::now();
            let hit = m.push(&block);
            cost.push(t.elapsed());
            // un blocco = una colonna: il punteggio che regge 2 colonne di fila è quello che conta per lo scatto
            best = best.max(m.last_score().min(prev));
            prev = m.last_score();
            if let Some(h) = hit {
                hits.push((b * HOP + chunk.len(), h.onset_ago_ms));
            }
        }
        (hits, best, cost)
    }

    fn noise_sigma(snr_db: f64) -> f64 {
        (power(&chirp(500.0, 3000.0)) / 10f64.powf(snr_db / 10.0)).sqrt()
    }

    #[test]
    fn sound_detected_in_noise_within_prefix_plus_30ms() {
        let clean = chirp(500.0, 3000.0);
        let limit = (PARAMS.prefix_ms as usize + 30) * RATE as usize / 1000;
        for snr in [0.0, 10.0] {
            let sigma = noise_sigma(snr);
            let mut rng = Rng(0x5eed_0000 + snr as u64);
            let trials = 100;
            let (mut ok, mut early, mut lat, mut worst, mut err) = (0, 0, Vec::new(), f32::MAX, 0f64);
            for _ in 0..trials {
                let onset = RATE as usize / 2 + (rng.next() % 960) as usize;
                let len = onset + clean.len() + RATE as usize / 2;
                let mut x: Vec<f64> = (0..len).map(|_| sigma * rng.gauss()).collect();
                x[onset..onset + clean.len()].iter_mut().zip(&clean).for_each(|(a, b)| *a += b);
                let mut m = Matcher::new(&sample(), PARAMS).unwrap();
                let (hits, best, _) = run(&mut m, &x);
                worst = worst.min(best);
                early += hits.iter().filter(|h| h.0 < onset).count();
                if let Some(&(h, est)) = hits.iter().find(|h| h.0 >= onset) {
                    if h - onset <= limit {
                        ok += 1;
                        let real = (h - onset) as f64 * 1000.0 / RATE as f64;
                        lat.push(real);
                        err = err.max((est as f64 - real).abs());
                    }
                }
            }
            lat.sort_by(f64::total_cmp);
            let rate = ok as f64 / trials as f64;
            println!(
                "SNR {snr} dB: rilevati {ok}/{trials} ({:.0} %) entro {} ms, latenza min {:.1} mediana {:.1} max {:.1} ms, scatti prima dell'inizio {early}, punteggio su 2 colonne più basso fra le prove {worst:.3}",
                rate * 100.0,
                PARAMS.prefix_ms + 30,
                lat.first().unwrap_or(&f64::NAN),
                lat.get(lat.len() / 2).unwrap_or(&f64::NAN),
                lat.last().unwrap_or(&f64::NAN),
            );
            println!("SNR {snr} dB: errore massimo di Hit::onset_ago_ms {err:.1} ms");
            assert!(rate >= 0.95, "SNR {snr} dB: {rate}");
            assert!(err <= 20.0, "SNR {snr} dB: onset_ago_ms sbaglia di {err} ms");
            assert_eq!(early, 0, "SNR {snr} dB: scatti prima del suono");
        }
    }

    #[test]
    fn digital_silence_scores_zero() {
        // colonne tutte uguali: la varianza è solo errore di arrotondamento, e divisa per quello ogni campione scattava
        for (f0, f1) in [(500.0, 3000.0), (3000.0, 500.0)] {
            let sample: Vec<i16> = chirp(f0, f1).into_iter().map(to_i16).collect();
            for prefix_ms in [50, 100, 200, 370] {
                let params = SoundParams { prefix_ms, ..PARAMS };
                let (hits, best, _) = run(&mut Matcher::new(&sample, params).unwrap(), &[0.0; RATE as usize]);
                assert!(hits.is_empty() && best == 0.0, "{f0}-{f1} Hz, prefisso {prefix_ms} ms: {hits:?}, punteggio {best}");
                let silence = Columns::new(&[0; RATE as usize], params.bands).unwrap();
                assert!(silence.norms(prefix_ms).iter().all(|n| *n == 0.0), "prefisso {prefix_ms} ms: offline");
            }
        }
    }

    #[test]
    fn sound_ten_minutes_of_noise_never_fires_and_block_cost() {
        let sigma = noise_sigma(0.0);
        let mut rng = Rng(0x0000_5eed);
        let x: Vec<f64> = (0..RATE as usize * 600).map(|_| sigma * rng.gauss()).collect();
        let mut m = Matcher::new(&sample(), PARAMS).unwrap();
        let (hits, best, mut cost) = run(&mut m, &x);
        cost.sort();
        let mean = cost.iter().sum::<Duration>() / cost.len() as u32;
        let profile = if cfg!(debug_assertions) { "debug" } else { "release" };
        println!(
            "10 min di rumore: {} scatti, punteggio massimo su 2 colonne {best:.3}; costo per blocco ({profile}) medio {:?}, p99 {:?}, max {:?}",
            hits.len(),
            mean,
            cost[cost.len() * 99 / 100],
            cost[cost.len() - 1],
        );
        assert!(hits.is_empty());
        assert!(mean <= Duration::from_millis(1), "costo medio {mean:?}");
    }

    #[test]
    fn sound_ten_minutes_of_a_similar_sound_never_fires() {
        // stesso timbro e durata, glissando al contrario, ogni secondo, nel rumore a 10 dB
        let other = chirp(3000.0, 500.0);
        let sigma = noise_sigma(10.0);
        let mut rng = Rng(0x0dd5_5eed);
        let mut x: Vec<f64> = (0..RATE as usize * 600).map(|_| sigma * rng.gauss()).collect();
        for start in (0..x.len() - other.len()).step_by(RATE as usize) {
            x[start..start + other.len()].iter_mut().zip(&other).for_each(|(a, b)| *a += b);
        }
        let mut m = Matcher::new(&sample(), PARAMS).unwrap();
        let (hits, best, _) = run(&mut m, &x);
        println!("10 min di suono simile: {} scatti, punteggio massimo su 2 colonne {best:.3}", hits.len());
        assert!(hits.is_empty());
    }

    #[test]
    fn columns_score_and_fire_like_the_matcher() {
        let sigma = noise_sigma(5.0);
        let mut rng = Rng(0xc01_5eed);
        let mut x: Vec<f64> = (0..RATE as usize * 8 + 123).map(|_| sigma * rng.gauss()).collect();
        for start in [200, 48_000, 101_234, 200_007, 300_000] {
            x[start..start + 19_200].iter_mut().zip(chirp(500.0, 3000.0)).for_each(|(a, b)| *a += b);
        }
        let mono: Vec<i16> = x.iter().map(|&v| to_i16(v)).collect();
        let mut m = Matcher::new(&sample(), PARAMS).unwrap();
        let (mut live, mut hits) = (Vec::new(), Vec::new());
        for (b, chunk) in mono.chunks_exact(HOP).enumerate() {
            let block: Vec<i16> = chunk.iter().flat_map(|&s| [s; CHANNELS as usize]).collect();
            if let Some(h) = m.push(&block) {
                hits.push(((b + 1) * HOP) as f32 - h.onset_ago_ms * 48.0);
            }
            live.push(m.last_score());
        }
        let cols = Columns::new(&mono, PARAMS.bands).unwrap();
        let norms = cols.norms(PARAMS.prefix_ms);
        let batch = cols.scores(&Template::new(&sample(), PARAMS).unwrap(), &norms, 0..norms.len());
        assert_eq!(batch.len(), live.len() - 9);
        batch.iter().zip(&live[9..]).for_each(|(a, b)| assert!((a - b).abs() < 1e-4, "{a} {b}"));
        let onsets: Vec<f32> = fires(&batch, PARAMS.threshold).into_iter().map(|i| Columns::start_sample(i) as f32).collect();
        assert!(hits.len() >= 4, "{hits:?}");
        assert_eq!(onsets.len(), hits.len());
        onsets.iter().zip(&hits).for_each(|(a, b)| assert!((a - b).abs() < 1.0, "{a} {b}"));
    }

    #[test]
    fn sound_rejects_bad_params() {
        assert!(Matcher::new(&sample()[..2000], PARAMS).is_err());
        assert!(Matcher::new(&sample(), SoundParams { bands: [8000.0, 200.0], ..PARAMS }).is_err());
        assert!(Matcher::new(&vec![0; 20_000], PARAMS).is_err());
    }
}
