//! Le squadre migliori coi personaggi che ci sono: chi ne fa parte, contro cosa vanno e chi hanno sostituito.

use std::collections::BTreeSet;

use ludus_gear::choices::{BASE, TeamStrength};
use ludus_gear::teams::{Member, Squad};

use crate::data::Loaded;
use crate::state::Game;

#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    /// La chiave della sua icona in `Icons::stats`.
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MemberRow {
    pub id: String,
    pub name: String,
    /// 0-100.
    pub strength: f64,
    /// L'attaccante principale: con [`TeamStrength::MainHalf`] conta metà.
    pub main: bool,
    /// Cosa fa in squadra, a parole.
    pub does: Vec<String>,
    /// Il nome della modalità, se non è la principale.
    pub mode: Option<String>,
    /// La modalità l'ha scelta l'utente, non la squadra.
    pub by_hand: bool,
    /// (id, nome) del consigliato che manca o che è più debole.
    pub instead_of: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SquadRow {
    /// Nell'ordine dei posti.
    pub members: Vec<MemberRow>,
    /// 0-100.
    pub strength: f64,
    pub hits: Vec<Element>,
    /// Fra `hits`, quelli che nessuna squadra più forte colpisce: il motivo per cui questa c'è.
    pub adds: Vec<Element>,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SquadsView {
    /// Il profilo del gioco non dice chi sa fare cosa.
    Unknown,
    /// Senza catalogo o senza personaggi letti non si può scegliere.
    Unread,
    NotImported,
    Unreadable(String),
    /// A ogni squadra consigliata manca qualcuno.
    Nothing,
    Rows {
        rows: Vec<SquadRow>,
        /// Gli elementi del gioco che nessuna squadra colpisce.
        uncovered: Vec<Element>,
    },
}

impl Game {
    /// Come si conta la forza delle squadre, con le scelte salvate.
    pub fn team_strength(&self) -> TeamStrength {
        self.data.book.ready().map(|b| b.now.team_strength).unwrap_or_default()
    }

    pub fn squads_view(&self) -> SquadsView {
        if self.data.profile.squad.is_none() {
            return SquadsView::Unknown;
        }
        let (Some(catalog), Some(_)) = (self.data.catalog.ready(), self.data.inventory.ready().filter(|i| !i.roles.is_empty())) else { return SquadsView::Unread };
        match &self.data.teams {
            Loaded::Missing => return SquadsView::NotImported,
            Loaded::Failed(error) => return SquadsView::Unreadable(error.clone()),
            Loaded::Ready(_) if self.squads.is_empty() => return SquadsView::Nothing,
            Loaded::Ready(_) => {}
        }
        let by_hand = self.data.book.ready().map(|b| b.now.by_hand()).unwrap_or_default();
        let mut covered = BTreeSet::new();
        let rows = self.squads.iter().map(|squad| self.squad_row(squad, &by_hand, &mut covered)).collect();
        let all: BTreeSet<&String> = catalog.farm.traits.values().map(|t| &t.element).collect();
        let uncovered = all.into_iter().filter(|e| !covered.contains(*e)).map(|e| self.element(e)).collect();
        SquadsView::Rows { rows, uncovered }
    }

    fn squad_row(&self, squad: &Squad, by_hand: &BTreeSet<String>, covered: &mut BTreeSet<String>) -> SquadRow {
        SquadRow {
            members: squad.members.iter().enumerate().map(|(n, m)| self.member_row(m, squad.main == Some(n), by_hand)).collect(),
            strength: squad.strength,
            hits: squad.hits.iter().map(|e| self.element(e)).collect(),
            adds: squad.hits.iter().filter(|e| covered.insert((*e).clone())).map(|e| self.element(e)).collect(),
            source: squad.source.clone(),
        }
    }

    fn member_row(&self, m: &Member, main: bool, by_hand: &BTreeSet<String>) -> MemberRow {
        MemberRow {
            id: m.role.clone(),
            name: self.role_name(&m.role),
            strength: m.strength,
            main,
            does: m.does.iter().map(|d| self.label(d)).collect(),
            mode: Some(self.mode_name(&m.role, &m.mode)).filter(|_| m.mode != BASE),
            by_hand: by_hand.contains(&m.role),
            instead_of: m.instead_of.as_ref().map(|id| (id.clone(), self.role_name(id))),
        }
    }

    fn mode_name(&self, role: &str, mode: &str) -> String {
        let modes = self.data.book.ready().map(|b| b.now.modes(role)).unwrap_or_default();
        modes.into_iter().find(|m| m.0 == mode).map(|m| m.1).filter(|n| !n.is_empty()).unwrap_or_else(|| mode.to_owned())
    }

    fn element(&self, id: &str) -> Element {
        Element { id: id.to_owned(), name: self.label(id) }
    }
}
