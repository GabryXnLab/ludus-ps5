//! Ciò che danno i pezzi al livello che hanno davvero, e il totale **calcolato** di un personaggio che nel gioco non si è ancora
//! letto. Un dato che la fonte non ha è un «non so» con il motivo, mai uno zero.

use std::collections::{BTreeMap, BTreeSet};

use crate::goal::{Base, Bases, Stats};
use crate::model::{Gear, Inventory, Role};
use crate::profile::{GameProfile, Rarity};
use crate::total::Shown;

/// Quanto dà la principale di un pezzo al suo livello.
pub fn main_value(profile: &GameProfile, bases: &Bases, gear: &Gear) -> Result<f64, String> {
    let find = |table: &BTreeMap<String, Stats>| table.get(&gear.slot).and_then(|m| m.get(&gear.main)).copied();
    let (mains, starts) = match bases.lesser.get(&gear.rarity) {
        _ if gear.rarity == bases.rarity => (&bases.mains, &bases.starts),
        Some(grade) => (&grade.mains, &grade.starts),
        None => return Err(format!("«{}» è di rarità {}: il catalogo non ne ha i valori", gear.name, gear.rarity)),
    };
    let full = find(mains).ok_or_else(|| format!("valore della principale {} di {} assente dal catalogo", profile.stat(&gear.main), profile.label(&gear.slot)))?;
    let top = profile.rarity(gear.rarity).map_or(0, Rarity::max_level);
    if gear.level >= top {
        return Ok(full);
    }
    let start = find(starts).ok_or_else(|| format!("«{}» non è al massimo: il catalogo non dice quanto vale la principale a +{}", gear.name, gear.level))?;
    Ok(start + (full - start) * f64::from(gear.level) / f64::from(top))
}

/// Un pezzo da solo, senza i bonus dei set.
pub fn alone(profile: &GameProfile, bases: &Bases, gear: &Gear) -> Result<Stats, String> {
    let mut sum = Stats::from([(gear.main.clone(), main_value(profile, bases, gear)?)]);
    let fixed = bases.fixed.get(&gear.slot).into_iter().flatten().map(|(s, v)| (s, *v));
    for (stat, v) in fixed.chain(gear.subs.iter().map(|s| (&s.stat, s.value))) {
        *sum.entry(stat.clone()).or_default() += v;
    }
    Ok(sum)
}

/// Ciò che i pezzi danno insieme, set compresi. Due pezzi con lo stesso nome contano una volta sola per il set.
pub fn given(profile: &GameProfile, bases: &Bases, worn: &[&Gear]) -> Result<Stats, String> {
    let mut sum = Stats::new();
    let mut sets: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for g in worn {
        add(&mut sum, &alone(profile, bases, g)?);
        sets.entry(&g.set).or_default().insert(&g.name);
    }
    for (name, names) in sets {
        let set = bases.sets.get(name).ok_or_else(|| format!("set «{name}» assente dal catalogo"))?;
        set.steps.iter().filter(|s| s.pieces <= names.len()).for_each(|s| add(&mut sum, &s.bonus));
    }
    Ok(sum)
}

fn add(sum: &mut Stats, more: &Stats) {
    more.iter().for_each(|(s, v)| *sum.entry(s.clone()).or_default() += v);
}

fn take(sum: &mut Stats, less: &Stats) {
    less.iter().for_each(|(s, v)| *sum.entry(s.clone()).or_default() -= v);
}

/// Di quanto `stats` sposta il totale di `axis`: la statistica com'è, più la sua percentuale sulla base.
pub(crate) fn shift(profile: &GameProfile, bases: &Bases, shown: &Shown, stats: &Stats, axis: &str) -> Result<f64, String> {
    let pct = bases.scaled.get(axis).and_then(|p| stats.get(p));
    let base = || shown.base.get(axis).ok_or_else(|| format!("la base di {} non si conosce", profile.stat(axis)));
    Ok(stats.get(axis).unwrap_or(&0.0) + pct.map_or(Ok(0.0), |p| base().map(|b| b * p / 100.0))?)
}

/// Il totale con `new` al posto di `old`, dove le percentuali moltiplicano la base.
pub fn moved(profile: &GameProfile, bases: &Bases, shown: &Shown, old: &Stats, new: &Stats) -> Result<Stats, String> {
    let gain = |s: &str| new.get(s).unwrap_or(&0.0) - old.get(s).unwrap_or(&0.0);
    let mut then = shown.total.clone();
    for (stat, value) in &mut then {
        *value += gain(stat);
        if let Some(pct) = bases.scaled.get(stat) {
            *value += shown.base.get(stat).ok_or_else(|| format!("la base di {} non si conosce", profile.stat(stat)))? * gain(pct) / 100.0;
        }
    }
    Ok(then)
}

