//! Ciò che si legge dal gioco e ciò che dice una guida. Gli id di statistiche e slot sono quelli del profilo.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sub {
    pub stat: String,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gear {
    pub id: String,
    pub name: String,
    pub set: String,
    pub slot: String,
    pub rarity: u8,
    pub level: u32,
    pub main: String,
    pub subs: Vec<Sub>,
    /// `None` = non letto: chi mette etichette o potenzia non lo tratta come «no».
    #[serde(default)]
    pub locked: Option<bool>,
    #[serde(default)]
    pub discarded: Option<bool>,
    /// `None` = libero, e lo si è visto: un pezzo di cui non si legge il proprietario non diventa un `Gear`.
    #[serde(default)]
    pub equipped_by: Option<String>,
    /// Quanti pezzi uguali il gioco mostra impilati in questa casella, questo compreso. `None` = non letto, che non è 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pile: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Role {
    pub id: String,
    pub name: String,
    /// Livello di ogni percorso di crescita (`level`, `weapon`, `skill.normal`…). Assente = non letto, che non è 0.
    pub tracks: BTreeMap<String, u32>,
    /// Id nel catalogo dell'arma impugnata; il suo livello è il percorso `weapon`. Assente = non letta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weapon: Option<String>,
    /// Posti occupati visti nel gioco, anche da pezzi non letti. Assente = non visto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filled: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub roles: Vec<Role>,
    /// `roles` sono tutti i personaggi posseduti: lo dice solo un giro finito senza nomi sconosciuti.
    #[serde(default)]
    pub roles_complete: bool,
    pub gear: Vec<Gear>,
    pub resources: BTreeMap<String, u64>,
}

/// Cosa vuole un personaggio, da una guida o dai dati del gioco (`source` lo dice).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoleGuide {
    pub role: String,
    pub source: String,
    pub sets: Vec<String>,
    /// Statistiche principali buone per slot, la migliore per prima.
    pub mains: BTreeMap<String, Vec<String>>,
    /// Quanto vale un tiro pieno di ogni secondaria (0-1). Assente = 0.
    pub weights: BTreeMap<String, f64>,
}

impl RoleGuide {
    pub fn weight(&self, stat: &str) -> f64 {
        self.weights.get(stat).copied().unwrap_or(0.0)
    }
}
