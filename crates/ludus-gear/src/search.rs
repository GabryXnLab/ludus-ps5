//! La combinazione migliore dei pezzi **insieme** fra migliaia, con la stessa risposta di [`crate::total::together`], che le prova
//! tutte. Si scartano i pezzi battuti in tutto da altri uguali per il resto, e i rami che neanche coi migliori pezzi rimasti
//! supererebbero ciò che si è già trovato. Chi finisce i passi dice «non finito»: non è mai un «non esiste».

use std::collections::{BTreeMap, BTreeSet};

use crate::goal::{Bases, Stats};
use crate::model::Gear;
use crate::partial::{alone, given, moved, shift};
use crate::profile::GameProfile;
use crate::total::{Outfit, Rules, Shown};

/// Passi di ricerca per domanda, se chi chiama non ne vuole altri.
pub const STEPS: u64 = 3_000_000;

/// Minimi di cui si guardano anche le somme: ogni gruppo di loro è una colonna in più.
const MIXED: usize = 5;

pub struct Ask<'a> {
    pub profile: &'a GameProfile,
    pub bases: &'a Bases,
    pub shown: &'a Shown,
    pub worn: &'a [&'a Gear],
    /// I pezzi che si possono prendere, a qualunque livello. Uno senza tutti i valori resta fuori.
    pub free: &'a [&'a Gear],
    pub rules: &'a Rules<'a>,
    /// I totali da cui dipende `worth`.
    pub stats: &'a [String],
    /// Non deve mai calare quando uno dei `stats` cresce.
    pub worth: &'a dyn Fn(&Stats) -> f64,
    pub steps: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// La migliore per numero di scambi; ne manca uno quando con meno scambi si fa già altrettanto bene.
    pub best: Vec<Outfit>,
    /// Falso = i passi sono finiti prima: può esisterne una migliore, o una sola che non si è vista.
    pub finished: bool,
}

type Row = Vec<f64>;

struct Piece<'a> {
    gear: &'a Gear,
    held: bool,
    gives: Row,
    /// Il massimo e il minimo che può portare ai bonus del suo set, diviso fra i pezzi che li attivano.
    most: Row,
    least: Row,
}

/// Ciò che resta da prendere da un posto in poi, per numero di scambi: il meglio e il peggio, statistica per statistica.
type Rest = Vec<Vec<Option<(Row, Row)>>>;

struct Kept {
    worth: f64,
    tie: f64,
    gear: Vec<String>,
}

struct Search<'a, 'b> {
    ask: &'b Ask<'a>,
    axes: Vec<String>,
    /// Per ogni statistica, da quanto a quanto può stare il totale; poi per ogni somma di più statistiche, in coda a ogni riga.
    limits: Vec<(f64, f64)>,
    /// Il totale senza pezzi.
    bare: Row,
    scratch: Stats,
    left: u64,
    best: BTreeMap<usize, Vec<Kept>>,
}

