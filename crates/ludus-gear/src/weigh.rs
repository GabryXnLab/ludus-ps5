//! I pesi delle secondarie da due fonti: il calcolo dai dati del gioco e l'ordine di una guida scritta.
//!
//! Il calcolo dà a un personaggio di supporto solo energia e statistica di base, anche quando chi scrive guide gli mette il critico per
//! primo (Cantarella, Chisa: 31/12). Quindi comanda l'ordine della guida; il calcolo riempie ciò che lei non nomina, senza superarla.

use std::collections::BTreeMap;

use crate::model::RoleGuide;
use crate::tuning::Tuning;

/// Da qui in su una statistica è fra le prime; sotto `IGNORED` è come se non contasse.
const FIRST: f64 = 0.7;
const IGNORED: f64 = 0.1;

/// I pesi di un ordine a gradini, il più importante per primo.
pub fn ranked(tuning: &Tuning, priority: &[Vec<String>]) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for (at, stat) in priority.iter().enumerate().flat_map(|(at, stats)| stats.iter().map(move |s| (at, s))) {
        out.entry(stat.clone()).or_insert(tuning.tiers[at.min(tuning.tiers.len() - 1)]);
    }
    out
}

/// Ciò che la guida nomina pesa come dice lei; il resto tiene il peso calcolato, ma mai sopra il gradino dopo il suo ultimo.
pub fn blend(tuning: &Tuning, calculated: &BTreeMap<String, f64>, told: &BTreeMap<String, f64>) -> BTreeMap<String, f64> {
    let Some(last) = told.values().copied().reduce(f64::min) else { return calculated.clone() };
    let next = tuning.tiers.iter().copied().find(|t| *t < last).unwrap_or(last);
    let mut out: BTreeMap<String, f64> = calculated.iter().map(|(s, w)| (s.clone(), w.min(next))).collect();
    out.extend(told.clone());
    out
}

/// Una statistica che per una fonte è fra le prime e per l'altra non conta.
#[derive(Clone, Debug, PartialEq)]
pub struct Gap {
    pub role: String,
    pub stat: String,
    pub calculated: f64,
    pub told: f64,
}

/// Dove le due fonti si contraddicono, da guardare quando si rigenerano i dati. Un personaggio con una fonte sola non ne ha.
pub fn gaps(calculated: &[RoleGuide], more: &[RoleGuide]) -> Vec<Gap> {
    let mut out = Vec::new();
    for guide in calculated {
        let Some(other) = more.iter().find(|m| m.role == guide.role && !m.weights.is_empty()) else { continue };
        let stats: std::collections::BTreeSet<&String> = guide.weights.keys().chain(other.weights.keys()).collect();
        let pairs = stats.into_iter().map(|s| (s, guide.weight(s), other.weight(s)));
        let far = pairs.filter(|(_, a, b)| a.max(*b) >= FIRST && a.min(*b) < IGNORED);
        out.extend(far.map(|(stat, calculated, told)| Gap { role: guide.role.clone(), stat: stat.clone(), calculated, told }));
    }
    out
}
