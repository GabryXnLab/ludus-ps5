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
    /// Lo slot del pezzo principale, quello che si usa in battaglia: conta quale pezzo è, non solo set e statistiche. Se ne
    /// può indossare più d'uno, ma il principale è uno solo. Una guida può dirne un altro. Assente = nel gioco i pezzi di uno slot sono tutti equivalenti.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
    /// Come comincia il nome di un pezzo che è un altro con un aspetto diverso: per chi gioca sono lo stesso.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub looks: Vec<String>,
    pub rarities: Vec<Rarity>,
    pub growth: Growth,
    /// Come si compone un equipaggiamento. Assente = nessuna proposta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builds: Option<crate::build::Builds>,
    /// Come si compone una squadra per il farm. Assente = nessun piano.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub squad: Option<crate::farm::SquadRules>,
    /// Vero se una statistica secondaria non può ripetere la principale (relic di HSR); gli Echo possono.
    pub main_excludes_sub: bool,
    /// Vero se il gioco taglia i decimali che non mostra (HSR: 34,56 è «34.5%») invece di arrotondarli.
    #[serde(default)]
    pub truncated: bool,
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
    /// Le scelte di calcolo dell'utente: non stanno nel file del gioco ([`crate::tuning::tuned`]).
    #[serde(skip)]
    pub tuning: crate::tuning::Tuning,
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
    /// Quante ne ha almeno. Assente = non si sa, e una secondaria persa non si nota.
    #[serde(default)]
    pub least_subs: Option<usize>,
    pub max_subs: usize,
    /// Un evento sulle secondarie per passo, con ciò che costa arrivarci dal passo prima.
    pub steps: Vec<Step>,
    /// La parte di ogni passo che si paga a parte, per scoprire la secondaria. Vuota = esce da sola salendo di livello.
    #[serde(default, skip_serializing_if = "Cost::is_empty")]
    pub reveal: Cost,
    /// Tiri di questa rarità, dove non sono quelli di `subs`.
    #[serde(default)]
    pub tiers: BTreeMap<String, Vec<(f64, f64)>>,
    /// Da dove vengono le probabilità delle secondarie di questa rarità (i pesi di `subs` e i tiri). Assente = non si sanno: di
    /// questi pezzi non si dice la fortuna.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub odds: Option<Odds>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Odds {
    /// Si legge nella finestra.
    pub source: String,
    /// Con che probabilità nasce con `initial_subs` secondarie invece che con `least_subs`. Serve solo se le due differiscono.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full_start: Option<f64>,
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
    /// Falso = Ludus non propone di bloccare i pezzi buoni.
    pub lock: bool,
    /// Vero solo se nel gioco «scarto» è un'etichetta che si toglie. Se distrugge il pezzo resta falso, e il
    /// software non lo propone mai.
    pub discard_is_label: bool,
    /// Quanti piani automatici ha il gioco (0 = nessuno).
    #[serde(default)]
    pub auto_plans: usize,
    /// Sotto questa rarità un pezzo è sempre uno scarto, anche bloccato o potenziato. Conta solo dove lo scarto è un'etichetta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discard_below: Option<u8>,
    /// Statistiche che servono fino a una soglia: se la guida di un personaggio non la dà, un pezzo con quella principale non si
    /// scarta, perché non si sa se gli serve.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thresholds: Vec<String>,
    /// Anche un pezzo già potenziato si blocca, se qualcuno lo vuole. Falso = i potenziati non si toccano.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lock_grown: bool,
    /// Una principale che la guida non nomina, ma che come secondaria pesa almeno tanto (0-1), non si scarta: le guide danno solo le
    /// prime scelte. Assente = ciò che la guida non nomina non serve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prized: Option<f64>,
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
        if let Some(lead) = self.lead.as_ref().filter(|l| self.slots.iter().all(|s| s.id != **l)) {
            errors.push(format!("lead: slot ignoto «{lead}»"));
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
            if r.least_subs.is_some_and(|l| l > r.initial_subs) || r.initial_subs > r.max_subs || r.max_subs >= self.subs.len() {
                errors.push(format!("rarities: {} ha più secondarie di quante ne esistono", r.id));
            }
            for (stat, _) in r.tiers.iter().filter(|(s, t)| self.sub(s).is_none() || t.is_empty() || t.iter().any(|t| t.0 <= 0.0)) {
                errors.push(format!("rarities: {} ha tiri non validi per «{stat}»", r.id));
            }
            errors.extend(r.odds.as_ref().and_then(|o| o.validate(r, self.growth)));
            if r.steps.windows(2).any(|w| w[0].to >= w[1].to) {
                errors.push(format!("rarities: {} ha passi non crescenti", r.id));
            }
            if r.steps.iter().any(|s| r.reveal.iter().any(|(k, v)| s.cost.get(k).is_none_or(|all| all < v))) {
                errors.push(format!("rarities: {} scopre una secondaria a un costo che i passi non contengono", r.id));
            }
            // Zero secondarie = pezzo che sale di livello e basta.
            if self.growth == Growth::Reveal && r.max_subs > 0 && r.initial_subs + r.steps.len() != r.max_subs {
                errors.push(format!("rarities: {} rivela un numero di secondarie diverso da max_subs", r.id));
            }
        }
        for stat in self.labels.thresholds.iter().filter(|t| !stats.contains(t.as_str())) {
            errors.push(format!("labels: soglia su una statistica ignota «{stat}»"));
        }
        errors.extend(self.builds.iter().flat_map(|b| b.validate(self)));
        errors.extend(self.squad.iter().flat_map(crate::farm::SquadRules::validate));
        errors
    }

    /// Uno scarto per la sola rarità, chiunque lo voglia. Chi lo indossa va avvisato, ma il pezzo non si tocca.
    pub fn is_junk(&self, gear: &crate::Gear) -> bool {
        self.labels.discard_is_label && self.labels.discard_below.is_some_and(|least| gear.rarity < least)
    }

    /// Il nome del pezzo senza l'aspetto.
    pub fn plain<'a>(&self, piece: &'a str) -> &'a str {
        self.looks.iter().find_map(|look| piece.strip_prefix(look.as_str())).unwrap_or(piece)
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

    /// Quante volte le secondarie possono ancora cambiare. Dove si scoprono a parte un pezzo può essere salito senza averle scoperte.
    pub fn events(&self, growth: Growth, gear: &crate::Gear) -> usize {
        match growth {
            Growth::Reveal => self.max_subs.saturating_sub(gear.subs.len()),
            Growth::RevealThenBoost => self.steps.iter().filter(|s| s.to > gear.level).count(),
        }
    }

    /// Secondarie già pagate col livello e ancora da scoprire.
    pub fn hidden(&self, growth: Growth, gear: &crate::Gear) -> usize {
        let risen = self.steps.iter().filter(|s| s.to <= gear.level).count();
        if growth == Growth::Reveal && self.max_subs > 0 { (self.initial_subs + risen).saturating_sub(gear.subs.len()) } else { 0 }
    }

    /// Ciò che manca per portare il pezzo al massimo.
    pub fn cost_left(&self, growth: Growth, gear: &crate::Gear) -> Cost {
        let mut total = self.cost_from(gear.level);
        for _ in 0..self.hidden(growth, gear) {
            crate::cost::add(&mut total, &self.reveal);
        }
        total
    }
}
