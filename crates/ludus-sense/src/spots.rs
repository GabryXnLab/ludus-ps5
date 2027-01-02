//! Cifre di un solo colore che nascono grandi e si rimpiccioliscono: il numero del danno ricevuto (docs/MISURE.md §DB.15).
//! Qui le macchie di un'immagine e la nascita di una cifra; quali macchie sono un colpo lo decide chi impara
//! (`harness/src/ludus/damage_number.py`), che vede anche dopo. Le soglie sono del gioco: `games/<gioco>/damage_number.json`.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

/// Soglie a 640×360; gli intervalli comprendono gli estremi.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpotSpec {
    /// Righe guardate: prima compresa, ultima esclusa.
    pub rows: [usize; 2],
    pub red_over: i16,
    pub red_green_over: i16,
    pub red_blue_over: i16,
    pub blue_green_over: i16,
    pub green_under: i16,
    pub height: [usize; 2],
    pub width: [usize; 2],
    pub min_area: usize,
    /// Un punto del bordo è scuro se il suo canale più alto sta sotto.
    pub dark_under: u8,
    pub min_dark: f64,
    pub born: Born,
}

/// Una cifra appena nata: gli stessi numeri di `damage_number.py`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Born {
    pub height: [usize; 2],
    pub max_width: usize,
    pub min_dark: f64,
    pub red: [u8; 2],
    pub green: [u8; 2],
    pub blue: [u8; 2],
    /// Le cifre dello stesso numero escono una alla volta, entro questi ms.
    pub settle_ms: u64,
}

/// `[y, x, altezza, larghezza, area, quota di bordo scuro, rosso, verde, blu]`, come le scrive `games/zzz/analisi/numero.py`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spot(pub usize, pub usize, pub usize, pub usize, pub usize, pub f64, pub u8, pub u8, pub u8);

/// Le macchie di un'immagine RGB larga `w`.
pub fn spots(spec: &SpotSpec, rgb: &[u8], w: usize) -> Vec<Spot> {
    let px = rgb.as_chunks::<3>().0;
    let (y0, y1) = (spec.rows[0], spec.rows[1].min(px.len() / w));
    let lit = |p: &[u8; 3]| {
        let [r, g, b] = p.map(i16::from);
        r > spec.red_over && g < spec.green_under && r - g > spec.red_green_over && r - b > spec.red_blue_over && b - g > spec.blue_green_over
    };
    let mut out = Vec::new();
    // 0 = niente, 1 = da visitare, poi il numero della macchia
    let mut label: Vec<u32> = Vec::new();
    let (mut stack, mut area, mut next) = (Vec::new(), Vec::new(), 1);
    for start in y0 * w..y1 * w {
        if label.is_empty() {
            if !lit(&px[start]) {
                continue;
            }
            // quasi tutte le immagini non hanno niente: la mappa si riempie solo dal primo punto acceso
            label = vec![0; y1 * w];
            (start..y1 * w).filter(|&i| lit(&px[i])).for_each(|i| label[i] = 1);
        }
        if label[start] != 1 {
            continue;
        }
        next += 1;
        label[start] = next;
        stack.push(start);
        area.clear();
        let (mut top, mut left, mut bottom, mut right) = (usize::MAX, usize::MAX, 0, 0);
        while let Some(i) = stack.pop() {
            area.push(i);
            let (y, x) = (i / w, i % w);
            (top, left, bottom, right) = (top.min(y), left.min(x), bottom.max(y), right.max(x));
            for ny in y.saturating_sub(1).max(y0)..(y + 2).min(y1) {
                for nx in x.saturating_sub(1)..(x + 2).min(w) {
                    if label[ny * w + nx] == 1 {
                        label[ny * w + nx] = next;
                        stack.push(ny * w + nx);
                    }
                }
            }
        }
        let (h, wide, n) = (bottom - top + 1, right - left + 1, area.len());
        if !within(h, spec.height) || !within(wide, spec.width) || n < spec.min_area {
            continue;
        }
        // il bordo: i punti a distanza 2 dalla macchia
        let near = |y: usize, x: usize, d: usize| {
            (y.saturating_sub(d).max(y0)..(y + d + 1).min(y1)).any(|ny| (x.saturating_sub(d)..(x + d + 1).min(w)).any(|nx| label[ny * w + nx] == next))
        };
        let (mut ring, mut dark) = (0u32, 0u32);
        for y in top.saturating_sub(2).max(y0)..(bottom + 3).min(y1) {
            for x in left.saturating_sub(2)..(right + 3).min(w) {
                if near(y, x, 2) && !near(y, x, 1) {
                    ring += 1;
                    dark += u32::from(px[y * w + x].iter().all(|&c| c < spec.dark_under));
                }
            }
        }
        let share = (f64::from(dark) / f64::from(ring) * 100.0).round_ties_even() / 100.0;
        if ring > 0 && share >= spec.min_dark {
            let mean = |c: usize| (area.iter().map(|&i| u64::from(px[i][c])).sum::<u64>() / n as u64) as u8;
            out.push(Spot(top, left, h, wide, n, share, mean(0), mean(1), mean(2)));
        }
    }
    out
}

