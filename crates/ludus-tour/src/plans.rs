//! I piani automatici del gioco contro il verdetto di Ludus: cosa può segnare il gioco da solo, e cosa resta da rivedere.
//!
//! Un piano distingue solo set, slot e principale. Ogni principale ha un segno suo, blocco o scarto
//! (visto il 31/12): dove lo scarto potrebbe essere sbagliato resta senza.

use std::collections::{BTreeMap, BTreeSet};

use ludus_gear::labels::{auto_plans, AutoPlan, Label, Wanted};
use ludus_gear::{Catalog, Gear, GameProfile, Inventory};
use serde::Serialize;

/// Il piano di un set com'è da impostare nel gioco.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SetPlan {
    pub set: String,
    /// Slot → principali da tenere.
    pub keep: BTreeMap<String, BTreeSet<String>>,
    /// Slot da non impostare, col motivo.
    pub out: BTreeMap<String, String>,
    /// Slot in cui il set non ha pezzi: l'editor del gioco non ne mostra le righe.
    pub absent: BTreeSet<String>,
    /// Principali da lasciare senza segni in uno slot impostato: non si sa se servono.
    pub leave: BTreeMap<String, BTreeSet<String>>,
    pub count: Count,
    /// Pezzi già potenziati e liberi che il piano scarterebbe: se il gioco tocchi anche quelli non si sa.
    pub grown: Vec<Gear>,
}

/// I pezzi liberi mai potenziati di un set, a caselle.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Count {
    /// Il piano dice ciò che direbbe Ludus.
    pub agreed: usize,
    /// Il piano tiene ciò che Ludus scarterebbe o lascerebbe: si corregge dall'inventario.
    pub too_kind: usize,
    /// Il piano scarterebbe ciò che Ludus non scarta. Deve essere zero.
    pub wrong: usize,
    /// Che il piano non segna: li segna Ludus.
    pub left: usize,
}

/// I piani da impostare, e quanti pezzi di set senza piano restano a Ludus.
pub fn plans(profile: &GameProfile, catalog: &Catalog, wanted: &Wanted, inventory: &Inventory) -> (Vec<SetPlan>, usize) {
    let all: Vec<SetPlan> = auto_plans(profile, wanted).into_iter().map(|p| plan(profile, catalog, wanted, inventory, p)).collect();
    let planned = |g: &&Gear| all.iter().any(|p| p.set == g.set);
    let rest = inventory.gear.iter().filter(|g| fresh(g) && !planned(g)).count();
    (all, rest)
}

fn fresh(gear: &Gear) -> bool {
    gear.equipped_by.is_none() && gear.level == 0
}

fn plan(profile: &GameProfile, catalog: &Catalog, wanted: &Wanted, inventory: &Inventory, auto: AutoPlan) -> SetPlan {
    let has = catalog.set_slots(&auto.set);
    let absent: BTreeSet<String> = profile.slots.iter().map(|s| &s.id).filter(|id| has.as_ref().is_some_and(|h| !h.contains(id.as_str()))).cloned().collect();
    let mut out = BTreeMap::new();
    for slot in profile.slots.iter().map(|s| &s.id) {
        let why = if absent.contains(slot) {
            "il set non ha pezzi qui".into()
        } else if auto.unknown.contains(slot) {
            "una guida tace, o non dice quale pezzo va nel posto principale".into()
        } else if !auto.keep.contains_key(slot) {
            "nessuno lo vuole: un piano vuoto non si è mai visto".into()
        } else {
            continue;
        };
        out.insert(slot.clone(), why);
    }
    let keep: BTreeMap<_, _> = auto.keep.into_iter().filter(|(slot, _)| !out.contains_key(slot)).collect();
    let leave: BTreeMap<_, _> = auto.unsure.into_iter().filter(|(slot, _)| !out.contains_key(slot)).collect();
    let left = |g: &Gear| leave.get(&g.slot).is_some_and(|mains: &BTreeSet<String>| mains.contains(&g.main));
    let kept = |g: &Gear| keep.get(&g.slot).filter(|_| !left(g)).map(|mains| mains.contains(&g.main));
    let mut count = Count::default();
    let own = || inventory.gear.iter().filter(|g| g.set == auto.set && g.equipped_by.is_none());
    for gear in own().filter(|g| fresh(g)) {
        // Lo stato di adesso non conta: si chiede cosa merita il pezzo.
        let label = wanted.fresh(profile, &Gear { locked: Some(false), ..gear.clone() });
        *match (kept(gear), label) {
            (None, _) => &mut count.left,
            (Some(true), Label::Lock) | (Some(false), Label::Discard) => &mut count.agreed,
            (Some(true), _) => &mut count.too_kind,
            (Some(false), _) => &mut count.wrong,
        } += 1;
    }
    let grown = own().filter(|g| g.level > 0 && kept(g) == Some(false)).cloned().collect();
    SetPlan { set: auto.set, keep, out, absent, leave, count, grown }
}
