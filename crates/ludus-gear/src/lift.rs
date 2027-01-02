//! Quali pezzi conviene livellare, giudicati sul **totale** del personaggio: le secondarie che mancano si estraggono con le
//! probabilità del gioco, e si conta quante volte il pezzo finito passa gli obiettivi e rende abbastanza.
//! Si parte dalla combinazione gratuita migliore ([`crate::swaps`]): livellare deve battere quella, non ciò che si ha addosso.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::cost::Cost;
use crate::draw::{Pool, Rng};
use crate::goal::Stats;
use crate::improve::{Judge, Move, Step};
use crate::model::{Gear, Inventory, RoleGuide, Sub};
use crate::pins::{imposed, Pins};
use crate::profile::{GameProfile, Rarity};
use crate::swaps::{Aim, Aims, Seen, Swap, Table};
use crate::total::after;

const SAMPLES: u32 = 2000;

/// Un pezzo da livellare al posto di un altro.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Lift {
    pub gear: String,
    /// Il pezzo di cui prende il posto, nella combinazione gratuita migliore.
    pub replaces: String,
    /// Quante volte riesce, 0-1.
    pub chance: f64,
    /// Guadagno in percento quando riesce.
    pub gain: f64,
    /// Quanto resta da spendere per finirlo.
    pub cost: Cost,
}

impl Lift {
    /// Guadagno medio in percento, contando zero quando non riesce.
    pub fn mean(&self) -> f64 {
        self.chance * self.gain
    }
}

impl Table<'_> {
    /// I pezzi liberi che un livellamento può rendere migliori di `swap`, dal guadagno medio più alto. `swap` è l'esito di
    /// [`Table::all`] per lo stesso personaggio: senza, non c'è una combinazione a norma da cui partire e non si livella niente.
    pub fn lifts(&self, role: &str, swap: &Swap) -> Result<Vec<Lift>, String> {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for g in self.inventory.gear.iter().filter(|g| g.equipped_by.is_none() && g.discarded != Some(true) && !self.reserved(role, &g.id)) {
            let left = self.profile.rarity(g.rarity).filter(|r| g.rarity == self.bases.rarity && (g.level < r.max_level() || g.subs.len() < r.max_subs));
            // Due copie mai toccate sono lo stesso tentativo.
            if left.is_none() || !seen.insert(format!("{} {} {} {} {} {:?}", g.name, g.slot, g.set, g.main, g.level, g.subs)) {
                continue;
            }
            out.extend(self.lift(role, swap, g)?);
        }
        out.sort_by(|a, b| b.mean().total_cmp(&a.mean()).then_with(|| a.gear.cmp(&b.gear)));
        Ok(out)
    }

    /// Lo stesso per un pezzo solo, com'è adesso: si richiama a ogni secondaria scoperta. `None` = non può riuscire.
    pub fn lift(&self, role: &str, swap: &Swap, gear: &Gear) -> Result<Option<Lift>, String> {
        let aim = self.aims.roles.get(role).ok_or("non ha obiettivi")?;
        let guide = self.guides.iter().find(|g| g.role == role).ok_or("manca la sua guida")?;
        let seen = self.seen.get(role).ok_or("il suo totale non è mai stato letto")?;
        let rarity = self.profile.rarity(gear.rarity).ok_or_else(|| format!("rarità di «{}» sconosciuta", gear.name))?;
        let worn = self.worn(role, seen)?;
        let base = outfit(self.inventory.gear.iter().collect(), &worn, swap)?;
        if base.len() != self.profile.pieces {
            return Err("ha posti vuoti: prima serve una combinazione intera".into());
        }
        let mains = guide.mains.get(&gear.slot);
        if !mains.is_none_or(|m| m.is_empty() || m.contains(&gear.main)) && !guide.floors.contains_key(&gear.main) {
            return Ok(None);
        }
        let worth = |t: &Stats| aim.metric.worth(self.bases.crit.as_ref(), t, true);
        let now = worth(&swap.then).ok_or("nel totale letto manca una statistica che conta")?;
        let sets = held(&base);
        let mut best: Option<Lift> = None;
        for (at, old) in base.iter().enumerate().filter(|(_, g)| g.slot == gear.slot) {
            let with: Vec<&Gear> = base.iter().enumerate().map(|(n, g)| if n == at { gear } else { *g }).collect();
            let imposed = self.exact.get(role).is_some_and(|only| only.contains(&old.id));
            if imposed || held(&with) != sets || !self.keeps_lead(guide, &base, &with, gear) {
                continue;
            }
            let (mut wins, mut sum) = (0u32, 0.0);
            // Lo stesso seme per tutti: due pezzi si confrontano sulle stesse estrazioni.
            let (pool, mut rng) = (Pool::new(self.profile, rarity, &gear.main), Rng(1));
            for _ in 0..SAMPLES {
                let done = Gear { level: rarity.max_level(), subs: finish(self.profile, &pool, &mut rng, gear, rarity.events(self.profile.growth, gear)), ..gear.clone() };
                let with: Vec<&Gear> = with.iter().map(|g| if g.id == gear.id { &done } else { *g }).collect();
                let total = after(self.profile, self.bases, &seen.shown, &worn, &with)?;
                let gain = (worth(&total).unwrap_or(f64::NEG_INFINITY) / now - 1.0) * 100.0;
                let costs = aim.tie.as_ref().is_some_and(|t| gain < t.within && total.get(&t.stat) < swap.then.get(&t.stat));
                if gain >= self.aims.min_gain && !costs && aim.bounds.iter().all(|b| b.allows(&seen.shown.total, &total)) {
                    (wins, sum) = (wins + 1, sum + gain);
                }
            }
            if wins == 0 {
                continue;
            }
            let lift = Lift { gear: gear.id.clone(), replaces: old.id.clone(), chance: f64::from(wins) / f64::from(SAMPLES), gain: sum / f64::from(wins), cost: rarity.cost_left(self.profile.growth, gear) };
            if best.as_ref().is_none_or(|b| lift.mean() > b.mean()) {
                best = Some(lift);
            }
        }
        Ok(best)
    }

    /// La specie del pezzo principale resta quella, o una che la guida mette prima: le statistiche non la scambiano.
    fn keeps_lead(&self, guide: &RoleGuide, before: &[&Gear], with: &[&Gear], new: &Gear) -> bool {
        let Some(slot) = guide.lead(self.profile).filter(|s| !guide.leads.is_empty() && *s == new.slot) else { return true };
        let plain = |n: &str| self.profile.plain(n).to_owned();
        let rank = |gear: &[&Gear]| guide.leads.iter().position(|n| gear.iter().any(|g| g.slot == slot && plain(&g.name) == plain(n)));
        match (rank(before), rank(with)) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(before), Some(after)) => after <= before,
        }
    }
}

