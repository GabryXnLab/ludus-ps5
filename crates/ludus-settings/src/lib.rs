//! Ciò che l'utente può cambiare. Il catalogo (`catalog.json`) dice cosa esiste, come si chiama e fra quali limiti sta; il valore iniziale
//! viene dal programma o dai dati di un gioco, con la sua fonte; le modifiche dell'utente stanno da sole in un altro file, così
//! un aggiornamento cambia i valori iniziali senza toccarle. `scripts/agent/impostazioni.py` è rosso se una scelta non passa da qui.

pub mod store;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub id: String,
    pub name: String,
    /// Cosa cambia per chi la usa, in parole semplici.
    pub help: String,
    pub kind: Kind,
    pub level: Level,
    pub scope: Scope,
    pub place: Place,
    pub applies: Applies,
    /// Da dove viene il valore iniziale.
    pub source: String,
    /// Assente = lo danno i dati del gioco, o la configurazione di ludusd.
    #[serde(default)]
    pub start: Option<Value>,
    /// Dove sta nel codice o nei dati: lo legge il controllo di verify.
    pub covers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Kind {
    Switch,
    Number {
        min: f64,
        max: f64,
        unit: String,
        #[serde(default)]
        whole: bool,
        /// Come si legge il valore vuoto («nessun limite»). Assente = un numero ci vuole.
        #[serde(default)]
        empty: Option<String>,
    },
    Choice { options: Vec<Choice> },
    /// Il primo conta di più.
    List {
        /// Le sole voci ammesse, una volta ognuna. Vuoto = testo libero.
        #[serde(default)]
        options: Vec<Choice>,
    },
    /// Una riga di testo.
    Text,
    /// Si cambia in una schermata sua, che ne controlla anche i valori.
    Screen { view: String },
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub value: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Simple,
    Advanced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Game,
    Ludus,
}

/// Il file che tiene la modifica dell'utente.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// `settings.json`, cioè [`Edits`].
    Settings,
    /// `choices.json`, che esisteva già.
    Choices,
    /// `limits.json`, che esisteva già.
    Limits,
    /// Lo custodisce ludusd, che può stare su un altro computer: si legge e si scrive coi suoi comandi `settings_*`.
    Daemon,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Applies {
    Now,
    NextRun,
    Restart,
}

impl Setting {
    pub fn check(&self, value: &Value) -> Result<(), String> {
        let wrong = |what: &str| Err(format!("«{}»: {what}", self.name));
        match &self.kind {
            Kind::Switch if value.is_boolean() => Ok(()),
            Kind::Switch => wrong("serve acceso o spento"),
            Kind::Number { empty: Some(_), .. } if value.is_null() => Ok(()),
            Kind::Number { min, max, unit, whole, .. } => match value.as_f64() {
                None => wrong("serve un numero"),
                Some(n) if *whole && n.fract() != 0.0 => wrong("serve un numero intero"),
                Some(n) if n < *min || n > *max => wrong(format!("va da {min} a {max} {unit}").trim_end()),
                Some(_) => Ok(()),
            },
            Kind::Choice { options } if options.iter().any(|o| value == o.value.as_str()) => Ok(()),
            Kind::Choice { .. } => wrong("non è una delle scelte"),
            Kind::List { options } => {
                let all: Option<Vec<&str>> = value.as_array().and_then(|v| v.iter().map(Value::as_str).collect());
                match all {
                    None => wrong("serve un elenco di nomi"),
                    Some(_) if options.is_empty() => Ok(()),
                    Some(all) if all.iter().any(|v| options.iter().all(|o| o.value != *v)) => wrong("c'è una voce che non è fra quelle ammesse"),
                    Some(all) if all.iter().collect::<BTreeSet<_>>().len() < all.len() => wrong("la stessa voce c'è due volte"),
                    Some(_) => Ok(()),
                }
            }
            // Finisce fra gli argomenti di un comando: con un trattino davanti sarebbe un'opzione.
            Kind::Text => match value.as_str() {
                Some(t) if t.trim() == t && !t.is_empty() && !t.starts_with('-') && t.len() <= 200 && !t.contains(char::is_control) => Ok(()),
                _ => wrong("serve un testo breve, che non comincia con un trattino"),
            },
            Kind::Screen { view } => wrong(&format!("si cambia nella schermata «{view}»")),
        }
    }
}

/// Il catalogo compilato nel programma.
pub fn catalog() -> Vec<Setting> {
    parse(include_str!("../catalog.json")).expect("catalogo delle impostazioni, letto dalle prove")
}

pub fn parse(text: &str) -> Result<Vec<Setting>, String> {
    let all: Vec<Setting> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut seen = BTreeSet::new();
    for s in &all {
        if !seen.insert(&s.id) {
            return Err(format!("«{}» è dichiarata due volte", s.id));
        }
        if s.covers.is_empty() || [&s.name, &s.help, &s.source].iter().any(|t| t.trim().is_empty()) {
            return Err(format!("«{}»: servono nome, spiegazione, fonte e dove sta", s.id));
        }
        if let Kind::Number { min, max, .. } = s.kind {
            if min >= max {
                return Err(format!("«{}»: limiti al contrario", s.id));
            }
        }
        if let Some(start) = &s.start {
            s.check(start)?;
        }
    }
    Ok(all)
}

/// Una modifica dell'utente, e il valore iniziale che ha visto facendola.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Edit {
    value: Value,
    start: Value,
}

/// Le modifiche dell'utente, e solo quelle. Una voce che il programma non conosce (più) resta nel file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Edits(BTreeMap<String, Edit>);

/// Un'impostazione come la si mostra e come la si usa.
#[derive(Clone, Debug, PartialEq)]
pub struct Current {
    pub value: Value,
    /// Il valore è dell'utente; altrimenti è quello iniziale.
    pub mine: bool,
    /// Il valore iniziale era questo quando l'utente ha scelto, e adesso è un altro.
    pub advice_was: Option<Value>,
    /// La scelta dell'utente non sta più nei limiti: si usa il valore iniziale finché non decide, e la sua resta scritta.
    pub refused: Option<String>,
}

impl Edits {
    /// Mai scelto niente è vuoto; un file che c'è e non si legge è un errore, e chi spende si ferma.
    pub fn load(path: &Path) -> Result<Self, String> {
        Ok(store::read(path)?.unwrap_or_default())
    }

    /// Un file che c'è e non si legge non si sovrascrive.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        Self::load(path)?;
        store::write(path, self)
    }

    /// Un valore uguale a quello iniziale non è una scelta: seguirà gli aggiornamenti.
    pub fn set(&mut self, setting: &Setting, start: &Value, value: Value) -> Result<(), String> {
        setting.check(&value)?;
        if same(&value, start) {
            self.reset(&setting.id);
        } else {
            self.0.insert(setting.id.clone(), Edit { value, start: start.clone() });
        }
        Ok(())
    }

    pub fn reset(&mut self, id: &str) {
        self.0.remove(id);
    }

    pub fn current(&self, setting: &Setting, start: &Value) -> Current {
        let Some(edit) = self.0.get(&setting.id) else {
            return Current { value: start.clone(), mine: false, advice_was: None, refused: None };
        };
        let refused = setting.check(&edit.value).err();
        Current {
            value: if refused.is_none() { edit.value.clone() } else { start.clone() },
            mine: refused.is_none(),
            advice_was: (!same(&edit.start, start)).then(|| edit.start.clone()),
            refused,
        }
    }
}

/// 5 e 5.0 sono lo stesso numero.
fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}
