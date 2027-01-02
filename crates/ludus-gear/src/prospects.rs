//! Pezzi che vale la pena provare: quelli non finiti che, portati al massimo, possono migliorare il **totale** di un personaggio. Il
//! valore del totale non è una soglia, quindi si simula, a seme fisso. Ogni probabilità vale per quel pezzo da solo: non si sommano.

use std::collections::BTreeMap;

use crate::draw::{Pool, Rng};
use crate::goal::{Bases, Stats};
use crate::model::{Gear, Sub};
use crate::partial::{given, moved};
use crate::profile::{GameProfile, Rarity};
use crate::total::{Bound, Shown};

const SEED: u64 = 20_270_101;

/// Un personaggio coi pezzi migliori che può avere oggi, e come si giudica un cambio.
pub struct Stage<'a> {
    pub profile: &'a GameProfile,
    pub bases: &'a Bases,
    /// Il totale coi pezzi di `outfit`.
    pub shown: Shown,
    pub outfit: Vec<&'a Gear>,
    pub sets: &'a [(String, usize)],
    pub bounds: &'a [Bound],
    pub worth: &'a dyn Fn(&Stats) -> f64,
    /// Da quanto in su, in percento, un pezzo finito è un miglioramento.
    pub least: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Odds {
    pub chance: f64,
    /// Quanto può sbagliare la simulazione, in più o in meno, 95 volte su 100.
    pub margin: f64,
    /// Guadagno medio in percento, quando migliora.
    pub gain: f64,
}

impl<'a> Stage<'a> {
    /// I tiri che mancano al pezzo cadono `draws` volte, e ogni volta si rifà il totale. Gli altri pezzi restano quelli.
    pub fn odds(&self, piece: &Gear, draws: u32) -> Odds {
        let Some(rarity) = self.profile.rarity(piece.rarity) else { return Odds::default() };
        let mut best: Vec<(Stats, Gear)> = Vec::new();
        let done = Gear { level: rarity.max_level(), ..piece.clone() };
        let Ok(old) = given(self.profile, self.bases, &self.outfit) else { return Odds::default() };
        for at in (0..self.outfit.len()).filter(|n| self.outfit[*n].slot == piece.slot) {
            let mut worn = self.outfit.clone();
            worn[at] = &done;
            let count = |set: &str| worn.iter().filter(|g| g.set == set).map(|g| &g.name).collect::<std::collections::BTreeSet<_>>().len();
            if self.sets.iter().any(|(set, n)| count(set) < *n) {
                continue;
            }
            if let Ok(total) = given(self.profile, self.bases, &worn).and_then(|new| moved(self.profile, self.bases, &self.shown, &old, &new)) {
                best.push((total, done.clone()));
            }
        }
        let now = (self.worth)(&self.shown.total);
        if best.is_empty() || now <= 0.0 {
            return Odds::default();
        }
        let gain = |more: &[(usize, f64)]| {
            let one = |(total, _): &(Stats, Gear)| {
                let mut t = total.clone();
                for (i, v) in more {
                    self.raise(&mut t, &self.profile.subs[*i].stat, *v);
                }
                self.bounds.iter().all(|b| allows(b, &self.shown.total, &t)).then(|| ((self.worth)(&t) / now - 1.0) * 100.0)
            };
            best.iter().filter_map(one).fold(f64::NEG_INFINITY, f64::max)
        };
        // Neanche col tiro più alto, ripetuto sulla secondaria che rende di più: inutile simulare.
        let steps = rarity.steps.iter().filter(|s| s.to > piece.level).count();
        let fresh = rarity.max_subs.saturating_sub(piece.subs.len());
        let all: Vec<(usize, f64)> = self.profile.subs.iter().enumerate().filter(|(_, d)| fresh > 0 || piece.subs.iter().any(|s| s.stat == d.stat)).map(|(i, d)| (i, d.max() * steps as f64)).collect();
        if self.bounds.iter().all(|b| b.max.is_none()) && gain(&all) < self.least {
            return Odds::default();
        }
        let pool = Pool::new(self.profile, rarity, &piece.main);
        let known: Option<Vec<usize>> = piece.subs.iter().map(|s| self.profile.subs.iter().position(|d| d.stat == s.stat)).collect();
        let Some(known) = known else { return Odds::default() };
        let (mut rng, mut hits, mut sum) = (Rng(SEED), 0u32, 0.0);
        for _ in 0..draws {
            let mut subs = known.clone();
            let more: Vec<(usize, f64)> = (0..steps).filter_map(|_| pool.step(&mut rng, &mut subs)).collect();
            let g = gain(&more);
            if g >= self.least {
                hits += 1;
                sum += g;
            }
        }
        let p = f64::from(hits) / f64::from(draws);
        Odds { chance: p, margin: margin(hits, draws), gain: if hits > 0 { sum / f64::from(hits) } else { 0.0 } }
    }

