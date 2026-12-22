//! Effetto visibile di un input: confronto fra il frame prima dell'azione e quello dopo, senza sapere quale
//! schermata è (decisione del proprietario, sessione 6: occhi generici al posto delle regole per schermata).
//!
//! Il fuoco della UI PS5 è un riquadro con bordo chiaro: spostandolo, dove arriva l'immagine schiarisce e da dove
//! parte si scurisce. La destinazione è quindi la zona connessa più grande dei punti schiariti, l'origine quella
//! dei punti scuriti. A 320×180 il bordo (1-2 px a 1280) sparisce nella riduzione: si lavora a 640×360.

use std::borrow::Cow;

use image::{imageops, GrayImage};
use serde::{Deserialize, Serialize};

use crate::screens::Roi;

const W: u32 = 640;
const H: u32 = 360;
/// Differenza di grigio che conta come cambio: sotto, rumore di compressione e luce animata dello sfondo.
pub const DIFF_T: i16 = 30;
/// Frazione di punti cambiati oltre cui è un'altra schermata (home → store: 35 %; fuoco spostato: 0,6-1,6 %).
pub const SCREEN_FRAC: f32 = 0.15;
/// Punti minimi (a 640×360) di una zona del fuoco: l'orologio e il rumore fanno zone da 10-20 punti.
pub const MIN_ZONE: usize = 80;
/// Distanza (in punti) entro cui due punti cambiati stanno nella stessa zona: unisce le lettere di una riga.
const GAP: i32 = 2;
/// Unione più larga per il fuoco piccolo di un tasto (~21×21 punti): il suo bordo sottile si spezza in frammenti.
const GAP_KEY: i32 = 8;
/// Punti minimi di una zona recuperata con `GAP_KEY`: vale solo se l'altro lato ha una zona piena di forma simile.
pub const MIN_ZONE_PAIRED: usize = 40;
/// Bordo del riquadro del fuoco: una riga più chiara di `BOX_T` dei punti a 2 sopra e sotto (a 640×360) su almeno
/// `BOX_LEN` punti; il lato opposto basta più chiaro di `BOX_T_WEAK` (riquadro pieno: il bordo alto si stacca poco
/// dall'interno chiaro, c03 snap-0012).
const BOX_T: i16 = 25;
const BOX_T_WEAK: i16 = 10;
/// Soglia del lato debole contro il solo esterno: il bordo in basso del riquadro sotto il fascio di luce delle
/// Impostazioni supera l'esterno di 7-13 punti (fixture bordo-b35).
const BOX_T_EDGE: i16 = 6;
const BOX_LEN: i32 = 40;
/// Altezza minima del riquadro (a 640×360): sotto, due righe di testo sottolineate o barre di avanzamento.
const BOX_MIN_H: i32 = 12;
const BOX_MAX_H: i32 = 120;
/// Frazione dell'interno del riquadro cambiata oltre cui il fuoco è su un'altra voce anche se il riquadro è fermo
/// (la lista scorre sotto il fuoco).
const BOX_INNER_FRAC: f32 = 0.02;
/// Il riquadro dell'ultima voce delle Impostazioni lampeggia (contorno ↔ riquadro pieno) al ↓ che non sposta nulla: i
/// cambi stanno tutti sul bordo («fuori» 0 punti in 5 coppie su 5, sessione 27), mentre quando il fuoco si sposta il
/// vecchio riquadro che si spegne è fuori dal nuovo (22-90 % dei cambi). Fuori al più 1/`OUTSIDE_DIV` = fuoco fermo.
const OUTSIDE_DIV: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    /// Nessun cambio visibile: l'input può essersi perso (o il fuoco era già al bordo).
    None,
    /// Il fuoco si è spostato (o è entrato in un elemento): `to` è la sua zona.
    Focus,
    /// Cambiata gran parte dello schermo: un'altra schermata o una sovrapposizione.
    Screen,
    /// Cambi piccoli senza una zona chiara (animazioni, testo che si aggiorna).
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    pub kind: EffectKind,
    /// Frazione di punti cambiati, 0-1.
    pub frac: f32,
    /// Zona dove l'immagine schiarisce (arrivo del fuoco), in coordinate logiche 1280×720.
    pub to: Option<Roi>,
    /// Zona dove l'immagine scurisce (partenza del fuoco).
    pub from: Option<Roi>,
}

