//! Condizione `red_cross`: almeno due rette rosse sottili che attraversano l'immagine e si incrociano attorno a un punto
//! (in Zenless il mirino di un drone o la croce d'attacco sul personaggio). `color` non lo esprime: conta i pixel e non sa
//! se stanno su una retta. Si lavora a 640×360 per punto più vicino, come le registrazioni, perché una soglia scelta lì
//! valga dal vivo. Numeri e soglie: docs/MISURE.md, «Mirini dei droni».

use crate::rule::Roi;

const W: usize = 640;
const H: usize = 360;
/// Un pixel è «retta» se il suo rosso (R − G) supera di tanto quello a `SIDE` pixel dai due lati: le macchie larghe no.
const SIDE: usize = 3;
const EDGE: i16 = 8;
/// Rette provate: ogni grado, a distanza dal punto fino a `RHO_MAX`, campionate ogni `STEP` fino a `REACH` (pixel a 640×360).
const RHO_MAX: i32 = 60;
const RHO_STEP: usize = 2;
const REACH: i32 = 300;
const STEP: i32 = 4;
/// Attorno al punto c'è il personaggio, che copre le rette.
const GAP: i32 = 24;
/// Sotto tanti campioni dentro la roi una retta non dice nulla.
const MIN_SAMPLES: u32 = 30;
/// Due angoli più vicini sono la stessa retta.
const APART_DEG: usize = 12;
/// I campioni si leggono a passate intercalate: una retta vuota si abbandona dopo pochi, ovunque sia il buco.
const PASSES: i32 = 8;

struct Line {
    deg: u8,
    x0: i32,
    y0: i32,
    dx: i32,
    dy: i32,
    samples: u32,
    /// Campioni dentro la roi, che è convessa: un solo tratto (posizione `k`·`STEP` − `REACH`).
    from: u16,
    to: u16,
}

pub(crate) struct Cross {
    lines: Vec<Line>,
    threshold: f64,
    roi: [usize; 4],
    red: Vec<i16>,
    lit: Vec<bool>,
}

fn fixed(v: f64) -> i32 {
    (v * 65536.0).round() as i32
}

impl Line {
    /// Posizione nell'immagine del campione `k`; `None` se sta sotto il personaggio.
    #[inline(always)]
    fn at(&self, k: i32) -> Option<(i32, i32)> {
        let s = k * STEP - REACH;
        (s.abs() >= GAP).then(|| ((self.x0 + s * self.dx + 0x8000) >> 16, (self.y0 + s * self.dy + 0x8000) >> 16))
    }
}

impl Cross {
    /// `at` e `roi` nel frame logico 1280×720; `tilt`: gradi ammessi fra ogni retta e l'asse (orizzontale o verticale) più vicino.
    pub fn new(at: [u32; 2], roi: Roi, threshold: f64, tilt: [u32; 2]) -> Cross {
        let roi = [roi[0], roi[1], (roi[0] + roi[2]).min(1280), (roi[1] + roi[3]).min(720)].map(|v| v as i32 / 2);
        let inside = |(x, y): (i32, i32)| x >= roi[0] && x < roi[2] && y >= roi[1] && y < roi[3];
        let (cx, cy) = (f64::from(at[0]) / 2.0, f64::from(at[1]) / 2.0);
        let mut lines = Vec::new();
        for deg in (0..180u32).filter(|d| (tilt[0]..=tilt[1]).contains(&(d % 90).min(90 - d % 90))) {
            let (sin, cos) = f64::from(deg).to_radians().sin_cos();
            for rho in (-RHO_MAX..=RHO_MAX).step_by(RHO_STEP).map(f64::from) {
                let mut l = Line { deg: deg as u8, x0: fixed(cx - sin * rho), y0: fixed(cy + cos * rho), dx: fixed(cos), dy: fixed(sin), samples: 0, from: 0, to: 0 };
                let mut seen = (0..=2 * REACH / STEP).filter(|&k| l.at(k).is_some_and(inside));
                let Some(from) = seen.next() else { continue };
                let (n, to) = seen.fold((1, from), |(n, _), k| (n + 1, k));
                (l.samples, l.from, l.to) = (n, from as u16, to as u16);
                if l.samples >= MIN_SAMPLES {
                    lines.push(l);
                }
            }
        }
        Cross { lines, threshold, roi: roi.map(|v| v as usize), red: vec![0; W * H], lit: vec![false; W * H] }
    }

    /// `true` se almeno due rette ad `APART_DEG` gradi l'una dall'altra sono accese per almeno `threshold` della lunghezza.
    pub fn matches(&mut self, width: u32, height: u32, bgrx: &[u8]) -> bool {
        if width == 0 || height == 0 || (bgrx.len() as u64 / 4) < u64::from(width) * u64::from(height) {
            return false;
        }
        self.trace(width as usize, height as usize, bgrx);
        let mut on = [false; 180];
        // le rette sono in ordine d'angolo: alla prima coppia abbastanza aperta la risposta è già decisa
        for l in &self.lines {
            let b = usize::from(l.deg);
            if on[b] || !self.crossed(l) {
                continue;
            }
            on[b] = true;
            if (b.saturating_sub(180 - APART_DEG)..(b + 1).saturating_sub(APART_DEG)).any(|a| on[a]) {
                return true;
            }
        }
        false
    }

    fn crossed(&self, l: &Line) -> bool {
        let mut spare = l.samples - (self.threshold * f64::from(l.samples)).ceil() as u32;
        for pass in 0..PASSES {
            let mut off = 0;
            let mut s = (i32::from(l.from) + pass) * STEP - REACH;
            // come `Line::at`, a somme: è il ciclo più caldo
            let (mut x, mut y) = (l.x0 + s * l.dx + 0x8000, l.y0 + s * l.dy + 0x8000);
            while s <= i32::from(l.to) * STEP - REACH {
                if s.abs() >= GAP {
                    off += u32::from(!self.lit[(y >> 16) as usize * W + (x >> 16) as usize]);
                }
                s += PASSES * STEP;
                x += PASSES * STEP * l.dx;
                y += PASSES * STEP * l.dy;
            }
            match spare.checked_sub(off) {
                Some(left) => spare = left,
                None => return false,
            }
        }
        true
    }

    /// Riempie `lit` con i pixel di retta dentro la roi, ingrossati di uno verso destra e verso il basso.
    fn trace(&mut self, width: usize, height: usize, bgrx: &[u8]) {
        let [x0, y0, x1, y1] = self.roi;
        // un pixel in più per l'ingrossamento, `SIDE` per i vicini
        let (ex0, ey0) = (x0.saturating_sub(1).max(SIDE), y0.saturating_sub(1).max(SIDE));
        let (ex1, ey1) = (x1.min(W - SIDE), y1.min(H - SIDE));
        for y in ey0 - SIDE..ey1 + SIDE {
            let src = &bgrx[(y * height / H) * width * 4..][..width * 4];
            for (x, r) in self.red[y * W..][..W].iter_mut().enumerate() {
                let p = &src[(x * width / W) * 4..][..4];
                *r = i16::from(p[2]) - i16::from(p[1]);
            }
        }
        self.lit.fill(false);
        for y in ey0..ey1 {
            for x in ex0..ex1 {
                let i = y * W + x;
                let v = self.red[i] - EDGE;
                let across = |d: usize| v > self.red[i - d] && v > self.red[i + d];
                if across(SIDE) || across(SIDE * W) {
                    self.lit[i] = true;
                    self.lit[i + 1] = true;
                    self.lit[i + W] = true;
                }
            }
        }
    }
}