pub fn search(ask: &Ask) -> Result<Found, String> {
    let (bases, rules) = (ask.bases, ask.rules);
    let mut axes: BTreeSet<String> = ask.stats.iter().cloned().collect();
    axes.extend(rules.bounds.iter().map(|b| b.stat.clone()));
    axes.extend(rules.tie.map(|t| t.stat.clone()));
    let axes: Vec<String> = axes.into_iter().collect();
    let total = |stat: &String| ask.shown.total.get(stat).copied().ok_or_else(|| format!("nel totale manca {}", ask.profile.stat(stat)));
    let mut limits = vec![(f64::NEG_INFINITY, f64::INFINITY); axes.len()];
    for b in rules.bounds {
        let (at, now) = (axes.iter().position(|a| *a == b.stat).unwrap_or(0), total(&b.stat)?);
        // Come `Bound::allows`: chi è già fuori non deve peggiorare, o deve rientrare se è fermo.
        let (low, high) = if b.firm { (f64::INFINITY, f64::NEG_INFINITY) } else { (now, now) };
        limits[at].0 = b.min.map_or(limits[at].0, |m| limits[at].0.max(m.min(low) - 1e-6));
        limits[at].1 = b.max.map_or(limits[at].1, |m| limits[at].1.min(m.max(high) + 1e-6));
    }
    let plain = |stats: &Stats| -> Result<Row, String> { axes.iter().map(|a| shift(ask.profile, bases, ask.shown, stats, a)).collect() };
    // Chi rispetta più minimi rispetta anche la loro somma, e un pezzo che dà molto dell'uno dà poco dell'altro: la somma taglia i
    // rami in cui ogni minimo da solo sembra a portata. Il metro di ogni statistica è il pezzo che ne dà di più.
    let gives: Vec<Row> = ask.worn.iter().chain(ask.free).filter_map(|g| plain(&alone(ask.profile, bases, g).ok()?).ok()).collect();
    let unit = |n: usize| 1.0 / gives.iter().map(|r| r[n]).fold(1e-9, f64::max);
    let low: Vec<usize> = (0..axes.len()).filter(|n| limits[*n].0.is_finite()).collect();
    let several = (1..1u32 << low.len().min(MIXED)).filter(|m| m.count_ones() > 1);
    let mixes: Vec<Row> = several.map(|m| (0..axes.len()).map(|n| if low.iter().take(MIXED).position(|l| *l == n).is_some_and(|b| m >> b & 1 == 1) { unit(n) } else { 0.0 }).collect()).collect();
    limits.extend(mixes.iter().map(|mix| (mix.iter().zip(&limits).filter(|(w, _)| **w > 0.0).map(|(w, l)| w * l.0).sum::<f64>() - 1e-9, f64::INFINITY)).collect::<Vec<_>>());
    let row = |stats: &Stats| -> Result<Row, String> { plain(stats).map(|r| mixed(&mixes, r)) };
    let old = given(ask.profile, bases, ask.worn)?;
    let bare = mixed(&mixes, axes.iter().map(total).zip(plain(&old)?).map(|(t, o)| t.map(|t| t - o)).collect::<Result<Row, _>>()?);
    let mut credits: BTreeMap<&str, (Row, Row)> = BTreeMap::new();
    let held: BTreeSet<&str> = ask.worn.iter().map(|g| g.id.as_str()).collect();
    let mut pieces = Vec::new();
    for g in ask.worn.iter().chain(ask.free.iter().filter(|g| !held.contains(g.id.as_str()))) {
        let own = held.contains(g.id.as_str());
        let Some(set) = bases.sets.get(&g.set) else {
            if own { return Err(format!("set «{}» assente dal catalogo", g.set)) } else { continue }
        };
        let gives = match alone(ask.profile, bases, g) {
            Ok(stats) => row(&stats)?,
            Err(why) if own => return Err(why),
            Err(_) => continue,
        };
        if !credits.contains_key(g.set.as_str()) {
            let (mut most, mut least, mut sum) = (vec![0.0; limits.len()], vec![0.0; limits.len()], vec![0.0; limits.len()]);
            let mut steps: Vec<_> = set.steps.iter().collect();
            steps.sort_by_key(|s| s.pieces);
            for step in steps {
                for (n, v) in row(&step.bonus)?.into_iter().enumerate() {
                    sum[n] += v;
                    most[n] = f64::max(most[n], sum[n] / step.pieces as f64);
                    least[n] = f64::min(least[n], sum[n] / step.pieces as f64);
                }
            }
            credits.insert(&g.set, (most, least));
        }
        let (most, least) = credits[g.set.as_str()].clone();
        pieces.push(Piece { gear: g, held: own, gives, most, least });
    }
    let mut s = Search { ask, axes, limits, bare, scratch: ask.shown.total.clone(), left: ask.steps, best: BTreeMap::new() };
    let repeats = ask.profile.weight_cap.is_some();
    let copies = if repeats { ask.profile.pieces } else { 1 };
    let mut by_slot: BTreeMap<&str, Vec<Piece>> = BTreeMap::new();
    for p in undominated(pieces, rules, copies) {
        by_slot.entry(p.gear.slot.as_str()).or_default().push(p);
    }
    for list in by_slot.values_mut() {
        let worth: BTreeMap<&str, f64> = list.iter().map(|p| (p.gear.id.as_str(), s.worth(&sum(&s.bare, &[&p.gives, &p.most])))).collect();
        list.sort_by(|a, b| worth[b.gear.id.as_str()].total_cmp(&worth[a.gear.id.as_str()]).then_with(|| a.gear.id.cmp(&b.gear.id)));
    }
    for posts in shapes(ask, &by_slot) {
        let lists: Vec<&[Piece]> = posts.iter().map(|slot| by_slot[slot].as_slice()).collect();
        let rest = s.rest(&lists);
        let start = s.bare.clone();
        s.grow(&lists, &rest, &mut Vec::new(), 0, &start, &start, 0);
    }
    s.end(&old)
}

/// La riga con in coda le sue somme.
fn mixed(mixes: &[Row], mut row: Row) -> Row {
    row.extend(mixes.iter().map(|mix| mix.iter().zip(&row).map(|(w, v)| w * v).sum::<f64>()).collect::<Vec<_>>());
    row
}

fn sum(a: &[f64], more: &[&Row]) -> Row {
    a.iter().enumerate().map(|(n, v)| v + more.iter().map(|m| m[n]).sum::<f64>()).collect()
}

