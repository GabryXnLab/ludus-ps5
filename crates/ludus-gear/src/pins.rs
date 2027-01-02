//! I pezzi imposti: quelli che l'utente ha scelto a mano per qualcuno. Nessun giudizio li scarta, e a nessuno si propongono al posto suo.
//!
//! Si riconoscono da ciò che sono: gli id dicono solo dove un pezzo è stato letto (la casella, il posto addosso), e dopo una lettura
//! nuova lo stesso id può essere di un altro.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::model::{Gear, RoleGuide, Sub};

/// Com'era il pezzo quando è stato scelto.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub slot: String,
    pub set: String,
    pub name: String,
    pub main: String,
    pub rarity: u8,
    pub level: u32,
    pub subs: Vec<Sub>,
}

impl Pin {
    pub fn of(g: &Gear) -> Self {
        Self { slot: g.slot.clone(), set: g.set.clone(), name: g.name.clone(), main: g.main.clone(), rarity: g.rarity, level: g.level, subs: g.subs.clone() }
    }

    /// Quel pezzo, o quel pezzo dopo qualche potenziamento: livello e secondarie possono solo crescere.
    fn grown(&self, g: &Gear) -> bool {
        let kind = (&self.slot, &self.set, &self.name, &self.main, self.rarity) == (&g.slot, &g.set, &g.name, &g.main, g.rarity);
        kind && g.level >= self.level && self.subs.iter().all(|a| g.subs.iter().any(|b| a.stat == b.stat && b.value > a.value - 0.05))
    }

    fn same(&self, g: &Gear) -> bool {
        self.grown(g) && g.level == self.level && g.subs.len() == self.subs.len() && g.subs.iter().all(|b| self.subs.iter().any(|a| a.stat == b.stat && b.value < a.value + 0.05))
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Held {
    role: String,
    pin: Pin,
    /// C'è ancora com'era. Se no vale ogni pezzo che può esserlo diventato.
    intact: bool,
    /// Nell'inventario non c'è niente che possa essere lui.
    lost: bool,
}

/// I pezzi imposti di più guide insieme, qualunque modalità sia in uso.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pins(Vec<Held>);

impl Pins {
    pub fn new<'a>(guides: impl IntoIterator<Item = &'a RoleGuide>, all: &[Gear]) -> Self {
        let mut out: Vec<Held> = Vec::new();
        for (role, pin) in guides.into_iter().flat_map(|g| g.gear.iter().map(move |p| (&g.role, p))) {
            if !out.iter().any(|h| h.role == *role && h.pin == *pin) {
                let (intact, lost) = (all.iter().any(|g| pin.same(g)), !all.iter().any(|g| pin.grown(g)));
                out.push(Held { role: role.clone(), pin: pin.clone(), intact, lost });
            }
        }
        Self(out)
    }

    /// Per chi è stato scelto. Di copie identiche non si sa quale sia: valgono tutte.
    pub fn roles<'a>(&'a self, gear: &'a Gear) -> impl Iterator<Item = &'a String> {
        self.0.iter().filter(|h| h.pin.same(gear) || !h.intact && h.pin.grown(gear)).map(|h| &h.role)
    }

    pub fn has(&self, gear: &Gear) -> bool {
        self.roles(gear).next().is_some()
    }

    /// È di qualcuno che non è `role`.
    pub fn reserved(&self, role: &str, gear: &Gear) -> bool {
        self.roles(gear).any(|r| r != role)
    }

    /// Chi aveva scelto un pezzo di questo genere che non si trova più: può essere una lettura sbagliata, e questo può essere lui.
    pub(crate) fn lost(&self, gear: &Gear) -> Vec<String> {
        let kind = |h: &&Held| h.lost && (&h.pin.slot, &h.pin.set, &h.pin.main) == (&gear.slot, &gear.set, &gear.main);
        self.0.iter().filter(kind).map(|h| h.role.clone()).collect::<BTreeSet<_>>().into_iter().collect()
    }
}

/// Gli id dei pezzi imposti a ognuno nella modalità in uso, che è la sua prima guida. Di chi non si trova, o non si sa quale sia, c'è la
/// descrizione: non è l'id di nessuno, e chi lo cerca si ferma.
pub fn imposed(guides: &[RoleGuide], all: &[Gear]) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for guide in guides.iter().filter(|g| seen.insert(&g.role)) {
        for pin in &guide.gear {
            let ids = out.entry(guide.role.clone()).or_default();
            let mut found: Vec<&Gear> = all.iter().filter(|g| pin.same(g)).collect();
            if found.is_empty() {
                found = all.iter().filter(|g| pin.grown(g)).collect();
                found.truncate(if found.iter().all(|g| Pin::of(g) == Pin::of(found[0])) { found.len() } else { 0 });
            }
            // Fra copie identiche prima quella che ha già addosso, poi una libera.
            found.retain(|g| !ids.contains(&g.id));
            let pick = found.iter().min_by_key(|g| (g.equipped_by.as_ref() != Some(&guide.role), g.equipped_by.is_some()));
            ids.insert(pick.map_or_else(|| format!("{} {} {} +{}: non si trova", pin.name, pin.slot, pin.main, pin.level), |g| g.id.clone()));
        }
    }
    out
}
