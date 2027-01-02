//! Scelta dell'azione quando arriva un attacco (traccia D, flusso C): schivata, parata, altro o niente. Puro e
//! deterministico: il tempo lo passa il chiamante, niente rete, file o casualità. Quali fatti esistono, le regole e le
//! soglie stanno nei dati del gioco (`games/<gioco>/reactions.json`): qui nessun nome di gioco.
//!
//! - I fatti lenti (chi è in campo, punti) si aggiornano prima con `observe`; quelli dell'attacco (suono, lampo) con
//!   `signal`, che apre la scelta. Ogni fatto è `Unread`, `Absent` o `Is`: «non l'ho letto» non vale «non c'è», e una
//!   lettura più vecchia di `max_age_ms` torna `Unread`.
//! - Le regole si provano in ordine. Una condizione su un fatto non letto è ignota: la regola non si applica e il fatto
//!   finisce in `missing`. Se l'ignoto è un segnale ancora atteso (`wait_ms`), si aspetta; scaduta l'attesa si sceglie
//!   con ciò che c'è, e senza una regola certa vale `fallback`.

mod rules;

pub use rules::{ActionSpec, Check, FactSpec, Lookup, ReactRule, Rules};

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Bool(bool),
    Num(f64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reading {
    /// Non si è potuto leggere.
    Unread,
    /// Letto, e non c'è.
    Absent,
    Is(Value),
}

/// Una scelta, col motivo: si registra per misurare giuste, sbagliate e mancate.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Decision {
    pub t_ms: u64,
    /// Ms dal primo segnale dell'attacco.
    pub waited_ms: u64,
    /// Nome dell'azione nei dati; `None` = non fare niente.
    pub action: Option<String>,
    /// Testo LAN; `None` anche per un'azione di cui i dati non danno ancora il tasto: si registra e non si preme.
    pub lan: Option<String>,
    /// Regola applicata; `None` = ripiego.
    pub rule: Option<String>,
    pub why: String,
    /// Fatti non letti che hanno impedito una regola precedente.
    pub missing: Vec<String>,
    /// Azioni scelte da una regola ma in ricarica.
    pub cooling: Vec<String>,
}

pub struct Decider {
    rules: Rules,
    facts: BTreeMap<String, (u64, Reading)>,
    /// Primo segnale dell'attacco in corso, non ancora deciso.
    open: Option<u64>,
    /// Inizio dell'ultimo attacco deciso: i segnali entro `attack_gap_ms` sono suoi.
    decided: Option<u64>,
    last: BTreeMap<String, u64>,
}

#[derive(PartialEq)]
enum Truth {
    Yes,
    No,
    Unknown,
}