/// Via i pezzi liberi battuti in ogni statistica da altri `copies` dello stesso posto, set e principale: in una combinazione uno
/// di quelli è sempre libero di prenderne il posto. Dove lo stesso posto si ripete conta anche il nome, che il set conta una volta.
fn undominated<'a>(pieces: Vec<Piece<'a>>, rules: &Rules, copies: usize) -> Vec<Piece<'a>> {
    let whole = |p: &Piece<'a>| {
        let g = p.gear;
        (g.slot.as_str(), g.set.as_str(), g.main.as_str(), if copies > 1 { g.name.as_str() } else { "" })
    };
    let capped = rules.bounds.iter().any(|b| b.max.is_some());
    let mut groups: BTreeMap<_, Vec<Piece>> = BTreeMap::new();
    for p in pieces {
        groups.entry(whole(&p)).or_default().push(p);
    }
    let beats = |a: &Piece, b: &Piece| {
        // Con un massimo da rispettare, di più può essere peggio: si toglie solo chi è uguale.
        let over = a.gives.iter().zip(&b.gives).all(|(x, y)| if capped { x == y } else { x >= y });
        over && (a.gives != b.gives || (a.held, &b.gear.id) > (b.held, &a.gear.id))
    };
    let mut out = Vec::new();
    for group in groups.into_values() {
        let keep: Vec<bool> = group.iter().map(|b| b.held || group.iter().filter(|a| beats(a, b)).count() < copies).collect();
        out.extend(group.into_iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| p));
    }
    out
}

/// I posti da riempire. Dove uno slot si può ripetere, ogni scelta di slot che sta nel peso massimo.
fn shapes<'a>(ask: &Ask, by_slot: &BTreeMap<&'a str, Vec<Piece>>) -> Vec<Vec<&'a str>> {
    let Some(cap) = ask.profile.weight_cap else { return vec![by_slot.keys().copied().collect()] };
    let weight = |slot: &str| ask.profile.slots.iter().find(|s| s.id == slot).map_or(0, |s| s.weight);
    let mut out: Vec<Vec<&str>> = vec![Vec::new()];
    for _ in 0..ask.profile.pieces {
        out = out.iter().flat_map(|done| by_slot.keys().filter(|s| done.last().is_none_or(|l| l <= *s)).map(|s| [done.as_slice(), &[*s]].concat())).collect();
    }
    let mut now: Vec<&str> = ask.worn.iter().map(|g| g.slot.as_str()).collect();
    now.sort_unstable();
    out.retain(|posts| posts.iter().map(|s| weight(s)).sum::<u32>() <= cap && (!ask.rules.same_slots || *posts == now));
    out
}

