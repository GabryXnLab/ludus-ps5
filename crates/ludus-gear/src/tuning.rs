//! Le scelte di calcolo che l'utente può cambiare dalla finestra (`settings.json`). Stanno nel [`GameProfile`], che arriva già a ogni
//! calcolo: chi lo legge chiama [`tuned`], e da lì in poi programma e finestra usano gli stessi valori.

use ludus_settings::{Choice, Edits, Kind, Place, Scope, Setting};
use serde_json::{Value, json};

use crate::farm::{Duty, SquadRules};
use crate::profile::GameProfile;

/// Ciò che non è un dato del gioco. I valori iniziali sono quelli del catalogo: lo controlla una prova.
#[derive(Clone, Debug, PartialEq)]
pub struct Tuning {
    /// Con la principale o il set sbagliato un pezzo può ancora servire da tappabuchi, ma non deve mai battere uno giusto con
    /// secondarie medie.
    pub wrong_main: f64,
    pub wrong_set: f64,
    /// Il posto principale con un pezzo che la guida non nomina: dà le sue statistiche e nient'altro.
    pub wrong_lead: f64,
    /// Quanto vale un tiro pieno per gradino d'importanza: le guide danno solo l'ordine.
    pub tiers: [f64; 5],
    /// Quanto perde un sostituto per ogni posto dopo il consigliato: una stima, nessuna fonte lo misura.
    pub substitute: f64,
    /// Si aggiunge alla forza di ognuno: chi non ha ancora niente resta scelto fra i posseduti, dopo tutti gli altri.
    pub bare: f64,
    /// Quanto valgono il secondo e il terzo set voluto, scegliendo il dominio.
    pub next_sets: [f64; 2],
    /// Se contano anche le guide scritte (`goal_guides.json`).
    pub written_guides: bool,
    pub tagging: Tagging,
}

/// Come si mettono le etichette nel gioco, se il comando non dice altro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tagging {
    pub apply: bool,
    /// `None` = nessun tetto.
    pub most: Option<u32>,
    pub undo: Undo,
}

/// A quali pezzi si toglie uno scarto già messo, oltre a quelli che servono.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Undo {
    Wanted,
    /// Anche a quelli che non è sicuro non servano.
    Doubts,
    /// Si toccano solo i pezzi da tenere comunque.
    KeptOnly,
}

impl Default for Tuning {
    fn default() -> Self {
        let tagging = Tagging { apply: false, most: None, undo: Undo::Wanted };
        Self { wrong_main: 0.4, wrong_set: 0.7, wrong_lead: 0.2, tiers: [1.0, 0.7, 0.5, 0.35, 0.25], substitute: 0.1, bare: 1.0, next_sets: [1.0 / 2.0, 1.0 / 3.0], written_guides: true, tagging }
    }
}

impl Tuning {
    /// Quanto vale il set numero `n` fra i voluti, da 0. Dal quarto in poi si scende come fra il primo e il terzo.
    pub(crate) fn nth_set(&self, n: usize) -> f64 {
        match n {
            0 => 1.0,
            1 | 2 => self.next_sets[n - 1],
            _ => self.next_sets[1] * 3.0 / (n + 1) as f64,
        }
    }
}

/// Le voci del catalogo che valgono per questo gioco: una che dipende dai suoi dati diventa una riga per ogni percorso, classe o posto.
pub fn entries(profile: &GameProfile, catalog: &[Setting]) -> Vec<Setting> {
    catalog.iter().flat_map(|s| if s.scope == Scope::Game && s.place == Place::Settings { rows(profile, s) } else { vec![s.clone()] }).collect()
}

/// Il valore iniziale per questo gioco. `None` = qui la voce non ha senso.
pub fn start(profile: &GameProfile, setting: &Setting) -> Option<Value> {
    setting.start.clone().or_else(|| from_data(profile, &setting.id))
}

