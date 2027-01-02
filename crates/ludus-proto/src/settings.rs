//! Le impostazioni che ludusd custodisce. Nomi, spiegazioni e limiti stanno nel catalogo di `ludus-settings`; qui passano i valori.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Chi, oltre a ludusd, usa le impostazioni.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reader {
    Agent,
    Gateway,
}

/// Una voce imposta da una variabile d'ambiente, che vince sulla scelta del proprietario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub setting: String,
    pub var: String,
    pub value: Value,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub rows: Vec<SettingRow>,
    /// In vigore sempre: nessun comando le cambia.
    pub safeguards: Vec<Safeguard>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingRow {
    pub setting: String,
    /// La scelta del proprietario o il valore iniziale; con `held` non è quello in uso.
    pub value: Value,
    /// Il valore iniziale; assente = è `value`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<Value>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mine: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advice_was: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<Held>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Safeguard {
    pub name: String,
    pub value: String,
    pub why: String,
}
