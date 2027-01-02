//! «Da farmare»: i pezzi che la guida vuole e che nessuno possiede. Si calcola a ogni lettura e non si salva, quindi una riga sparisce
//! da sola quando il pezzo si trova. Il formato è uno solo per tutti i giochi (`handoff/obiettivi/README.md`, §«Da farmare»).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::build::{Builds, Group};
use crate::catalog::Catalog;
use crate::model::{Gear, Inventory, RoleGuide};
use crate::profile::GameProfile;
use crate::yields::{Drops, Yield};

/// Un posto di un personaggio che nessun pezzo posseduto può riempire.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Need {
    pub role: String,
    pub slot: String,
    /// Quanti pezzi, di nome diverso.
    pub count: usize,
    /// Le specie ammesse, la preferita per prima. Vuoto = qualunque.
    pub names: Vec<String>,
    pub sets: Vec<String>,
    /// Le principali ammesse, la preferita per prima. Vuoto = qualunque.
    pub mains: Vec<String>,
    /// La guida che lo chiede.
    pub source: String,
    pub reason: Reason,
    /// Il pezzo principale della guida.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lead: bool,
    /// 1 = il primo da cercare, fra tutti i personaggi ([`Search::queue`]). Assente = non ordinato.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank: Option<u32>,
    pub because: String,
    /// Principale → la probabilità di arrivare agli obiettivi con un pezzo nuovo così. Vuoto = la riga non dipende dalle secondarie, o
    /// un pezzo solo non basta.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub chances: BTreeMap<String, f64>,
    /// Vuoto = non si sa dove.
    pub places: Vec<Place>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Il pezzo obbligato non c'è.
    Missing,
    /// I pezzi ci sono, i tentativi sono finiti.
    Exhausted,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub kind: PlaceKind,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy: Option<u32>,
    pub play: Play,
    /// Quanto ci vuole in media per la riga o, in un consiglio, per il primo pezzo che serve. Assente = non si sa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yields: Option<Yield>,
    pub source: String,
    /// Visto nel gioco, non solo letto in `source`.
    pub verified: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceKind {
    Domain,
    World,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Play {
    /// Combatte Ludus.
    Auto,
    /// Serve il proprietario.
    Owner,
}

/// Un pezzo che c'è ma non si è letto per intero: i set fra cui il suo nome lasciava scegliere, vuoto = non si sa niente.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unread {
    pub sets: Vec<String>,
}

/// Set → quanti posti prende. `None` = posti che la guida lascia a qualunque set.
type Choice<'a> = Vec<(Option<&'a str>, usize)>;

/// I modi di riempire un gruppo coi set della guida, il preferito per primo: il primo piano che la guida riempie per intero; se nessuno, il
/// primo che riempie in parte. Un set con un numero di pezzi nella guida vale solo per quel numero.
fn choices<'a>(guide: &RoleGuide, group: &Group, sets: &[&'a String]) -> Vec<Choice<'a>> {
    let mut partial = Vec::new();
    for plan in &group.plans {
        let mut all: Vec<(usize, Choice)> = vec![(0, Vec::new())];
        for &part in &plan.pieces {
            let grow = |(rank, done): (usize, Choice<'a>)| {
                let free = |s: &str| done.iter().all(|(d, _)| *d != Some(s)) && guide.pieces.get(s).is_none_or(|n| *n == part);
                let mut more: Vec<(usize, Option<&'a str>)> = sets.iter().enumerate().filter(|(_, s)| free(s)).map(|(n, s)| (n, Some(s.as_str()))).collect();
                if more.is_empty() {
                    more.push((sets.len(), None));
                }
                more.into_iter().map(|(n, set)| (rank + n, [done.as_slice(), &[(set, part)]].concat())).collect::<Vec<_>>()
            };
            all = all.into_iter().flat_map(grow).collect();
        }
        all.sort_by_key(|(rank, _)| *rank);
        let (full, some): (Vec<Choice>, Vec<Choice>) = all.into_iter().map(|(_, c)| c).partition(|c| c.iter().all(|(s, _)| s.is_some()));
        if !full.is_empty() {
            return full;
        }
        if partial.is_empty() {
            partial = some.into_iter().filter(|c| c.iter().any(|(s, _)| s.is_some())).collect();
        }
    }
    partial
}

