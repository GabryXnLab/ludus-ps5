//! I pezzi che il proprietario ha deciso di tenere senza etichetta, anche dove il calcolo li vorrebbe altrove: `kept.json` accanto
//! all'inventario. Si riconoscono da ciò che sono, non da dove stanno: la posizione cambia a ogni drop.

use ludus_gear::{Gear, Sub};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    pub set: String,
    pub name: String,
    pub slot: String,
    pub main: String,
    /// Tutte, in qualsiasi ordine: è ciò che distingue due pezzi con lo stesso nome.
    pub subs: Vec<Sub>,
    /// Perché, per chi rilegge il file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
}

impl Kept {
    pub fn of(gear: &Gear) -> Self {
        Self { set: gear.set.clone(), name: gear.name.clone(), slot: gear.slot.clone(), main: gear.main.clone(), subs: gear.subs.clone(), why: String::new() }
    }

    pub fn is(&self, gear: &Gear) -> bool {
        let same = |a: &Sub| gear.subs.iter().any(|b| a.stat == b.stat && (a.value - b.value).abs() < 0.05);
        (&self.set, &self.name, &self.slot, &self.main, self.subs.len()) == (&gear.set, &gear.name, &gear.slot, &gear.main, gear.subs.len()) && self.subs.iter().all(same)
    }
}

/// I tenuti che non corrispondono a un solo pezzo: chi applica solo quelli non parte.
pub fn astray<'a>(kept: &'a [Kept], gear: impl Iterator<Item = &'a Gear> + Clone) -> Vec<String> {
    let count = |k: &Kept| gear.clone().filter(|g| k.is(g)).count();
    kept.iter().map(|k| (k, count(k))).filter(|(_, n)| *n != 1).map(|(k, n)| format!("«{}» {} {}: {n} pezzi", k.name, k.set, k.main)).collect()
}
