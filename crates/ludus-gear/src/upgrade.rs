//! Potenziamento in serie con un tetto. A ogni passo si sale il pezzo con la miglior probabilità di riuscita per
//! costo residuo, si rilegge e si ridecide: un pezzo sfortunato perde il turno da solo, senza soglie per livello.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::cost::{add, fits, Cost};
use crate::draw::{Pool, Rng};
use crate::limits::Day;
use crate::model::{Gear, RoleGuide};
use crate::profile::GameProfile;
use crate::score;

const SAMPLES: u32 = 4000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    /// Spesa massima per risorsa in questa ricerca. Una risorsa assente non si spende, se non sta in `unlimited`.
    pub budget: Cost,
    /// Quanti pezzi diversi si possono toccare.
    pub max_pieces: usize,
    /// Sotto questa probabilità di riuscire un pezzo si abbandona.
    pub min_chance: f64,
    /// Il punteggio da cui un pezzo basta: non si sostituisce e per quel posto non si prova altro. Assente = si cerca sempre il meglio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enough: Option<f64>,
    /// Le risorse che l'utente ha voluto senza tetto. Un limite che freni il pezzo serve comunque ([`Limits::covers`]).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub unlimited: BTreeSet<String>,
    /// Quanti pezzi interi, da 0 al massimo, si possono pagare; un pezzo fermato prima conta solo per la sua parte. Assente = senza limite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub levelings: Option<f64>,
    /// Quanto al più nelle ultime 24 ore, con gli altri ordini dello stesso gioco. Assente = senza limite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<Day>,
}

impl Limits {
    /// Limiti di partenza per un personaggio: ogni risorsa ha un tetto (tre pezzi interi), perché senza un tetto si spende tutto.
    pub fn usual(profile: &GameProfile) -> Self {
        let piece = profile.rarities.iter().max_by_key(|r| r.id).map(|r| r.cost_from(0)).unwrap_or_default();
        Self { budget: piece.into_iter().map(|(k, v)| (k, v * 3)).collect(), max_pieces: 10, min_chance: 0.05, ..Self::default() }
    }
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

/// Ricerca su un pezzo solo, senza il gioco: guarda soltanto `budget`. Ciò che spende davvero passa da [`crate::improve`].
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
pub(crate) fn fits_lead(profile: &GameProfile, guide: &RoleGuide, gear: &Gear) -> bool {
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

/// Cosa ci si aspetta da un pezzo portato al massimo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Outlook {
    /// Probabilità di arrivare a `target`.
    pub chance: f64,
    /// Di quanti punti supera `target` in media; le volte che non ci arriva contano zero.
    pub gain: f64,
}

/// Probabilità che il pezzo, portato al massimo, arrivi a `target`.
pub fn chance(profile: &GameProfile, guide: &RoleGuide, gear: &Gear, target: f64) -> f64 {
    outlook(profile, guide, gear, target).chance
}

/// Il punteggio che un pezzo come `gear`, portato al massimo, raggiunge con probabilità `chance`.
pub fn reachable(profile: &GameProfile, guide: &RoleGuide, gear: &Gear, chance: f64) -> f64 {
    let (mut low, mut high) = (0.0, 100.0);
    for _ in 0..8 {
        let middle = (low + high) / 2.0;
        if outlook(profile, guide, gear, middle).chance >= chance { low = middle } else { high = middle }
    }
    low
}

/// Simulazione a seme fisso: stesso pezzo, stessa risposta; l'errore sulla probabilità è sotto 1,6 punti percentuali (2σ su
/// 4000 prove).
pub fn outlook(profile: &GameProfile, guide: &RoleGuide, gear: &Gear, target: f64) -> Outlook {
    let Some(rarity) = profile.rarity(gear.rarity) else { return Outlook::default() };
    let ideal = score::ideal(profile, guide, rarity, &gear.main);
    if ideal <= 0.0 {
        return Outlook::default();
    }
    let events = rarity.events(profile.growth, gear);
    let start = score::raw(profile, guide, &gear.subs);
    let point = 100.0 * score::fit(profile, guide, gear) / ideal;
    let needed = target / point;
    if events == 0 {
        return if start >= needed { Outlook { chance: 1.0, gain: (start - needed) * point } } else { Outlook::default() };
    }
    // I tiri già tradotti in punti. Niente allocazioni per prova.
    let worth: Vec<f64> = profile.subs.iter().map(|d| guide.weight(&d.stat) / d.max()).collect();
    let pool = Pool::new(profile, rarity, &gear.main);
    let owned: Vec<usize> = profile.subs.iter().enumerate().filter(|(_, d)| gear.subs.iter().any(|s| s.stat == d.stat)).map(|(i, _)| i).collect();
    let (mut rng, mut subs, mut hits, mut over) = (Rng(0x9E37_79B9_7F4A_7C15), Vec::with_capacity(rarity.max_subs), 0u32, 0.0);
    for _ in 0..SAMPLES {
        subs.clear();
        subs.extend_from_slice(&owned);
        let mut points = start;
        for _ in 0..events {
            let Some((i, more)) = pool.step(&mut rng, &mut subs) else { break };
            points += more * worth[i];
        }
        hits += u32::from(points >= needed);
        over += (points - needed).max(0.0);
    }
    Outlook { chance: f64::from(hits) / f64::from(SAMPLES), gain: over * point / f64::from(SAMPLES) }
}
