//! Il totale del personaggio con altri pezzi addosso, e la ricerca dei pezzi **insieme**.
//!
//! Si parte dal totale letto nel gioco: si toglie ciò che danno i pezzi indossati e si aggiunge ciò che danno i nuovi.
//! Livello, arma e nodi dell'albero restano dentro il totale letto, quindi non vanno conosciuti né indovinati.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::goal::{Bases, Stats};
use crate::model::Gear;
use crate::profile::{GameProfile, Rarity};

/// Ciò che il gioco mostra di un personaggio coi pezzi che indossa ora.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shown {
    pub total: Stats,
    /// La parte che le percentuali moltiplicano (personaggio e arma), per le statistiche di [`Bases::scaled`].
    pub base: Stats,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Guide,
    User,
}

/// Un obiettivo su una statistica totale: è un dato che l'utente può cambiare.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bound {
    pub stat: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    pub origin: Origin,
    pub source: String,
    /// Va raggiunto anche se adesso è fuori. Falso = basta non peggiorare.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub firm: bool,
}

impl Bound {
    /// Chi è già fuori non deve peggiorare, o deve rientrare se `firm`; chi è dentro non deve uscire. Un valore ignoto non passa.
    pub(crate) fn allows(&self, now: &Stats, then: &Stats) -> bool {
        let (Some(now), Some(then)) = (now.get(&self.stat), then.get(&self.stat)) else { return false };
        let (low, high) = if self.firm { (f64::INFINITY, f64::NEG_INFINITY) } else { (*now, *now) };
        self.min.is_none_or(|m| *then >= m.min(low) - 1e-6) && self.max.is_none_or(|m| *then <= m.max(high) + 1e-6)
    }

    /// Il totale è dentro i limiti, qualunque fosse prima. `None` = nel totale quella statistica non c'è.
    pub fn reached(&self, total: &Stats) -> Option<bool> {
        let v = total.get(&self.stat)?;
        Some(self.min.is_none_or(|m| *v >= m - 1e-6) && self.max.is_none_or(|m| *v <= m + 1e-6))
    }
}

/// Ciò che i pezzi danno, set compresi, sommato per statistica. `Err` = un valore manca: il totale non si può dire.
pub(crate) fn given(profile: &GameProfile, bases: &Bases, worn: &[&Gear]) -> Result<Stats, String> {
    let mut sum = Stats::new();
    let mut add = |stat: &str, v: f64| *sum.entry(stat.to_owned()).or_default() += v;
    let full = profile.rarity(bases.rarity).map(Rarity::max_level);
    let mut sets: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for g in worn {
        if g.rarity != bases.rarity || Some(g.level) != full {
            return Err(format!("«{}» non è al massimo: il valore della principale non è nel catalogo", g.name));
        }
        let main = bases.mains.get(&g.slot).and_then(|m| m.get(&g.main));
        add(&g.main, *main.ok_or_else(|| format!("valore della principale {} di {} assente dal catalogo", profile.stat(&g.main), profile.label(&g.slot)))?);
        bases.fixed.get(&g.slot).into_iter().flatten().for_each(|(s, v)| add(s, *v));
        g.subs.iter().for_each(|s| add(&s.stat, s.value));
        // Due pezzi con lo stesso nome contano una volta sola per il set.
        sets.entry(&g.set).or_default().insert(&g.name);
    }
    for (name, names) in sets {
        let set = bases.sets.get(name).ok_or_else(|| format!("set «{name}» assente dal catalogo"))?;
        for step in set.steps.iter().filter(|s| s.pieces <= names.len()) {
            step.bonus.iter().for_each(|(s, v)| add(s, *v));
        }
    }
    Ok(sum)
}

/// Il totale che il gioco mostrerebbe con `new` al posto di `old`.
pub fn after(profile: &GameProfile, bases: &Bases, shown: &Shown, old: &[&Gear], new: &[&Gear]) -> Result<Stats, String> {
    swap(profile, bases, shown, &given(profile, bases, old)?, &given(profile, bases, new)?)
}

fn swap(profile: &GameProfile, bases: &Bases, shown: &Shown, old: &Stats, new: &Stats) -> Result<Stats, String> {
    let gain = |s: &str| new.get(s).unwrap_or(&0.0) - old.get(s).unwrap_or(&0.0);
    let mut then = shown.total.clone();
    for (stat, value) in &mut then {
        *value += gain(stat);
        if let Some(pct) = bases.scaled.get(stat) {
            let base = shown.base.get(stat).ok_or_else(|| format!("la base di {} non è stata letta", profile.stat(stat)))?;
            *value += base * gain(pct) / 100.0;
        }
    }
    Ok(then)
}

/// Cosa deve restare vero della combinazione.
pub struct Rules<'a> {
    /// (set, pezzi di nome diverso) da tenere attivi.
    pub sets: &'a [(String, usize)],
    pub bounds: &'a [Bound],
    /// Almeno un pezzo deve essere così. `None` = non importa.
    pub lead: Option<&'a dyn Fn(&Gear) -> bool>,
    /// Gli stessi slot di adesso: un pezzo per volta, un'altra disposizione passerebbe sopra il peso massimo.
    pub same_slots: bool,
    /// A parità quasi di valore si preferisce chi ha di più di una statistica.
    pub tie: Option<&'a Tie>,
}

impl Rules<'_> {
    /// Il valore da cui si è alla pari con `top`.
    fn least(&self, top: f64) -> f64 {
        top / (1.0 + self.tie.map_or(0.0, |t| t.within) / 100.0)
    }
}

