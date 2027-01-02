//! Cosa cambia se si salvano certe scelte: etichette e build, prima di decidere. Un calcolo sui dati salvati.

use serde::Serialize;

use crate::build::{proposals, Proposal};
use crate::catalog::Catalog;
use crate::labels::{review, Label, Roster, Wanted};
use crate::model::{Gear, Inventory, RoleGuide};
use crate::profile::GameProfile;

/// Le guide da confrontare: quelle del catalogo e quelle di altre fonti, che contano solo per le etichette.
#[derive(Clone, Copy)]
pub struct Side<'a> {
    pub catalog: &'a Catalog,
    pub more: &'a [RoleGuide],
    /// I personaggi non posseduti che contano nelle etichette ([`crate::Choices::others`]).
    pub others: &'a [String],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Effect {
    pub labels: Vec<Relabel>,
    pub builds: Vec<Rebuild>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Relabel {
    pub gear: String,
    pub before: Label,
    pub after: Label,
}

/// Una build che cambia, anche di un personaggio non toccato: può perdere o guadagnare un pezzo.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Rebuild {
    pub role: String,
    pub mode: String,
    /// Punteggio della proposta. `None` = la modalità non c'è. I due valori hanno pesi diversi se la guida è cambiata.
    pub before: Option<f64>,
    pub after: Option<f64>,
    /// Pezzi della proposta nuova che non erano nella vecchia.
    pub pieces: usize,
    /// L'arma consigliata non è più la stessa.
    pub arm: bool,
}

impl Effect {
    pub fn is_empty(&self) -> bool {
        self.labels.is_empty() && self.builds.is_empty()
    }

    /// Quanti pezzi passano a questa etichetta.
    pub fn becoming(&self, label: Label) -> usize {
        self.labels.iter().filter(|l| l.after == label).count()
    }
}

pub fn effect(profile: &GameProfile, inventory: &Inventory, before: Side, after: Side, min_chance: f64) -> Effect {
    let labels = relabels(profile, inventory, before, after, min_chance);
    let (was, now) = (proposals(profile, before.catalog, inventory), proposals(profile, after.catalog, inventory));
    let same = |a: &Proposal, b: &Proposal| (&a.role, &a.mode) == (&b.role, &b.mode);
    let gears = |p: &Proposal| p.picks.iter().filter_map(|p| p.gear.clone()).collect::<Vec<_>>();
    let gone = was.iter().filter(|w| !now.iter().any(|n| same(w, n)));
    let gone = gone.map(|w| Rebuild { role: w.role.clone(), mode: w.mode.clone(), before: Some(w.then), after: None, pieces: 0, arm: false });
    let changed = now.iter().filter_map(|n| {
        let old = was.iter().find(|w| same(w, n));
        let had = old.map(gears).unwrap_or_default();
        let pieces = gears(n).iter().filter(|g| !had.contains(g)).count();
        let arm = old.is_some_and(|o| o.arm.as_ref().map(|a| &a.weapon) != n.arm.as_ref().map(|a| &a.weapon));
        let moved = arm || old.is_none_or(|o| pieces > 0 || had.len() != gears(n).len() || (o.then - n.then).abs() > 1e-6);
        moved.then(|| Rebuild { role: n.role.clone(), mode: n.mode.clone(), before: old.map(|o| o.then), after: Some(n.then), pieces, arm })
    });
    Effect { labels, builds: changed.chain(gone).collect() }
}

fn relabels<'a>(profile: &GameProfile, inventory: &'a Inventory, before: Side<'a>, after: Side<'a>, min_chance: f64) -> Vec<Relabel> {
    let wanted = |side: Side| Wanted::new(profile, &[&side.catalog.guides, side.more].concat(), inventory, side.others);
    let (fresh_was, fresh_now) = (wanted(before), wanted(after));
    let roster = |side: Side<'a>| Roster::new(profile, &side.catalog.guides, inventory, side.others);
    let (was, now) = (roster(before), roster(after));
    let changed = was.differing(&now).zip(now.differing(&was));
    let fresh = |g: &Gear| g.level == 0 && g.subs.is_empty();
    let judge = |g: &Gear| {
        // Come chi mette le etichette: un pezzo mai potenziato dal set e dalla principale, gli altri dalle secondarie.
        if fresh(g) {
            return (fresh_was.fresh(profile, g), fresh_now.fresh(profile, g));
        }
        // La probabilità è una simulazione: si rifà tutta solo se una guida cambiata giudica il pezzo in un altro modo.
        let same = |(a, b): &(Vec<&RoleGuide>, Vec<&RoleGuide>)| was.opinion(a, profile, g, min_chance) == now.opinion(b, profile, g, min_chance);
        if g.locked.is_none() || was.pinned(g) == now.pinned(g) && changed.as_ref().is_some_and(same) {
            return (Label::Leave, Label::Leave);
        }
        (review(profile, &was, g, min_chance).label, review(profile, &now, g, min_chance).label)
    };
    let free = inventory.gear.iter().filter(|g| g.equipped_by.is_none() && (fresh(g) || g.locked != Some(true)));
    let all = free.map(|g| (g, judge(g))).filter(|(_, (before, after))| before != after);
    all.map(|(g, (before, after))| Relabel { gear: g.id.clone(), before, after }).collect()
}
