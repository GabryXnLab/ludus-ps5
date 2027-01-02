//! Gli obiettivi di un personaggio dopo le scelte dell'utente. Si parte da [`Aims`] (guida o programma) e dalle soglie della guida;
//! le modifiche stanno in [`crate::Choices`]. I minimi obbligatori restano in `Mode::floors`, perché decidono anche le etichette;
//! di ciò che sta qui contano solo i pezzi imposti, che si tengono: un massimo o una preferenza non fanno scartare un pezzo.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::choices::{Choices, Mode, Value, BASE};
use crate::derive::Threshold;
use crate::model::RoleGuide;
use crate::pins::Pin;
use crate::swaps::{Aim, Aims, Metric};
use crate::total::{Bound, Origin, Tie};

/// La fonte di ciò che ha scelto l'utente.
const YOURS: &str = "tuo";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Range {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

/// Le differenze dell'utente sugli obiettivi di una modalità.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AimEdits {
    /// Massimi obbligatori, per statistica. `None` = nessuno, anche se quello di partenza c'è.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub caps: BTreeMap<String, Option<f64>>,
    /// «Se possibile», per statistica. `None` = nessuno, anche se quello di partenza c'è.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub wishes: BTreeMap<String, Option<Range>>,
    /// Le statistiche, la più importante per prima. Chi non è nominato viene dopo, nell'ordine di partenza.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<String>>,
    /// Cosa far crescere una volta rispettato il resto.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metric: Option<Metric>,
    /// `within` a zero = nessuno spareggio.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tie: Option<Tie>,
    /// I pezzi imposti: entrano proprio questi, o niente.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gear: Vec<Pin>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AimField {
    Cap(String),
    Wish(String),
    Order,
    Metric,
    Tie,
    Gear,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AimValue {
    Cap(String, Option<f64>),
    Wish(String, Option<Range>),
    Order(Vec<String>),
    Metric(Metric),
    Tie(Tie),
    Gear(Vec<Pin>),
}

impl AimEdits {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn touched(&self, field: &AimField) -> bool {
        match field {
            AimField::Cap(stat) => self.caps.contains_key(stat),
            AimField::Wish(stat) => self.wishes.contains_key(stat),
            AimField::Order => self.order.is_some(),
            AimField::Metric => self.metric.is_some(),
            AimField::Tie => self.tie.is_some(),
            AimField::Gear => !self.gear.is_empty(),
        }
    }

    pub(crate) fn clear(&mut self, field: &AimField) {
        match field {
            AimField::Cap(stat) => drop(self.caps.remove(stat)),
            AimField::Wish(stat) => drop(self.wishes.remove(stat)),
            AimField::Order => self.order = None,
            AimField::Metric => self.metric = None,
            AimField::Tie => self.tie = None,
            AimField::Gear => self.gear.clear(),
        }
    }

    pub(crate) fn put(&mut self, value: AimValue) {
        match value {
            AimValue::Cap(stat, max) => drop(self.caps.insert(stat, max)),
            AimValue::Wish(stat, range) => drop(self.wishes.insert(stat, range)),
            AimValue::Order(v) => self.order = Some(v),
            AimValue::Metric(v) => self.metric = Some(v),
            AimValue::Tie(v) => self.tie = Some(v),
            AimValue::Gear(v) => self.gear = v,
        }
    }

    /// Le statistiche nominate, per trovare quelle che il gioco non ha.
    pub(crate) fn stats(&self) -> impl Iterator<Item = &String> {
        let metric = self.metric.iter().flat_map(|m| m.bonus.keys().chain([&m.scale]));
        self.caps.keys().chain(self.wishes.keys()).chain(self.order.iter().flatten()).chain(metric).chain(self.tie.iter().map(|t| &t.stat))
    }
}

impl AimValue {
    pub(crate) fn field(&self) -> AimField {
        match self {
            Self::Cap(stat, _) => AimField::Cap(stat.clone()),
            Self::Wish(stat, _) => AimField::Wish(stat.clone()),
            Self::Order(_) => AimField::Order,
            Self::Metric(_) => AimField::Metric,
            Self::Tie(_) => AimField::Tie,
            Self::Gear(_) => AimField::Gear,
        }
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        let good = |v: f64| v.is_finite() && v > 0.0;
        let share = |v: f64| v.is_finite() && v >= 0.0;
        match self {
            Self::Cap(_, Some(max)) if !good(*max) => Err("il massimo deve essere positivo".into()),
            Self::Wish(_, Some(r)) if r.min.or(r.max).is_none() => Err("serve un minimo o un massimo".into()),
            Self::Wish(_, Some(r)) if !r.min.into_iter().chain(r.max).all(good) => Err("i limiti devono essere positivi".into()),
            Self::Wish(_, Some(Range { min: Some(min), max: Some(max) })) if min > max => Err("il minimo supera il massimo".into()),
            Self::Metric(m) if !m.bonus.values().chain([&m.battle]).chain(&m.crit_from).all(|v| share(*v)) => Err("i numeri di cosa far crescere non possono essere negativi".into()),
            Self::Tie(t) if !share(t.within) => Err("lo scarto dello spareggio non può essere negativo".into()),
            _ => Ok(()),
        }
    }

    /// È già il valore di partenza.
    pub(crate) fn same(&self, start: Option<&Aim>) -> bool {
        let of = |list: fn(&Aim) -> &Vec<Bound>, stat: &String| start.into_iter().flat_map(list).filter(|b| b.stat == *stat).cloned().collect::<Vec<_>>();
        match self {
            Self::Cap(stat, max) => of(|a| &a.bounds, stat).iter().find_map(|b| b.max) == *max,
            Self::Wish(stat, range) => of(|a| &a.wishes, stat).first().map(|b| Range { min: b.min, max: b.max }) == *range,
            Self::Order(v) => start.is_some_and(|a| stats(a) == *v),
            Self::Metric(v) => start.is_some_and(|a| a.metric == *v),
            Self::Tie(v) => start.and_then(|a| a.tie.as_ref()).map_or(v.within == 0.0, |t| t == v),
            Self::Gear(v) => v.is_empty(),
        }
    }
}

/// Le statistiche di un obiettivo, la più importante per prima: prima ciò che è obbligatorio.
pub fn stats(aim: &Aim) -> Vec<String> {
    let mut seen = BTreeSet::new();
    aim.bounds.iter().chain(&aim.wishes).filter(|b| seen.insert(&b.stat)).map(|b| b.stat.clone()).collect()
}

fn yours(stat: &str, min: Option<f64>, max: Option<f64>, firm: bool) -> Bound {
    Bound { stat: stat.into(), min, max, origin: Origin::User, source: YOURS.into(), firm }
}

/// Toglie un estremo di una statistica; un limite rimasto senza estremi sparisce.
fn drop_end(bounds: &mut Vec<Bound>, stat: &str, end: fn(&mut Bound) -> &mut Option<f64>) {
    bounds.iter_mut().filter(|b| b.stat == stat).for_each(|b| *end(b) = None);
    bounds.retain(|b| b.min.is_some() || b.max.is_some());
}

/// I set che la combinazione deve avere secondo la guida. Vuoto = uno intero, e la ricerca li prova nell'ordine.
fn sets(guide: &RoleGuide, pieces: usize) -> Vec<(String, usize)> {
    let need = |set: &String| guide.pieces.get(set).copied().unwrap_or(pieces);
    if guide.sets.iter().any(|s| need(s) >= pieces) {
        return Vec::new();
    }
    let mut left = pieces;
    guide.sets.iter().filter(|s| left.checked_sub(need(s)).inspect(|l| left = *l).is_some()).map(|s| (s.clone(), need(s))).collect()
}

/// L'utente ha scelto i set o quanti pezzi.
fn own_sets(mode: &Mode) -> bool {
    mode.sets.is_some() || !mode.pieces.is_empty()
}

/// `guide` è già quella scelta dall'utente. `None` = non si sa cosa far crescere.
fn aim(mode: &Mode, start: Option<&Aim>, guide: &RoleGuide, pieces: usize) -> Option<Aim> {
    let edits = &mode.aim;
    let metric = edits.metric.clone().or_else(|| start.map(|a| a.metric.clone()))?;
    let (mut bounds, mut wishes) = start.map(|a| (a.bounds.clone(), a.wishes.clone())).unwrap_or_default();
    for stat in mode.floors.keys() {
        drop_end(&mut bounds, stat, |b| &mut b.min);
    }
    for (stat, min) in &guide.floors {
        if mode.floors.contains_key(stat) {
            bounds.push(yours(stat, Some(*min), None, true));
        } else if !bounds.iter().any(|b| b.stat == *stat && b.min.is_some()) {
            bounds.push(Bound { stat: stat.clone(), min: Some(*min), max: None, origin: Origin::Guide, source: guide.source.clone(), firm: false });
        }
    }
    for (stat, max) in &edits.caps {
        drop_end(&mut bounds, stat, |b| &mut b.max);
        bounds.extend(max.map(|max| yours(stat, None, Some(max), true)));
    }
    for (stat, range) in &edits.wishes {
        wishes.retain(|b| b.stat != *stat);
        wishes.extend(range.map(|r| yours(stat, r.min, r.max, false)));
    }
    // Chi si modifica resta al posto che aveva; i nuovi in fondo, finché l'utente non li ordina.
    let first = edits.order.clone().or_else(|| start.map(stats)).unwrap_or_default();
    let place = |b: &Bound| first.iter().position(|s| *s == b.stat).unwrap_or(usize::MAX);
    bounds.sort_by_key(place);
    wishes.sort_by_key(place);
    Some(Aim {
        bounds,
        wishes,
        sets: start.filter(|a| !own_sets(mode) && !a.sets.is_empty()).map_or_else(|| sets(guide, pieces), |a| a.sets.clone()),
        metric,
        tie: edits.tie.clone().or_else(|| start.and_then(|a| a.tie.clone())).filter(|t| t.within > 0.0),
    })
}

impl Choices {
    /// Gli obiettivi che l'utente vuole. `guides` sono quelle dopo le sue scelte, per ogni personaggio la modalità in uso per prima;
    /// `pieces` è quanti pezzi si indossano nel gioco.
    pub fn aims(&self, start: &Aims, guides: &[RoleGuide], pieces: usize) -> Aims {
        let none = Mode::default();
        let mut roles = start.roles.clone();
        for role in start.roles.keys().chain(self.roles.keys()) {
            let Some(guide) = guides.iter().find(|g| g.role == *role) else { continue };
            let mode = self.mode(role, &guide.mode).unwrap_or(&none);
            roles.extend(aim(mode, start.roles.get(role), guide, pieces).map(|a| (role.clone(), a)));
        }
        Aims { min_gain: self.min_gain.unwrap_or(start.min_gain), roles }
    }

    /// L'obiettivo di uno solo, per chi giudica e per il rapporto: si parte da quello scritto per lui (`start`) o, se non c'è, da quello
    /// ricavato dalla guida (`derived`); sopra vanno le scelte dell'utente. Senza set = non li ha scelti nessuno: quello intero che ha
    /// già si tiene, e [`Choices::aims`] invece li riempie dalla guida.
    pub(crate) fn aim(&self, start: Option<&Aim>, derived: &Aim, guide: &RoleGuide, pieces: usize) -> Aim {
        let none = Mode::default();
        let mode = self.mode(&guide.role, &guide.mode).unwrap_or(&none);
        let wanted = match start {
            Some(start) => aim(mode, Some(start), guide, pieces),
            None if mode.floors.is_empty() && mode.aim.is_empty() && !own_sets(mode) => None,
            // I minimi della guida in `derived` ci sono già, dove una soglia con fonte non li sostituisce: restano da mettere i suoi.
            None => {
                let floors = guide.floors.iter().filter(|(stat, _)| mode.floors.contains_key(*stat)).map(|(s, v)| (s.clone(), *v)).collect();
                aim(mode, Some(derived), &RoleGuide { floors, ..guide.clone() }, pieces)
            }
        };
        let mut wanted = wanted.unwrap_or_else(|| derived.clone());
        if !own_sets(mode) && start.is_none_or(|a| a.sets.is_empty()) {
            wanted.sets.clear();
        }
        wanted
    }

    /// Toglie dalle soglie indicative i minimi che l'utente ha tolto.
    pub(crate) fn forget(&self, battle: &mut Vec<Threshold>, guide: &RoleGuide) {
        let Some(mode) = self.mode(&guide.role, &guide.mode) else { return };
        battle.iter_mut().filter(|t| mode.floors.get(&t.stat) == Some(&None)).for_each(|t| t.min = None);
        battle.retain(|t| t.min.is_some() || t.max.is_some());
    }

    /// Un valore uguale a quello di partenza non è una scelta: seguirà la guida nuova.
    pub fn set_aim(&mut self, role: &str, mode: &str, value: AimValue, start: Option<&Aim>) -> Result<(), String> {
        value.check()?;
        if value.same(start) {
            self.reset_aim(role, mode, &value.field());
            return Ok(());
        }
        self.known(role, mode)?.aim.put(value);
        Ok(())
    }

    /// Il minimo obbligatorio di una statistica, dove quello di partenza può stare negli obiettivi e non solo nella guida:
    /// con [`Choices::set`] toglierne uno che la guida non ha non cambierebbe niente.
    pub fn set_floor(&mut self, role: &str, mode: &str, stat: &str, min: Option<f64>, was: Option<&RoleGuide>, start: Option<&Aim>) -> Result<(), String> {
        let aim = start.and_then(|a| a.bounds.iter().filter(|b| b.stat == stat).find_map(|b| b.min));
        let first = aim.or_else(|| was.and_then(|g| g.floors.get(stat).copied()));
        let begins = RoleGuide { floors: first.map(|v| (stat.to_owned(), v)).into_iter().collect(), ..Default::default() };
        self.set(role, mode, Value::Floor(stat.to_owned(), min), Some(&begins))
    }

    /// Porta fra le scelte gli obiettivi dell'utente scritti fra quelli di partenza, così rifare quel file non li perde. Ciò che l'utente
    /// ha già cambiato qui resta. Diventano obbligatori; rende i personaggi toccati.
    pub fn adopt(&mut self, start: &Aims) -> Vec<String> {
        let mut out = Vec::new();
        for (role, aim) in &start.roles {
            let mine = |list: &[Bound]| list.iter().filter(|b| b.origin == Origin::User).cloned().collect::<Vec<_>>();
            let (bounds, wishes) = (mine(&aim.bounds), mine(&aim.wishes));
            if bounds.is_empty() && wishes.is_empty() {
                continue;
            }
            let before = self.roles.get(role).cloned();
            let all = &mut self.roles.entry(role.clone()).or_default().modes;
            all.entry(BASE.into()).or_default();
            for mode in all.values_mut() {
                for b in &bounds {
                    b.min.map(|min| mode.floors.entry(b.stat.clone()).or_insert(Some(min)));
                    b.max.map(|max| mode.aim.caps.entry(b.stat.clone()).or_insert(Some(max)));
                }
                for b in &wishes {
                    mode.aim.wishes.entry(b.stat.clone()).or_insert(Some(Range { min: b.min, max: b.max }));
                }
            }
            if self.roles.get(role) != before.as_ref() {
                out.push(role.clone());
            }
        }
        out
    }
}
