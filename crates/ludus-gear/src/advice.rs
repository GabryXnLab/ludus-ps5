//! Da dove cominciare: i pezzi peggiori fra tutti i personaggi, cioè dove cercarne di migliori.

use serde::Serialize;

use crate::model::{Gear, RoleGuide};
use crate::profile::GameProfile;
use crate::score;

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
    let mut out: Vec<Weak> = all
        .iter()
        .filter_map(|g| {
            let guide = guides.iter().find(|x| Some(&x.role) == g.equipped_by.as_ref())?;
            Some(Weak {
                role: guide.role.clone(),
                gear: g.id.clone(),
                slot: g.slot.clone(),
                score: score::gear(profile, guide, g)?,
                sets: guide.sets.clone(),
                mains: guide.mains.get(&g.slot).cloned().unwrap_or_default(),
            })
        })
        .collect();
    out.sort_by(|a, b| a.score.total_cmp(&b.score));
    out
}