/// Il profilo con le scelte dell'utente. Una scelta fuori dai limiti non vale ([`Edits::current`]); più scelte che insieme non
/// stanno in piedi sono un errore, perché nessuna è quella sbagliata.
pub fn tuned(base: &GameProfile, edits: &Edits) -> Result<GameProfile, String> {
    let mut out = base.clone();
    for setting in entries(base, &ludus_settings::catalog()).iter().filter(|s| s.scope == Scope::Game && s.place == Place::Settings) {
        let Some(start) = start(base, setting) else { continue };
        let now = edits.current(setting, &start);
        if now.mine {
            put(&mut out, &setting.id, &now.value).ok_or_else(|| format!("questa versione di Ludus non sa usare «{}»", setting.name))?;
        }
    }
    // Un set ridotto non vale mai meno di uno sbagliato.
    let least = out.tuning.wrong_set;
    plans(&mut out).for_each(|worth| *worth = worth.max(least));
    let errors = out.validate();
    if errors.is_empty() { Ok(out) } else { Err(format!("impostazioni che insieme non vanno: {}", errors.join("; "))) }
}

fn rows(profile: &GameProfile, setting: &Setting) -> Vec<Setting> {
    let squad = profile.squad.as_ref();
    let each = |keys: Vec<(String, String)>| -> Vec<Setting> {
        keys.into_iter().map(|(key, name)| Setting { id: format!("{}.{key}", setting.id), name: format!("{}: {name}", setting.name), ..setting.clone() }).collect()
    };
    let named = |id: &str| profile.names.get(id).cloned().unwrap_or_else(|| match id {
        "level" => "personaggio".into(),
        "weapon" => "arma".into(),
        other => other.into(),
    });
    let mut out = match (setting.id.as_str(), squad) {
        ("squad.ready", Some(s)) => each(s.ready.keys().map(|k| (k.clone(), named(k))).collect()),
        ("squad.duties", Some(s)) => each(s.duties.keys().map(|k| (k.clone(), named(k))).collect()),
        ("squad.seats", Some(s)) => each((1..=s.seats.len()).map(|n| (n.to_string(), format!("posto {n}"))).collect()),
        _ if start(profile, setting).is_some() => vec![setting.clone()],
        _ => Vec::new(),
    };
    let choices: Vec<String> = match setting.id.as_str() {
        "squad.duties" | "squad.seats" => squad.map(all_duties).unwrap_or_default(),
        "labels.thresholds" => profile.stats.iter().map(|s| &s.id).filter(|s| profile.slots.iter().any(|d| d.mains.contains(s))).cloned().collect(),
        _ => Vec::new(),
    };
    let name = |id: &String| profile.stats.iter().find(|s| s.id == *id).map_or_else(|| named(id), |s| format!("{}{}", s.names[0], if s.percent && !s.names[0].ends_with('%') { " %" } else { "" }));
    for row in &mut out {
        if let Kind::List { options } = &mut row.kind {
            *options = choices.iter().map(|id| Choice { value: id.clone(), name: name(id) }).collect();
        }
    }
    out
}

fn all_duties(squad: &SquadRules) -> Vec<String> {
    let all: std::collections::BTreeSet<&String> = squad.duties.values().flatten().map(|d| &d.does).collect();
    all.into_iter().cloned().collect()
}

fn from_data(profile: &GameProfile, id: &str) -> Option<Value> {
    let (labels, squad) = (&profile.labels, profile.squad.as_ref());
    let under = |group: &str| id.strip_prefix(group);
    if let Some(track) = under("squad.ready.") {
        return squad?.ready.get(track).map(|n| json!(n));
    }
    if let Some(kind) = under("squad.duties.") {
        return squad?.duties.get(kind).map(|all| json!(does(all)));
    }
    if let Some(n) = under("squad.seats.") {
        return squad?.seats.get(seat(n)?).map(|s| json!(s.duties));
    }
    Some(match id {
        "squad.hits" => json!(squad?.seats.iter().find_map(|s| s.hits)?),
        "builds.split" => json!(profile.builds.iter().flat_map(|b| &b.groups).flat_map(|g| &g.plans).map(|p| p.worth).find(|w| *w < 1.0)?),
        "labels.lock" => json!(labels.lock),
        "labels.lock_grown" => json!(labels.lock_grown),
        "labels.prized" => json!(labels.prized),
        // Dove lo scarto non è un'etichetta Ludus non scarta mai: la rarità non conta.
        "labels.discard_below" if labels.discard_is_label => json!(labels.discard_below),
        "labels.thresholds" => json!(labels.thresholds),
        "labels.most" => Value::Null,
        "labels.auto_plans" if labels.auto_plans > 0 => json!(labels.auto_plans),
        _ => return None,
    })
}