/// Un totale calcolato dai dati del gioco e mai confrontato con lo schermo.
#[derive(Clone, Debug, PartialEq)]
pub struct Computed {
    pub shown: Shown,
    /// Cosa si è dato per buono.
    pub doubts: Vec<String>,
}

/// Le basi di chi è a `level`; il secondo valore dice se a quel livello il gioco ne ammette due, prima e dopo l'ascensione.
fn at_level(bases: &Bases, entry: &Base, level: u32, who: &str) -> Result<(Stats, bool), String> {
    if level >= bases.level {
        return Ok((entry.base.clone(), false));
    }
    let step = entry.climb.iter().find(|c| level <= c.to).ok_or_else(|| format!("{who} è a livello {level}: il catalogo ha solo i valori al {}", bases.level))?;
    let mut base = entry.base.clone();
    for (stat, first) in &step.first {
        base.insert(stat.clone(), first + step.each.get(stat).unwrap_or(&0.0) * f64::from(level.saturating_sub(1)));
    }
    Ok((base, level == step.to))
}

/// Il totale di un personaggio coi pezzi che indossa: personaggio, arma, albero, set e pezzi.
pub fn computed(profile: &GameProfile, bases: &Bases, inventory: &Inventory, role: &Role, level: Option<u32>, worn: &[&Gear]) -> Result<Computed, String> {
    let mut doubts = Vec::new();
    let own = bases.roles.get(&role.id).ok_or("le sue basi non sono nel catalogo")?;
    doubts.extend(own.unknown.iter().cloned());
    let level = match (role.tracks.get("level"), level) {
        (Some(level), _) => *level,
        (None, Some(level)) => {
            doubts.push(format!("livello non letto: preso da un'altra forma dello stesso personaggio ({level})"));
            level
        }
        (None, None) => return Err("il suo livello non è stato letto".into()),
    };
    let twice = |who: &str, level: u32| format!("{who} a livello {level}: contato prima dell'ascensione");
    let (mut base, edge) = at_level(bases, own, level, "il personaggio")?;
    doubts.extend(edge.then(|| twice("personaggio", level)));
    let mut more = Stats::new();
    own.bonus.values().for_each(|b| add(&mut more, b));
    // Un nodo che a questo livello non si può ancora prendere non è un dubbio: non c'è.
    own.nodes.iter().filter(|n| n.level > level).for_each(|n| take(&mut more, &n.gives));
    more.retain(|_, v| v.abs() > 1e-9);
    if !more.is_empty() {
        doubts.push(format!("nodi dell'albero non letti: contati tutti quelli possibili ({}); se ne manca qualcuno il vero è più basso", profile.gives(&more)));
    }
    match &role.weapon {
        None => doubts.push("arma non letta o assente: contata zero".into()),
        Some(id) => {
            let first = bases.weapons.get(id).ok_or_else(|| "il catalogo non ha le basi della sua arma".to_owned())?;
            let level = *role.tracks.get("weapon").ok_or("il livello dell'arma non è stato letto")?;
            let same = inventory.weapons.iter().filter(|w| w.weapon == *id && w.worn == Some(true) && w.level == Some(level));
            let ranks: BTreeSet<u32> = same.filter_map(|w| w.rank).collect();
            let rank = ranks.first().copied().unwrap_or(1);
            if ranks.len() != 1 {
                doubts.push(format!("grado dell'arma incerto: contato {rank}"));
            }
            let held = first.at(rank);
            doubts.extend(held.unknown.iter().cloned());
            // La crescita sta una volta sola, sul primo grado: cambia solo ciò che la passiva dà.
            let (mut values, edge) = at_level(bases, &Base { climb: first.climb.clone(), ..held.clone() }, level, "l'arma")?;
            doubts.extend(edge.then(|| twice("arma", level)));
            held.bonus.values().for_each(|b| add(&mut more, b));
            if let (Some((_, now)), Some((_, top))) = (first.second.range(..=level).next_back(), first.second.last_key_value()) {
                take(&mut more, top);
                add(&mut more, now);
            }
            std::mem::take(&mut values).into_iter().for_each(|(s, v)| *base.entry(s).or_default() += v);
        }
    }
    add(&mut more, &given(profile, bases, worn)?);
    let scaled = base.iter().filter(|(s, _)| bases.scaled.contains_key(*s)).map(|(s, v)| (s.clone(), *v)).collect();
    let naked = Shown { total: base, base: scaled };
    Ok(Computed { shown: Shown { total: moved(profile, bases, &naked, &Stats::new(), &more)?, base: naked.base }, doubts })
}
