//! Potenziamento in serie con un tetto. A ogni passo si sale il pezzo con la miglior probabilità di riuscita per
//! costo residuo, si rilegge e si ridecide: un pezzo sfortunato perde il turno da solo, senza soglie per livello.

use serde::{Deserialize, Serialize};

use crate::cost::{add, fits, Cost};
use crate::model::{Gear, RoleGuide};
use crate::profile::{GameProfile, Growth};
use crate::score;

const SAMPLES: u32 = 4000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    /// Spesa massima per risorsa in questa ricerca. Una risorsa assente non ha tetto.
    pub budget: Cost,
    /// Quanti pezzi diversi si possono toccare.
    pub max_pieces: usize,
    /// Sotto questa probabilità di riuscire un pezzo si abbandona.
    pub min_chance: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Next {
    Upgrade { gear: String, to: u32, chance: f64, cost: Cost },
    /// Trovato: il pezzo supera l'obiettivo. Va equipaggiato, e gli avanzi rivalutati (`labels::review`).
    Found { gear: String, score: f64 },
    /// Il tetto di spesa o di pezzi impedisce ogni altro passo utile.
    LimitReached,
    /// Nessun pezzo ha ancora una probabilità decente.
    NoCandidate,
}

pub struct Search<'a> {
    pub profile: &'a GameProfile,
    pub guide: &'a RoleGuide,
    /// Punteggio da superare: di solito quello del pezzo equipaggiato più un margine.
    pub target: f64,
    pub limits: Limits,
    spent: Cost,
    touched: Vec<String>,
}

impl<'a> Search<'a> {
    pub fn new(profile: &'a GameProfile, guide: &'a RoleGuide, target: f64, limits: Limits) -> Self {
        Self { profile, guide, target, limits, spent: Cost::new(), touched: Vec::new() }
    }

    pub fn spent(&self) -> &Cost {
        &self.spent
    }

    /// I pezzi già toccati da questa ricerca: gli avanzi da rivalutare alla fine.
    pub fn touched(&self) -> &[String] {
        &self.touched
    }

    /// Da chiamare solo quando la rilettura conferma che il gioco ha eseguito il passo.
    pub fn record(&mut self, gear: &str, cost: &Cost) {
        add(&mut self.spent, cost);
        if !self.touched.iter().any(|g| g == gear) {
            self.touched.push(gear.to_owned());
        }
    }

    pub fn next(&self, candidates: &[Gear]) -> Next {
        let scored = |g: &Gear| score::gear(self.profile, self.guide, g).unwrap_or(0.0);
        let candidates = || candidates.iter().filter(|g| fits_lead(self.profile, self.guide, g));
        if let Some(best) = candidates().filter(|g| g.equipped_by.is_none() && scored(g) >= self.target).max_by(|a, b| scored(a).total_cmp(&scored(b))) {
            return Next::Found { gear: best.id.clone(), score: scored(best) };
        }
        let (mut best, mut blocked): (Option<(f64, Next)>, bool) = (None, false);
        for g in candidates().filter(|g| g.discarded == Some(false) && g.equipped_by.is_none()) {
            let Some(rarity) = self.profile.rarity(g.rarity) else { continue };
            let Some(step) = rarity.next_step(g.level) else { continue };
            let chance = chance(self.profile, self.guide, g, self.target);
            if chance < self.limits.min_chance {
                continue;
            }
            let new_piece = !self.touched.contains(&g.id);
            if !fits(&step.cost, &self.limits.budget, &self.spent) || (new_piece && self.touched.len() >= self.limits.max_pieces) {
                blocked = true;
                continue;
            }
            let value = chance / self.share(&rarity.cost_from(g.level));
            if best.as_ref().is_none_or(|(v, _)| value > *v) {
                best = Some((value, Next::Upgrade { gear: g.id.clone(), to: step.to, chance, cost: step.cost.clone() }));
            }
        }
        match best {
            Some((_, next)) => next,
            None if blocked => Next::LimitReached,
            None => Next::NoCandidate,
        }
    }

    /// Costo in quote del tetto: rende confrontabili risorse diverse. Senza tetti tutti i pezzi costano uguale.
    fn share(&self, cost: &Cost) -> f64 {
        let s: f64 = cost
            .iter()
            .filter_map(|(k, v)| self.limits.budget.get(k).map(|max| *v as f64 / (*max).max(1) as f64))
            .sum();
        if s > 0.0 { s } else { 1.0 }
    }
}

