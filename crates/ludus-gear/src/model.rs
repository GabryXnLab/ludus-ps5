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

/// Un'arma posseduta. `None` = non letto.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weapon {
    pub id: String,
    /// Id nel catalogo.
    pub weapon: String,
    pub name: String,
    pub rarity: Option<u8>,
    pub level: Option<u32>,
    /// Copie fuse insieme (sovrapposizione, sintonia): 1 = una sola.
    pub rank: Option<u32>,
    pub locked: Option<bool>,
    /// C'è scritto che qualcuno la impugna; chi, lo dice `Role::weapon`.
    pub worn: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub roles: Vec<Role>,
    /// `roles` sono tutti i personaggi posseduti: lo dice solo un giro finito senza nomi sconosciuti.
    #[serde(default)]
    pub roles_complete: bool,
    pub gear: Vec<Gear>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weapons: Vec<Weapon>,
    pub resources: BTreeMap<String, u64>,
}

/// Cosa vuole un personaggio, da una guida o dai dati del gioco (`source` lo dice).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoleGuide {
    pub role: String,
    /// Le modalità dello stesso personaggio hanno una guida ciascuna, quella in uso per prima ([`crate::choices`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mode: String,
    pub source: String,
    pub sets: Vec<String>,
    /// Quanti pezzi al massimo servono di un set («4» o «2» di «4+2»). Un set assente non ha limite.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pieces: BTreeMap<String, usize>,
    /// Statistiche principali buone per slot, la migliore per prima.
    pub mains: BTreeMap<String, Vec<String>>,
    /// Quanto vale un tiro pieno di ogni secondaria (0-1). Assente = 0.
    pub weights: BTreeMap<String, f64>,
    /// Id nel catalogo delle armi adatte, la migliore per prima. Vuoto = la guida tace.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weapons: Vec<String>,
    /// Minimi delle statistiche finali.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub floors: BTreeMap<String, f64>,
    /// Lo slot del pezzo principale di questo personaggio, se non è quello solito del gioco ([`crate::GameProfile::lead`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lead_slot: String,
    /// Nomi dei pezzi adatti al posto principale, il consigliato per primo. Vuoto = la guida tace.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leads: Vec<String>,
    /// Da dove vengono `leads`, se non da `source`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub leads_source: String,
    /// La guida vuole più di un pezzo nello slot del principale: dal secondo in poi va bene un nome qualsiasi.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lead_doubled: bool,
    /// L'altra fonte vuole un set principale che questa non nomina: vale questa, finché l'utente non sceglie i set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dissent: Option<Dissent>,
    /// I pezzi che l'utente ha scelto a mano per lui ([`crate::pins`]). Una guida letta non ne ha.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gear: Vec<crate::pins::Pin>,
}

/// I set secondo un'altra fonte, dove le due non concordano su quello da più pezzi.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dissent {
    pub source: String,
    /// (set, pezzi), come li dà la fonte.
    pub sets: Vec<(String, usize)>,
    /// I set, dell'una e dell'altra, su cui non concordano: non se ne scarta niente.
    pub disputed: Vec<String>,
}

impl RoleGuide {
    /// Lo slot del pezzo principale. `None` = nel gioco non ce n'è uno.
    pub fn lead<'a>(&'a self, profile: &'a crate::GameProfile) -> Option<&'a str> {
        let usual = profile.lead.as_deref()?;
        Some(if self.lead_slot.is_empty() { usual } else { &self.lead_slot })
    }

    /// Le principali di uno slot che servono a raggiungere una soglia, anche se la guida non le nomina fra le migliori.
    pub fn floor_mains<'a>(&'a self, slot: &'a crate::profile::SlotDef) -> impl Iterator<Item = &'a String> {
        slot.mains.iter().filter(|m| self.floors.contains_key(*m))
    }

    pub fn weight(&self, stat: &str) -> f64 {
        self.weights.get(stat).copied().unwrap_or(0.0)
    }
}