/// Due combinazioni che distano meno di `within` percento valgono uguale: vince chi ha più `stat`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tie {
    pub stat: String,
    pub within: f64,
}

impl Tie {
    fn get(&self, o: &Outfit) -> f64 {
        o.total.get(&self.stat).copied().unwrap_or(f64::NEG_INFINITY)
    }

    /// `a` rende più di `b`, ma di così poco che conta ciò che perde.
    pub fn refuses(&self, a: &Outfit, b: &Outfit) -> bool {
        a.worth < b.worth * (1.0 + self.within / 100.0) && self.get(a) < self.get(b)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outfit {
    /// Gli id dei pezzi indossati.
    pub gear: Vec<String>,
    pub swaps: usize,
    pub total: Stats,
    pub worth: f64,
}

/// La combinazione migliore per ogni numero di scambi, da zero in su: chi chiama decide quanti ne valgono la pena.
/// `free` sono i pezzi che si possono prendere. Un pezzo senza tutti i valori resta fuori; se manca a uno indossato è un errore.
pub fn together(
    profile: &GameProfile,
    bases: &Bases,
    shown: &Shown,
    worn: &[&Gear],
    free: &[&Gear],
    rules: &Rules,
    worth: &dyn Fn(&Stats) -> f64,
) -> Result<Vec<Outfit>, String> {
    let old = given(profile, bases, worn)?;
    let slots = kinds(worn);
    let held: BTreeSet<&str> = worn.iter().map(|g| g.id.as_str()).collect();
    let usable = |g: &&&Gear| !held.contains(g.id.as_str()) && given(profile, bases, &[**g]).is_ok();
    let pool: Vec<&Gear> = worn.iter().chain(free.iter().filter(usable)).copied().collect();
    let mut search = Search { profile, bases, shown, old, slots, held, rules, worth, best: BTreeMap::new() };
    search.grow(&pool, &mut Vec::new());
    let best = |all: Vec<Outfit>| {
        let top = all.iter().map(|o| o.worth).fold(f64::NEG_INFINITY, f64::max);
        let value = |o: &Outfit| rules.tie.map_or((0.0, o.worth), |t| (t.get(o), o.worth));
        let near = all.into_iter().filter(|o| o.worth >= rules.least(top));
        near.reduce(|a, b| if value(&b) > value(&a) { b } else { a })
    };
    Ok(std::mem::take(&mut search.best).into_values().filter_map(best).collect())
}

fn kinds(gear: &[&Gear]) -> Vec<String> {
    let mut slots: Vec<String> = gear.iter().map(|g| g.slot.clone()).collect();
    slots.sort();
    slots
}

struct Search<'a> {
    profile: &'a GameProfile,
    bases: &'a Bases,
    shown: &'a Shown,
    old: Stats,
    slots: Vec<String>,
    held: BTreeSet<&'a str>,
    rules: &'a Rules<'a>,
    worth: &'a dyn Fn(&Stats) -> f64,
    /// Per numero di scambi, chi dista dal migliore visto fin lì meno di quanto ammette [`Rules::tie`].
    best: BTreeMap<usize, Vec<Outfit>>,
}

impl<'a> Search<'a> {
    fn grow(&mut self, pool: &[&'a Gear], picked: &mut Vec<&'a Gear>) {
        let weight = |g: &&Gear| self.profile.slots.iter().find(|s| s.id == g.slot).map_or(0, |s| s.weight);
        if self.profile.weight_cap.is_some_and(|cap| picked.iter().map(weight).sum::<u32>() > cap) {
            return;
        }
        // Senza un peso massimo ogni slot tiene un pezzo solo.
        if self.profile.weight_cap.is_none() && picked.split_last().is_some_and(|(last, rest)| rest.iter().any(|g| g.slot == last.slot)) {
            return;
        }
        if picked.len() == self.profile.pieces {
            return self.weigh(picked);
        }
        for (n, g) in pool.iter().enumerate() {
            picked.push(g);
            self.grow(&pool[n + 1..], picked);
            picked.pop();
        }
    }

    fn weigh(&mut self, picked: &[&Gear]) {
        let names = |set: &str| picked.iter().filter(|g| g.set == set).map(|g| &g.name).collect::<BTreeSet<_>>().len();
        if self.rules.sets.iter().any(|(set, pieces)| names(set) < *pieces) {
            return;
        }
        if self.rules.lead.is_some_and(|lead| !picked.iter().any(|g| lead(g))) || (self.rules.same_slots && kinds(picked) != self.slots) {
            return;
        }
        let Ok(total) = given(self.profile, self.bases, picked).and_then(|new| swap(self.profile, self.bases, self.shown, &self.old, &new)) else { return };
        if !self.rules.bounds.iter().all(|b| b.allows(&self.shown.total, &total)) {
            return;
        }
        let swaps = picked.iter().filter(|g| !self.held.contains(g.id.as_str())).count();
        let worth = (self.worth)(&total);
        let all = self.best.entry(swaps).or_default();
        let top = all.iter().map(|o| o.worth).fold(f64::NEG_INFINITY, f64::max);
        if all.is_empty() || worth >= self.rules.least(top) {
            if worth > top {
                let least = self.rules.least(worth);
                all.retain(|o| o.worth >= least);
            }
            all.push(Outfit { gear: picked.iter().map(|g| g.id.clone()).collect(), swaps, total, worth });
        }
    }
}
