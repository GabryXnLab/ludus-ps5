//! L'ordine di «Da farmare»: un posto solo per riga, su tutti i personaggi insieme, e il luogo da cui cominciare. Senza punti inventati
//! (`handoff/obiettivi/README.md`, §«Da farmare»).

use crate::counsel::Tip;
use crate::farm::{self, growth};
use crate::need::{Need, Place, PlaceKind, Play, Search};
use crate::yields::cheapest_first;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Queue {
    /// Con [`Need::rank`], la prima da cercare per prima.
    pub rows: Vec<Need>,
    /// Personaggio → perché non si può dire cosa gli manca. Non vuol dire che non gli manchi niente.
    pub unsure: Vec<(String, String)>,
}

impl Search<'_> {
    /// Cosa manca a tutti i personaggi letti. `order`: quelli ordinati dall'utente; gli altri sono alla pari, dopo.
    pub fn queue(&self, order: &[String]) -> Queue {
        self.queue_with(order, Vec::new())
    }

    /// Lo stesso, con in più le righe di chi non ha altro da provare ([`crate::tries`]). Un posto già fra i pezzi che mancano resta lì.
    pub fn queue_with(&self, order: &[String], exhausted: Vec<Need>) -> Queue {
        let mut out = Queue::default();
        let mut keyed = Vec::new();
        for role in &self.inventory.roles {
            let rows = match self.needs(&role.id) {
                Ok(rows) => rows,
                Err(why) => {
                    out.unsure.push((role.id.clone(), why));
                    continue;
                }
            };
            let completes = rows.iter().map(|r| r.count).sum::<usize>() == 1;
            let grown = growth(self.profile, self.catalog, role);
            keyed.extend(rows.into_iter().map(|r| (completes, grown, r)));
        }
        for row in exhausted {
            let Some(role) = self.inventory.roles.iter().find(|r| r.id == row.role) else { continue };
            if !keyed.iter().any(|(.., r)| r.role == row.role && r.slot == row.slot) {
                keyed.push((false, growth(self.profile, self.catalog, role), row));
            }
        }
        for (.., row) in &mut keyed {
            let found: Vec<_> = row.places.iter().map(|p| self.yields(row, &p.id)).collect();
            row.places.iter_mut().zip(found).for_each(|(p, y)| p.yields = y);
        }
        let slot = |id: &str| self.profile.slots.iter().position(|s| s.id == id);
        let key = |completes: &bool, n: &Need| (place_of(order, &n.role), n.reason, !completes);
        keyed.sort_by(|(one, grown, a), (other, more, b)| {
            let tie = |n: &Need| (n.role.clone(), slot(&n.slot));
            key(one, a).cmp(&key(other, b)).then(more.total_cmp(grown)).then_with(|| tie(a).cmp(&tie(b)))
        });
        cheapest_first(&mut keyed, |(one, grown, a), (other, more, b)| key(one, a) == key(other, b) && grown == more, |(.., row)| row.energy());
        out.rows = keyed.into_iter().zip(1..).map(|((_, _, row), n)| Need { rank: Some(n), ..row }).collect();
        out
    }

    /// Dove esce un pezzo: i luoghi scritti per nome, poi i domini del catalogo coi suoi set e il suo posto.
    pub(crate) fn places(&self, slot: &str, names: &[String], sets: &[String]) -> Vec<Place> {
        let mut out: Vec<Place> = names.iter().filter_map(|n| self.places.get(n)).flatten().cloned().collect();
        for d in &self.catalog.farm.domains {
            if d.slots.iter().any(|s| s == slot) && d.sets.iter().any(|s| sets.contains(s)) && !out.iter().any(|p| p.id == d.id) {
                let play = if self.fights { Play::Auto } else { Play::Owner };
                out.push(Place { kind: PlaceKind::Domain, id: d.id.clone(), name: d.name.clone(), energy: Some(d.energy), play, yields: None, source: format!("dati del gioco {}", self.catalog.version), verified: false });
            }
        }
        out
    }
}

/// Chi l'utente non ha ordinato viene dopo, alla pari.
pub(crate) fn place_of(order: &[String], role: &str) -> usize {
    order.iter().position(|r| r == role).unwrap_or(order.len())
}

/// Il dominio da fare fra `plans`: il primo del consiglio ([`crate::counsel`]) dove Ludus combatte da solo e che ha una squadra. Se il
/// consiglio non ne ha, il primo con una squadra.
pub fn next(plans: &[farm::Plan], tips: &[Tip]) -> Option<usize> {
    let auto = tips.iter().filter_map(|t| t.place.as_ref()).filter(|p| p.play == Play::Auto);
    let wanted = auto.into_iter().find_map(|place| plans.iter().position(|p| p.domain == place.id && p.squad.is_ok()));
    wanted.or_else(|| plans.iter().position(|p| p.squad.is_ok()))
}
