//! Da dove parte chi giudica gli obiettivi, oltre a catalogo, pezzi e scelte: i file che il rapporto, `--obiettivo` e la finestra
//! leggono allo stesso modo.

use std::collections::BTreeMap;

use ludus_gear::derive::Threshold;
use ludus_gear::report::Data;
use ludus_gear::swaps::{Aim, Seen};
use ludus_gear::{store, Catalog, Choices, GameProfile, Inventory};

use crate::report::{Told, DRAWS, MIN_GAIN};
use crate::Files;

#[derive(Clone, Debug, Default)]
pub struct Ground {
    /// Gli obiettivi di partenza scritti. Chi non c'è parte dalla guida.
    pub start: BTreeMap<String, Aim>,
    pub thresholds: Vec<Threshold>,
    /// I totali letti nel gioco.
    pub seen: BTreeMap<String, Seen>,
}

impl Files {
    /// Un file che manca è vuoto, uno illeggibile è un errore.
    pub fn ground(&self) -> Result<Ground, String> {
        Ok(Ground {
            start: self.start_aims()?,
            thresholds: store::read::<Told>(&self.games.join("thresholds.json"))?.unwrap_or_default().thresholds,
            seen: store::read(&self.data.join("totals.json"))?.unwrap_or_default(),
        })
    }
}

impl Ground {
    pub fn data<'a>(&'a self, profile: &'a GameProfile, catalog: &'a Catalog, inventory: &'a Inventory, choices: &'a Choices) -> Data<'a> {
        Data { profile, catalog, inventory, thresholds: &self.thresholds, start: &self.start, choices, seen: &self.seen, drops: None, first: &[], min_gain: choices.min_gain.unwrap_or(MIN_GAIN), draws: DRAWS }
    }
}
