//! Cosa esce da una battaglia di un dominio, con che probabilità ne esce almeno un pezzo che serve, e quante battaglie ed energia ci
//! vogliono in media per una riga di «Da farmare». Le rese hanno la loro fonte in `drops.json`; finché non sono controllate nel gioco chi
//! le mostra deve dirlo.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::farm::Domain;
use crate::need::{Need, Reason, Search};
use crate::profile::GameProfile;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drops {
    pub rarity: u8,
    pub farms: Vec<Farm>,
    /// Slot → principale → probabilità.
    pub mains: BTreeMap<String, Share>,
    #[serde(default)]
    pub credits: Option<Credits>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Farm {
    pub id: String,
    pub pieces: Share,
    pub slots: Share,
    /// I set di un dominio escono alla pari: qui c'è solo quanto lo si sa.
    #[serde(default)]
    pub sets: Trust,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Share {
    pub p: BTreeMap<String, f64>,
    /// Il posto di cui si sa solo fra che valori sta; gli altri si dividono il resto.
    #[serde(default)]
    pub range: BTreeMap<String, [f64; 2]>,
    #[serde(flatten)]
    pub trust: Trust,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trust {
    /// Controllato nel gioco.
    pub verified: bool,
    /// Senza un campione, o con una parte ipotizzata.
    pub estimate: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Credits {
    /// Rarità → cosa costa ogni passo.
    pub rarities: BTreeMap<String, Vec<Fee>>,
    #[serde(default)]
    pub verified: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fee {
    pub to: u32,
    pub credits: u64,
}

impl Credits {
    /// I crediti per portare al massimo un pezzo che è a `level`.
    pub fn from(&self, rarity: u8, level: u32) -> Option<u64> {
        Some(self.rarities.get(&rarity.to_string())?.iter().filter(|f| f.to > level).map(|f| f.credits).sum())
    }
}

/// Un tipo di pezzo che può uscire, e la probabilità che un pezzo uscito sia quello.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer<'a> {
    pub set: &'a str,
    pub slot: &'a str,
    pub main: &'a str,
    pub p: f64,
}

/// Quanto ci vuole in media. Da un valore all'altro dove una resa si sa solo fra due valori; di solito sono uguali.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Yield {
    pub runs: [f64; 2],
    pub energy: [f64; 2],
    pub until: Until,
    pub trust: Trust,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Until {
    /// Nel consiglio: il primo pezzo fra più righe.
    First,
    /// Il pezzo che manca: trovarlo basta.
    Found,
    /// Un pezzo nuovo con cui si arriva agli obiettivi. È il minimo: conta ogni pezzo come se gli altri da finire si ritirassero ogni volta.
    Reached,
    /// Un pezzo del tipo giusto, che da solo non basta: quanto serva in tutto non si sa.
    Kind,
}

impl Yield {
    /// Per mettere in ordine: il caso peggiore. `None` = quanto ci vuole in tutto non si sa.
    pub(crate) fn rank(&self) -> Option<f64> {
        // Lo stesso conto fatto in un altro ordine non deve decidere.
        (self.until != Until::Kind).then(|| (self.energy[1] * 1e6).round())
    }
}

/// Fra chi è pari (`same`, in un elenco già ordinato) prima chi costa meno energia. Chi non si sa quanto costa resta dov'è.
pub(crate) fn cheapest_first<T: Clone>(items: &mut [T], same: impl Fn(&T, &T) -> bool, cost: impl Fn(&T) -> Option<f64>) {
    for tied in items.chunk_by_mut(same) {
        let mut known: Vec<(f64, T)> = tied.iter().filter_map(|t| Some((cost(t)?, t.clone()))).collect();
        known.sort_by(|a, b| a.0.total_cmp(&b.0));
        tied.iter_mut().filter(|t| cost(t).is_some()).zip(known).for_each(|(t, (_, k))| *t = k);
    }
}

impl Need {
    /// L'energia del luogo che ne chiede meno.
    pub(crate) fn energy(&self) -> Option<f64> {
        self.places.iter().filter_map(|p| p.yields.as_ref()?.rank()).min_by(f64::total_cmp)
    }

    fn until(&self) -> Until {
        match self.reason {
            Reason::Missing => Until::Found,
            Reason::Exhausted if self.chances.is_empty() => Until::Kind,
            Reason::Exhausted => Until::Reached,
        }
    }
}

impl Search<'_> {
    /// Quanto ci vuole in `place` per chiudere la riga da sola. `None` = non si sa.
    pub fn yields(&self, need: &Need, place: &str) -> Option<Yield> {
        let domain = self.catalog.farm.domains.iter().find(|d| d.id == place)?;
        let sets = domain.sets.iter().filter(|s| need.sets.is_empty() || need.sets.contains(s)).count();
        // Pezzi di nome diverso da due set insieme: dipende da quale esce prima.
        if need.count > 1 && sets > 1 {
            return None;
        }
        self.wait(domain, &[need], need.until(), |offers| (0..need.count).map(|had| offers.iter().map(|o| Some(o.p * self.hit(need, o, had)?)).sum()).collect())
    }

    /// Quanto ci vuole in `place` per il primo pezzo che serve a una qualsiasi delle righe.
    pub(crate) fn first_yield(&self, rows: &[&Need], place: &str) -> Option<Yield> {
        let domain = self.catalog.farm.domains.iter().find(|d| d.id == place)?;
        let least = rows.iter().map(|r| r.until()).min()?;
        // Chi non si chiude con un pezzo conta solo se nessun altro si chiude.
        let rows: Vec<&Need> = rows.iter().copied().filter(|r| least == Until::Kind || r.until() != Until::Kind).collect();
        let until = rows.iter().map(|r| r.until()).max().map(|u| if u == Until::Found && rows.len() > 1 { Until::First } else { u })?;
        // Un pezzo che serve a due conta una volta.
        let best = |o: &Offer| rows.iter().map(|r| self.hit(r, o, 0)).try_fold(0.0, |best, hit| Some(f64::max(best, hit?)));
        self.wait(domain, &rows, until, |offers| Some(vec![offers.iter().map(|o| Some(o.p * best(o)?)).sum::<Option<f64>>()?]))
    }

    /// `each`: dalle uscite possibili, la probabilità che un pezzo uscito sia il primo che serve, poi il secondo…
    fn wait(&self, domain: &Domain, rows: &[&Need], until: Until, each: impl Fn(&[Offer]) -> Option<Vec<f64>>) -> Option<Yield> {
        let drops = self.drops?;
        let farm = drops.farm(domain)?;
        let runs = farm.cases().into_iter().map(|f| {
            let each = each(&f.offers(self.profile, drops, domain)?)?;
            // Mai visto uscire non vuol dire che non esca: non si sa.
            each.iter().all(|p| *p > 0.0).then(|| f.runs(&each))
        });
        let runs: Vec<f64> = runs.collect::<Option<_>>()?;
        let span = [runs.iter().copied().fold(f64::INFINITY, f64::min), runs.iter().copied().fold(0.0, f64::max)];
        let mains = rows.iter().filter(|r| !r.mains.is_empty()).filter_map(|r| drops.mains.get(&r.slot));
        let sure = [farm.pieces.trust, farm.slots.trust, farm.sets].into_iter().chain(mains.map(|m| m.trust));
        let trust = sure.fold(Trust { verified: true, estimate: false }, |a, b| Trust { verified: a.verified && b.verified, estimate: a.estimate || b.estimate });
        // Le specie di un set escono alla pari solo per ipotesi.
        let guessed = rows.iter().any(|r| domain.sets.iter().any(|s| r.sets.contains(s) && self.named(r, s, 0) != Some(1.0)));
        Some(Yield { runs: span, energy: span.map(|r| r * f64::from(domain.energy)), until, trust: Trust { estimate: trust.estimate || guessed, ..trust } })
    }

    /// La probabilità che un pezzo di quel tipo serva alla riga, quando ne ha già trovati `had`. `None` = non si sa.
    fn hit(&self, need: &Need, offer: &Offer, had: usize) -> Option<f64> {
        let right = need.slot == offer.slot && (need.sets.is_empty() || need.sets.iter().any(|s| s == offer.set)) && (need.mains.is_empty() || need.mains.iter().any(|m| m == offer.main));
        if !right {
            return Some(0.0);
        }
        let reaches = if need.chances.is_empty() { 1.0 } else { need.chances.get(offer.main).copied().unwrap_or(0.0) };
        Some(reaches * self.named(need, offer.set, had)?)
    }

    /// La parte delle specie di `set` in quel posto che va bene, tolte le `had` già trovate. `None` = il catalogo non le conosce tutte.
    fn named(&self, need: &Need, set: &str, had: usize) -> Option<f64> {
        // Dove ogni posto è diverso un set ha un pezzo solo per posto.
        if need.names.is_empty() || self.profile.slots.len() == self.profile.pieces {
            return (need.count == 1).then_some(1.0);
        }
        let all = self.every_species(&need.slot, set)?;
        let good = need.names.iter().filter(|n| all.contains(self.profile.plain(n))).count();
        Some(good.saturating_sub(had) as f64 / all.len().max(1) as f64)
    }
}

/// `None` = le rese di quel dominio non si conoscono.
pub fn offers<'a>(profile: &'a GameProfile, drops: &'a Drops, domain: &'a Domain) -> Option<(&'a Farm, Vec<Offer<'a>>)> {
    let farm = drops.farm(domain)?;
    Some((farm, farm.offers(profile, drops, domain)?))
}

impl Drops {
    fn farm(&self, domain: &Domain) -> Option<&Farm> {
        self.farms.iter().find(|f| domain.slots.iter().all(|s| f.slots.p.contains_key(s)))
    }
}

impl Farm {
    fn offers<'a>(&self, profile: &'a GameProfile, drops: &'a Drops, domain: &'a Domain) -> Option<Vec<Offer<'a>>> {
        let mut out = Vec::new();
        for slot in &domain.slots {
            let mains: Vec<(&str, f64)> = match drops.mains.get(slot) {
                Some(share) => share.p.iter().map(|(m, p)| (m.as_str(), *p)).collect(),
                None => match profile.slots.iter().find(|s| s.id == *slot)?.mains.as_slice() {
                    [only] => vec![(only, 1.0)],
                    _ => return None,
                },
            };
            for set in &domain.sets {
                out.extend(mains.iter().map(|(main, p)| Offer { set, slot, main, p: p * self.slots.p[slot] / domain.sets.len() as f64 }));
            }
        }
        Some(out)
    }

    /// Lo stesso dominio ai due capi di ciò che non si sa.
    fn cases(&self) -> Vec<Farm> {
        let Some((slot, ends)) = self.slots.range.iter().next() else { return vec![self.clone()] };
        let now = self.slots.p[slot];
        let with = |p: f64| {
            let share = |(s, v): (&String, &f64)| (s.clone(), if s == slot { p } else { v * (1.0 - p) / (1.0 - now) });
            Farm { slots: Share { p: self.slots.p.iter().map(share).collect(), ..self.slots.clone() }, ..self.clone() }
        };
        ends.map(with).into()
    }

    /// Le battaglie che servono in media per trovare uno dopo l'altro i pezzi che riescono con probabilità `each`, tutte sopra zero. Mai meno di una.
    pub fn runs(&self, each: &[f64]) -> f64 {
        let last = each.len();
        let mut wait = vec![0.0; last + 1];
        for had in (0..last).rev() {
            let mut then = vec![0.0; last + 1];
            for (n, p) in &self.pieces.p {
                let mut at = vec![0.0; last + 1];
                at[had] = 1.0;
                for _ in 0..n.parse().unwrap_or(0) {
                    for k in (had..last).rev() {
                        let up = at[k] * each[k];
                        at[k] -= up;
                        at[k + 1] += up;
                    }
                }
                then.iter_mut().zip(at).for_each(|(t, a)| *t += p * a);
            }
            let rest: f64 = (had + 1..last).map(|k| then[k] * wait[k]).sum();
            wait[had] = (1.0 + rest) / (1.0 - then[had]);
        }
        wait[0]
    }

    /// La probabilità che in una battaglia esca almeno un pezzo di quelli che riescono con probabilità `each`.
    pub fn at_least_one(&self, each: f64) -> f64 {
        self.pieces.p.iter().map(|(n, p)| p * (1.0 - (1.0 - each).powi(n.parse().unwrap_or(0)))).sum()
    }

    pub fn mean(&self) -> f64 {
        self.pieces.p.iter().map(|(n, p)| p * n.parse::<f64>().unwrap_or(0.0)).sum()
    }
}
