//! Il massimo (o il minimo) che un personaggio può avere con pezzi perfetti: la scelta migliore di disposizione, principali e tiri su
//! tutti i posti, coi set obbligatori. È un limite **valido**: dove semplifica, ammette di più, quindi «impossibile» è vero davvero.
//! Oltre tre richieste insieme le scelte sono troppe: si guardano a due a due, e tutte insieme con una prova per pesi che ammette di più.
//! Due richieste che si contendono gli stessi posti si guardano insieme: di ogni posto restano le scelte che nessun'altra batte.

use std::collections::BTreeMap;

use crate::goal::{Bases, SetBase, Stats};
use crate::model::Gear;
use crate::partial::{alone, shift};
use crate::profile::{GameProfile, Growth, SlotDef};
use crate::total::Shown;

const NEAR: f64 = 1e-9;
/// Richieste di cui si tengono tutte le scelte.
pub(crate) const EXACT: usize = 3;
/// Pesi provati, e quanto ognuno si sposta verso la richiesta più lontana.
const TURNS: usize = 300;
const PULL: f64 = 0.5;
/// Oltre [`EXACT`] richieste, in quante parti si divide ciò che un totale può valere: ogni prova costa decine di millisecondi.
const FINE: f64 = 128.0;

pub(crate) struct Reach<'a> {
    pub profile: &'a GameProfile,
    pub bases: &'a Bases,
    pub shown: &'a Shown,
    pub axes: &'a [String],
    /// Il totale senza pezzi.
    pub bare: &'a [f64],
    pub worn: &'a [&'a Gear],
    /// Slot → principali ammesse. Uno slot assente o vuoto le ammette tutte.
    pub mains: &'a BTreeMap<String, Vec<String>>,
    pub sets: &'a [(String, usize)],
}

/// Una scelta: quanto può dare al più a ogni totale, e quanto gli dà comunque.
#[derive(Clone, Debug, PartialEq)]
struct Way {
    most: Vec<f64>,
    least: Vec<f64>,
}

impl Way {
    fn plus(&self, other: &Self) -> Self {
        let sum = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x + y).collect();
        Self { most: sum(&self.most, &other.most), least: sum(&self.least, &other.least) }
    }
}

/// Una principale con ciò che il posto dà comunque, e il tiro più alto di ogni secondaria che serve.
struct Main {
    fixed: Vec<f64>,
    rolls: Vec<Vec<f64>>,
}

impl Main {
    /// I tiri che valgono di più coi pesi `up`: le secondarie migliori, e tutti i tiri in più sulla prima.
    fn lucky(&self, up: &[f64], lines: usize, boosts: usize) -> Way {
        let value = |r: &[f64]| r.iter().zip(up).map(|(v, k)| v * k).sum::<f64>();
        let mut rolls: Vec<(f64, &Vec<f64>)> = self.rolls.iter().map(|r| (value(r), r)).collect();
        rolls.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut most = self.fixed.clone();
        for (n, (_, roll)) in rolls.into_iter().take(lines).enumerate() {
            let times = if n == 0 { boosts + 1 } else { 1 };
            most.iter_mut().zip(roll).for_each(|(a, v)| *a += v * times as f64);
        }
        Way { most, least: self.fixed.clone() }
    }
}

