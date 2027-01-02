//! Il verdetto sui pezzi liberi da ciò che è già in memoria, col motivo di ognuno e il conto di quante etichette verrebbero. Non tocca il gioco.

use std::collections::BTreeMap;

use ludus_gear::labels::{Doubt, Label, Use};
use ludus_gear::luck::Fortune;
use ludus_gear::Gear;

use crate::Files;

pub struct Row {
    pub gear: Gear,
    /// Cosa farebbe oggi chi mette le etichette: resta fermo dove il blocco non è letto o lo scarto non è provato.
    pub label: Label,
    /// Cosa si pensa del pezzo, comunque stiano le cose nel gioco.
    pub usage: Use,
    /// Nomi di chi lo vuole.
    pub roles: Vec<String>,
    /// Chi ne trarrebbe di più e quanto promette per lui, 0-100 ([`Fortune::prospect`]). `None` = non lo vuole nessuno, o non si può misurare.
    pub best: Option<(String, f64)>,
    /// L'ha imposto l'utente: non è mai debole.
    pub pinned: bool,
    pub why: String,
}

impl Files {
    pub fn classify(&self) -> Result<Vec<Row>, String> {
        let (profile, inventory, wanted, guides) = self.wanted()?;
        let name = self.namer(&inventory)?;
        let mut fortune = Fortune::new(&profile);
        let names = |ids: &[String]| ids.iter().map(&name).collect::<Vec<_>>().join(", ");
        let free = inventory.gear.iter().filter(|g| g.equipped_by.is_none());
        Ok(free
            .map(|gear| {
                let usage = wanted.judge(gear);
                let ids: Vec<&String> = wanted.roles(gear).collect();
                let own = guides.iter().filter(|g| ids.contains(&&g.role) && g.sets.contains(&gear.set));
                let hopes = own.filter_map(|g| Some((&g.role, fortune.prospect(g, gear).ok()?)));
                let best = hopes.max_by(|a, b| a.1.total_cmp(&b.1)).map(|(role, hope)| (name(role), hope));
                let why = match &usage {
                    Use::Wanted => String::new(),
                    Use::Useless if wanted.of_set(&gear.set).next().is_none() => "nessuna guida usa questo set".into(),
                    Use::Useless => "chi usa il set non vuole questa principale".into(),
                    Use::Unsure(Doubt::Roles) => "manca un personaggio o la sua guida".into(),
                    Use::Unsure(Doubt::Sets(ids)) => format!("le fonti non concordano sul set per {}", names(ids)),
                    Use::Unsure(Doubt::Slot) => "una guida usa il set e tace su questo posto".into(),
                    Use::Unsure(Doubt::Floor) => "la principale serve a una soglia che una guida non dà".into(),
                    Use::Unsure(Doubt::Lead(ids)) => format!("non si sa quale pezzo principale serve a {}", names(ids)),
                    Use::Unsure(Doubt::Imposed(ids)) => format!("può essere il pezzo scelto a mano per {}, che non si trova più", names(ids)),
                    Use::Unsure(Doubt::Main(ids)) => format!("la guida non la nomina, ma potrebbe servire a {}", names(ids)),
                };
                Row { pinned: wanted.pinned(gear), label: wanted.fresh(&profile, gear), usage, roles: ids.into_iter().map(&name).collect(), best, why, gear: gear.clone() }
            })
            .collect())
    }
}

/// Quanti pezzi si bloccherebbero e quanti andrebbero a scarto, se un pezzo voluto che promette meno di `least` non valesse il posto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub lock: usize,
    pub discard: usize,
    pub unsure: usize,
    /// Di `lock` e `discard`, quelli già così nel gioco e quelli di cui l'etichetta di oggi non è letta.
    pub already: usize,
    pub unread: usize,
    /// Già potenziati e da scartare: non si etichettano da soli, si guardano.
    pub grown: usize,
}

pub fn count(rows: &[Row], least: f64) -> Tally {
    let mut out = Tally::default();
    for row in rows {
        // Ciò che non si può misurare non è debole.
        let weak = !row.pinned && row.best.as_ref().is_some_and(|b| b.1 < least);
        let (gear, lock) = (&row.gear, row.usage == Use::Wanted && !weak);
        match &row.usage {
            Use::Unsure(_) => {
                out.unsure += 1;
                continue;
            }
            _ if lock => out.lock += 1,
            _ if gear.level > 0 => {
                out.grown += 1;
                continue;
            }
            _ => out.discard += 1,
        }
        match (gear.locked, gear.discarded) {
            (Some(locked), Some(discarded)) => out.already += usize::from(if lock { locked } else { discarded }),
            _ => out.unread += 1,
        }
    }
    out
}

/// Motivo → pezzi, per ciò che nessuno vuole con certezza.
pub fn reasons(rows: &[Row]) -> BTreeMap<&str, usize> {
    let mut out = BTreeMap::new();
    for row in rows.iter().filter(|r| r.usage != Use::Wanted) {
        *out.entry(row.why.as_str()).or_default() += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La soglia scarta i pezzi deboli, non quelli scelti a mano.
    #[test]
    fn a_piece_chosen_by_hand_is_never_weak() {
        let text = r#"{"id":"1","name":"N","set":"S","slot":"feet","rarity":5,"level":0,"main":"spd","subs":[],"locked":false,"discarded":false}"#;
        let gear: Gear = serde_json::from_str(text).unwrap();
        let row = |pinned| Row { gear: gear.clone(), label: Label::Lock, usage: Use::Wanted, roles: vec![], best: Some(("A".into(), 10.0)), pinned, why: String::new() };
        assert_eq!(count(&[row(false)], 50.0), Tally { discard: 1, ..Default::default() });
        assert_eq!(count(&[row(true)], 50.0), Tally { lock: 1, ..Default::default() });
    }
}