pub struct Search<'a> {
    pub profile: &'a GameProfile,
    /// Con le guide dopo le scelte dell'utente ([`crate::Choices::apply`]).
    pub catalog: &'a Catalog,
    pub inventory: &'a Inventory,
    /// I pezzi non letti. `None` = l'inventario non è stato letto fino in fondo.
    pub unread: Option<&'a [Unread]>,
    /// Personaggio → lo slot di ogni pezzo da indossare. Serve dove uno slot può ripetersi.
    pub layouts: &'a BTreeMap<String, Vec<String>>,
    /// Nome del pezzo → dove si trova.
    pub places: &'a BTreeMap<String, Vec<Place>>,
    /// Nei domini di questo gioco Ludus combatte da solo.
    pub fights: bool,
    /// Le rese dei domini. `None` = non si conoscono.
    pub drops: Option<&'a Drops>,
}

impl Search<'_> {
    /// Cosa manca a un personaggio. Vuoto = niente; `Err` = non si può dire, e non vuol dire che manchi.
    pub fn needs(&self, role: &str) -> Result<Vec<Need>, String> {
        let guide = self.catalog.guides.iter().find(|g| g.role == role).ok_or("manca la sua guida")?;
        let layout = self.layout(role)?;
        let rows = match &self.profile.builds {
            Some(builds) if self.profile.lead.is_none() && self.profile.slots.len() == self.profile.pieces => self.by_group(guide, builds)?,
            _ => self.by_set(guide, &layout)?,
        };
        for row in &rows {
            let all = self.unread.ok_or("l'inventario non è stato letto fino in fondo: non so se manca qualcosa")?;
            if all.iter().any(|u| self.could_be(u, row)) {
                return Err(format!("un pezzo non letto per intero potrebbe essere quello che serve in {}: non so se manca", self.profile.label(&row.slot)));
            }
        }
        Ok(rows)
    }

    /// Dove un set può riempire tutti i posti, e uno slot si può ripetere.
    fn by_set(&self, guide: &RoleGuide, layout: &BTreeMap<String, usize>) -> Result<Vec<Need>, String> {
        let whole = |set: &&String| guide.pieces.get(*set).is_none_or(|n| *n >= self.profile.pieces);
        // I set interi si provano uno per volta, nell'ordine della guida; i mezzi set si dividono i posti.
        let mut ways: Vec<Vec<&String>> = guide.sets.iter().filter(whole).map(|s| vec![s]).collect();
        if ways.is_empty() && !guide.sets.is_empty() {
            ways.push(guide.sets.iter().collect());
        }
        let mut first = None;
        let mut why = "la guida non dice nessun set".to_owned();
        for sets in &ways {
            match self.with(guide, layout, sets) {
                Ok(rows) if rows.is_empty() => return Ok(rows),
                Ok(rows) => first = first.or(Some(rows)),
                Err(e) => why = e,
            }
        }
        first.ok_or(why)
    }

    /// Dove ogni posto è diverso: ogni gruppo di posti ha i suoi set, e un set non si cerca nei posti di un altro gruppo.
    fn by_group(&self, guide: &RoleGuide, builds: &Builds) -> Result<Vec<Need>, String> {
        let (mut rows, mut silent) = (Vec::new(), None);
        for group in &builds.groups {
            let here: Vec<&String> = guide.sets.iter().filter(|s| builds.groups.len() == 1 || self.homes(s).iter().any(|h| group.slots.iter().any(|g| g == h))).collect();
            let mut first = None;
            for choice in choices(guide, group, &here) {
                let found = self.fewest(guide, &group.slots, &choice);
                let done = found.is_empty();
                if done || first.is_none() {
                    first = Some(found);
                }
                if done {
                    break;
                }
            }
            match first {
                Some(found) => rows.extend(found),
                None => silent = group.slots.first(),
            }
        }
        match silent {
            Some(slot) if rows.is_empty() => Err(format!("non so quale set della guida va in {}", self.profile.label(slot))),
            _ => Ok(rows),
        }
    }

    /// I posti in cui un set ha pezzi, per quanto se ne sa. Vuoto = non si sa, e allora non se ne possiede nessuno.
    pub(crate) fn homes(&self, set: &str) -> BTreeSet<&str> {
        let farmed = || self.catalog.farm.domains.iter().filter(|d| d.sets.iter().any(|s| s == set)).flat_map(|d| &d.slots).map(String::as_str);
        let seen = || self.inventory.gear.iter().filter(|g| g.set == set).map(|g| g.slot.as_str());
        self.catalog.set_slots(set).unwrap_or_else(|| farmed().chain(seen()).collect())
    }

    /// I posti divisi fra i set nel modo che lascia meno da cercare.
    fn fewest(&self, guide: &RoleGuide, slots: &[String], choice: &Choice) -> Vec<Need> {
        let Some((slot, rest)) = slots.split_first() else { return Vec::new() };
        let ways = choice.iter().enumerate().filter(|(_, (_, left))| *left > 0).map(|(n, (set, _))| {
            let sets: Vec<String> = set.iter().map(|s| s.to_string()).collect();
            let mut after = choice.clone();
            after[n].1 -= 1;
            let mut rows = Vec::new();
            if !self.inventory.gear.iter().any(|g| self.fits(guide, slot, &sets, g)) {
                let names = self.species(slot, &sets, &BTreeSet::new());
                let of = if sets.is_empty() { String::new() } else { format!(" di {}", sets[0]) };
                rows.push(self.row(guide, slot, 1, names, &sets, format!("{}{of}: nessun pezzo posseduto ha la principale giusta", self.profile.label(slot))));
            }
            rows.extend(self.fewest(guide, rest, &after));
            rows
        });
        ways.min_by_key(Vec::len).unwrap_or_default()
    }

    /// Un pezzo che va bene in quel posto, anche segnato scarto: l'etichetta si toglie, e cercarne un altro sarebbe tempo perso.
    fn fits(&self, guide: &RoleGuide, slot: &str, sets: &[String], g: &Gear) -> bool {
        let main = guide.mains.get(slot).is_none_or(|m| m.is_empty() || m.contains(&g.main)) || guide.floors.contains_key(&g.main);
        g.slot == slot && (sets.is_empty() || sets.contains(&g.set)) && main && g.rarity == self.rarity()
    }

    pub(crate) fn row(&self, guide: &RoleGuide, slot: &str, count: usize, names: Vec<String>, sets: &[String], because: String) -> Need {
        let places = self.places(slot, &names, sets);
        let mains = guide.mains.get(slot).cloned().unwrap_or_default();
        Need { role: guide.role.clone(), slot: slot.into(), count, names, sets: sets.to_vec(), mains, source: guide.source.clone(), reason: Reason::Missing, lead: false, rank: None, because, chances: BTreeMap::new(), places }
    }

    pub(crate) fn layout(&self, role: &str) -> Result<BTreeMap<String, usize>, String> {
        let slots: Vec<&String> = match self.layouts.get(role) {
            Some(own) => own.iter().collect(),
            None if self.profile.slots.len() == self.profile.pieces => self.profile.slots.iter().map(|s| &s.id).collect(),
            None => return Err("la guida non dice quanti pezzi vuole in ogni posto".into()),
        };
        let mut out = BTreeMap::new();
        slots.into_iter().for_each(|s| *out.entry(s.clone()).or_default() += 1);
        Ok(out)
    }

    fn with(&self, guide: &RoleGuide, layout: &BTreeMap<String, usize>, sets: &[&String]) -> Result<Vec<Need>, String> {
        let mut rows = Vec::new();
        let lead = guide.lead(self.profile).filter(|_| !guide.leads.is_empty());
        // I posti che pesano di più per primi.
        let mut slots: Vec<_> = self.profile.slots.iter().filter_map(|s| Some((s, *layout.get(&s.id)?))).collect();
        slots.sort_by_key(|(s, _)| std::cmp::Reverse(s.weight));
        for (slot, count) in slots {
            let here: Vec<String> = sets.iter().filter(|s| self.catalog.set_slots(s).is_none_or(|own| own.contains(slot.id.as_str()))).map(|s| s.to_string()).collect();
            if here.is_empty() {
                return Err(format!("nessuno dei set della guida ha pezzi per {}", self.profile.label(&slot.id)));
            }
            let fits = self.inventory.gear.iter().filter(|g| self.fits(guide, &slot.id, &here, g));
            let owned: BTreeSet<&str> = fits.map(|g| self.profile.plain(&g.name)).collect();
            let row = |count, names, because| self.row(guide, &slot.id, count, names, &here, because);
            let label = format!("{} di {}", self.profile.label(&slot.id), here.join(" o "));
            let mut left = count;
            if lead == Some(slot.id.as_str()) {
                let leads: Vec<String> = guide.leads.iter().filter(|n| self.can_be(n, &here)).cloned().collect();
                if leads.is_empty() {
                    return Err(format!("nessuno dei pezzi principali della guida esce in {}", here.join(" o ")));
                }
                if !leads.iter().any(|n| owned.contains(self.profile.plain(n))) {
                    // Il pezzo principale prende uno dei posti, e quelli che ci sono possono riempire solo gli altri.
                    left -= 1;
                    let mut out = row(1, leads, format!("il pezzo principale della guida non c'è fra quelli posseduti ({label})"));
                    out.lead = true;
                    if guide.leads_source != guide.source && !guide.leads_source.is_empty() {
                        out.source.clone_from(&guide.leads_source);
                    }
                    rows.push(out);
                }
            }
            if owned.len() < left {
                // Una specie già chiesta come pezzo principale riempie quel posto, non questo.
                let asked: BTreeSet<&str> = rows.iter().filter(|r| r.slot == slot.id).flat_map(|r| &r.names).map(|n| self.profile.plain(n)).collect();
                let names = self.species(&slot.id, &here, &owned.union(&asked).copied().collect());
                if names.is_empty() && !asked.is_empty() {
                    return Err(format!("per {label} il catalogo non conosce altre specie"));
                }
                rows.push(row(left - owned.len(), names, format!("{label}: ne servono {left} di nome diverso e ne ha {}", owned.len())));
            }
        }
        Ok(rows)
    }

    pub(crate) fn rarity(&self) -> u8 {
        self.catalog.bases.as_ref().map(|b| b.rarity).or_else(|| self.profile.rarities.iter().map(|r| r.id).max()).unwrap_or_default()
    }

    /// Il catalogo tace su un nome = può essere.
    fn can_be(&self, name: &str, sets: &[String]) -> bool {
        self.catalog.gear_sets.get(name).is_none_or(|own| own.iter().any(|s| sets.contains(s)))
    }

    /// Le specie che riempirebbero il posto, senza quelle che ci sono già e senza gli aspetti. Di un nome di cui non si sa lo slot si tace.
    pub(crate) fn species(&self, slot: &str, sets: &[String], owned: &BTreeSet<&str>) -> Vec<String> {
        let all = self.catalog.gear_sets.iter().filter(|(_, own)| own.iter().any(|s| sets.contains(s))).map(|(name, _)| name);
        all.filter(|n| self.profile.plain(n) == n.as_str() && !owned.contains(n.as_str()) && self.slot_of(n) == Some(slot)).cloned().collect()
    }

    /// Tutte le specie di un set in un posto, senza gli aspetti. `None` = di una non si sa lo slot, o non se ne conosce nessuna.
    pub(crate) fn every_species(&self, slot: &str, set: &str) -> Option<BTreeSet<&str>> {
        let all = self.catalog.gear_sets.iter().filter(|(n, own)| self.profile.plain(n) == n.as_str() && own.iter().any(|s| s == set));
        let here = all.map(|(n, _)| Some((n.as_str(), self.slot_of(n)?))).collect::<Option<Vec<_>>>()?;
        let here: BTreeSet<&str> = here.into_iter().filter(|(_, s)| *s == slot).map(|(n, _)| n).collect();
        (!here.is_empty()).then_some(here)
    }

    fn slot_of(&self, name: &str) -> Option<&str> {
        let seen = || self.inventory.gear.iter().find(|g| g.name == name).map(|g| g.slot.as_str());
        self.catalog.gear_slots.get(name).map(String::as_str).or_else(seen)
    }

    /// Il pezzo non letto può essere di un nome coi set fra cui era incerto, e quel nome può servire qui?
    pub(crate) fn could_be(&self, unread: &Unread, need: &Need) -> bool {
        let set = |sets: &[String]| sets.iter().cloned().collect::<BTreeSet<_>>();
        let named: Vec<&String> = self.catalog.gear_sets.iter().filter(|(_, own)| !unread.sets.is_empty() && set(own) == set(&unread.sets)).map(|(n, _)| n).collect();
        if named.is_empty() {
            return unread.sets.is_empty() || need.sets.is_empty() || unread.sets.iter().any(|s| need.sets.contains(s));
        }
        let wanted = |n: &str| need.names.is_empty() || need.names.iter().any(|w| self.profile.plain(w) == self.profile.plain(n));
        named.into_iter().any(|n| (need.sets.is_empty() || self.can_be(n, &need.sets)) && self.slot_of(n).is_none_or(|s| s == need.slot) && wanted(n))
    }
}
