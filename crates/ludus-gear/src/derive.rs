//! Gli obiettivi di partenza ([`Aim`]) ricavati dalla guida del catalogo e dalle soglie con fonte: stessi dati, stessi obiettivi, in
//! ogni gioco. Una guida che non dà una soglia non ne riceve una inventata.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::goal::Stats;
use crate::model::{Inventory, RoleGuide};
use crate::profile::GameProfile;
use crate::swaps::{Aim, Metric};
use crate::total::{Bound, Origin, Tie};

/// Una soglia che una guida dà per un personaggio.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Threshold {
    pub role: String,
    pub stat: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    pub source: String,
    /// Vale coi potenziamenti della battaglia, che la scheda non mostra: si dice e non si impone.
    #[serde(default)]
    pub battle: bool,
}

/// Il proprietario, 1/1/2027: «Il crit rate deve essere almeno più del 50% per i personaggi che attaccano».
const CRIT_OVER: f64 = 50.05;
const CRIT_SOURCE: &str = "proprietario, 1/1/2027: più del 50% per chi attacca";
/// Fra due scelte che rendono quasi uguale, chi attacca tiene quella con più probabilità di critico.
const NEAR: f64 = 2.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Derived {
    /// Senza set: li sceglie chi cerca fra `sets`.
    pub aim: Aim,
    /// Le scelte di set della guida, dalla migliore.
    pub sets: Vec<Vec<(String, usize)>>,
    /// Le soglie che valgono solo in battaglia.
    pub battle: Vec<Threshold>,
    pub attacks: bool,
}

pub fn derive(profile: &GameProfile, catalog: &Catalog, inventory: &Inventory, guide: &RoleGuide, thresholds: &[Threshold]) -> Result<Derived, String> {
    let bases = catalog.bases.as_ref().ok_or("il catalogo non ha le basi del gioco")?;
    let role = &guide.role;
    let own = bases.roles.get(role).ok_or("le sue basi non sono nel catalogo")?;
    let top = guide.weights.values().copied().fold(0.0, f64::max);
    if top <= 0.0 {
        return Err("la guida non dice quali secondarie contano".into());
    }
    let crit = bases.crit.as_ref().filter(|c| guide.weight(&c.rate) > 0.0 && guide.weight(&c.dmg) > 0.0);
    let attacks = crit.is_some_and(|c| guide.weight(&c.rate) >= top);

    let (battle, sheet): (Vec<Threshold>, Vec<Threshold>) = thresholds.iter().filter(|t| t.role == *role).cloned().partition(|t| t.battle);
    let mut bounds: Vec<Bound> = sheet.into_iter().map(|t| Bound { stat: t.stat, min: t.min, max: t.max, origin: Origin::Guide, source: t.source, firm: false }).collect();
    for (stat, min) in guide.floors.iter().filter(|(s, _)| !bounds.iter().any(|b| b.stat == **s)).collect::<Vec<_>>() {
        bounds.push(Bound { stat: stat.clone(), min: Some(*min), max: None, origin: Origin::Guide, source: guide.source.clone(), firm: false });
    }
    if let Some(c) = crit.filter(|_| attacks) {
        bounds.retain(|b| b.stat != c.rate || b.min.is_none_or(|m| m > CRIT_OVER));
        bounds.push(Bound { stat: c.rate.clone(), min: Some(CRIT_OVER), max: None, origin: Origin::User, source: CRIT_SOURCE.into(), firm: true });
    }

    // La statistica di scala: quella che una percentuale voluta moltiplica. Chi non ne vuole nessuna vale per la prima della guida.
    let rank = |list: Vec<(String, f64)>| list.into_iter().reduce(|a, b| if b.1 > a.1 { b } else { a });
    let flats = bases.scaled.iter().filter(|(flat, pct)| pct != flat && guide.weight(pct) > 0.0).map(|(flat, pct)| (flat.clone(), guide.weight(pct))).collect();
    let spare = || rank(guide.weights.iter().filter(|(s, _)| own.base.contains_key(*s)).map(|(s, w)| (s.clone(), *w)).collect());
    let scale = rank(flats).or_else(spare).ok_or("nessuna delle secondarie della guida è nel totale del personaggio")?.0;
    let mut bonus = Stats::new();
    let covered: BTreeSet<&str> = bounds.iter().filter(|b| b.min.is_some() && b.origin == Origin::Guide).map(|b| b.stat.as_str()).collect();
    for (stat, w) in &guide.weights {
        let flat = bases.scaled.iter().find(|(_, pct)| *pct == stat).map_or(stat, |(flat, _)| flat);
        let pair = crit.is_some_and(|c| *stat == c.rate || *stat == c.dmg);
        // Oltre il minimo della guida una statistica secondaria non serve più.
        if pair || *flat == scale || (*w < top && covered.contains(flat.as_str())) {
            continue;
        }
        let Some(start) = own.base.get(flat) else { continue };
        // Un punto di una statistica senza percentuale vale quanto un punto percentuale della sua base.
        let unit = if bases.scaled.contains_key(flat) && *start > 0.0 { 100.0 / start } else { 1.0 };
        bonus.insert(flat.clone(), (w * unit * 1e6).round() / 1e6);
    }
    if let Some(t) = catalog.farm.traits.get(role).filter(|t| guide.mains.values().flatten().any(|m| *m == t.element)) {
        bonus.insert(t.element.clone(), 1.0);
    }
    // Dove il danno critico di partenza supera 100, il numero mostrato comprende il colpo normale.
    let crit_from = crit.map(|c| if own.base.get(&c.dmg).is_some_and(|d| *d >= 100.0) { 100.0 } else { 0.0 });
    let tie = crit.filter(|_| attacks).map(|c| Tie { stat: c.rate.clone(), within: NEAR });
    let sets = sets(profile, inventory, guide)?;
    Ok(Derived { aim: Aim { bounds, wishes: Vec::new(), sets: Vec::new(), metric: Metric { scale, crit_from, bonus, battle: 0.0 }, tie }, sets, battle, attacks })
}

