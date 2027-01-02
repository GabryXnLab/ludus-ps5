//! Da dove cominciare: i pezzi dal peggiore, cioè dove cercarne di migliori.

use serde::Serialize;

use crate::model::{Gear, Inventory, RoleGuide};
use crate::profile::GameProfile;
use crate::score;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Weak {
    pub role: String,
    pub gear: String,
    pub slot: String,
    pub score: f64,
    /// Sta nel posto principale senza esserne il pezzo giusto: per questo `score` è più basso di quello delle sue statistiche.
    pub stopgap: bool,
    pub sets: Vec<String>,
    pub mains: Vec<String>,
}

/// I pezzi indossati e giudicabili, dal peggiore.
pub fn weakest(profile: &GameProfile, guides: &[RoleGuide], all: &[Gear]) -> Vec<Weak> {
    // Nel posto principale c'è un pezzo che la guida non nomina, e nessun altro indossato è quello giusto.
    let leads = |guide: &RoleGuide, g: &Gear| score::leads(profile, guide, g);
    let stopgap = |guide: &RoleGuide, g: &Gear| leads(guide, g) == Some(false) && !all.iter().any(|o| o.equipped_by == g.equipped_by && leads(guide, o) == Some(true));
    let mut out: Vec<Weak> = all
        .iter()
        .filter_map(|g| {
            let guide = guides.iter().find(|x| Some(&x.role) == g.equipped_by.as_ref())?;
            let stopgap = stopgap(guide, g);
            Some(Weak {
                role: guide.role.clone(),
                gear: g.id.clone(),
                slot: g.slot.clone(),
                score: score::gear(profile, guide, g)? * if stopgap { profile.tuning.wrong_lead } else { 1.0 },
                stopgap,
                sets: guide.sets.clone(),
                mains: guide.mains.get(&g.slot).cloned().unwrap_or_default(),
            })
        })
        .collect();
    out.sort_by(|a, b| a.score.total_cmp(&b.score));
    out
}

/// Di ogni pezzo libero con almeno una secondaria, il personaggio posseduto a cui serve di più (nella modalità in uso) e quanto vale
/// per lui; dal peggiore. Uno mai potenziato e ancora senza secondarie non è brutto: non c'è niente da giudicare.
pub fn spare<'a>(profile: &GameProfile, guides: &'a [RoleGuide], inventory: &'a Inventory) -> Vec<(&'a Gear, &'a RoleGuide, f64)> {
    let used: Vec<&RoleGuide> = inventory.roles.iter().filter_map(|r| guides.iter().find(|g| g.role == r.id)).collect();
    let best = |gear: &'a Gear| {
        let scored = used.iter().filter_map(|guide| Some((gear, *guide, score::gear(profile, guide, gear)?)));
        scored.reduce(|a, b| if b.2 > a.2 { b } else { a })
    };
    let mut out: Vec<_> = inventory.gear.iter().filter(|g| g.equipped_by.is_none() && !g.subs.is_empty()).filter_map(best).collect();
    out.sort_by(|a, b| a.2.total_cmp(&b.2));
    out
}