impl Decider {
    pub fn new(rules: Rules) -> Decider {
        Decider { rules, facts: BTreeMap::new(), open: None, decided: None, last: BTreeMap::new() }
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    /// Un fatto lento letto a `t_ms`. Errore se i dati non lo dichiarano: un refuso non deve restare «non letto».
    pub fn observe(&mut self, t_ms: u64, fact: &str, reading: Reading) -> Result<(), String> {
        if !self.rules.facts.contains_key(fact) {
            return Err(format!("fatto «{fact}» non dichiarato"));
        }
        self.facts.insert(fact.to_string(), (t_ms, reading));
        Ok(())
    }

    /// Un segnale dell'attacco: apre la scelta, o completa quella aperta. `None` = si aspetta, o è ancora lo stesso attacco.
    pub fn signal(&mut self, t_ms: u64, fact: &str, value: Value) -> Result<Option<Decision>, String> {
        if !self.rules.facts.get(fact).is_some_and(|f| f.signal) {
            return Err(format!("segnale «{fact}» non dichiarato"));
        }
        if self.decided.is_some_and(|d| t_ms.saturating_sub(d) < self.rules.attack_gap_ms) {
            return Ok(None);
        }
        if self.open.is_none() {
            // i segnali dell'attacco precedente non valgono per questo
            let Rules { facts: specs, .. } = &self.rules;
            self.facts.retain(|name, _| !specs[name].signal);
            self.open = Some(t_ms);
        }
        self.facts.insert(fact.to_string(), (t_ms, Reading::Is(value)));
        Ok(self.decide(t_ms))
    }

    /// Da chiamare a ogni giro: chiude la scelta quando l'attesa dei segnali scade.
    pub fn tick(&mut self, t_ms: u64) -> Option<Decision> {
        self.decide(t_ms)
    }

    /// Il fatto com'è a `t_ms`, compresi quelli ricavati da una tabella.
    pub fn reading(&self, t_ms: u64, fact: &str) -> Reading {
        if let Some(l) = self.rules.lookups.get(fact) {
            return match self.reading(t_ms, &l.from) {
                // una voce che la tabella non ha è ignota, non falsa
                Reading::Is(Value::Text(k)) => l.table.get(&k).map_or(Reading::Unread, |v| Reading::Is(v.clone())),
                Reading::Is(_) => Reading::Unread,
                other => other,
            };
        }
        let fresh = |at: u64| self.rules.facts.get(fact).and_then(|f| f.max_age_ms).is_none_or(|max| t_ms.saturating_sub(at) <= max);
        match self.facts.get(fact) {
            Some((at, r)) if fresh(*at) => r.clone(),
            _ => Reading::Unread,
        }
    }

    fn truth(&self, t_ms: u64, check: &Check) -> Truth {
        match self.reading(t_ms, &check.fact) {
            Reading::Unread => Truth::Unknown,
            Reading::Absent => if check.absent { Truth::Yes } else { Truth::No },
            Reading::Is(v) => if check.accepts(&v) { Truth::Yes } else { Truth::No },
        }
    }

    fn decide(&mut self, t_ms: u64) -> Option<Decision> {
        let opened = self.open?;
        let waited_ms = t_ms.saturating_sub(opened);
        let waiting = waited_ms < self.rules.wait_ms;
        let (mut missing, mut cooling) = (Vec::new(), Vec::new());
        let mut chosen = None;
        for rule in &self.rules.rules {
            let mut unknown = Vec::new();
            let mut no = false;
            for c in &rule.when {
                match self.truth(t_ms, c) {
                    Truth::Yes => {}
                    Truth::No => no = true,
                    Truth::Unknown => unknown.push(&c.fact),
                }
            }
            if no {
                continue;
            }
            if !unknown.is_empty() {
                // un segnale che può ancora arrivare potrebbe far valere questa regola, che viene prima
                if waiting && unknown.iter().any(|f| self.rules.facts.get(*f).is_some_and(|s| s.signal)) {
                    return None;
                }
                for f in unknown {
                    if !missing.contains(f) {
                        missing.push(f.clone());
                    }
                }
                continue;
            }
            if let Some(a) = rule.action.as_ref().filter(|a| self.cooling(t_ms, a)) {
                cooling.push(a.clone());
                continue;
            }
            chosen = Some((Some(rule.id.clone()), rule.action.clone(), rule.why.clone()));
            break;
        }
        let (rule, action, why) = chosen.unwrap_or_else(|| {
            let f = &self.rules.fallback;
            if self.cooling(t_ms, f) {
                cooling.push(f.clone());
                return (None, None, "ripiego in ricarica".into());
            }
            (None, Some(f.clone()), "nessuna regola certa: ripiego".into())
        });
        self.open = None;
        self.decided = Some(opened);
        let lan = action.as_ref().and_then(|a| {
            self.last.insert(a.clone(), t_ms);
            self.rules.actions[a].lan.clone()
        });
        Some(Decision { t_ms, waited_ms, action, lan, rule, why, missing, cooling })
    }

    fn cooling(&self, t_ms: u64, action: &str) -> bool {
        self.last.get(action).is_some_and(|l| t_ms.saturating_sub(*l) < self.rules.actions[action].cooldown_ms)
    }
}
