//! Materiali, luoghi e tempo. Vale per livelli, armi, abilità ed equipaggiamento: sono tutti passi con un costo.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Quantità per risorsa. L'esperienza e la moneta sono risorse come le altre.
pub type Cost = BTreeMap<String, u64>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub to: u32,
    pub cost: Cost,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stamina {
    pub name: String,
    pub per_day: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub place: String,
    /// Assente = si raccoglie senza spendere energia.
    #[serde(default)]
    pub stamina: Option<u32>,
    /// Resa media di una corsa. Assente = non misurata: il tempo resta sconosciuto, non zero.
    #[serde(default)]
    pub per_run: Option<f64>,
}

pub fn add(total: &mut Cost, cost: &Cost) {
    for (k, v) in cost {
        *total.entry(k.clone()).or_default() += v;
    }
}

pub fn fits(cost: &Cost, budget: &Cost, spent: &Cost) -> bool {
    cost.iter().all(|(k, v)| budget.get(k).is_none_or(|max| spent.get(k).copied().unwrap_or(0) + v <= *max))
}

/// Costo dei passi oltre `from`, fino a `to` compreso.
pub fn between(steps: &[Step], from: u32, to: u32) -> Cost {
    let mut total = Cost::new();
    for s in steps.iter().filter(|s| s.to > from && s.to <= to) {
        add(&mut total, &s.cost);
    }
    total
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Farm {
    pub resource: String,
    pub missing: u64,
    pub place: Option<String>,
    pub runs: Option<u64>,
    pub stamina: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FarmPlan {
    pub items: Vec<Farm>,
    pub stamina: u64,
    pub days: f64,
    /// Risorse mancanti di cui non si conosce il tempo: con anche una sola, `days` è un minimo.
    pub unknown: Vec<String>,
}

pub fn farm(need: &Cost, owned: &Cost, sources: &BTreeMap<String, Source>, stamina: &Stamina) -> FarmPlan {
    let (mut items, mut unknown, mut total) = (Vec::new(), Vec::new(), 0u64);
    for (resource, n) in need {
        let missing = n.saturating_sub(owned.get(resource).copied().unwrap_or(0));
        if missing == 0 {
            continue;
        }
        let source = sources.get(resource);
        let runs = source.and_then(|s| s.per_run).filter(|y| *y > 0.0).map(|y| (missing as f64 / y).ceil() as u64);
        let spent = runs.zip(source.and_then(|s| s.stamina)).map(|(r, s)| r * u64::from(s));
        match spent {
            Some(s) => total += s,
            None => unknown.push(resource.clone()),
        }
        items.push(Farm { resource: resource.clone(), missing, place: source.map(|s| s.place.clone()), runs, stamina: spent });
    }
    let days = total as f64 / f64::from(stamina.per_day.max(1));
    FarmPlan { items, stamina: total, days, unknown }
}