impl Reach<'_> {
    /// Esiste una scelta con ogni totale fra `low` e `high`.
    pub fn possible(&self, low: &[f64], high: &[f64]) -> Result<bool, String> {
        // Le scelte tengono minimo e massimo separati: un minimo oltre il massimo non lo vedrebbero.
        if low.iter().zip(high).any(|(l, h)| l > h) {
            return Ok(false);
        }
        let asked: Vec<usize> = (0..low.len()).filter(|n| low[*n] > f64::NEG_INFINITY || high[*n] < f64::INFINITY).collect();
        if asked.len() <= EXACT {
            return Ok(!self.ends(low, high)?.is_empty());
        }
        // Chi è rispettato comunque non è una richiesta: lasciarlo sposterebbe i pesi.
        let (mut low, mut high, free) = (low.to_vec(), high.to_vec(), (vec![f64::NEG_INFINITY; low.len()], vec![f64::INFINITY; low.len()]));
        for n in &asked {
            if low[*n] > f64::NEG_INFINITY && self.best(*n, true, &free.0, &free.1)?.is_some_and(|v| low[*n] <= v) {
                low[*n] = f64::NEG_INFINITY;
            }
            if high[*n] < f64::INFINITY && self.best(*n, false, &free.0, &free.1)?.is_some_and(|v| high[*n] >= v) {
                high[*n] = f64::INFINITY;
            }
        }
        let (low, high) = (low.as_slice(), high.as_slice());
        let left = |n: &usize| low[*n] > f64::NEG_INFINITY || high[*n] < f64::INFINITY;
        if !asked.iter().all(left) {
            return self.possible(low, high);
        }
        for (i, a) in asked.iter().enumerate() {
            for b in &asked[i + 1..] {
                let only = |all: &[f64], none: f64| (0..all.len()).map(|n| if n == *a || n == *b { all[n] } else { none }).collect::<Vec<_>>();
                if self.ends(&only(low, f64::NEG_INFINITY), &only(high, f64::INFINITY))?.is_empty() {
                    return Ok(false);
                }
            }
        }
        self.balanced(low, high)
    }

    /// Falso = provato che non si può: dando a ogni richiesta un peso, nemmeno la scelta che le accontenta di più in tutto arriva alla
    /// somma che chi le rispetta tutte supererebbe. I pesi si spostano verso ciò che manca; se non bastano si ammette.
    fn balanced(&self, low: &[f64], high: &[f64]) -> Result<bool, String> {
        let slots = self.profile.slots.iter().map(|s| self.posts(s, low)).collect::<Result<Vec<_>, _>>()?;
        let bonuses = self.bonuses(low, high)?;
        // Ogni richiesta in quote di ciò che la separa dal totale senza pezzi.
        let unit = |goal: f64, bare: f64| 1.0 / (goal - bare).abs().max(1.0);
        let mins = (0..low.len()).filter(|n| low[*n] > f64::NEG_INFINITY).map(|n| (n, true, low[n], unit(low[n], self.bare[n])));
        let maxs = (0..low.len()).filter(|n| high[*n] < f64::INFINITY).map(|n| (n, false, high[n], unit(high[n], self.bare[n])));
        let asked: Vec<(usize, bool, f64, f64)> = mins.chain(maxs).collect();
        let mut pulls = vec![0.0f64; asked.len()];
        for _ in 0..TURNS {
            let top = pulls.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let weights: Vec<f64> = pulls.iter().map(|p| (p - top).exp()).collect();
            let (mut up, mut down) = (vec![0.0; low.len()], vec![0.0; low.len()]);
            asked.iter().zip(&weights).for_each(|((n, min, _, unit), w)| *(if *min { &mut up[*n] } else { &mut down[*n] }) += w * unit);
            let value = |w: &Way| w.most.iter().zip(&up).map(|(v, k)| v * k).sum::<f64>() - w.least.iter().zip(&down).map(|(v, k)| v * k).sum::<f64>();
            let best = |all: &mut dyn Iterator<Item = Way>| all.map(|w| (value(&w), w)).reduce(|a, b| if b.0 > a.0 { b } else { a }).map(|b| b.1);
            let each: Vec<Option<Way>> = slots.iter().map(|(worn, mains, lines, boosts)| best(&mut worn.iter().cloned().chain(mains.iter().map(|m| m.lucky(&up, *lines, *boosts))))).collect();
            let Some(set) = best(&mut bonuses.iter().cloned()) else { return Ok(false) };
            let start = set.plus(&Way { most: self.bare.to_vec(), least: self.bare.to_vec() });
            let Some(pick) = best(&mut self.shapes(&each).into_iter().map(|w| w.plus(&start))) else { return Ok(false) };
            let miss: Vec<f64> = asked.iter().map(|(n, min, goal, unit)| unit * if *min { goal - pick.most[*n] } else { pick.least[*n] - goal }).collect();
            if miss.iter().all(|m| *m <= NEAR) {
                return Ok(true);
            }
            if miss.iter().zip(&weights).map(|(m, w)| m * w).sum::<f64>() > NEAR {
                return Ok(false);
            }
            let widest = miss.iter().fold(0.0, |a: f64, m| a.max(m.abs()));
            pulls.iter_mut().zip(&miss).for_each(|(p, m)| *p += PULL * m / widest);
        }
        Ok(true)
    }

    /// Le somme delle disposizioni che stanno nel peso, con un pezzo scelto per ogni slot.
    fn shapes(&self, each: &[Option<Way>]) -> Vec<Way> {
        let zero = Way { most: vec![0.0; self.axes.len()], least: vec![0.0; self.axes.len()] };
        let Some(cap) = self.profile.weight_cap else {
            return each.iter().flatten().cloned().reduce(|a, b| a.plus(&b)).filter(|_| each.iter().all(Option::is_some)).into_iter().collect();
        };
        let mut all = vec![(0, 0, zero)];
        for (slot, way) in self.profile.slots.iter().zip(each) {
            let mut next = Vec::new();
            for (posts, weight, sum) in all {
                let (mut posts, mut weight, mut sum) = (posts, weight, sum);
                loop {
                    next.push((posts, weight, sum.clone()));
                    let Some(way) = way.as_ref().filter(|_| posts < self.profile.pieces && weight + slot.weight <= cap) else { break };
                    (posts, weight, sum) = (posts + 1, weight + slot.weight, sum.plus(way));
                }
            }
            all = next;
        }
        all.into_iter().filter(|w| w.0 == self.profile.pieces).map(|w| w.2).collect()
    }

    /// Il valore più alto di un totale (più basso se `down`) mentre tutto sta fra `low` e `high`. Oltre tre richieste lo si cerca a metà
    /// per volta, fino a `step` o a una parte su [`FINE`], con una prova che ammette di più. `None` = già così non ci si sta.
    pub fn nearest(&self, axis: usize, down: bool, low: &[f64], high: &[f64], step: f64) -> Result<Option<f64>, String> {
        let others: Vec<usize> = (0..low.len()).filter(|n| *n != axis && (low[*n] > f64::NEG_INFINITY || high[*n] < f64::INFINITY)).collect();
        if others.len() < EXACT {
            return self.best(axis, down, low, high);
        }
        if !self.possible(low, high)? {
            return Ok(None);
        }
        let only = |all: &[f64], m: Option<usize>, none: f64| (0..all.len()).map(|n| if n == axis || Some(n) == m { all[n] } else { none }).collect::<Vec<_>>();
        let best = |down, m| self.best(axis, down, &only(low, m, f64::NEG_INFINITY), &only(high, m, f64::INFINITY));
        // Nessuno lo può portare oltre ciò che ammette ogni altra richiesta da sola.
        let (mut yes, mut no) = (best(!down, None)?, best(down, None)?);
        for m in others {
            no = no.zip(best(down, Some(m))?).map(|(a, b)| if down { a.max(b) } else { a.min(b) });
        }
        let at = |v: f64| {
            let (mut low, mut high) = (low.to_vec(), high.to_vec());
            if down { high[axis] = v } else { low[axis] = v }
            self.possible(&low, &high)
        };
        let Some((yes, no)) = yes.as_mut().zip(no) else { return Ok(None) };
        if at(no)? {
            return Ok(Some(no));
        }
        let mut no = no;
        let step = step.max((no - *yes).abs() / FINE);
        while (no - *yes).abs() > step {
            let half = (*yes + no) / 2.0;
            *(if at(half)? { &mut *yes } else { &mut no }) = half;
        }
        Ok(Some(*yes))
    }

    /// Lo stesso, tenendo tutte le scelte.
    pub fn best(&self, axis: usize, down: bool, low: &[f64], high: &[f64]) -> Result<Option<f64>, String> {
        let (mut low, mut high) = (low.to_vec(), high.to_vec());
        *(if down { &mut high[axis] } else { &mut low[axis] }) = if down { f64::NEG_INFINITY } else { f64::INFINITY };
        let all = self.ends(&low, &high)?;
        Ok(if down { all.iter().map(|w| w.least[axis]).reduce(f64::min) } else { all.iter().map(|w| w.most[axis]).reduce(f64::max) })
    }

    /// Le scelte intere che nessun'altra batte. Un minimo infinito chiede «il più possibile», un massimo meno infinito «il meno».
    fn ends(&self, low: &[f64], high: &[f64]) -> Result<Vec<Way>, String> {
        let bare = Way { most: self.bare.to_vec(), least: self.bare.to_vec() };
        let start: Vec<Way> = self.bonuses(low, high)?.iter().map(|b| b.plus(&bare)).collect();
        let slots = self.profile.slots.iter().map(|s| Ok((s, self.options(s, low, high)?))).collect::<Result<Vec<_>, String>>()?;
        let mut out = Vec::new();
        self.fill(&slots, self.profile.pieces, self.profile.weight_cap, start, (low, high), &mut out);
        let fits = |w: &Way| (0..low.len()).all(|n| (low[n] == f64::INFINITY || w.most[n] >= low[n]) && (high[n] == f64::NEG_INFINITY || w.least[n] <= high[n]));
        out.retain(fits);
        Ok(out)
    }

    fn fill(&self, slots: &[(&SlotDef, Vec<Way>)], posts: usize, weight: Option<u32>, done: Vec<Way>, (low, high): (&[f64], &[f64]), out: &mut Vec<Way>) {
        if posts == 0 {
            return out.extend(done);
        }
        // Ciò che manca a un minimo lo può dare solo il resto: chi non ci arriva nemmeno col meglio di ogni posto si lascia qui.
        let rest = |n: usize| {
            let tops = slots.iter().map(|(_, all)| all.iter().map(|w| w.most[n]).fold(f64::NEG_INFINITY, f64::max));
            if weight.is_some() { posts as f64 * tops.fold(f64::NEG_INFINITY, f64::max) } else { tops.sum() }
        };
        let need: Vec<f64> = (0..low.len()).map(|n| if low[n] == f64::INFINITY { f64::NEG_INFINITY } else { low[n] - rest(n) - NEAR }).collect();
        let done: Vec<Way> = done.into_iter().filter(|w| w.most.iter().zip(&need).all(|(v, l)| v >= l)).collect();
        if done.is_empty() {
            return;
        }
        let Some(((slot, options), rest)) = slots.split_first() else { return };
        // Da qui i pezzi possono solo aggiungere: oltre il minimo è tutto uguale, e oltre il massimo non si torna.
        let add = |done: &[Way]| {
            let all = done.iter().flat_map(|d| options.iter().map(|o| d.plus(o)));
            let cut = all.filter(|w| w.least.iter().zip(high).all(|(v, h)| *h == f64::NEG_INFINITY || v <= h));
            front(cut.map(|mut w| { w.most.iter_mut().zip(low).for_each(|(v, l)| *v = v.min(*l)); w }).collect(), low, high)
        };
        let Some(left) = weight else { return self.fill(rest, posts - 1, None, add(&done), (low, high), out) };
        let (mut done, mut left) = (done, left);
        for more in 0..=posts {
            if more > 0 {
                let Some(now) = left.checked_sub(slot.weight) else { break };
                (left, done) = (now, add(&done));
            }
            self.fill(rest, posts - more, Some(left), done.clone(), (low, high), out);
        }
    }

    fn row(&self, stats: &Stats) -> Result<Vec<f64>, String> {
        self.axes.iter().map(|a| shift(self.profile, self.bases, self.shown, stats, a)).collect()
    }

    /// Ciò che uno slot può avere: i pezzi che ci sono, e per ogni principale i tiri più alti; poi quante secondarie e quanti tiri in più.
    fn posts(&self, slot: &SlotDef, low: &[f64]) -> Result<(Vec<Way>, Vec<Main>, usize, usize), String> {
        let rarity = self.profile.rarity(self.bases.rarity).ok_or("il profilo non ha la rarità del catalogo")?;
        let here = || self.worn.iter().filter(|g| g.slot == slot.id);
        let allowed = |m: &&String| self.mains.get(&slot.id).is_none_or(|all| all.is_empty() || all.contains(m)) || here().any(|g| g.main == **m);
        let mut worn = Vec::new();
        for g in here() {
            let gives = self.row(&alone(self.profile, self.bases, g)?)?;
            worn.push(Way { most: gives.clone(), least: gives });
        }
        let born = rarity.initial_subs + rarity.steps.len();
        let boosts = if self.profile.growth == Growth::RevealThenBoost { born.saturating_sub(rarity.max_subs) } else { 0 };
        let mut mains = Vec::new();
        for main in slot.mains.iter().filter(allowed) {
            let value = self.bases.mains.get(&slot.id).and_then(|m| m.get(main));
            let value = *value.ok_or_else(|| format!("valore della principale {} di {} assente dal catalogo", self.profile.stat(main), self.profile.label(&slot.id)))?;
            let mut fixed = Stats::from([(main.clone(), value)]);
            self.bases.fixed.get(&slot.id).into_iter().flatten().for_each(|(s, v)| *fixed.entry(s.clone()).or_default() += v);
            let mut rolls = Vec::new();
            for def in self.profile.subs.iter().filter(|d| !(self.profile.main_excludes_sub && d.stat == *main)) {
                let top = rarity.tiers.get(&def.stat).unwrap_or(&def.tiers).iter().fold(0.0, |m: f64, t| m.max(t.0));
                let gives = self.row(&Stats::from([(def.stat.clone(), top)]))?;
                if gives.iter().zip(low).any(|(v, l)| *v > 0.0 && *l > f64::NEG_INFINITY) {
                    rolls.push(gives);
                }
            }
            mains.push(Main { fixed: self.row(&fixed)?, rolls });
        }
        Ok((worn, mains, born.min(rarity.max_subs), boosts))
    }

    /// Le scelte di uno slot che nessun'altra batte.
    fn options(&self, slot: &SlotDef, low: &[f64], high: &[f64]) -> Result<Vec<Way>, String> {
        let (mut out, mains, lines, boosts) = self.posts(slot, low)?;
        for Main { fixed, rolls } in mains {
            let mut all = vec![(lines, boosts, fixed.clone())];
            for roll in &rolls {
                let more = all.iter().filter(|a| a.0 > 0).flat_map(|(lines, left, sum)| {
                    (0..=*left).map(move |n| (lines - 1, left - n, sum.iter().zip(roll).map(|(a, b)| a + b * (n + 1) as f64).collect()))
                });
                let more: Vec<_> = more.collect();
                all.extend(more);
            }
            out.extend(all.into_iter().map(|(_, _, most)| Way { most, least: fixed.clone() }));
        }
        Ok(front(out, low, high))
    }

    /// Ciò che danno i set: gli obbligatori, e nei posti che restano qualunque altro, o pezzi in più degli stessi.
    fn bonuses(&self, low: &[f64], high: &[f64]) -> Result<Vec<Way>, String> {
        let gives = |set: &SetBase, pieces: usize| {
            let mut sum = Stats::new();
            set.steps.iter().filter(|s| s.pieces <= pieces).flat_map(|s| &s.bonus).for_each(|(s, v)| *sum.entry(s.clone()).or_default() += v);
            self.row(&sum)
        };
        let asked = |name: &str| self.sets.iter().find(|s| s.0 == name).map_or(0, |s| s.1);
        let mut start = vec![0.0; self.axes.len()];
        for (name, pieces) in self.sets {
            let set = self.bases.sets.get(name).ok_or_else(|| format!("set «{name}» assente dal catalogo"))?;
            start.iter_mut().zip(gives(set, *pieces)?).for_each(|(a, b)| *a += b);
        }
        let spare = self.profile.pieces.saturating_sub(self.sets.iter().map(|s| s.1).sum());
        let mut by_used: Vec<Vec<Way>> = vec![Vec::new(); spare + 1];
        by_used[0].push(Way { most: start.clone(), least: start });
        for (name, set) in &self.bases.sets {
            let first = gives(set, asked(name))?;
            let mut more = Vec::new();
            for extra in 1..=spare {
                let gain: Vec<f64> = gives(set, asked(name) + extra)?.iter().zip(&first).map(|(a, b)| a - b).collect();
                if gain.iter().any(|v| v.abs() > NEAR) {
                    more.push((extra, Way { most: gain.clone(), least: gain }));
                }
            }
            for used in (1..=spare).rev() {
                let new: Vec<Way> = more.iter().filter(|m| m.0 <= used).flat_map(|(extra, gain)| by_used[used - extra].iter().map(|w| w.plus(gain))).collect();
                by_used[used].extend(new);
                by_used[used] = front(std::mem::take(&mut by_used[used]), low, high);
            }
        }
        Ok(front(by_used.concat(), low, high))
    }
}

/// Toglie le scelte battute: un totale senza minimo non conta verso l'alto, uno senza massimo non conta verso il basso.
fn front(mut all: Vec<Way>, low: &[f64], high: &[f64]) -> Vec<Way> {
    let (up, down) = (|n: &usize| low[*n] > f64::NEG_INFINITY, |n: &usize| high[*n] < f64::INFINITY);
    let beats = |a: &Way, b: &Way| {
        (0..low.len()).filter(up).all(|n| a.most[n] >= b.most[n] - NEAR) && (0..low.len()).filter(down).all(|n| a.least[n] <= b.least[n] + NEAR)
    };
    // Chi dà di più in tutto viene prima: così quasi tutti cadono al primo confronto.
    let worth = |w: &Way| (0..low.len()).filter(up).map(|n| w.most[n]).sum::<f64>() - (0..low.len()).filter(down).map(|n| w.least[n]).sum::<f64>();
    all.sort_by(|a, b| worth(b).total_cmp(&worth(a)));
    let mut out: Vec<Way> = Vec::new();
    for w in all {
        if !out.iter().any(|o| beats(o, &w)) {
            out.push(w);
        }
    }
    out
}

#[cfg(test)]
mod tests;