fn within<T: PartialOrd>(v: T, [lo, hi]: [T; 2]) -> bool {
    lo <= v && v <= hi
}

/// Le ultime immagini con macchie, per sapere se una cifra sta nascendo.
#[derive(Default)]
pub struct Births {
    seen: VecDeque<(u64, Vec<Spot>)>,
    last: Option<u64>,
}

impl Births {
    /// `true` se in questa immagine nasce un numero nuovo. Le immagini senza macchie si possono non passare.
    pub fn push(&mut self, b: &Born, t_ms: u64, spots: &[Spot]) -> bool {
        let before = || self.seen.iter().filter(|(t, _)| t_ms.saturating_sub(*t) <= 150).flat_map(|(_, s)| s);
        let born = spots.iter().any(|s| {
            within(s.2, b.height)
                && s.3 <= b.max_width
                && s.5 >= b.min_dark
                && within(s.6, b.red)
                && within(s.7, b.green)
                && within(s.8, b.blue)
                && !before().any(|q| 10 * q.2 >= 8 * s.2 && close(q, s, 12))
        });
        self.seen.push_back((t_ms, spots.to_vec()));
        if self.seen.len() > 4 {
            self.seen.pop_front();
        }
        let new = born && self.last.is_none_or(|l| t_ms.saturating_sub(l) > b.settle_ms);
        if born {
            self.last = Some(t_ms);
        }
        new
    }
}

/// Centri a non più di `px` pixel, in verticale e in orizzontale.
fn close(a: &Spot, b: &Spot, px: usize) -> bool {
    let far = |p: usize, l: usize, q: usize, m: usize| (2 * p + l).abs_diff(2 * q + m) > 2 * px;
    !far(a.0, a.2, b.0, b.2) && !far(a.1, a.3, b.1, b.3)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 640;
    const RED: [u8; 3] = [149, 14, 42];

    fn spec() -> SpotSpec {
        serde_json::from_str(
            r#"{"rows":[40,330],"red_over":110,"red_green_over":85,"red_blue_over":60,"blue_green_over":-12,"green_under":85,
                "height":[6,34],"width":[3,30],"min_area":14,"dark_under":62,"min_dark":0.25,
                "born":{"height":[15,18],"max_width":26,"min_dark":0.45,"red":[130,162],"green":[5,19],"blue":[26,48],"settle_ms":200}}"#,
        )
        .unwrap()
    }

    /// Sfondo chiaro, con rettangoli `[y, x, altezza, larghezza]` rossi; `edge` = con il bordo nero attorno.
    fn image(boxes: &[[usize; 4]], edge: bool) -> Vec<u8> {
        let mut px = vec![[200u8; 3]; W * 360];
        let mut fill = |[y, x, h, w]: [usize; 4], c| (y..y + h).for_each(|j| px[j * W + x..][..w].fill(c));
        for &[y, x, h, w] in boxes {
            if edge {
                fill([y - 3, x - 3, h + 6, w + 6], [10; 3]);
            }
        }
        boxes.iter().for_each(|&b| fill(b, RED));
        px.concat()
    }

    #[test]
    fn a_dark_edged_digit_is_a_spot_and_the_rest_is_not() {
        let found = spots(&spec(), &image(&[[100, 300, 16, 8]], true), W);
        assert_eq!(found, [Spot(100, 300, 16, 8, 128, 1.0, 149, 14, 42)]);
        for (why, boxes, edge) in [
            ("senza bordo nero", [100, 300, 16, 8], false),
            ("troppo larga", [100, 300, 16, 31], true),
            ("troppo bassa", [100, 300, 5, 8], true),
            ("fuori dalle righe guardate", [335, 300, 16, 8], true),
        ] {
            assert!(spots(&spec(), &image(&[boxes], edge), W).is_empty(), "{why}");
        }
    }

    #[test]
    fn corners_join_and_image_sides_are_safe() {
        // due rettangoli che si toccano solo di spigolo sono una macchia
        assert_eq!(spots(&spec(), &image(&[[100, 300, 8, 4], [108, 304, 8, 4]], true), W).len(), 1);
        let mut px = image(&[], false);
        for y in 314..330 {
            for x in 632..640 {
                px[(y * W + x) * 3..][..3].copy_from_slice(&RED);
            }
        }
        assert!(spots(&spec(), &px, W).is_empty());
    }

    #[test]
    fn a_number_is_born_once() {
        let (b, mut births) = (spec().born, Births::default());
        let digit = |y, x, h| Spot(y, x, h, 8, 60, 0.7, 149, 14, 42);
        assert!(births.push(&b, 1000, &[digit(100, 300, 16)]));
        assert!(!births.push(&b, 1033, &[digit(101, 300, 15)]), "è la stessa");
        assert!(!births.push(&b, 1066, &[digit(102, 300, 9), digit(100, 312, 16)]), "seconda cifra dello stesso numero");
        assert!(births.push(&b, 1400, &[digit(100, 300, 16)]), "numero nuovo nello stesso posto");
        assert!(!births.push(&b, 2000, &[digit(100, 300, 9)]), "già piccola");
    }
}
