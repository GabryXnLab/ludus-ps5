//! Tenere o segnare come scarto: il verdetto su un pezzo guarda tutti i personaggi, non solo chi lo cercava.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::model::{Gear, RoleGuide};
use crate::profile::GameProfile;
use crate::{score, upgrade};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Label {
    Keep,
    Discard,
    /// Il verdetto manca: guida assente, rarità ignota o gioco in cui lo scarto distrugge. Non si tocca.
    Leave,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Verdict {
    pub gear: String,
    pub label: Label,
    /// Il personaggio a cui serve di più, con la probabilità di battere ciò che ha.
    pub best_for: Option<(String, f64)>,
}

/// `equipped` dà il punteggio del pezzo più debole di (personaggio, slot); assente = slot vuoto, quindi 0.
/// Un pezzo già al massimo ha probabilità 0 o 1: la stessa regola vale per i drop nuovi e per gli avanzi.
pub fn review(
    profile: &GameProfile,
    guides: &[RoleGuide],
    equipped: &BTreeMap<(String, String), f64>,
    gear: &Gear,
    min_chance: f64,
) -> Verdict {
    let verdict = |label, best_for| Verdict { gear: gear.id.clone(), label, best_for };
    if gear.locked || gear.equipped_by.is_some() {
        return verdict(Label::Keep, None);
    }
    if guides.is_empty() || profile.rarity(gear.rarity).is_none() {
        return verdict(Label::Leave, None);
    }
    // Una guida che vuole questo set ma tace sullo slot non dice che il pezzo è inutile.
    let unknown = guides.iter().any(|g| g.sets.contains(&gear.set) && !g.mains.contains_key(&gear.slot));
    let best = guides
        .iter()
        .filter(|g| g.sets.contains(&gear.set) && g.mains.get(&gear.slot).is_some_and(|m| m.contains(&gear.main)))
        .map(|g| {
            let now = equipped.get(&(g.role.clone(), gear.slot.clone())).copied().unwrap_or(0.0);
            // Oltre il pezzo attuale, non alla pari: un doppione non è un miglioramento.
            (g.role.clone(), upgrade::chance(profile, g, gear, now + f64::EPSILON.max(now * 1e-9) + 1e-6))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1));
    let label = match &best {
        Some((_, c)) if *c >= min_chance => Label::Keep,
        _ if unknown => Label::Leave,
        _ if profile.labels.discard_is_label => Label::Discard,
        _ => Label::Leave,
    };
    verdict(label, best)
}

/// Punteggio più debole per (personaggio, slot), per `review`.
pub fn weakest(profile: &GameProfile, guides: &[RoleGuide], all: &[Gear]) -> BTreeMap<(String, String), f64> {
    let mut out = BTreeMap::new();
    for g in all {
        let Some(guide) = g.equipped_by.as_ref().and_then(|r| guides.iter().find(|x| &x.role == r)) else { continue };
        let Some(s) = score::gear(profile, guide, g) else { continue };
        out.entry((guide.role.clone(), g.slot.clone())).and_modify(|v: &mut f64| *v = v.min(s)).or_insert(s);
    }
    out
}

/// Un piano automatico del gioco: di un set, le principali da tenere per slot. Il resto del set si scarta.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AutoPlan {
    pub set: String,
    pub keep: BTreeMap<String, BTreeSet<String>>,
    /// Slot su cui almeno una guida tace: il piano non deve scartarci niente.
    pub unknown: BTreeSet<String>,
}

/// I piani da impostare per i personaggi dati, al più quanti ne ammette il gioco (prima i set più usati). Gli
/// altri set restano senza piano, cioè senza scarto automatico.
pub fn auto_plans(profile: &GameProfile, guides: &[RoleGuide]) -> Vec<AutoPlan> {
    let mut by_set: BTreeMap<&str, (usize, AutoPlan)> = BTreeMap::new();
    for guide in guides {
        for set in &guide.sets {
            let (users, plan) = by_set
                .entry(set)
                .or_insert_with(|| (0, AutoPlan { set: set.clone(), keep: BTreeMap::new(), unknown: BTreeSet::new() }));
            *users += 1;
            plan.unknown.extend(profile.slots.iter().map(|s| &s.id).filter(|s| !guide.mains.contains_key(*s)).cloned());
            for (slot, mains) in &guide.mains {
                plan.keep.entry(slot.clone()).or_default().extend(mains.iter().cloned());
            }
        }
    }
    let mut plans: Vec<_> = by_set.into_values().collect();
    plans.sort_by_key(|p| std::cmp::Reverse(p.0));
    plans.into_iter().take(profile.labels.auto_plans).map(|p| p.1).collect()
}