    /// Lo stesso per un pezzo ancora da trovare, con le secondarie iniziali a caso.
    pub fn unborn(&self, like: &Gear, draws: u32) -> Odds {
        let Some(rarity) = self.profile.rarity(like.rarity) else { return Odds::default() };
        let (pool, mut rng) = (Pool::new(self.profile, rarity, &like.main), Rng(SEED ^ 0x5EED));
        let (mut chance, mut gain) = (0.0, 0.0);
        let births = (draws / BIRTH).max(1);
        for _ in 0..births {
            let odds = self.odds(&Gear { subs: self.newborn(rarity, &pool, &mut rng), level: 0, ..like.clone() }, BIRTH);
            chance += odds.chance;
            gain += odds.chance * odds.gain;
        }
        let p = chance / f64::from(births);
        Odds { chance: p, margin: 1.96 * (p * (1.0 - p) / f64::from(births)).sqrt(), gain: if chance > 0.0 { gain / chance } else { 0.0 } }
    }

    /// Il pezzo finito con fortuna media: i tiri che mancano divisi fra le secondarie che ha, senza contare quelle ancora da uscire.
    pub fn typical(&self, piece: &Gear) -> Gear {
        let Some(rarity) = self.profile.rarity(piece.rarity) else { return piece.clone() };
        let steps = rarity.steps.iter().filter(|s| s.to > piece.level).count().saturating_sub(rarity.max_subs.saturating_sub(piece.subs.len()));
        let boosts = if self.profile.growth == crate::profile::Growth::RevealThenBoost { steps as f64 / rarity.max_subs.max(1) as f64 } else { 0.0 };
        let mean = |stat: &str| {
            let tiers = self.profile.sub(stat).map(|d| rarity.tiers.get(stat).unwrap_or(&d.tiers).as_slice()).unwrap_or_default();
            tiers.iter().map(|t| t.0 * t.1).sum::<f64>() / tiers.iter().map(|t| t.1).sum::<f64>().max(1e-9)
        };
        let subs = piece.subs.iter().map(|s| Sub { stat: s.stat.clone(), value: s.value + boosts * mean(&s.stat) }).collect();
        Gear { level: rarity.max_level(), subs, ..piece.clone() }
    }

    fn newborn(&self, rarity: &Rarity, pool: &Pool, rng: &mut Rng) -> Vec<Sub> {
        let least = rarity.least_subs.unwrap_or(rarity.initial_subs);
        // Senza una misura si prende il caso più povero.
        let full = rarity.odds.as_ref().and_then(|o| o.full_start).unwrap_or(0.0);
        let lines = if least < rarity.initial_subs && rng.unit() >= full { least } else { rarity.initial_subs };
        let mut subs = Vec::new();
        let first: Vec<(usize, f64)> = (0..lines).filter_map(|_| pool.step(rng, &mut subs)).collect();
        first.into_iter().map(|(i, value)| Sub { stat: self.profile.subs[i].stat.clone(), value }).collect()
    }

    fn raise(&self, total: &mut Stats, stat: &str, v: f64) {
        if let Some(t) = total.get_mut(stat) {
            *t += v;
        }
        for (flat, _) in self.bases.scaled.iter().filter(|(_, pct)| *pct == stat) {
            if let (Some(t), Some(base)) = (total.get_mut(flat), self.shown.base.get(flat)) {
                *t += base * v / 100.0;
            }
        }
    }
}

/// Quanto può sbagliare `hits` su `draws`, 95 volte su 100. Con pochi esiti dello stesso segno non è zero: se ne contano tre in più.
pub(crate) fn margin(hits: u32, draws: u32) -> f64 {
    let wide = (f64::from(hits) + 3.0).min(f64::from(draws - hits) + 3.0) / f64::from(draws);
    1.96 * (wide * (1.0 - wide) / f64::from(draws)).max(0.0).sqrt()
}

/// Livellamenti provati per ogni pezzo nuovo immaginato.
const BIRTH: u32 = 4;

/// Chi è già fuori non deve peggiorare. Un obiettivo fermo che oggi non è raggiunto non si pretende da un pezzo solo.
fn allows(b: &Bound, now: &Stats, then: &Stats) -> bool {
    let (Some(now), Some(then)) = (now.get(&b.stat), then.get(&b.stat)) else { return false };
    b.min.is_none_or(|m| *then >= m.min(*now) - 1e-6) && b.max.is_none_or(|m| *then <= m.max(*now) + 1e-6)
}

/// La spesa per finire un pezzo: risorse del profilo e, se si conoscono, i crediti.
pub fn spend(profile: &GameProfile, drops: Option<&crate::yields::Drops>, piece: &Gear) -> BTreeMap<String, u64> {
    let mut cost = profile.rarity(piece.rarity).map(|r| r.cost_from(piece.level)).unwrap_or_default();
    let fee = drops.and_then(|d| d.credits.as_ref()).and_then(|c| c.from(piece.rarity, piece.level));
    cost.extend(fee.map(|f| ("credits".to_owned(), f)));
    cost
}
