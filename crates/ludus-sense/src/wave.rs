//! Rilevatore di suoni a forma d'onda (`"method": "wave"` nel sidecar): correlazione normalizzata fra gli ultimi
//! `prefix_ms` dello stream e l'inizio del campione, entrambi passa-banda fra `bands` e ridotti a 16 kHz.
//!
//! Serve dove il log-mel non basta: un suono che il gioco ripete identico, sommato a musica e colpi (MISURE §«Zenless:
//! il suono d'attacco»: 2 su 38 col mel, 38 su 38 così). Il tempo e la fase contano: una voce o un suono che cambia
//! intonazione non si riconoscono. Puro, niente allocazioni in `push`; ~25 milioni di prodotti al secondo con 100 ms.

use crate::audio::{CHANNELS, RATE};
use crate::sound::{Hit, SoundParams};

const DECIM: usize = 3;
const WAVE_RATE: usize = RATE as usize / DECIM;
/// Sotto la metà di 16 kHz con margine per la pendenza del filtro.
const MAX_HZ: f32 = 7000.0;
/// Dopo uno scatto si tace per questo tempo: la correlazione di un suono intonato oscilla attorno al picco.
const HOLD: usize = WAVE_RATE / 5;
/// Energia media sotto cui lo stream è silenzio (−80 dB): il rapporto non vuol dire niente.
const SILENCE: f64 = 1e-8;

/// Biquad in forma diretta II trasposta.
#[derive(Clone, Copy)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    fn new(hz: f32, q: f32, high: bool) -> Biquad {
        let w = 2.0 * std::f32::consts::PI * hz / RATE as f32;
        let (alpha, c) = (w.sin() / (2.0 * q), w.cos());
        let a0 = 1.0 + alpha;
        let (edge, mid) = if high { ((1.0 + c) / 2.0, -(1.0 + c)) } else { ((1.0 - c) / 2.0, 1.0 - c) };
        Biquad { b: [edge / a0, mid / a0, edge / a0], a: [-2.0 * c / a0, (1.0 - alpha) / a0], z: [0.0; 2] }
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z = [self.b[1] * x - self.a[0] * y + self.z[1], self.b[2] * x - self.a[1] * y];
        y
    }
}

/// Passa-banda (Butterworth di quarto ordine per lato) e riduzione a 16 kHz.
#[derive(Clone, Copy)]
struct Front {
    filters: [Biquad; 4],
    phase: usize,
}

impl Front {
    fn new(lo: f32, hi: f32) -> Front {
        let q = [0.541_196_1, 1.306_563];
        Front { filters: [Biquad::new(lo, q[0], true), Biquad::new(lo, q[1], true), Biquad::new(hi, q[0], false), Biquad::new(hi, q[1], false)], phase: 0 }
    }

    fn run(&mut self, x: f32) -> Option<f32> {
        let y = self.filters.iter_mut().fold(x, |x, f| f.run(x));
        self.phase = (self.phase + 1) % DECIM;
        (self.phase == 0).then_some(y)
    }

    fn reset(&mut self) {
        self.filters.iter_mut().for_each(|f| f.z = [0.0; 2]);
        self.phase = 0;
    }
}

pub struct WaveMatcher {
    front: Front,
    /// Inizio del campione filtrato, norma 1.
    template: Vec<f32>,
    threshold: f32,
    /// Gli ultimi `n` campioni, scritti due volte (`pos` e `pos + n`): la finestra è sempre contigua.
    ring: Vec<f32>,
    pos: usize,
    energy: f64,
    filled: usize,
    hold: usize,
    last_score: f32,
}

impl WaveMatcher {
    pub fn new(sample: &[i16], params: SoundParams) -> Result<WaveMatcher, String> {
        let [lo, hi] = params.bands;
        let hi = hi.min(MAX_HZ);
        if !(lo > 0.0 && lo < hi) {
            return Err(format!("bands {lo}-{hi} Hz: col metodo wave servono 0 < minimo < massimo ≤ {MAX_HZ}"));
        }
        let n = params.prefix_ms as usize * WAVE_RATE / 1000;
        if sample.len() < n * DECIM {
            return Err(format!("campione di {} campioni, il prefisso di {} ms ne chiede {}", sample.len(), params.prefix_ms, n * DECIM));
        }
        let mut front = Front::new(lo, hi);
        let mut template: Vec<f32> = sample[..n * DECIM].iter().filter_map(|&s| front.run(s as f32 / 32768.0)).collect();
        front.reset();
        let norm = template.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm < 1e-3 {
            return Err("prefisso del campione vuoto fra le bande date".into());
        }
        template.iter_mut().for_each(|x| *x /= norm);
        Ok(WaveMatcher { front, threshold: params.threshold, ring: vec![0.0; 2 * n], template, pos: 0, energy: 0.0, filled: 0, hold: 0, last_score: 0.0 })
    }

