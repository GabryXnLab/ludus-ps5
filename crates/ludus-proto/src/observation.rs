//! Osservazione compatta per l'agente (`proto/schemas/observation.schema.json`, ARCHITETTURA §8.3).

use serde::{Deserialize, Serialize};

use crate::Event;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub t: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub delta: bool,
    /// `None` = schermata sconosciuta. Lo schema vuole il campo sempre presente: con
    /// `deserialize_with` serde smette di trattare l'assenza come `None`.
    #[serde(deserialize_with = "Option::deserialize")]
    pub scr: Option<ScreenId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub el: Vec<Element>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ev: Vec<Event>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<LastAction>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub conf_low: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenId {
    pub id: String,
    pub conf: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Element {
    pub n: u32,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// x, y, larghezza, altezza in pixel del frame 1280×720.
    #[serde(default, rename = "box", skip_serializing_if = "Option::is_none")]
    pub bbox: Option<[u32; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Tile,
    Button,
    Tab,
    Item,
    Field,
    Label,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LastAction {
    pub act: String,
    pub result: ActResult,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActResult {
    Ok,
    Fail,
    Cancelled,
    Preempted,
    Running,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_examples_round_trip() {
        let text = include_str!("../../../proto/examples/valid/observation.jsonl");
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let original: serde_json::Value = serde_json::from_str(line).unwrap();
            let obs: Observation =
                serde_json::from_str(line).unwrap_or_else(|e| panic!("{line}: {e}"));
            assert_eq!(serde_json::to_value(&obs).unwrap(), original, "{line}");
        }
    }

    #[test]
    fn invalid_examples_are_rejected() {
        let text = include_str!("../../../proto/examples/invalid/observation.jsonl");
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let case: serde_json::Value = serde_json::from_str(line).unwrap();
            let doc = case["doc"].clone();
            assert!(serde_json::from_value::<Observation>(doc).is_err(), "{line}");
        }
    }

    #[test]
    fn unknown_screen_serializes_as_null() {
        let obs = Observation {
            t: 1.0,
            delta: false,
            scr: None,
            focus: None,
            el: vec![],
            ev: vec![],
            last: None,
            conf_low: false,
        };
        assert_eq!(crate::to_line(&obs), r#"{"t":1.0,"scr":null}"#);
    }
}