fn seat(n: &str) -> Option<usize> {
    n.parse::<usize>().ok()?.checked_sub(1)
}

fn does(duties: &[Duty]) -> Vec<&String> {
    let mut out: Vec<&String> = Vec::new();
    duties.iter().for_each(|d| if !out.contains(&&d.does) { out.push(&d.does) });
    out
}

/// Quanto valgono i modi ridotti di comporre i set (2+2 invece di 4).
fn plans(profile: &mut GameProfile) -> impl Iterator<Item = &mut f64> {
    profile.builds.iter_mut().flat_map(|b| &mut b.groups).flat_map(|g| &mut g.plans).map(|p| &mut p.worth).filter(|w| **w < 1.0)
}

/// `value` ha già passato [`Setting::check`]. `None` = nessuno sa dove va.
fn put(profile: &mut GameProfile, id: &str, value: &Value) -> Option<()> {
    let list = || value.as_array().map(|all| all.iter().filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>());
    if let Some(track) = id.strip_prefix("squad.ready.") {
        *profile.squad.as_mut()?.ready.get_mut(track)? = value.as_f64()? as u32;
        return Some(());
    }
    if let Some(kind) = id.strip_prefix("squad.duties.") {
        let duties = profile.squad.as_mut()?.duties.get_mut(kind)?;
        // Un compito che c'era tiene la sua condizione; uno aggiunto vale per tutta la classe.
        let was = std::mem::take(duties);
        for does in list()? {
            let own: Vec<Duty> = was.iter().filter(|d| d.does == does).cloned().collect();
            duties.extend(if own.is_empty() { vec![Duty { does, wants: None, lacks: None }] } else { own });
        }
        return Some(());
    }
    if let Some(n) = id.strip_prefix("squad.seats.") {
        profile.squad.as_mut()?.seats.get_mut(seat(n)?)?.duties = list()?;
        return Some(());
    }
    let (tuning, labels, n) = (&mut profile.tuning, &mut profile.labels, value.as_f64());
    match id {
        "score.wrong_main" => tuning.wrong_main = n?,
        "score.wrong_set" => tuning.wrong_set = n?,
        "score.wrong_lead" => tuning.wrong_lead = n?,
        "weights.second" => tuning.tiers[1] = n?,
        "weights.third" => tuning.tiers[2] = n?,
        "weights.fourth" => tuning.tiers[3] = n?,
        "weights.rest" => tuning.tiers[4] = n?,
        "teams.substitute" => tuning.substitute = n?,
        "teams.bare" => tuning.bare = n?,
        "farm.second_set" => tuning.next_sets[0] = n?,
        "farm.third_set" => tuning.next_sets[1] = n?,
        "guides.written" => tuning.written_guides = value.as_bool()?,
        "labels.apply" => tuning.tagging.apply = value == "apply",
        "labels.most" => tuning.tagging.most = n.map(|n| n as u32),
        "labels.undo" => {
            tuning.tagging.undo = match value.as_str()? {
                "wanted" => Undo::Wanted,
                "doubts" => Undo::Doubts,
                "kept_only" => Undo::KeptOnly,
                _ => return None,
            }
        }
        "labels.lock" => labels.lock = value.as_bool()?,
        "labels.lock_grown" => labels.lock_grown = value.as_bool()?,
        "labels.prized" => labels.prized = n,
        "labels.discard_below" => labels.discard_below = n.map(|n| n as u8),
        "labels.thresholds" => labels.thresholds = list()?,
        "labels.auto_plans" => labels.auto_plans = n? as usize,
        "squad.hits" => profile.squad.as_mut()?.seats.iter_mut().filter_map(|s| s.hits.as_mut()).for_each(|h| *h = n.unwrap_or(*h)),
        "builds.split" => {
            let n = n?;
            plans(profile).for_each(|worth| *worth = n);
        }
        _ => return None,
    }
    Some(())
}