/// Le combinazioni di set della guida, dalla migliore: in ogni gruppo di posti un set intero.
fn sets(profile: &GameProfile, inventory: &Inventory, guide: &RoleGuide) -> Result<Vec<Vec<(String, usize)>>, String> {
    if !guide.pieces.is_empty() {
        return Ok(vec![guide.pieces.clone().into_iter().collect()]);
    }
    let builds = profile.builds.as_ref().ok_or("né la guida né il profilo dicono quanti pezzi servono di un set")?;
    let mut homes: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    inventory.gear.iter().for_each(|g| _ = homes.entry(&g.set).or_default().insert(&g.slot));
    let mut all: Vec<(usize, Vec<(String, usize)>)> = vec![(0, Vec::new())];
    for group in &builds.groups {
        let here: Vec<&String> = guide.sets.iter().filter(|s| homes.get(s.as_str()).is_some_and(|h| h.iter().all(|slot| group.slots.iter().any(|g| g == slot)))).collect();
        let mut options: Vec<(usize, Vec<(String, usize)>)> = Vec::new();
        for (n, plan) in group.plans.iter().enumerate() {
            let skip = n * here.len();
            // Un set per gruppo di posti: due mezzi set non si propongono (proprietario, 1/1/2027).
            if let [whole] = plan.pieces.as_slice() {
                options.extend(here.iter().enumerate().map(|(at, s)| (skip + at, vec![((*s).clone(), *whole)])));
            }
        }
        if !options.is_empty() {
            all = all.iter().flat_map(|(r, done)| options.iter().map(move |(more, s)| (r + more, [done.as_slice(), s].concat()))).collect();
        }
    }
    all.sort_by_key(|o| o.0);
    Ok(all.into_iter().map(|o| o.1).filter(|o| !o.is_empty()).collect())
}
