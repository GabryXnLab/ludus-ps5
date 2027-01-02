//! Tutto ciò che si dice di «Da farmare» in una volta: le righe in ordine, i tentativi di ognuno e quale set farmare. Lo usano la riga di
//! comando e la finestra, che così danno lo stesso consiglio (`handoff/obiettivi/README.md`, §«Da farmare»).

use serde::{Deserialize, Serialize};

use crate::counsel::{counsel, Tip};
use crate::need::{Need, Reason, Search};
use crate::queue::Queue;
use crate::report::{Data, Means};
use crate::teams::Team;
use crate::tries::Tries;

/// Quale riga è, da una lettura all'altra. Il numero di pezzi e le specie cambiano appena se ne trova uno: la riga resta quella.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NeedKey {
    pub role: String,
    pub slot: String,
    pub sets: Vec<String>,
    /// Il pezzo principale della guida, e non un altro dello stesso posto.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lead: bool,
    pub reason: Reason,
}

impl Need {
    pub fn key(&self) -> NeedKey {
        NeedKey { role: self.role.clone(), slot: self.slot.clone(), sets: self.sets.clone(), lead: self.lead, reason: self.reason }
    }
}

impl Queue {
    /// Toglie le righe messe da parte dall'utente e le rende; le altre si rinumerano.
    pub fn without(&mut self, aside: &[NeedKey]) -> Vec<Need> {
        let (out, kept): (Vec<Need>, Vec<Need>) = std::mem::take(&mut self.rows).into_iter().partition(|r| aside.contains(&r.key()));
        self.rows = kept.into_iter().zip(1..).map(|(row, n)| Need { rank: Some(n), ..row }).collect();
        out.into_iter().map(|row| Need { rank: None, ..row }).collect()
    }
}

/// Cosa cercare, a che punto sono i tentativi di chi non ha i suoi obiettivi, e quale set farmare.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub queue: Queue,
    pub tries: Vec<(String, Tries)>,
    pub tips: Vec<Tip>,
    /// Le righe che l'utente ha messo da parte: non contano nel consiglio.
    pub aside: Vec<Need>,
}

impl Search<'_> {
    /// Costa secondi: simula i potenziamenti di ogni personaggio. `teams`: quelli dopo le scelte dell'utente.
    pub fn wanted(&self, data: &Data, means: &Means, teams: &[Team]) -> Wanted {
        let order = &data.choices.role_order;
        let tries: Vec<(String, Tries)> = self.inventory.roles.iter().filter_map(|r| Some((r.id.clone(), self.tries(data, &r.id, means)?))).collect();
        let fresh = tries.iter().filter_map(|(_, t)| if let Tries::Nothing { rows, .. } = t { Some(rows.clone()) } else { None }).flatten().collect();
        let mut queue = self.queue_with(order, fresh);
        let aside = queue.without(&data.choices.set_aside);
        let tips = counsel(self, &queue.rows, teams, order);
        Wanted { queue, tries, tips, aside }
    }
}
