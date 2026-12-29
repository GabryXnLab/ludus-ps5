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
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub discarded: bool,
    #[serde(default)]
    pub equipped_by: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Role {
    pub id: String,
    pub name: String,
    /// Livello di ogni percorso di crescita (`level`, `weapon`, `skill.normal`…). Assente = non letto, che non è 0.
    pub tracks: BTreeMap<String, u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub roles: Vec<Role>,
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