impl<'a> Search<'a, '_> {
    fn worth(&mut self, row: &[f64]) -> f64 {
        for (a, v) in self.axes.iter().zip(row) {
            if let Some(slot) = self.scratch.get_mut(a) {
                *slot = *v;
            }
        }
        (self.ask.worth)(&self.scratch)
    }

    fn least(&self, top: f64) -> f64 {
        top / (1.0 + self.ask.rules.tie.map_or(0.0, |t| t.within) / 100.0)
    }

    /// Il valore da superare per contare qualcosa con `swaps` scambi.
    fn bar(&self, swaps: usize) -> f64 {
        let top = self.best.range(..=swaps).flat_map(|(_, all)| all).map(|k| k.worth).fold(f64::NEG_INFINITY, f64::max);
        self.least(top)
    }

    fn rest(&self, lists: &[&[Piece]]) -> Rest {
        let n = lists.len();
        let mut rest: Rest = vec![vec![None; n + 1]; n + 1];
        let zero = vec![0.0; self.limits.len()];
        rest[n][0] = Some((zero.clone(), zero));
        for at in (0..n).rev() {
            for swaps in 0..=n - at {
                let mut all: Option<(Row, Row)> = None;
                for held in [true, false] {
                    let Some(before) = swaps.checked_sub(usize::from(!held)) else { continue };
                    let Some((high, low)) = rest[at + 1][before].clone() else { continue };
                    for p in lists[at].iter().filter(|p| p.held == held) {
                        let (up, down) = (sum(&high, &[&p.gives, &p.most]), sum(&low, &[&p.gives, &p.least]));
                        let (h, l) = all.get_or_insert_with(|| (up.clone(), down.clone()));
                        h.iter_mut().zip(up).for_each(|(a, b)| *a = a.max(b));
                        l.iter_mut().zip(down).for_each(|(a, b)| *a = a.min(b));
                    }
                }
                rest[at][swaps] = all;
            }
        }
        rest
    }

    /// `high` e `low`: il totale coi pezzi presi, contando per i loro set il più e il meno possibile.
    #[allow(clippy::too_many_arguments)]
    fn grow<'p>(&mut self, lists: &[&'p [Piece<'a>]], rest: &Rest, picked: &mut Vec<&'p Piece<'a>>, from: usize, high: &Row, low: &Row, swaps: usize) {
        if self.left == 0 {
            return;
        }
        self.left -= 1;
        let at = picked.len();
        if at == lists.len() {
            return self.weigh(picked, swaps);
        }
        let missing: usize = self.ask.rules.sets.iter().map(|(set, n)| n.saturating_sub(names(picked, set))).sum();
        if missing > lists.len() - at {
            return;
        }
        let hope = (0..rest[at].len()).any(|more| {
            let Some((up, down)) = &rest[at][more] else { return false };
            let (top, bottom) = (sum(high, &[up]), sum(low, &[down]));
            let fits = self.limits.iter().enumerate().all(|(n, (min, max))| top[n] >= *min && bottom[n] <= *max);
            let bar = self.bar(swaps + more);
            fits && { let w = self.worth(&top); w > bar || (self.ask.rules.tie.is_some() && w >= bar) }
        });
        if !hope {
            return;
        }
        for (n, p) in lists[at].iter().enumerate().skip(from) {
            let again = lists.get(at + 1).is_some_and(|next| std::ptr::eq(*next, lists[at]));
            let (up, down) = (sum(high, &[&p.gives, &p.most]), sum(low, &[&p.gives, &p.least]));
            picked.push(p);
            self.grow(lists, rest, picked, if again { n + 1 } else { 0 }, &up, &down, swaps + usize::from(!p.held));
            picked.pop();
        }
    }

    fn weigh(&mut self, picked: &[&Piece<'a>], swaps: usize) {
        let rules = self.ask.rules;
        if rules.sets.iter().any(|(set, n)| names(picked, set) < *n) || rules.lead.is_some_and(|lead| !picked.iter().any(|p| lead(p.gear))) {
            return;
        }
        let mut total = self.bare[..self.axes.len()].to_vec();
        picked.iter().for_each(|p| total.iter_mut().zip(&p.gives).for_each(|(t, v)| *t += v));
        let sets: BTreeSet<&str> = picked.iter().map(|p| p.gear.set.as_str()).collect();
        for set in sets {
            let worn = names(picked, set);
            for step in self.ask.bases.sets[set].steps.iter().filter(|s| s.pieces <= worn) {
                for (n, a) in self.axes.iter().enumerate() {
                    let pct = self.ask.bases.scaled.get(a).and_then(|p| step.bonus.get(p));
                    total[n] += step.bonus.get(a).unwrap_or(&0.0) + pct.map_or(0.0, |p| self.ask.shown.base.get(a).unwrap_or(&0.0) * p / 100.0);
                }
            }
        }
        if self.limits.iter().zip(&total).any(|((min, max), v)| v < min || v > max) {
            return;
        }
        let worth = self.worth(&total);
        let tie = rules.tie.map_or(0.0, |t| self.axes.iter().position(|a| *a == t.stat).map_or(f64::NEG_INFINITY, |n| total[n]));
        let all = self.best.entry(swaps).or_default();
        if all.iter().any(|k| k.worth >= worth && k.tie >= tie) {
            return;
        }
        // Senza una statistica da preferire a parità, ne resta una sola.
        all.retain(|k| k.worth > worth || k.tie > tie);
        all.push(Kept { worth, tie, gear: picked.iter().map(|p| p.gear.id.clone()).collect() });
    }

    fn end(self, old: &Stats) -> Result<Found, String> {
        let gear: BTreeMap<&str, &Gear> = self.ask.worn.iter().chain(self.ask.free).map(|g| (g.id.as_str(), *g)).collect();
        let (mut best, mut before) = (Vec::new(), f64::NEG_INFINITY);
        for (swaps, all) in &self.best {
            let top = all.iter().map(|k| k.worth).fold(f64::NEG_INFINITY, f64::max);
            let dull = if self.ask.rules.tie.is_some() { top < self.least(before) } else { top <= before };
            before = before.max(top);
            if dull {
                continue;
            }
            let near = all.iter().filter(|k| k.worth >= self.least(top));
            let Some(pick) = near.reduce(|a, b| if (b.tie, b.worth) > (a.tie, a.worth) { b } else { a }) else { continue };
            let worn: Vec<&Gear> = pick.gear.iter().map(|id| gear[id.as_str()]).collect();
            let total = moved(self.ask.profile, self.ask.bases, self.ask.shown, old, &given(self.ask.profile, self.ask.bases, &worn)?)?;
            best.push(Outfit { gear: pick.gear.clone(), swaps: *swaps, total, worth: pick.worth });
        }
        Ok(Found { best, finished: self.left > 0 })
    }
}

fn names(picked: &[&Piece], set: &str) -> usize {
    picked.iter().enumerate().filter(|(n, p)| p.gear.set == set && !picked[..*n].iter().any(|q| q.gear.set == set && q.gear.name == p.gear.name)).count()
}
