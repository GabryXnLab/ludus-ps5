//! Il catalogo di un gioco: chi esiste, quanto costa crescere, cosa consiglia la guida. Lo genera l'importatore
//! del gioco fuori da git; il nucleo lo legge soltanto.

use std::collections::{BTreeMap, BTreeSet};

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
    /// Nome del pezzo → il suo slot, dove il nome basta a dirlo. Facoltativo.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub gear_slots: BTreeMap<String, String>,
    /// Un altro nome che il gioco dà a un personaggio (quello per intero) → il suo id. Facoltativo.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub aliases: BTreeMap<String, String>,
    /// Facoltative: un catalogo senza si carica lo stesso.
    #[serde(default)]
    pub icons: Icons,
    /// Ciò che serve a calcolare le statistiche finali. Assente nei cataloghi generati prima.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bases: Option<crate::goal::Bases>,
    /// Chi impugna cosa. Facoltativo: senza, di ogni arma non si sa a chi va bene.
    #[serde(default)]
    pub arms: Arms,
    /// Facoltativo: senza, nessun piano di farm.
    #[serde(default)]
    pub farm: crate::farm::FarmData,
}

impl Catalog {
    /// Gli slot in cui un set ha pezzi; `None` se di un suo pezzo il catalogo non dice lo slot, o se non ne conosce nessuno.
    pub fn set_slots(&self, set: &str) -> Option<BTreeSet<&str>> {
        let own = self.gear_sets.iter().filter(|(_, sets)| sets.iter().any(|s| s == set));
        let slots: BTreeSet<&str> = own.map(|(name, _)| self.gear_slots.get(name).map(String::as_str)).collect::<Option<_>>()?;
        (!slots.is_empty()).then_some(slots)
    }
}

/// Percorsi delle icone, relativi alla cartella del catalogo. Chi manca ha un segnaposto.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Icons {
    /// Per id del personaggio.
    pub roles: BTreeMap<String, String>,
    /// I volti coi costumi, per «personaggio/costume»: a schermo il ritratto cambia col costume.
    pub role_looks: BTreeMap<String, String>,
    pub role_elements: BTreeMap<String, String>,
    pub weapons: BTreeMap<String, String>,
    /// Per nome del pezzo e del set.
    pub gear: BTreeMap<String, String>,
    pub sets: BTreeMap<String, String>,
    /// Per id di statistica del profilo (gli elementi).
    pub stats: BTreeMap<String, String>,
    pub resources: BTreeMap<String, String>,
}

/// Il tipo di arma, per id: un personaggio impugna solo quelle del suo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Arms {
    pub roles: BTreeMap<String, String>,
    pub weapons: BTreeMap<String, String>,
}

impl Arms {
    /// `None` = del personaggio o dell'arma non si sa il tipo.
    pub fn fits(&self, role: &str, weapon: &str) -> Option<bool> {
        Some(self.roles.get(role)? == self.weapons.get(weapon)?)
    }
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
