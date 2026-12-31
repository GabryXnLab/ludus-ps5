//! Da dove cominciare: i pezzi peggiori fra tutti i personaggi, cioè dove cercarne di migliori.

use serde::Serialize;

use crate::model::{Gear, RoleGuide};
use crate::profile::GameProfile;
use crate::score::{self, WRONG_LEAD};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Weak {
    pub role: String,
    pub gear: String,
    pub slot: String,
    pub score: f64,
    pub sets: Vec<String>,
    pub mains: Vec<String>,
}

pub fn weakest(profile: &GameProfile, guides: &[RoleGuide], all: &[Gear]) -> Vec<Weak> {
    // Nel posto principale c'è un pezzo che la guida non nomina, e nessun altro indossato è quello giusto.
    let leads = |guide: &RoleGuide, g: &Gear| score::leads(profile, guide, g);
    let stopgap = |guide: &RoleGuide, g: &Gear| leads(guide, g) == Some(false) && !all.iter().any(|o| o.equipped_by == g.equipped_by && leads(guide, o) == Some(true));
    let mut out: Vec<Weak> = all
        .iter()
        .filter_map(|g| {
            let guide = guides.iter().find(|x| Some(&x.role) == g.equipped_by.as_ref())?;
            Some(Weak {
                role: guide.role.clone(),
                gear: g.id.clone(),
                slot: g.slot.clone(),
                score: score::gear(profile, guide, g)? * if stopgap(guide, g) { WRONG_LEAD } else { 1.0 },
                sets: guide.sets.clone(),
                mains: guide.mains.get(&g.slot).cloned().unwrap_or_default(),
            })
        })
        .collect();
    out.sort_by(|a, b| a.score.total_cmp(&b.score));
    out
}