    /// Come `sound::Matcher::push`. `last_score` diventa il massimo del blocco.
    pub fn push(&mut self, pcm: &[i16]) -> Option<Hit> {
        let n = self.template.len();
        let frames = pcm.len() / CHANNELS as usize;
        let mut hit = None;
        let mut best = 0f32;
        for (i, f) in pcm.as_chunks::<{ CHANNELS as usize }>().0.iter().enumerate() {
            let mono = f.iter().map(|&s| s as f32).sum::<f32>() / (CHANNELS as f32 * 32768.0);
            let Some(x) = self.front.run(mono) else { continue };
            self.energy += (x as f64).powi(2) - (self.ring[self.pos] as f64).powi(2);
            self.ring[self.pos] = x;
            self.ring[self.pos + n] = x;
            self.pos = (self.pos + 1) % n;
            self.filled = (self.filled + 1).min(n);
            self.hold = self.hold.saturating_sub(1);
            if self.filled < n || self.energy < SILENCE * n as f64 {
                continue;
            }
            let score = dot(&self.template, &self.ring[self.pos..self.pos + n]) / (self.energy as f32).sqrt();
            best = best.max(score);
            if score >= self.threshold && self.hold == 0 {
                self.hold = HOLD;
                let samples = n * DECIM + frames - 1 - i;
                hit.get_or_insert(Hit { score, onset_ago_ms: samples as f32 * 1000.0 / RATE as f32 });
            }
        }
        self.last_score = best;
        hit
    }

    pub fn reset(&mut self) {
        self.front.reset();
        self.ring.fill(0.0);
        (self.pos, self.filled, self.hold) = (0, 0, 0);
        (self.energy, self.last_score) = (0.0, 0.0);
    }

    pub fn last_score(&self) -> f32 {
        self.last_score
    }
}

/// A corsie, perché il compilatore vettorizzi (la somma di f32 in ordine non si può riordinare).
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let (a8, ar) = a.as_chunks::<8>();
    let (b8, br) = b.as_chunks::<8>();
    let mut acc = [0f32; 8];
    for (x, y) in a8.iter().zip(b8) {
        for k in 0..8 {
            acc[k] += x[k] * y[k];
        }
    }
    acc.iter().sum::<f32>() + ar.iter().zip(br).map(|(x, y)| x * y).sum::<f32>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::Method;

    const PARAMS: SoundParams = SoundParams { prefix_ms: 100, threshold: 0.3, bands: [1000.0, 7000.0], method: Method::Wave };

    fn noise(seed: u64, len: usize, amp: f32) -> Vec<i16> {
        let mut s = seed;
        (0..len)
            .map(|_| {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                ((s as f64 / u64::MAX as f64 * 2.0 - 1.0) as f32 * amp) as i16
            })
            .collect()
    }

    /// Istanti d'inizio trovati (ms), a blocchi da 10 ms.
    fn scan(m: &mut WaveMatcher, mono: &[i16]) -> Vec<f32> {
        let mut out = vec![];
        for (b, c) in mono.chunks(480).enumerate() {
            let st: Vec<i16> = c.iter().flat_map(|&x| [x, x]).collect();
            if let Some(h) = m.push(&st) {
                out.push((b * 480 + c.len()) as f32 / 48.0 - h.onset_ago_ms);
            }
        }
        out
    }

    /// Il caso vero: suono uguale sommato a un fondo più forte di lui. Il fondo da solo non fa scattare.
    #[test]
    fn trova_il_suono_sotto_un_fondo_piu_forte() {
        let cue = noise(7, 48 * 300, 3000.0);
        let mut mono = noise(99, 48_000 * 10, 6000.0);
        for at in [100_003, 250_001, 400_000] {
            cue.iter().enumerate().for_each(|(i, &x)| mono[at + i] += x);
        }
        let mut m = WaveMatcher::new(&cue, PARAMS).unwrap();
        let found = scan(&mut m, &mono);
        assert_eq!(found.len(), 3, "{found:?}");
        for (f, at) in found.iter().zip([100_003f32, 250_001.0, 400_000.0]) {
            assert!((f - at / 48.0).abs() < 2.0, "{f} contro {}", at / 48.0);
        }
    }

    #[test]
    fn il_silenzio_e_la_ripartenza_non_fanno_scattare() {
        let cue = noise(7, 48 * 300, 3000.0);
        let mut m = WaveMatcher::new(&cue, PARAMS).unwrap();
        assert!(scan(&mut m, &vec![0; 48_000]).is_empty());
        // mezzo suono, ripartenza, l'altra metà: non è il suono
        assert!(scan(&mut m, &cue[..2400]).is_empty());
        m.reset();
        assert!(scan(&mut m, &cue[2400..4800]).is_empty());
        m.reset();
        assert_eq!(scan(&mut m, &cue).len(), 1);
    }

    #[test]
    fn rifiuta_bande_e_campioni_che_non_reggono() {
        let cue = noise(7, 48 * 300, 3000.0);
        assert!(WaveMatcher::new(&cue, SoundParams { bands: [0.0, 7000.0], ..PARAMS }).is_err());
        assert!(WaveMatcher::new(&cue, SoundParams { bands: [7500.0, 8000.0], ..PARAMS }).is_err());
        assert!(WaveMatcher::new(&cue[..1000], PARAMS).is_err());
        assert!(WaveMatcher::new(&[0; 9600], PARAMS).is_err());
    }
}
