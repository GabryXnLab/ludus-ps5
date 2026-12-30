//! Il profilo di un gioco: la sola parte specializzata.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::cost::{Cost, Source, Stamina, Step};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameProfile {
    pub id: String,
    pub name: String,
    pub stats: Vec<StatDef>,
    pub slots: Vec<SlotDef>,
    /// Quanti pezzi indossa un personaggio: i posti vuoti contano zero nel punteggio.
    pub pieces: usize,
    /// Somma massima dei `weight` dei pezzi indossati («COST n/12»). Assente = il gioco non ne ha una.
    #[serde(default)]
    pub weight_cap: Option<u32>,
    pub rarities: Vec<Rarity>,
    pub growth: Growth,
    /// Vero se una statistica secondaria non può ripetere la principale (relic di HSR); gli Echo possono.
    pub main_excludes_sub: bool,
    pub subs: Vec<SubDef>,
    pub labels: LabelRules,
    pub stamina: Stamina,
    #[serde(default)]
    pub sources: BTreeMap<String, Source>,
    /// Nomi da mostrare per slot e risorse del profilo.
    #[serde(default)]
    pub names: BTreeMap<String, String>,
    /// Valori non ancora letti in gioco: chi li usa li dichiara come stime.
    #[serde(default)]
    pub estimates: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatDef {
    pub id: String,
    /// Come il gioco la scrive a schermo, in ogni lingua che serve.
    pub names: Vec<String>,
    pub percent: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlotDef {
    pub id: String,
    pub mains: Vec<String>,
    /// Quanto conta verso `weight_cap`.
    #[serde(default)]
    pub weight: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rarity {
    pub id: u8,
    /// Quante ne può avere al massimo a livello 0 (4 per un relic che nasce con 3 o 4).
    pub initial_subs: usize,
    pub max_subs: usize,
    /// Un evento sulle secondarie per passo, con ciò che costa arrivarci dal passo prima.
    pub steps: Vec<Step>,
}

/// Cosa succede a una secondaria a ogni passo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Growth {
    /// Ne compare una nuova e non cambia più (Wuthering Waves).
    Reveal,
    /// Ne compare una nuova finché c'è posto, poi ne sale una a caso (Honkai: Star Rail, Zenless Zone Zero).
    RevealThenBoost,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubDef {
    pub stat: String,
    pub weight: f64,
    /// (valore, peso) di ogni tiro possibile.
    pub tiers: Vec<(f64, f64)>,
}

impl SubDef {
    pub fn max(&self) -> f64 {
        self.tiers.iter().fold(0.0, |m, t| m.max(t.0))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelRules {
    pub lock: bool,
    /// Vero solo se nel gioco «scarto» è un'etichetta che si toglie. Se distrugge il pezzo resta falso, e il
    /// software non lo propone mai.
    pub discard_is_label: bool,
    /// Quanti piani automatici ha il gioco (0 = nessuno).
    #[serde(default)]
    pub auto_plans: usize,
}

impl GameProfile {
    pub fn parse(json: &str) -> Result<Self, String> {
        let profile: Self = serde_json::from_str(json).map_err(|e| format!("profilo illeggibile: {e}"))?;
        let errors = profile.validate();
        if errors.is_empty() { Ok(profile) } else { Err(errors.join("\n")) }
    }

    /// Tutti gli errori insieme: chi scrive un profilo (un agente) li corregge in un giro solo.
    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        let mut stats = BTreeSet::new();
        for s in &self.stats {
            if !stats.insert(s.id.as_str()) {
                errors.push(format!("stats: «{}» ripetuta", s.id));
            }
            if s.names.is_empty() {
                errors.push(format!("stats: «{}» senza nomi a schermo", s.id));
            }
        }
        for slot in &self.slots {
            if slot.mains.is_empty() {
                errors.push(format!("slots: «{}» senza statistiche principali", slot.id));
            }
            for m in slot.mains.iter().filter(|m| !stats.contains(m.as_str())) {
                errors.push(format!("slots: «{}» usa la statistica ignota «{m}»", slot.id));
            }
        }
        for sub in &self.subs {
            if !stats.contains(sub.stat.as_str()) {
                errors.push(format!("subs: statistica ignota «{}»", sub.stat));
            }
            if sub.weight.is_nan() || sub.weight <= 0.0 || sub.tiers.is_empty() || sub.tiers.iter().any(|t| t.0 <= 0.0 || t.1 <= 0.0) {
                errors.push(format!("subs: «{}» vuole peso e tiri positivi", sub.stat));
            }
        }
        for r in &self.rarities {
            if r.initial_subs > r.max_subs || r.max_subs >= self.subs.len() {
                errors.push(format!("rarities: {} ha più secondarie di quante ne esistono", r.id));
            }
            if r.steps.windows(2).any(|w| w[0].to >= w[1].to) {
                errors.push(format!("rarities: {} ha passi non crescenti", r.id));
            }
            // Zero secondarie = pezzo che sale di livello e basta.
            if self.growth == Growth::Reveal && r.max_subs > 0 && r.initial_subs + r.steps.len() != r.max_subs {
                errors.push(format!("rarities: {} rivela un numero di secondarie diverso da max_subs", r.id));
            }
        }
        errors
    }

    /// Il nome da mostrare, o l'id se il profilo non lo dà.
    pub fn label<'a>(&'a self, id: &'a str) -> &'a str {
        self.names.get(id).map_or(id, String::as_str)
    }

    pub fn rarity(&self, id: u8) -> Option<&Rarity> {
        self.rarities.iter().find(|r| r.id == id)
    }

    pub fn sub(&self, stat: &str) -> Option<&SubDef> {
        self.subs.iter().find(|s| s.stat == stat)
    }

    /// La statistica scritta a schermo. Il segno «%» la distingue quando il nome è lo stesso (ATK e ATK%).
    pub fn stat_named(&self, text: &str, percent: bool) -> Option<&StatDef> {
        let key = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        let wanted = key(text);
        self.stats.iter().find(|s| s.percent == percent && s.names.iter().any(|n| key(n) == wanted))
    }
}

impl Rarity {
    pub fn max_level(&self) -> u32 {
        self.steps.last().map_or(0, |s| s.to)
    }

    pub fn next_step(&self, level: u32) -> Option<&Step> {
        self.steps.iter().find(|s| s.to > level)
    }

    pub fn cost_from(&self, level: u32) -> Cost {
        crate::cost::between(&self.steps, level, self.max_level())
    }
}