/// Un pezzo col nome sbagliato non prende il posto principale: non ci si spende.
fn fits_lead(profile: &GameProfile, guide: &RoleGuide, gear: &Gear) -> bool {
    guide.lead_doubled || score::leads(profile, guide, gear) != Some(false)
}

/// I pezzi liberi che così come sono battono `now`, il migliore per primo: spesso avanzi livellati per un altro. Si
/// guardano prima di spendere e quando la ricerca finisce senza aver trovato.
pub fn ready<'a>(profile: &GameProfile, guide: &RoleGuide, now: f64, gear: &'a [Gear]) -> Vec<(&'a Gear, f64)> {
    let free = gear.iter().filter(|g| g.equipped_by.is_none() && fits_lead(profile, guide, g));
    let mut out: Vec<_> = free.filter_map(|g| score::gear(profile, guide, g).filter(|s| *s > now).map(|s| (g, s))).collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

/// Probabilità che il pezzo, portato al massimo, arrivi a `target`. Simulazione a seme fisso: stesso pezzo, stessa
/// risposta; l'errore è sotto 1,6 punti percentuali (2σ su 4000 prove).
pub fn chance(profile: &GameProfile, guide: &RoleGuide, gear: &Gear, target: f64) -> f64 {
    let Some(rarity) = profile.rarity(gear.rarity) else { return 0.0 };
    let ideal = score::ideal(profile, guide, rarity, &gear.main);
    if ideal <= 0.0 {
        return 0.0;
    }
    let events = rarity.steps.iter().filter(|s| s.to > gear.level).count();
    let start = score::raw(profile, guide, &gear.subs);
    let needed = target * ideal / (100.0 * score::fit(guide, gear));
    if events == 0 {
        return if start >= needed { 1.0 } else { 0.0 };
    }
    // Per ogni secondaria possibile: peso d'uscita e tiri già tradotti in punti. Niente allocazioni per prova.
    let pool: Vec<(f64, Vec<(f64, f64)>)> = profile
        .subs
        .iter()
        .map(|d| {
            let k = guide.weight(&d.stat) / d.max();
            let banned = profile.main_excludes_sub && d.stat == gear.main;
            (if banned { 0.0 } else { d.weight }, d.tiers.iter().map(|t| (t.0 * k, t.1)).collect())
        })
        .collect();
    let owned: Vec<usize> = profile.subs.iter().enumerate().filter(|(_, d)| gear.subs.iter().any(|s| s.stat == d.stat)).map(|(i, _)| i).collect();
    let (mut rng, mut subs, mut hits) = (Rng(0x9E37_79B9_7F4A_7C15), Vec::with_capacity(rarity.max_subs), 0u32);
    for _ in 0..SAMPLES {
        subs.clear();
        subs.extend_from_slice(&owned);
        let mut points = start;
        for _ in 0..events {
            let i = if subs.len() < rarity.max_subs {
                let i = rng.pick(pool.len(), |i| if subs.contains(&i) { 0.0 } else { pool[i].0 });
                subs.push(i);
                i
            } else if profile.growth == Growth::RevealThenBoost && !subs.is_empty() {
                subs[rng.pick(subs.len(), |_| 1.0)]
            } else {
                break;
            };
            let tiers = &pool[i].1;
            points += tiers[rng.pick(tiers.len(), |t| tiers[t].1)].0;
        }
        hits += u32::from(points >= needed);
    }
    f64::from(hits) / f64::from(SAMPLES)
}

/// splitmix64: basta per una stima e non aggiunge dipendenze.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Un indice fra `0..n` con probabilità proporzionale a `weight`; quelli a peso zero non escono mai.
    fn pick(&mut self, n: usize, weight: impl Fn(usize) -> f64) -> usize {
        let mut x = self.unit() * (0..n).map(&weight).sum::<f64>();
        let mut last = 0;
        for i in (0..n).filter(|i| weight(*i) > 0.0) {
            last = i;
            x -= weight(i);
            if x < 0.0 {
                break;
            }
        }
        last
    }
}
