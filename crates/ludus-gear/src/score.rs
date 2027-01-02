//! Punteggi 0-100. Un pezzo vale per un personaggio, mai in assoluto.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::model::{Gear, Role, RoleGuide, Sub};
use crate::profile::{GameProfile, Growth, Rarity};

/// Somma pesata delle secondarie in tiri pieni.
pub(crate) fn raw(profile: &GameProfile, guide: &RoleGuide, subs: &[Sub]) -> f64 {
    subs.iter()
        .filter_map(|s| profile.sub(&s.stat).map(|d| guide.weight(&s.stat) * s.value / d.max()))
        // `sum` di nessuna secondaria è -0,0, e a schermo «-0».
        .fold(0.0, |sum, x| sum + x)
}

/// Il massimo raggiungibile da un pezzo perfetto di quella rarità e principale.
pub(crate) fn ideal(profile: &GameProfile, guide: &RoleGuide, rarity: &Rarity, main: &str) -> f64 {
    let mut w: Vec<f64> = profile
        .subs
        .iter()
        .filter(|d| !(profile.main_excludes_sub && d.stat == main))
        .map(|d| guide.weight(&d.stat))
        .collect();
    w.sort_by(|a, b| b.total_cmp(a));
    let base: f64 = w.iter().take(rarity.max_subs).sum();
    let boosts = match profile.growth {
        Growth::Reveal => 0,
        Growth::RevealThenBoost => (rarity.initial_subs + rarity.steps.len()).saturating_sub(rarity.max_subs),
    };
    base + boosts as f64 * w.first().copied().unwrap_or(0.0)
}

pub(crate) fn main_fit(profile: &GameProfile, guide: &RoleGuide, gear: &Gear) -> f64 {
    if guide.mains.get(&gear.slot).is_some_and(|m| m.contains(&gear.main)) { 1.0 } else { profile.tuning.wrong_main }
}

/// Se è uno dei pezzi che la guida vuole nel posto principale. `None` = non è quello slot, o la guida non dice quale serve.
pub fn leads(profile: &GameProfile, guide: &RoleGuide, gear: &Gear) -> Option<bool> {
    (guide.lead(profile) == Some(gear.slot.as_str()) && !guide.leads.is_empty()).then(|| guide.leads.contains(&gear.name))
}

/// Quanto perdono insieme i pezzi indossati se nessuno è quello giusto per il posto principale: ci sta il peggiore dei suoi. Con tutti
/// i posti pieni e nessuno di quello slot (una disposizione che lo salta) il principale è comunque un altro pezzo.
pub(crate) fn lead_loss<'a>(profile: &GameProfile, guide: &RoleGuide, worn: impl Iterator<Item = (f64, &'a Gear)>) -> f64 {
    let (mut least, mut any, mut count) = (None::<f64>, f64::MAX, 0);
    for (score, gear) in worn {
        (any, count) = (any.min(score), count + 1);
        match leads(profile, guide, gear) {
            Some(true) => return 0.0,
            Some(false) => least = Some(least.map_or(score, |l| l.min(score))),
            None => {}
        }
    }
    let skipped = count >= profile.pieces && count > 0 && !guide.leads.is_empty() && guide.lead(profile).is_some();
    least.or(skipped.then_some(any)).unwrap_or(0.0) * (1.0 - profile.tuning.wrong_lead)
}

/// Quanto la principale e il set riducono il punteggio.
pub(crate) fn fit(profile: &GameProfile, guide: &RoleGuide, gear: &Gear) -> f64 {
    main_fit(profile, guide, gear) * (if guide.sets.contains(&gear.set) { 1.0 } else { profile.tuning.wrong_set })
}

/// Il pezzo da solo: se è quello giusto per il posto principale lo dice [`leads`], perché dipende dagli altri indossati.
/// `None` se il profilo non conosce la rarità, o se la guida tace sullo slot o su tutte le secondarie.
pub fn gear(profile: &GameProfile, guide: &RoleGuide, gear: &Gear) -> Option<f64> {
    guide.mains.get(&gear.slot)?;
    let ideal = ideal(profile, guide, profile.rarity(gear.rarity)?, &gear.main);
    (ideal > 0.0).then(|| 100.0 * fit(profile, guide, gear) * raw(profile, guide, &gear.subs) / ideal)
}

/// Come [`gear`], senza guardare il set.
pub(crate) fn bare(profile: &GameProfile, guide: &RoleGuide, gear: &Gear) -> Option<f64> {
    guide.mains.get(&gear.slot)?;
    let ideal = ideal(profile, guide, profile.rarity(gear.rarity)?, &gear.main);
    (ideal > 0.0).then(|| 100.0 * main_fit(profile, guide, gear) * raw(profile, guide, &gear.subs) / ideal)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RoleScore {
    pub role: String,
    pub total: f64,
    /// Media dei percorsi letti (livello, arma, abilità) sul loro massimo.
    pub growth: Option<f64>,
    pub gear: Option<f64>,
    /// (id del pezzo, punteggio), dal peggiore.
    pub pieces: Vec<(String, f64)>,
}

/// Punteggio di un personaggio: metà crescita e metà equipaggiamento. Se una delle due non è stata letta vale
/// solo l'altra, e il campo `None` lo dice. Un posto vuoto (`GameProfile::pieces`) vale zero.
pub fn role(
    profile: &GameProfile,
    guide: &RoleGuide,
    role: &Role,
    max: &BTreeMap<String, u32>,
    all: &[Gear],
) -> RoleScore {
    let ratios: Vec<f64> = role
        .tracks
        .iter()
        .filter_map(|(k, v)| max.get(k).filter(|m| **m > 0).map(|m| (f64::from(*v) / f64::from(*m)).min(1.0)))
        .collect();
    let growth = (!ratios.is_empty()).then(|| 100.0 * ratios.iter().sum::<f64>() / ratios.len() as f64);
    let worn: Vec<&Gear> = all.iter().filter(|g| g.equipped_by.as_deref() == Some(role.id.as_str())).collect();
    let mut pieces: Vec<(String, f64)> = worn
        .iter()
        .filter_map(|g| gear(profile, guide, g).map(|s| (g.id.clone(), s)))
        .collect();
    pieces.sort_by(|a, b| a.1.total_cmp(&b.1));
    // Vuoto = 0; un pezzo che la guida non giudica non conta; nessun pezzo letto = non si sa, salvo averli visti tutti vuoti.
    let n = worn.len().max(profile.pieces) - (worn.len() - pieces.len());
    let gear = match role.filled {
        Some(0) if worn.is_empty() => Some(0.0),
        _ => (!pieces.is_empty()).then(|| {
            let scored = worn.iter().filter_map(|g| Some((pieces.iter().find(|p| p.0 == g.id)?.1, *g)));
            (pieces.iter().map(|p| p.1).sum::<f64>() - lead_loss(profile, guide, scored)) / n as f64
        }),
    };
    let parts: Vec<f64> = [growth, gear].into_iter().flatten().collect();
    let total = if parts.is_empty() { 0.0 } else { parts.iter().sum::<f64>() / parts.len() as f64 };
    RoleScore { role: role.id.clone(), total, growth, gear, pieces }
}
