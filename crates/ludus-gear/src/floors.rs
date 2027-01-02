//! Le soglie di una guida: a quanto arriva una statistica finale con certi pezzi, tutti portati al massimo.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::build::expected;
use crate::goal::{Bases, Held, Sheet, Stats};
use crate::model::{Dissent, Gear, RoleGuide};
use crate::profile::GameProfile;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Check {
    pub stat: String,
    pub min: f64,
    /// `Err` = non calcolabile, col motivo: la soglia allora non cambia la build.
    pub value: Result<f64, String>,
}

impl Check {
    pub fn short(&self) -> bool {
        self.value.as_ref().is_ok_and(|v| v + 1e-9 < self.min)
    }
}

/// Dove una guida non dà soglie, armi o pezzo principale si prendono dall'altra fonte; i pesi si combinano ([`crate::weigh`]).
pub fn lend(tuning: &crate::tuning::Tuning, guides: &mut [RoleGuide], more: &[RoleGuide]) {
    for guide in guides.iter_mut() {
        if let Some(other) = more.iter().find(|m| m.role == guide.role && !m.weights.is_empty()) {
            guide.weights = crate::weigh::blend(tuning, &guide.weights, &other.weights);
            guide.source = format!("{}; ordine delle secondarie: {}", guide.source, other.source);
        }
    }
    for guide in guides.iter_mut().filter(|g| g.weapons.is_empty()) {
        if let Some(other) = more.iter().find(|m| m.role == guide.role && !m.weapons.is_empty()) {
            guide.weapons.clone_from(&other.weapons);
            guide.source = format!("{}; armi: {}", guide.source, other.source);
        }
    }
    for guide in guides.iter_mut().filter(|g| g.leads.is_empty()) {
        if let Some(other) = more.iter().find(|m| m.role == guide.role && !m.leads.is_empty()) {
            guide.leads.clone_from(&other.leads);
            guide.lead_slot.clone_from(&other.lead_slot);
            guide.leads_source.clone_from(&other.source);
            guide.lead_doubled = other.lead_doubled;
        }
    }
    for guide in guides.iter_mut().filter(|g| g.floors.is_empty()) {
        if let Some(other) = more.iter().find(|m| m.role == guide.role) {
            guide.floors.clone_from(&other.floors);
        }
    }
    // Solo dove la guida distingue il set da più pezzi dagli altri: negli altri giochi i suoi set si equivalgono.
    for guide in guides.iter_mut().filter(|g| !g.pieces.is_empty()) {
        if let Some(other) = more.iter().find(|m| m.role == guide.role) {
            guide.dissent = dissent(guide, other);
            for (set, most) in &other.pieces {
                guide.pieces.entry(set.clone()).or_insert(*most);
            }
        }
    }
}

fn dissent(guide: &RoleGuide, other: &RoleGuide) -> Option<Dissent> {
    let most = *other.pieces.values().max()?;
    let main = |g: &RoleGuide| g.sets.iter().filter(|s| g.pieces.get(*s) == Some(&most)).cloned().collect::<Vec<_>>();
    let (own, told) = (main(guide), main(other));
    if told.iter().any(|s| own.contains(s)) {
        return None;
    }
    let sets = other.sets.iter().filter_map(|s| Some((s.clone(), *other.pieces.get(s)?))).collect();
    Some(Dissent { source: other.source.clone(), sets, disputed: [own, told].concat() })
}

pub(crate) struct Needs<'a> {
    pub profile: &'a GameProfile,
    pub bases: Option<&'a Bases>,
    pub guide: &'a RoleGuide,
}

impl Needs<'_> {
    pub fn check(&self, role: &str, weapon: Option<Held>, worn: &[&Gear]) -> Vec<Check> {
        if self.guide.floors.is_empty() {
            return Vec::new();
        }
        let sheet = self.bases.ok_or("il catalogo non ha le basi dei personaggi").and_then(|bases| {
            let mut sheet = Sheet::new(self.profile, bases, role, weapon.ok_or("arma non letta")?);
            let mut sets: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
            for gear in worn {
                sets.entry(&gear.set).or_default().insert(&gear.name);
                sheet.piece(bases, &gear.slot, &gear.main);
                sheet.add(&gear.name, &self.subs(gear));
            }
            sheet.sets(bases, &sets.iter().map(|(set, names)| (set.to_string(), names.len())).collect::<Vec<_>>());
            Ok((bases, sheet))
        });
        let value = |stat: &String| sheet.as_ref().map_err(|e| e.to_string()).and_then(|(bases, sheet)| sheet.target(bases, stat).value);
        self.guide.floors.iter().map(|(stat, min)| Check { stat: stat.clone(), min: *min, value: value(stat) }).collect()
    }

    /// Le secondarie medie del pezzo al massimo.
    fn subs(&self, gear: &Gear) -> Stats {
        let Some(rarity) = self.profile.rarity(gear.rarity) else { return Stats::new() };
        let of = |stat: &String| expected(self.profile, rarity, gear, |d| f64::from(u8::from(d.stat == *stat)));
        self.profile.subs.iter().map(|d| (d.stat.clone(), of(&d.stat))).filter(|s| s.1 > 0.0).collect()
    }

    /// Quanta parte delle soglie copre il pezzo da solo, in punti: 100 = una soglia intera.
    pub fn help(&self, role: &str, weapon: Option<Held>, gear: &Gear) -> f64 {
        let Some(bases) = self.bases else { return 0.0 };
        let mut gives = self.subs(gear);
        let main = bases.mains.get(&gear.slot).and_then(|m| Some((&gear.main, *m.get(&gear.main)?)));
        for (stat, value) in main.into_iter().chain(bases.fixed.get(&gear.slot).into_iter().flatten().map(|(s, v)| (s, *v))) {
            *gives.entry(stat.clone()).or_default() += value;
        }
        let base = |stat: &str| {
            let of = |entry: Option<&crate::goal::Base>| entry.and_then(|e| e.base.get(stat)).copied().unwrap_or(0.0);
            of(bases.roles.get(role)) + of(weapon.and_then(|(w, rank)| Some(bases.weapons.get(w)?.at(rank))))
        };
        let part = |(stat, min): (&String, &f64)| {
            let percent = bases.scaled.get(stat).and_then(|p| gives.get(p)).map_or(0.0, |p| p * base(stat) / 100.0);
            100.0 * (gives.get(stat).copied().unwrap_or(0.0) + percent) / min
        };
        self.guide.floors.iter().map(part).fold(0.0, |sum, x| sum + x)
    }
}
