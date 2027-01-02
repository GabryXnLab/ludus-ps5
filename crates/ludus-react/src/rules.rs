//! I dati di un gioco: fatti, tabelle, azioni e regole. Un nome sbagliato si rifiuta al carico.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::Value;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    /// Attesa dal primo segnale per gli altri segnali dello stesso attacco.
    pub wait_ms: u64,
    /// Dal primo segnale di un attacco, entro questo tempo i segnali sono ancora suoi.
    pub attack_gap_ms: u64,
    pub facts: BTreeMap<String, FactSpec>,
    #[serde(default)]
    pub lookups: BTreeMap<String, Lookup>,
    pub actions: BTreeMap<String, ActionSpec>,
    /// Azione prudente quando nessuna regola è certa.
    pub fallback: String,
    pub rules: Vec<ReactRule>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactSpec {
    /// Nasce con l'attacco (suono, lampo), non si tiene aggiornato prima.
    #[serde(default)]
    pub signal: bool,
    /// Una lettura più vecchia vale «non letto».
    #[serde(default)]
    pub max_age_ms: Option<u64>,
    /// Fonte o limite del dato, per chi legge.
    #[serde(default)]
    pub note: Option<String>,
}

/// Un fatto ricavato da un altro per tabella (es. da chi entra a come entra).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lookup {
    pub from: String,
    pub table: BTreeMap<String, Value>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionSpec {
    /// Obbligatorio e anche `null`: un tasto non ancora verificato si dichiara, non si dimentica.
    #[serde(deserialize_with = "Option::deserialize")]
    pub lan: Option<String>,
    #[serde(default)]
    pub cooldown_ms: u64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReactRule {
    pub id: String,
    pub when: Vec<Check>,
    /// `null` = non fare niente.
    #[serde(rename = "do", deserialize_with = "Option::deserialize")]
    pub action: Option<String>,
    pub why: String,
}

/// Vera se il fatto è uno di `is` e sta fra `min` e `max`; con `absent` è vera anche se è letto e non c'è.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub fact: String,
    #[serde(default)]
    pub is: Option<Vec<Value>>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub absent: bool,
}

impl Check {
    fn is_empty(&self) -> bool {
        self.is.is_none() && self.min.is_none() && self.max.is_none()
    }

    pub(crate) fn accepts(&self, v: &Value) -> bool {
        // solo `absent`: il fatto c'è, quindi no
        if self.is_empty() {
            return false;
        }
        let range = self.min.is_none() && self.max.is_none()
            || matches!(v, Value::Num(n) if self.min.is_none_or(|m| *n >= m) && self.max.is_none_or(|m| *n <= m));
        range && self.is.as_ref().is_none_or(|is| is.contains(v))
    }
}

impl Rules {
    pub fn parse(text: &str) -> Result<Rules, String> {
        let r: Rules = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if let Some(name) = r.lookups.keys().find(|n| r.facts.contains_key(*n)) {
            return Err(format!("«{name}» è sia un fatto sia una tabella"));
        }
        for (name, l) in &r.lookups {
            // solo da un fatto letto: una catena di tabelle potrebbe girare in tondo
            if !r.facts.contains_key(&l.from) {
                return Err(format!("tabella «{name}»: fatto «{}» non dichiarato", l.from));
            }
        }
        if !r.actions.contains_key(&r.fallback) {
            return Err(format!("fallback «{}» non è fra le azioni", r.fallback));
        }
        for (i, rule) in r.rules.iter().enumerate() {
            if r.rules[..i].iter().any(|o| o.id == rule.id) {
                return Err(format!("regola «{}» doppia", rule.id));
            }
            if let Some(a) = rule.action.as_ref().filter(|a| !r.actions.contains_key(*a)) {
                return Err(format!("regola «{}»: azione «{a}» non dichiarata", rule.id));
            }
            for c in &rule.when {
                if !r.facts.contains_key(&c.fact) && !r.lookups.contains_key(&c.fact) {
                    return Err(format!("regola «{}»: fatto «{}» non dichiarato", rule.id, c.fact));
                }
                if c.is_empty() && !c.absent {
                    return Err(format!("regola «{}»: «{}» senza condizione", rule.id, c.fact));
                }
            }
        }
        Ok(r)
    }
}
