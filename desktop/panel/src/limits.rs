//! I limiti del potenziamento come si leggono e si cambiano: una riga per ogni risorsa che potenziare costa, anche quelle su cui
//! l'utente non ha ancora detto niente. Chi decide se spendere è [`ludus_gear::limits`].

use std::collections::BTreeSet;

use ludus_gear::cost::Cost;
use ludus_gear::limits::convert;
use ludus_gear::upgrade::Limits;
pub use ludus_gear::words::grouped;

use crate::data::full_piece;
use crate::state::Game;

/// Tre cose diverse: l'assenza di una risorsa dai limiti non è «senza limite», e ferma la spesa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    Max(u64),
    /// Scelto dall'utente.
    Unlimited,
    Undeclared,
}

impl Cap {
    /// Quello dell'ordine. Con un tetto e «senza limite» insieme vale il tetto, come in [`Limits::allows`].
    pub fn of(limits: &Limits, id: &str) -> Self {
        match limits.budget.get(id) {
            Some(max) => Self::Max(*max),
            None if limits.unlimited.contains(id) => Self::Unlimited,
            None => Self::Undeclared,
        }
    }

    /// Quello delle ultime 24 ore. Senza un numero segue l'ordine: una risorsa mai dichiarata resta ferma anche qui.
    pub fn of_day(limits: &Limits, id: &str) -> Self {
        match (limits.day.as_ref().and_then(|d| d.budget.get(id)), Self::of(limits, id)) {
            (Some(max), _) => Self::Max(*max),
            (None, Self::Undeclared) => Self::Undeclared,
            (None, _) => Self::Unlimited,
        }
    }

    pub fn max(self) -> Option<u64> {
        if let Self::Max(max) = self { Some(max) } else { None }
    }

    pub fn text(self) -> String {
        match self {
            Self::Max(max) => grouped(max),
            Self::Unlimited => "nessun limite".into(),
            Self::Undeclared => "non dichiarata: Ludus non la spende".into(),
        }
    }
}

/// Una risorsa da limitare.
#[derive(Clone, Debug, PartialEq)]
pub struct CapRow {
    pub id: String,
    pub name: String,
    pub cap: Cap,
    pub day: Cap,
    /// Fin dove arriva il cursore.
    pub top: u64,
}

impl CapRow {
    /// Il tetto da cui si parte quando non ce n'era uno: mai 0, che fermerebbe tutto senza dirlo.
    pub fn first(&self) -> u64 {
        first_cap(self.top, 0)
    }

    /// Lo stesso per le 24 ore: il doppio del tetto di una ricerca, se c'è.
    pub fn first_day(&self) -> u64 {
        let twice = self.cap.max().filter(|max| *max > 0).map(|max| max.saturating_mul(2).min(self.top.max(max)));
        twice.unwrap_or(self.top / 2).max(1)
    }
}

/// Un quarto del cursore, cioè cinque pezzi interi, o `need` se serve di più.
pub fn first_cap(top: u64, need: u64) -> u64 {
    (top / 4).max(need).max(1)
}

/// `None` = nessun limite, scritto come scelta.
pub fn set_cap(limits: &mut Limits, id: &str, cap: Option<u64>) {
    match cap {
        Some(max) => {
            limits.budget.insert(id.to_owned(), max);
            limits.unlimited.remove(id);
        }
        None => {
            limits.budget.remove(id);
            limits.unlimited.insert(id.to_owned());
        }
    }
}

/// Torna a una risorsa di cui non si è detto niente, che non si spende. Un tetto al giorno resta scritto.
pub fn undeclare(limits: &mut Limits, id: &str) {
    limits.budget.remove(id);
    limits.unlimited.remove(id);
}

/// `None` = nessun limite al giorno. Da solo un tetto al giorno non dichiara la risorsa: serve anche [`set_cap`].
pub fn set_day_cap(limits: &mut Limits, id: &str, cap: Option<u64>) {
    let mut day = limits.day.take().unwrap_or_default();
    match cap {
        Some(max) => drop(day.budget.insert(id.to_owned(), max)),
        None => drop(day.budget.remove(id)),
    }
    limits.day = Some(day).filter(|d| *d != Default::default());
}

pub fn set_day_levelings(limits: &mut Limits, levelings: Option<f64>) {
    let day = ludus_gear::limits::Day { levelings, ..limits.day.take().unwrap_or_default() };
    limits.day = Some(day).filter(|d| *d != Default::default());
}

impl Game {
    /// Una riga per ogni risorsa che il costo di un pezzo nomina, di qualunque rarità, più quelle già scritte nei limiti.
    pub fn caps(&self) -> Vec<CapRow> {
        let (limits, piece) = (&self.limits, full_piece(&self.data.profile));
        let others: Vec<Cost> = self.data.profile.rarities.iter().map(|r| r.cost_from(0)).collect();
        let day = limits.day.iter().flat_map(|d| d.budget.keys());
        let ids: BTreeSet<&String> = others.iter().flat_map(Cost::keys).chain(limits.budget.keys()).chain(&limits.unlimited).chain(day).collect();
        let whole = |id: &String| piece.get(id).or(others.iter().filter_map(|c| c.get(id)).max()).copied().unwrap_or(0);
        let row = |id: &String| {
            let (cap, day) = (Cap::of(limits, id), Cap::of_day(limits, id));
            CapRow { id: id.clone(), name: self.resource_name(id), cap, day, top: (whole(id) * 20).max(cap.max().unwrap_or(0)).max(day.max().unwrap_or(0)) }
        };
        ids.into_iter().map(row).collect()
    }

    /// «3 livellamenti = circa 427.800 Esperienza Echo, …».
    pub fn levelings_note(&self, levelings: f64) -> String {
        let cost: Vec<String> = convert(&self.data.profile, levelings).iter().map(|(id, n)| format!("{} {}", grouped(*n), self.resource_name(id))).collect();
        let what = if levelings == 1.0 { "livellamento" } else { "livellamenti" };
        format!("{} {what} = circa {}", levelings.to_string().replace('.', ","), cost.join(", "))
    }
}