/// Il pezzo solo di un ordine, con ciò che serve a giudicarlo: gli obiettivi e il totale sono quelli di quando si è detto sì.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Single {
    pub gear: String,
    pub aim: Aim,
    pub min_gain: f64,
    /// Il totale letto coi pezzi che il personaggio ha addosso adesso: gli scambi gratuiti vanno fatti prima.
    pub seen: Seen,
}

impl Single {
    fn with<T>(&self, judge: &Judge, inventory: &Inventory, ask: impl FnOnce(&Table, &str, &Swap) -> Result<T, String>) -> Result<T, String> {
        let role = &judge.guide.role;
        let aims = Aims { min_gain: self.min_gain, roles: BTreeMap::from([(role.clone(), self.aim.clone())]) };
        let (seen, exact) = (BTreeMap::from([(role.clone(), self.seen.clone())]), imposed(std::slice::from_ref(judge.guide), &inventory.gear));
        let bases = judge.catalog.bases.as_ref().ok_or("il catalogo non ha le basi del gioco")?;
        let table = Table { profile: judge.profile, bases, guides: std::slice::from_ref(judge.guide), inventory, aims: &aims, seen: &seen, exact: &exact };
        let total = &self.seen.shown.total;
        let stay = Swap { now: total.clone(), then: total.clone(), gain: 0.0, moves: Vec::new(), by_count: BTreeMap::new(), missing: None };
        ask(&table, role, &stay)
    }

