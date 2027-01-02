//! «Da farmare»: i pezzi che la guida vuole e nessuno possiede, da capo a ogni lettura e a ogni scelta. La finestra li mostra e basta.

use ludus_gear::need::{Need, Play};
use ludus_gear::queue::Queue;
use ludus_gear::wanted::NeedKey;
use ludus_tour::place_line;

use crate::state::Game;

#[derive(Clone, Debug, PartialEq)]
pub struct NeedRow {
    pub key: NeedKey,
    /// Il posto nella lista; assente = messa da parte.
    pub rank: Option<u32>,
    /// Ludus può cercarlo da solo.
    pub auto: bool,
    pub role: String,
    pub role_name: String,
    /// «1 × Specie», o di che specie basta che sia.
    pub what: String,
    pub slot: String,
    pub sets: Vec<String>,
    pub mains: Vec<String>,
    pub because: String,
    /// La guida che lo chiede.
    pub source: String,
    /// Vuoto = luogo non noto.
    pub places: Vec<NeedPlace>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NeedPlace {
    pub text: String,
    pub verified: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NeedView {
    pub rows: Vec<NeedRow>,
    /// Messe da parte dall'utente.
    pub aside: Vec<NeedRow>,
    /// Di chi non si può dire, e perché: non vuol dire che non gli manchi niente.
    pub unsure: Vec<(String, String)>,
    /// I dati non si leggono, o non si è ancora letto niente.
    pub error: Option<String>,
}

impl Game {
    /// I pezzi che mancano, nell'ordine in cui cercarli, e quelli messi da parte; `Err` = non si può dire di nessuno. È la parte veloce: chi
    /// ha finito i tentativi lo aggiunge [`crate::wanted`].
    pub(crate) fn queue(&self) -> Result<(Queue, Vec<Need>), String> {
        let (Some(catalog), Some(inventory)) = (self.data.catalog.ready(), self.data.inventory.ready()) else { return Err("serve prima il catalogo e una lettura dei pezzi".into()) };
        let none = Default::default();
        let choices = self.data.book.ready().map_or(&none, |b| &b.now);
        let mut queue = self.data.hunt.as_ref()?.search(&self.data.profile, catalog, inventory).queue(&choices.role_order);
        let aside = queue.without(&choices.set_aside);
        Ok((queue, aside))
    }

    pub(crate) fn need_view(&self, queue: Result<(Queue, Vec<Need>), String>) -> NeedView {
        match queue {
            Err(why) => NeedView { error: Some(why), ..Default::default() },
            Ok((queue, aside)) => NeedView {
                rows: queue.rows.into_iter().map(|n| self.need_row(n)).collect(),
                aside: aside.into_iter().map(|n| self.need_row(n)).collect(),
                unsure: queue.unsure.into_iter().map(|(id, why)| (self.role_name(&id), why)).collect(),
                error: None,
            },
        }
    }

    fn need_row(&self, n: Need) -> NeedRow {
        let species = if n.names.is_empty() { "una specie qualsiasi".into() } else { n.names.join(" o ") };
        NeedRow {
            key: n.key(),
            rank: n.rank,
            auto: n.places.iter().any(|p| p.play == Play::Auto),
            role_name: self.role_name(&n.role),
            what: format!("{} × {species}", n.count),
            slot: self.label(&n.slot),
            mains: n.mains.iter().map(|m| self.stat_name(m)).collect(),
            places: n.places.iter().map(|p| NeedPlace { text: place_line(p), verified: p.verified }).collect(),
            role: n.role,
            sets: n.sets,
            because: n.because,
            source: n.source,
        }
    }
}
