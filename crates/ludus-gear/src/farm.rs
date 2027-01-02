//! Dove cercare i pezzi che mancano e con quale squadra: un calcolo sui dati salvati, senza console. Combatte il gioco da solo,
//! quindi la scelta è tutta qui, ed è prudente: senza una squadra pronta non si propone niente.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::build::{proposals, Proposal};
use crate::catalog::{Catalog, CatalogRole};
use crate::model::{Inventory, Role};
use crate::profile::GameProfile;
use crate::score;

/// La parte del catalogo che serve al farm.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FarmData {
    pub domains: Vec<Domain>,
    /// Per id del personaggio.
    pub traits: BTreeMap<String, Traits>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Domain {
    pub id: String,
    /// Come il gioco lo scrive nell'elenco.
    pub name: String,
    /// Energia di una battaglia.
    pub energy: u32,
    pub sets: Vec<String>,
    pub slots: Vec<String>,
    /// Elemento → parte dei nemici che ne è debole, 0-1. Assente = nessuno.
    pub weak: BTreeMap<String, f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Traits {
    pub element: String,
    /// La classe nel gioco, da cui `SquadRules::duties` ricava i compiti.
    pub kind: String,
    /// Uguale per le forme dello stesso personaggio, che non stanno in squadra insieme.
    pub person: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SquadRules {
    /// I posti, nell'ordine in cui si riempiono.
    pub seats: Vec<Seat>,
    /// Classe → cosa sa fare.
    pub duties: BTreeMap<String, Vec<Duty>>,
    /// Livello minimo di ogni percorso; in più servono tutti i pezzi addosso. Non letto = non pronto.
    pub ready: BTreeMap<String, u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Duty {
    pub does: String,
    /// Dove la classe non basta decide la guida: vale solo per chi vuole questa statistica secondaria…
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wants: Option<String>,
    /// …o solo per chi non la vuole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lacks: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seat {
    /// Il primo compito per cui c'è qualcuno.
    pub duties: Vec<String>,
    /// Chi ci sta deve colpire una debolezza di almeno questa parte dei nemici.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hits: Option<f64>,
}

impl SquadRules {
    pub(crate) fn validate(&self) -> Vec<String> {
        let known: BTreeSet<&String> = self.duties.values().flatten().map(|d| &d.does).collect();
        let bad = self.seats.iter().flat_map(|s| &s.duties).filter(|d| !known.contains(d)).map(|d| format!("squad: nessuna classe fa «{d}»"));
        let mut errors: Vec<String> = bad.collect();
        if self.seats.is_empty() || self.seats.iter().all(|s| s.hits.is_none()) || self.ready.is_empty() {
            errors.push("squad: servono dei posti, almeno uno che colpisca la debolezza, e i livelli di chi è pronto".into());
        }
        errors
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Plan {
    pub domain: String,
    pub name: String,
    pub energy: u32,
    /// Quanto manca a chi vuole questi set, pesato per quanto è cresciuto: serve solo a confrontare i domini.
    pub value: f64,
    /// Id dei personaggi a cui serve, da chi pesa di più.
    pub roles: Vec<String>,
    /// Gli id nell'ordine dei posti, o perché la squadra non c'è.
    pub squad: Result<Vec<String>, String>,
}

/// I domini che servono a qualcuno, dal più utile. Quello da fare è il primo con una squadra.
pub fn plans(profile: &GameProfile, catalog: &Catalog, inventory: &Inventory) -> Vec<Plan> {
    plans_for(profile, catalog, inventory, &proposals(profile, catalog, inventory))
}

/// Lo stesso con le proposte già calcolate, che sono la parte lenta.
pub fn plans_for(profile: &GameProfile, catalog: &Catalog, inventory: &Inventory, all: &[Proposal]) -> Vec<Plan> {
    let Some(rules) = &profile.squad else { return Vec::new() };
    let growth: BTreeMap<&str, f64> = inventory.roles.iter().map(|r| (r.id.as_str(), growth(profile, catalog, r))).collect();
    let mut out: Vec<Plan> = Vec::new();
    for domain in &catalog.farm.domains {
        let mut needs: Vec<(f64, &str)> = all
            .iter()
            .map(|p| (need(profile, catalog, inventory, domain, p) * growth.get(p.role.as_str()).copied().unwrap_or(0.0), p.role.as_str()))
            .filter(|n| n.0 > 0.0)
            .collect();
        needs.sort_by(|a, b| b.0.total_cmp(&a.0));
        if needs.is_empty() {
            continue;
        }
        let squad = squad(profile, rules, catalog, inventory, domain, all, &growth);
        let value = needs.iter().map(|n| n.0).sum();
        // Più modalità dello stesso personaggio: uno solo.
        let mut seen = BTreeSet::new();
        let roles = needs.iter().filter(|n| seen.insert(n.1)).map(|n| n.1.to_owned()).collect();
        out.push(Plan { domain: domain.id.clone(), name: domain.name.clone(), energy: domain.energy, value, roles, squad });
    }
    out.sort_by(|a, b| b.value.total_cmp(&a.value));
    out
}

pub(crate) fn growth(profile: &GameProfile, catalog: &Catalog, role: &Role) -> f64 {
    let max = catalog.roles.iter().find(|r| r.id == role.id).map(CatalogRole::max).unwrap_or_default();
    let guide = catalog.guides.iter().find(|g| g.role == role.id);
    guide.and_then(|g| score::role(profile, g, role, &max, &[]).growth).unwrap_or(0.0) / 100.0
}

/// Quanto resta da migliorare nei posti del dominio dopo la proposta, per la probabilità che esca un set voluto. Il primo set
/// della guida conta per intero, gli altri come dice [`crate::tuning::Tuning`].
fn need(profile: &GameProfile, catalog: &Catalog, inventory: &Inventory, domain: &Domain, proposal: &Proposal) -> f64 {
    let Some(guide) = catalog.guides.iter().find(|g| g.role == proposal.role && g.mode == proposal.mode) else { return 0.0 };
    let place = |set: &String| guide.sets.iter().position(|s| s == set).map(|n| profile.tuning.nth_set(n));
    let wanted: f64 = domain.sets.iter().filter_map(place).sum();
    let set = |id: &str| inventory.gear.iter().find(|g| g.id == id).map(|g| &g.set);
    let missing = |slot: &String| {
        let own = || proposal.picks.iter().filter(|p| p.slot == *slot);
        let pick = own().find(|p| p.lead.is_some()).or_else(|| own().next());
        // Un ripiego nel posto principale lascia quasi tutto da migliorare.
        let lead = if pick.is_some_and(|p| p.lead == Some(false)) { profile.tuning.wrong_lead } else { 1.0 };
        let right = pick.and_then(|p| p.gear.as_deref()).and_then(set).is_some_and(|s| guide.sets.contains(s));
        1.0 - pick.map_or(0.0, |p| p.score * lead * if right { 1.0 } else { profile.tuning.wrong_set }).clamp(0.0, 100.0) / 100.0
    };
    let slots = domain.slots.len().max(1) as f64;
    wanted / domain.sets.len().max(1) as f64 * domain.slots.iter().map(missing).sum::<f64>() / slots
}

/// Ogni posto a chi è più forte fra i pronti; dove serve la debolezza conta anche quanti nemici la hanno.
fn squad(profile: &GameProfile, rules: &SquadRules, catalog: &Catalog, inventory: &Inventory, domain: &Domain, all: &[Proposal], growth: &BTreeMap<&str, f64>) -> Result<Vec<String>, String> {
    let worn = |role: &Role| inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&role.id)).count();
    let ready = |role: &&Role| worn(role) >= profile.pieces && rules.ready.iter().all(|(track, min)| role.tracks.get(track).is_some_and(|n| n >= min));
    let wants = |role: &Role, stat: &String| catalog.guides.iter().find(|g| g.role == role.id).is_some_and(|g| g.weight(stat) > 0.0);
    let does = |role: &Role, traits: &Traits, duty: &String| {
        let fits = |d: &Duty| d.does == *duty && d.wants.as_ref().is_none_or(|s| wants(role, s)) && d.lacks.as_ref().is_none_or(|s| !wants(role, s));
        rules.duties.get(&traits.kind).is_some_and(|all| all.iter().any(fits))
    };
    let known: Vec<(&Role, &Traits, f64)> = inventory
        .roles
        .iter()
        .filter(ready)
        .filter_map(|r| {
            let now = all.iter().find(|p| p.role == r.id)?.now;
            Some((r, catalog.farm.traits.get(&r.id)?, now * growth.get(r.id.as_str()).copied()?))
        })
        .collect();
    let (mut people, mut chosen) = (BTreeSet::new(), Vec::new());
    for seat in &rules.seats {
        let value = |duty: &String, (role, traits, strength): &(&Role, &Traits, f64)| {
            let able = does(role, traits, duty);
            let weak = domain.weak.get(&traits.element).copied().unwrap_or(0.0);
            let hit = seat.hits.map_or(Some(1.0), |least| (weak >= least).then_some(weak));
            (able && !people.contains(&traits.person)).then_some(())?;
            hit.map(|hit| (strength * hit, role.id.clone(), traits.person.clone()))
        };
        let Some((_, id, person)) = seat.duties.iter().find_map(|duty| known.iter().filter_map(|k| value(duty, k)).max_by(|a, b| a.0.total_cmp(&b.0))) else {
            let names = |ids: Vec<&String>, between: &str| ids.into_iter().map(|id| profile.label(id)).collect::<Vec<_>>().join(between);
            let weak = seat.hits.map_or(String::new(), |least| {
                let hit = domain.weak.iter().filter(|w| *w.1 >= least).map(|w| w.0).collect();
                format!(" contro nemici deboli a {}", names(hit, ", "))
            });
            return Err(format!("nessuno pronto per {}{weak}", names(seat.duties.iter().collect(), " o ")));
        };
        people.insert(person);
        chosen.push(id);
    }
    Ok(chosen)
}
