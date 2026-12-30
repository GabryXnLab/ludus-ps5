//! Tenere o segnare come scarto: il verdetto su un pezzo guarda tutti i personaggi, non solo chi lo cercava.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::model::{Gear, Inventory, RoleGuide};
use crate::profile::GameProfile;
use crate::{score, upgrade};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Label {
    /// In uso o già bloccato: non si tocca.
    Keep,
    /// Serve a qualcuno e non è bloccato.
    Lock,
    Discard,
    /// Il verdetto manca: elenco dei personaggi incompleto, guida assente, blocco non letto, rarità ignota o gioco in cui lo scarto distrugge. Non si tocca.
    Leave,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Verdict {
    pub gear: String,
    pub label: Label,
    /// A chi può servire, con la probabilità di battere ciò che ha: il più favorito per primo.
    pub useful_for: Vec<(String, f64)>,
}

/// I personaggi che contano nel giudizio: quelli posseduti, con ciò che indossano. Gli altri non esistono.
pub struct Roster<'a> {
    guides: Vec<&'a RoleGuide>,
    /// Punteggio del pezzo più debole di (personaggio, slot). Assente = slot mai occupato.
    weakest: BTreeMap<(&'a str, &'a str), f64>,
    /// Chi ha ancora un posto libero, dove qualunque pezzo giusto è un guadagno.
    open: BTreeSet<&'a str>,
    /// Falso se manca un personaggio o la guida di uno: non si può escludere che un pezzo gli serva.
    complete: bool,
}

impl<'a> Roster<'a> {
    pub fn new(profile: &GameProfile, guides: &'a [RoleGuide], inventory: &'a Inventory) -> Self {
        let guides: Vec<&RoleGuide> = guides.iter().filter(|g| inventory.roles.iter().any(|r| r.id == g.role)).collect();
        let (mut weakest, mut open) = (BTreeMap::new(), BTreeSet::new());
        for guide in &guides {
            let worn = || inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&guide.role));
            if worn().count() < profile.pieces {
                open.insert(guide.role.as_str());
            }
            for g in worn() {
                let Some(s) = score::gear(profile, guide, g) else { continue };
                weakest.entry((guide.role.as_str(), g.slot.as_str())).and_modify(|v: &mut f64| *v = v.min(s)).or_insert(s);
            }
        }
        let complete = inventory.roles_complete && guides.len() == inventory.roles.len();
        Self { guides, weakest, open, complete }
    }

    /// Probabilità che il pezzo migliori ciò che il personaggio indossa.
    fn use_of(&self, profile: &GameProfile, guide: &RoleGuide, gear: &Gear) -> f64 {
        let now = self.weakest.get(&(guide.role.as_str(), gear.slot.as_str())).copied();
        let right = guide.sets.contains(&gear.set) && guide.mains.get(&gear.slot).is_some_and(|m| m.contains(&gear.main));
        if right {
            let now = if self.open.contains(guide.role.as_str()) { 0.0 } else { now.unwrap_or(0.0) };
            // Oltre il pezzo attuale, non alla pari: un doppione non è un miglioramento.
            return upgrade::chance(profile, guide, gear, now + 1e-6 + now * 1e-9);
        }
        // Set o principale sbagliati: vale solo per com'è già (un avanzo livellato), non per ciò che potrebbe diventare,
        // altrimenti ogni pezzo nuovo andrebbe tenuto per chi oggi è messo male.
        let better = now.zip(score::gear(profile, guide, gear)).is_some_and(|(now, s)| s > now + 1e-6);
        f64::from(u8::from(better))
    }
}

