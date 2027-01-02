//! Il piano di farm: dove andare, per chi e con quale squadra. La finestra lo mostra, non lo esegue.

use ludus_gear::counsel::Tip;
use ludus_gear::farm::plans_for;

use crate::state::Game;

#[derive(Clone, Debug, PartialEq)]
pub struct FarmRow {
    pub id: String,
    pub name: String,
    pub energy: u32,
    pub sets: Vec<String>,
    /// Rispetto al dominio più utile, 0-1.
    pub share: f32,
    /// (id, nome) di chi ne ha bisogno, da chi pesa di più.
    pub roles: Vec<(String, String)>,
    /// La squadra nell'ordine dei posti, o perché non c'è.
    pub squad: Result<Vec<(String, String)>, String>,
    /// Quello da fare ([`ludus_gear::queue::next`]). Uno al massimo, non sempre il primo.
    pub next: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FarmView {
    /// Il profilo del gioco non dice come si compone una squadra, o il catalogo non ha domini.
    Unknown,
    /// Nessun dominio serve a qualcuno.
    Nothing,
    Rows(Vec<FarmRow>),
}

impl Game {
    /// `tips` assente = il consiglio non c'è ancora, e nessun dominio è quello da fare.
    pub(crate) fn farm_view(&self, tips: Option<&[Tip]>) -> FarmView {
        let (Some(catalog), Some(inventory)) = (self.data.catalog.ready(), self.data.inventory.ready()) else { return FarmView::Unknown };
        if self.data.profile.squad.is_none() || catalog.farm.domains.is_empty() {
            return FarmView::Unknown;
        }
        let plans = plans_for(&self.data.profile, catalog, inventory, &self.proposals);
        let most = plans.iter().map(|p| p.value).fold(0.0, f64::max);
        let next = tips.and_then(|t| ludus_gear::queue::next(&plans, t));
        let named = |ids: Vec<String>| ids.into_iter().map(|id| (self.role_name(&id), id)).map(|(name, id)| (id, name)).collect::<Vec<_>>();
        let rows: Vec<FarmRow> = plans
            .into_iter()
            .enumerate()
            .map(|(n, p)| FarmRow {
                sets: catalog.farm.domains.iter().find(|d| d.id == p.domain).map(|d| d.sets.clone()).unwrap_or_default(),
                id: p.domain,
                name: p.name,
                energy: p.energy,
                share: (p.value / most) as f32,
                roles: named(p.roles),
                squad: p.squad.map(named),
                next: Some(n) == next,
            })
            .collect();
        if rows.is_empty() { FarmView::Nothing } else { FarmView::Rows(rows) }
    }
}