    fn piece<'i>(&self, judge: &Judge, inventory: &'i Inventory) -> Result<&'i Gear, String> {
        let gear = inventory.gear.iter().find(|g| g.id == self.gear).ok_or_else(|| "il pezzo non è nell'inventario".to_owned())?;
        match &gear.equipped_by {
            _ if gear.discarded != Some(false) => Err(format!("«{}» è a scarto, o non si sa", gear.name)),
            Some(_) => Err(format!("«{}» lo indossa qualcuno", gear.name)),
            None if Pins::new(&judge.catalog.guides, &inventory.gear).reserved(&judge.guide.role, gear) => Err(format!("«{}» è stato scelto a mano per un altro", gear.name)),
            None => Ok(gear),
        }
    }

    /// Il passo seguente: lo stesso pezzo, finché la probabilità di riuscire non scende sotto `min_chance`.
    pub fn next(&self, judge: &Judge, inventory: &Inventory, min_chance: f64) -> Result<Step, String> {
        let gear = self.piece(judge, inventory)?;
        let rarity = judge.profile.rarity(gear.rarity).ok_or_else(|| format!("rarità di «{}» sconosciuta", gear.name))?;
        if finished(rarity, gear) {
            return Ok(Step::Enough { blocked: false });
        }
        let lift = self.with(judge, inventory, |table, role, stay| table.lift(role, stay, gear))?;
        Ok(match lift.filter(|l| l.chance >= min_chance) {
            None => Step::Enough { blocked: false },
            Some(l) => Step::Raise { gear: l.gear, post: 0, to: rarity.next_step(gear.level).map_or(gear.level, |s| s.to), chance: l.chance },
        })
    }

    /// Lo scambio che mette il pezzo finito al suo posto, e il totale che il gioco dovrà mostrare. `None` = non è finito o non è riuscito.
    pub(crate) fn outfit(&self, judge: &Judge, inventory: &Inventory) -> Result<Option<(Move, Stats)>, String> {
        let gear = self.piece(judge, inventory)?;
        if !judge.profile.rarity(gear.rarity).is_some_and(|r| finished(r, gear)) {
            return Ok(None);
        }
        self.with(judge, inventory, |table, role, stay| {
            let Some(lift) = table.lift(role, stay, gear)? else { return Ok(None) };
            let worn = table.worn(role, &self.seen)?;
            let with: Vec<&Gear> = worn.iter().map(|g| if g.id == lift.replaces { gear } else { *g }).collect();
            let then = after(table.profile, table.bases, &self.seen.shown, &worn, &with)?;
            Ok(Some((Move { role: role.into(), gear: lift.gear, slot: gear.slot.clone(), replaces: Some(lift.replaces), from: None }, then)))
        })
    }
}

fn finished(rarity: &Rarity, gear: &Gear) -> bool {
    gear.level >= rarity.max_level() && gear.subs.len() >= rarity.max_subs
}

/// I materiali di esperienza sono interi: il gioco ne mette fino a `unit` di troppo, e la moneta cresce insieme.
#[derive(Clone, Debug, PartialEq)]
pub struct Whole {
    pub experience: String,
    pub unit: u64,
    pub coin: String,
    /// Quanta esperienza costa una moneta.
    pub per_coin: u64,
}

/// Il costo più alto per finire un pezzo. Un tetto più basso può fermarlo a metà, con la spesa già fatta.
pub fn worst(rarity: &Rarity, left: &Cost, level: u32, whole: &Whole) -> Cost {
    let mut cost = left.clone();
    for step in rarity.steps.iter().filter(|s| s.to > level) {
        let exp = step.cost.get(&whole.experience).copied().unwrap_or(0);
        let more = exp.next_multiple_of(whole.unit) - exp;
        *cost.entry(whole.experience.clone()).or_default() += more;
        *cost.entry(whole.coin.clone()).or_default() += more.div_ceil(whole.per_coin);
    }
    cost
}

/// I pezzi addosso dopo gli scambi.
fn outfit<'a>(all: Vec<&'a Gear>, worn: &[&'a Gear], swap: &Swap) -> Result<Vec<&'a Gear>, String> {
    let mut out: Vec<&Gear> = worn.iter().filter(|g| !swap.moves.iter().any(|m| m.replaces.as_ref() == Some(&g.id))).copied().collect();
    for m in &swap.moves {
        out.push(all.iter().find(|g| g.id == m.gear).ok_or_else(|| "un pezzo del piano non c'è più".to_owned())?);
    }
    Ok(out)
}

/// Set → pezzi di nome diverso.
fn held<'a>(gear: &[&'a Gear]) -> BTreeMap<&'a str, usize> {
    let mut names: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for g in gear {
        names.entry(&g.set).or_default().insert(&g.name);
    }
    names.into_iter().map(|(set, names)| (set, names.len())).collect()
}

/// Le secondarie del pezzo finito, con una estrazione per ogni passo che manca.
fn finish(profile: &GameProfile, pool: &Pool, rng: &mut Rng, gear: &Gear, events: usize) -> Vec<Sub> {
    let mut subs = gear.subs.clone();
    let mut known: Vec<usize> = subs.iter().filter_map(|s| profile.subs.iter().position(|d| d.stat == s.stat)).collect();
    for _ in 0..events {
        let Some((i, value)) = pool.step(rng, &mut known) else { break };
        let stat = &profile.subs[i].stat;
        match subs.iter_mut().find(|s| s.stat == *stat) {
            Some(s) => s.value += value,
            None => subs.push(Sub { stat: stat.clone(), value }),
        }
    }
    subs
}