/// Un pezzo già al massimo ha probabilità 0 o 1: la stessa regola vale per i drop nuovi e per gli avanzi.
pub fn review(profile: &GameProfile, roster: &Roster, gear: &Gear, min_chance: f64) -> Verdict {
    let verdict = |label, useful_for| Verdict { gear: gear.id.clone(), label, useful_for };
    if gear.locked == Some(true) || gear.equipped_by.is_some() {
        return verdict(Label::Keep, Vec::new());
    }
    if profile.rarity(gear.rarity).is_none() {
        return verdict(Label::Leave, Vec::new());
    }
    let mut useful: Vec<(String, f64)> =
        roster.guides.iter().map(|g| (g.role.clone(), roster.use_of(profile, g, gear))).filter(|u| u.1 >= min_chance && u.1 > 0.0).collect();
    useful.sort_by(|a, b| b.1.total_cmp(&a.1));
    // Una guida che vuole questo set ma tace sullo slot non dice che il pezzo è inutile.
    let unknown = !roster.complete || gear.locked.is_none() || roster.guides.iter().any(|g| g.sets.contains(&gear.set) && !g.mains.contains_key(&gear.slot));
    let label = match useful.first() {
        Some(_) if gear.locked == Some(false) => Label::Lock,
        Some(_) => Label::Leave,
        None if unknown || !profile.labels.discard_is_label => Label::Leave,
        None => Label::Discard,
    };
    verdict(label, useful)
}

/// Cosa serve ai personaggi posseduti, tutti insieme: (set, slot, principale) → chi la vuole. Basta a giudicare un pezzo
/// appena trovato, che oltre a questo ha solo la statistica fissa del suo slot, uguale per tutti.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    by: BTreeMap<(String, String, String), BTreeSet<String>>,
    /// (set, slot) che qualcuno vuole senza dire con quale principale.
    silent: BTreeSet<(String, String)>,
    complete: bool,
}

impl Wanted {
    /// `guides` di più fonti insieme: si scarta solo ciò che nessuna vuole.
    pub fn new(profile: &GameProfile, guides: &[RoleGuide], inventory: &Inventory) -> Self {
        let (mut by, mut silent) = (BTreeMap::<_, BTreeSet<String>>::new(), BTreeSet::new());
        let mut complete = inventory.roles_complete;
        for role in &inventory.roles {
            let own = || guides.iter().filter(|g| g.role == role.id);
            complete &= own().any(|g| !g.sets.is_empty());
            for (set, slot) in own().flat_map(|g| &g.sets).flat_map(|set| profile.slots.iter().map(move |s| (set, &s.id))) {
                let mut mains = own().filter_map(|g| g.mains.get(slot)).flatten().peekable();
                if mains.peek().is_none() {
                    silent.insert((set.clone(), slot.clone()));
                }
                for main in mains {
                    by.entry((set.clone(), slot.clone(), main.clone())).or_default().insert(role.id.clone());
                }
            }
        }
        Self { by, silent, complete }
    }

    /// Chi vuole un pezzo con questo set, slot e principale.
    pub fn roles(&self, gear: &Gear) -> impl Iterator<Item = &String> {
        self.by.get(&(gear.set.clone(), gear.slot.clone(), gear.main.clone())).into_iter().flatten()
    }

    /// Di un set: (slot, principale) → chi la vuole. È la tabella da far vedere prima di mettere etichette.
    pub fn of_set<'a>(&'a self, set: &'a str) -> impl Iterator<Item = (&'a str, &'a str, &'a BTreeSet<String>)> {
        self.by.iter().filter(move |((s, ..), _)| s == set).map(|((_, slot, main), roles)| (slot.as_str(), main.as_str(), roles))
    }

    /// Il verdetto su un pezzo mai potenziato; per gli altri c'è [`review`], che guarda le secondarie.
    pub fn fresh(&self, profile: &GameProfile, gear: &Gear) -> Label {
        if gear.locked == Some(true) || gear.equipped_by.is_some() {
            return Label::Keep;
        }
        if gear.locked.is_none() || gear.level > 0 || !gear.subs.is_empty() || profile.rarity(gear.rarity).is_none() {
            return Label::Leave;
        }
        if self.roles(gear).next().is_some() {
            return Label::Lock;
        }
        let unsure = !self.complete || self.silent.contains(&(gear.set.clone(), gear.slot.clone()));
        if unsure || !profile.labels.discard_is_label { Label::Leave } else { Label::Discard }
    }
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
