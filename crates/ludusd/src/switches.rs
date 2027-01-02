//! Interruttori dell'assistenza (ARCHITETTURA §4, «Interruttori»): `games/<gioco>/assist.json` dice quali regole servono
//! a ogni azione, qui si sceglie quali caricare per una combinazione di interruttori e si salva la scelta. Chi li usa
//! sul demone vivo è `server/switches.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ludus_proto::assist::AssistAction;
use ludus_proto::lan::{self, Action, Button};
use ludus_reflex::{Condition, Do, Engine, Leaf};
use serde::Deserialize;

use crate::reflex;
use crate::reflex_cli::load_rule;

pub type Actions = BTreeSet<AssistAction>;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KitRule {
    /// Percorso della regola, senza `.json`, relativo alla cartella del gioco.
    rule: String,
    /// L'unica azione che la regola compie: con quella spenta non si carica mai.
    action: AssistAction,
    /// Altre azioni che devono essere accese…
    #[serde(default)]
    with: Actions,
    /// …o spente perché la regola serva.
    #[serde(default)]
    without: Actions,
    /// Da quale segnale contano i tempi imparati che questa regola può usare al posto dei suoi; solo per la schivata.
    learns: Option<Anchor>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    Cue,
    /// La prima perfetta di una serie…
    Perfect,
    /// …e le seguenti.
    Again,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct KitFile {
    game: String,
    battle: String,
    buttons: BTreeMap<AssistAction, Vec<Button>>,
    rules: Vec<KitRule>,
}

/// Le regole di un gioco, già provate una per una.
pub struct Kit {
    pub game: String,
    file: KitFile,
    dir: PathBuf,
    /// Azioni con una regola che non si carica: per le combinazioni contano come spente.
    pub broken: BTreeMap<AssistAction, String>,
    /// Id delle regole di ogni azione.
    ids: BTreeMap<String, AssistAction>,
    /// Id delle regole che usano tempi imparati.
    pub learns: BTreeMap<String, Anchor>,
    hears: Actions,
}

impl Kit {
    /// Errore solo se il file del gioco non si legge; una regola guasta toglie la sua azione e basta.
    pub fn open(dir: &Path) -> Result<Kit, String> {
        let path = dir.join("assist.json");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file: KitFile = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut kit = Kit { game: file.game.clone(), file, dir: dir.into(), broken: BTreeMap::new(), ids: BTreeMap::new(), learns: BTreeMap::new(), hears: Actions::new() };
        for i in 0..kit.file.rules.len() {
            let action = kit.file.rules[i].action;
            if let Err(e) = kit.check(i) {
                kit.broken.entry(action).or_insert(e);
            }
        }
        Ok(kit)
    }

    fn check(&mut self, i: usize) -> Result<(), String> {
        let KitRule { rule: name, action, learns, .. } = &self.file.rules[i];
        let (rule, _) = load_rule(&self.dir.join(name))?;
        reflex::add(&mut Engine::new(), &self.dir, name, 0)?;
        let allowed = self.file.buttons.get(action).map_or(&[][..], Vec::as_slice);
        let Do::Lan(text) = &rule.act else { return Err(format!("{name}: il do non è testo LAN")) };
        if !only(&lan::parse(text)?, allowed) {
            return Err(format!("{name}: preme altro da {allowed:?}"));
        }
        if let Some(anchor) = learns {
            if *action != AssistAction::Dodge {
                return Err(format!("{name}: solo la schivata impara"));
            }
            self.learns.insert(rule.id.clone(), *anchor);
        }
        if hears(&rule.when) {
            self.hears.insert(*action);
        }
        match self.ids.insert(rule.id, *action) {
            Some(other) if other != *action => Err(format!("{name}: stesso id di una regola di un'altra azione")),
            _ => Ok(()),
        }
    }

    pub fn has(&self, action: AssistAction) -> bool {
        self.file.rules.iter().any(|r| r.action == action)
    }

    pub fn hears(&self, action: AssistAction) -> bool {
        self.hears.contains(&action)
    }

    pub fn action_of(&self, rule: &str) -> Option<AssistAction> {
        self.ids.get(rule).copied()
    }

    /// Le regole per gli interruttori accesi `on`.
    pub fn pick(&self, on: &Actions) -> Vec<String> {
        let on: Actions = on.iter().copied().filter(|a| self.has(*a) && !self.broken.contains_key(a)).collect();
        let used = |r: &&KitRule| on.contains(&r.action) && r.with.is_subset(&on) && r.without.is_disjoint(&on);
        self.file.rules.iter().filter(used).map(|r| r.rule.clone()).collect()
    }

    pub fn engine(&self, rules: &[String], t_ms: u64) -> Result<Engine, String> {
        reflex::load(&self.dir, rules, t_ms)
    }

    /// Un motore a parte che guarda solo se si è in battaglia, e l'id della sua regola.
    pub fn battle(&self) -> Result<(Engine, String), String> {
        let (rule, _) = load_rule(&self.dir.join(&self.file.battle))?;
        let (id, mut engine) = (rule.id.clone(), Engine::new());
        engine.add(rule, 0, &mut |_| Err("la battaglia si riconosce dalle immagini".into()))?;
        Ok((engine, id))
    }
}

fn only(a: &Action, allowed: &[Button]) -> bool {
    match a {
        Action::Press { button, .. } => allowed.contains(button),
        Action::Sequence { steps } => steps.iter().all(|s| only(s, allowed)),
        Action::Parallel { tracks } => tracks.iter().all(|t| only(&t.action, allowed)),
        _ => false,
    }
}

fn hears(c: &Condition) -> bool {
    match c {
        Condition::Leaf(leaf, _) => matches!(leaf, Leaf::Audio { .. }),
        Condition::All(cs, _) | Condition::Any(cs, _) => cs.iter().any(hears),
        Condition::Not(c) => hears(c),
    }
}

/// I giochi del workspace con un `assist.json`.
pub fn kits(ws: &Path) -> BTreeMap<String, Kit> {
    let mut out = BTreeMap::new();
    for dir in std::fs::read_dir(ws.join("games")).into_iter().flatten().flatten().map(|e| e.path()).filter(|d| d.join("assist.json").exists()) {
        match Kit::open(&dir) {
            Ok(k) => drop(out.insert(k.game.clone(), k)),
            Err(e) => eprintln!("ludusd: interruttori: {e}"),
        }
    }
    out
}

/// Gli interruttori accesi, per gioco.
pub type Choices = BTreeMap<String, Actions>;

pub fn default_path() -> PathBuf {
    crate::config::default_path().with_file_name("assist.json")
}

/// Un file che c'è e non si legge è un errore, non «tutto spento»: salvando lo si perderebbe.
pub fn read(path: &Path) -> Result<Choices, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => serde_json::from_str(&t).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Choices::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

pub fn write(path: &Path, choices: &Choices) -> Result<(), String> {
    let text = serde_json::to_string_pretty(choices).map_err(|e| e.to_string())?;
    let new = path.with_extension("json.new");
    let done = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&new, text)).and_then(|()| std::fs::rename(&new, path));
    done.map_err(|e| format!("{}: {e}", path.display()))
}
