//! Il catalogo di un gioco: chi esiste, quanto costa crescere, cosa consiglia la guida. Lo genera l'importatore
//! del gioco fuori da git; il nucleo lo legge soltanto.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::cost::{add, between, Cost, Source, Step};
use crate::model::{Role, RoleGuide};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub game: String,
    /// Versione dei dati: se è più vecchia di quella installata, i personaggi nuovi mancano.
    pub version: String,
    pub roles: Vec<CatalogRole>,
    pub weapons: Vec<CatalogRole>,
    pub guides: Vec<RoleGuide>,
    /// Nome a schermo di ogni risorsa.
    pub resources: BTreeMap<String, String>,
    pub sources: BTreeMap<String, Source>,
    /// Nome del pezzo → set in cui può uscire.
    pub gear_sets: BTreeMap<String, Vec<String>>,
}

/// Un personaggio o un'arma: ogni percorso è una lista di passi con il loro costo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogRole {
    pub id: String,
    pub name: String,
    pub tracks: BTreeMap<String, Vec<Step>>,
}

impl CatalogRole {
    pub fn max(&self) -> BTreeMap<String, u32> {
        self.tracks.iter().filter_map(|(k, s)| Some((k.clone(), s.last()?.to))).collect()
    }

    /// Ciò che manca per portare i percorsi letti a `target` (assente = al massimo), e i percorsi non letti: di
    /// quelli il costo non è zero, è sconosciuto.
    pub fn missing(&self, role: &Role, target: &BTreeMap<String, u32>) -> (Cost, Vec<String>) {
        let (mut cost, mut unread) = (Cost::new(), Vec::new());
        for (track, steps) in &self.tracks {
            match role.tracks.get(track) {
                Some(now) => add(&mut cost, &between(steps, *now, target.get(track).copied().unwrap_or(u32::MAX))),
                None => unread.push(track.clone()),
            }
        }
        (cost, unread)
    }
}