fn work(img: &GrayImage) -> Cow<'_, GrayImage> {
    if img.dimensions() == (W, H) {
        Cow::Borrowed(img)
    } else {
        Cow::Owned(imageops::resize(img, W, H, imageops::FilterType::Triangle))
    }
}

/// Zona connessa più grande della maschera: (punti, riquadro logico 1280×720).
fn largest_zone(mask: &[bool], gap: i32) -> Option<(usize, Roi)> {
    let (w, h) = (W as i32, H as i32);
    let mut seen = vec![false; mask.len()];
    let mut best: Option<(usize, Roi)> = None;
    let mut stack = Vec::new();
    for start in 0..mask.len() {
        if !mask[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let (mut n, mut x0, mut y0, mut x1, mut y1) = (0usize, w, h, 0, 0);
        while let Some(i) = stack.pop() {
            let (x, y) = ((i as i32) % w, (i as i32) / w);
            n += 1;
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            for dy in -gap..=gap {
                for dx in -gap..=gap {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        continue;
                    }
                    let j = (ny * w + nx) as usize;
                    if mask[j] && !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        if best.as_ref().is_none_or(|b| n > b.0) {
            let s = 1280 / W as i32;
            best = Some((n, [(x0 * s) as u32, (y0 * s) as u32, ((x1 - x0 + 1) * s) as u32, ((y1 - y0 + 1) * s) as u32]));
        }
    }
    best
}

/// Zona piccola ma di dimensioni dello stesso ordine di `other` (anche metà riquadro: dove il fuoco arriva da un lato il bordo cambia solo da una parte) (il fuoco di un tasto, il cui bordo sottile si spezza): senza
/// una zona piena sull'altro lato, o con una forma diversa, è rumore e non conta.
fn paired_zone(mask: &[bool], other: Option<Roi>) -> Option<Roi> {
    let o = other?;
    let (n, z) = largest_zone(mask, GAP_KEY)?;
    let close = |a: u32, b: u32| a <= b * 2 && b <= a * 2;
    (n >= MIN_ZONE_PAIRED && close(z[2], o[2]) && close(z[3], o[3])).then_some(z)
}

/// Righe chiare di 1-2 punti: orizzontali (`vertical` falso) o verticali.
fn thin_lines(g: &GrayImage, t: i16, vertical: bool) -> Vec<bool> {
    edge_lines(g, t, t, vertical)
}

/// Righe più chiare di `ta` punti dal lato prima (sopra o a sinistra) e di `tb` dal lato dopo.
fn edge_lines(g: &GrayImage, ta: i16, tb: i16, vertical: bool) -> Vec<bool> {
    let (w, h) = (W as i32, H as i32);
    let px = |x: i32, y: i32| i16::from(g.as_raw()[(y * w + x) as usize]);
    let mut m = vec![false; (W * H) as usize];
    for y in 0..h {
        for x in 0..w {
            let (a, b) = if vertical { ((x - 2, y), (x + 2, y)) } else { ((x, y - 2), (x, y + 2)) };
            if a.0 < 0 || a.1 < 0 || b.0 >= w || b.1 >= h {
                continue;
            }
            let v = px(x, y);
            m[(y * w + x) as usize] = v - px(a.0, a.1) > ta && v - px(b.0, b.1) > tb;
        }
    }
    m
}

/// Tratti orizzontali lunghi almeno `BOX_LEN` (buchi fino a 2 punti uniti): (y, x0, x1).
fn runs(m: &[bool]) -> Vec<(i32, i32, i32)> {
    let w = W as i32;
    let mut out = Vec::new();
    for y in 0..H as i32 {
        let row = &m[(y * w) as usize..((y + 1) * w) as usize];
        let mut x = 0;
        while x < w {
            if !row[x as usize] {
                x += 1;
                continue;
            }
            let (x0, mut last) = (x, x);
            while x < w && x - last <= 3 {
                if row[x as usize] {
                    last = x;
                }
                x += 1;
            }
            if last - x0 + 1 >= BOX_LEN {
                out.push((y, x0, last));
            }
        }
    }
    out
}

/// Riquadro del fuoco nel frame (bordo chiaro su quattro lati, il più largo), in coordinate logiche 1280×720.
/// Nelle liste che scorrono (Impostazioni da Audio in giù) il riquadro resta fermo e la voce cambia sotto: la zona
/// del cambio fra due frame sono le righe di testo spostate, non il fuoco (MISURE §Varianza, c03).
pub fn focus_box(img: &GrayImage) -> Option<Roi> {
    widest_box(&focus_boxes(img))
}

/// Il primo dei più larghi, come prima che i candidati uscissero tutti.
fn widest_box(boxes: &[Roi]) -> Option<Roi> {
    boxes.iter().copied().fold(None, |best: Option<Roi>, r| if best.is_none_or(|b| r[2] > b[2]) { Some(r) } else { best })
}

/// Tutti i riquadri con bordo chiaro su quattro lati (candidati di `focus_box`), in coordinate logiche 1280×720.
pub fn focus_boxes(img: &GrayImage) -> Vec<Roi> {
    let g = work(img);
    let strong = runs(&thin_lines(&g, BOX_T, false));
    if strong.is_empty() {
        return Vec::new();
    }
    // Il lato debole si confronta solo con l'esterno: nel riquadro pieno l'interno schiarisce verso destra e il bordo
    // in basso ne esce per metà (226 punti su 440, fixture bordo-b35), sotto la sovrapposizione richiesta.
    let below = runs(&edge_lines(&g, 0, BOX_T_EDGE, false));
    let above = runs(&edge_lines(&g, BOX_T_EDGE, 0, false));
    let v = thin_lines(&g, BOX_T_WEAK, true);
    let w = W as i32;
    let side = |lo: i32, hi: i32, top: i32, bot: i32| {
        let ys = top + (bot - top) / 4..=bot - (bot - top) / 4;
        let n = ys.clone().count().max(1);
        let hit = ys.filter(|&y| (lo.max(0)..hi.min(w)).any(|x| v[(y * w + x) as usize])).count();
        hit as f32 / n as f32 >= 0.5
    };
    let mut all = Vec::new();
    for &(y1, a0, a1) in &strong {
        for &(y2, b0, b1) in below.iter().filter(|r| r.0 > y1).chain(above.iter().filter(|r| r.0 < y1)) {
            let hgt = (y2 - y1).abs();
            if !(BOX_MIN_H..=BOX_MAX_H).contains(&hgt) || ((a0 - b0).abs() > 6 && (a1 - b1).abs() > 6) {
                continue;
            }
            let overlap = a1.min(b1) - a0.max(b0) + 1;
            if (overlap as f32) < 0.6 * ((a1 - a0).max(b1 - b0) + 1) as f32 {
                continue;
            }
            let (top, bot) = (y1.min(y2), y1.max(y2));
            let (x0, x1) = if a1 - a0 >= b1 - b0 { (a0, a1) } else { (b0, b1) };
            if !side(x0 - 8, x0 + 3, top, bot) || !side(x1 - 2, x1 + 9, top, bot) {
                continue;
            }
            let s = 1280 / W as i32;
            all.push([(x0 * s) as u32, (top * s) as u32, ((x1 - x0 + 1) * s) as u32, ((bot - top + 1) * s) as u32]);
        }
    }
    all
}

/// Il più largo dei riquadri spariti e il più largo di quelli comparsi, se non si toccano.
fn moved_box(before: &[Roi], after: &[Roi]) -> Option<(Roi, Roi)> {
    let near = |p: &Roi, q: &Roi| p.iter().zip(q).all(|(u, v)| u.abs_diff(*v) <= 6);
    let widest = |a: &[Roi], b: &[Roi]| {
        a.iter().filter(|p| !b.iter().any(|q| near(p, q))).fold(None, |m: Option<Roi>, r| if m.is_none_or(|m| r[2] > m[2]) { Some(*r) } else { m })
    };
    let (gone, new) = (widest(before, after)?, widest(after, before)?);
    disjoint(gone, new).then_some((gone, new))
}

/// Due riquadri senza punti in comune.
fn disjoint(a: Roi, b: Roi) -> bool {
    a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1]
}

/// Punti cambiati fuori da `r` (logico) allargato di 3 punti.
fn outside(mask: &[bool], r: Roi) -> usize {
    let s = 1280 / W;
    let (x0, y0) = ((r[0] / s).saturating_sub(3), (r[1] / s).saturating_sub(3));
    let (x1, y1) = ((r[0] + r[2]) / s + 3, (r[1] + r[3]) / s + 3);
    let inside = |i: usize| {
        let (x, y) = (i as u32 % W, i as u32 / W);
        (x0..x1).contains(&x) && (y0..y1).contains(&y)
    };
    mask.iter().enumerate().filter(|&(i, m)| *m && !inside(i)).count()
}

/// Frazione dei punti cambiati dentro `r` (logico), 3 punti di margine per non contare il bordo.
fn inner_changed(mask: &[bool], r: Roi) -> f32 {
    let s = 1280 / W;
    let (x0, y0) = (r[0] / s + 3, r[1] / s + 3);
    let (x1, y1) = ((r[0] + r[2]) / s, (r[1] + r[3]) / s);
    if x1 <= x0 + 3 || y1 <= y0 + 3 {
        return 0.0;
    }
    let (x1, y1) = (x1 - 3, y1 - 3);
    let n = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| mask[(y * W + x) as usize]).count();
    n as f32 / ((x1 - x0) * (y1 - y0)) as f32
}

/// Effetto fra `before` e `after` (grigi di qualunque dimensione, stesso inquadramento).
pub fn effect(before: &GrayImage, after: &GrayImage) -> Effect {
    let (a, b) = (work(before), work(after));
    let n = (W * H) as usize;
    let mut up = vec![false; n];
    let mut down = vec![false; n];
    let mut changed = 0usize;
    for (i, (pa, pb)) in a.as_raw().iter().zip(b.as_raw()).enumerate() {
        let d = i16::from(*pb) - i16::from(*pa);
        up[i] = d > DIFF_T;
        down[i] = d < -DIFF_T;
        changed += usize::from(up[i] || down[i]);
    }
    let frac = changed as f32 / n as f32;
    if frac >= SCREEN_FRAC {
        return Effect { kind: EffectKind::Screen, frac, to: None, from: None };
    }
    if changed >= MIN_ZONE {
        let mask: Vec<bool> = up.iter().zip(&down).map(|(u, d)| *u || *d).collect();
        let still = |r: Roi| inner_changed(&mask, r) < BOX_INNER_FRAC && outside(&mask, r) * OUTSIDE_DIV <= changed;
        let none = Effect { kind: EffectKind::None, frac, to: None, from: None };
        let (boxes_a, boxes_b) = (focus_boxes(&a), focus_boxes(&b));
        let prev = widest_box(&boxes_a);
        if let Some(bx) = widest_box(&boxes_b) {
            if inner_changed(&mask, bx) >= BOX_INNER_FRAC {
                let from = prev.filter(|f| *f != bx);
                return Effect { kind: EffectKind::Focus, frac, to: Some(bx), from };
            }
            // f22-dump-36b a96: → da «Giochi» a «Contenuti multimediali» accende il contorno attorno a un testo già chiaro
            // (interno fermo) mentre il carosello sotto scorre; le zone di cambio davano un pezzo del carosello.
            // Un riquadro che c'è solo dopo e uno che c'era solo prima, in posti diversi, sono il fuoco che si è spostato;
            // i riquadri presenti in tutti e due (riquadri fermi più larghi del fuoco, 1020,544 in a101) non contano.
            if let Some((p, q)) = moved_box(&boxes_a, &boxes_b) {
                return Effect { kind: EffectKind::Focus, frac, to: Some(q), from: Some(p) };
            }
            // varianza-16/17 c03: ↓ sull'ultima voce lascia il riquadro dov'era e i cambi piccoli altrove (luce dello
            // sfondo, barra di scorrimento) uscivano come «fuoco spostato» in zone di pochi punti.
            if prev.is_some_and(|p| p.iter().zip(&bx).all(|(u, v)| u.abs_diff(*v) <= 6)) || still(bx) {
                return none;
            }
        } else if prev.is_some_and(|p| outside(&mask, p) * OUTSIDE_DIV <= changed) {
            // Riquadro solo prima e cambi solo dentro di esso: un fuoco spostato si accenderebbe fuori. Qui l'interno
            // non conta: il riquadro pieno schiarisce l'interno oltre DIFF_T (fixture bordo-a20).
            return none;
        }
    }
    let mut to = largest_zone(&up, GAP).filter(|z| z.0 >= MIN_ZONE).map(|z| z.1);
    let mut from = largest_zone(&down, GAP).filter(|z| z.0 >= MIN_ZONE).map(|z| z.1);
    if to.is_none() {
        to = paired_zone(&up, from);
    } else if from.is_none() {
        from = paired_zone(&down, to);
    }
    let kind = match (to, changed) {
        (Some(_), _) => EffectKind::Focus,
        (None, 0..MIN_ZONE) => EffectKind::None,
        (None, _) => EffectKind::Other,
    };
    Effect { kind, frac, to, from }
}
