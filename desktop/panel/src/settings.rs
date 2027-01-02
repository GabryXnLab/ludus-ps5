//! La pagina «Impostazioni», generata dal catalogo: una voce nuova compare da sola. Solo le voci che stanno in `choices.json` e
//! `limits.json`, file con una forma loro, vogliono un ramo in [`chosen`] e [`limit`]: una prova le passa tutte.

use ludus_gear::Choices;
use ludus_gear::upgrade::Limits;
use ludus_proto::settings::{Held, Safeguard};
use ludus_settings::{Applies, Current, Edits, Kind, Level, Place, Scope, Setting};
use ludus_gear::tuning;
use ludus_tour::Kept;
use serde_json::{Value, json};

use crate::command::Command;
use crate::data::{Loaded, Paths};
use crate::edit::Kind as Draft;
use crate::limits::{grouped, set_day_levelings};
use crate::state::Panel;

const UNREAD: &str = "le impostazioni di tutto Ludus non sono ancora state lette";

/// Le schermate che una voce del catalogo può indicare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Limits,
    Role,
    Squads,
    Ranking,
    Farm,
}

impl Screen {
    /// `None` = il catalogo nomina una schermata che questa versione non ha.
    pub fn of(view: &str) -> Option<Self> {
        match view {
            "limiti" => Some(Self::Limits),
            "personaggio" => Some(Self::Role),
            "squadre" => Some(Self::Squads),
            "classifica" => Some(Self::Ranking),
            "piano di farm" => Some(Self::Farm),
            _ => None,
        }
    }
}

/// Un cursore in mano. Finché non si lascia, niente di ciò che mostra è salvato.
#[derive(Clone, Debug, Default)]
pub(crate) struct Grip {
    /// I limiti com'erano: [`Game::limits`] segue il cursore.
    limits: Option<Limits>,
    setting: Option<(String, f64)>,
}

/// Un'impostazione come si mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub setting: Setting,
    /// Nullo anche quando non si sa: una schermata sua, o un gioco che non lo dice.
    pub start: Value,
    /// Per `choices.json` e `limits.json` il valore è sempre quello scritto, che il programma usa anche fuori dai limiti del catalogo.
    pub now: Current,
    /// Il suo file non si legge: si vede il valore iniziale e non si cambia niente.
    pub broken: Option<String>,
    /// Lo stesso valore detto in un altro modo: i livellamenti in risorse.
    pub note: Option<String>,
    /// Comanda una variabile d'ambiente, e la scelta scritta aspetta.
    pub held: Option<Held>,
}

impl Row {
    /// La schermata che la cambia.
    pub fn opens(&self) -> Option<&str> {
        if let Kind::Screen { view } = &self.setting.kind { Some(view) } else { None }
    }

    /// C'è qualcosa da ripristinare: anche una scelta rifiutata, che resta scritta finché l'utente non decide.
    pub fn resettable(&self) -> bool {
        self.broken.is_none() && self.opens().is_none() && (self.now.mine || self.now.refused.is_some())
    }

    /// Il titolo di `broken`.
    pub fn trouble(&self) -> &'static str {
        if self.setting.place == Place::Daemon { "Adesso non si può cambiare" } else { "File illeggibile: valore mostrato solo in lettura" }
    }

    /// Chi comanda al posto della scelta scritta.
    pub fn commanded(&self) -> Option<String> {
        let held = self.held.as_ref()?;
        Some(format!("Comanda la variabile {}: Ludus usa {}. Ciò che scegli qui si salva e varrà quando la variabile non c'è più.", held.var, self.text(&held.value)))
    }

    /// Cosa succede con un valore salvato fuori dai limiti del catalogo.
    pub fn refusal(&self) -> Option<String> {
        let why = self.now.refused.as_ref()?;
        Some(match self.setting.place {
            Place::Settings | Place::Daemon => format!("{why}. Ludus usa il valore consigliato ({}).", self.text(&self.start)),
            // Lì il programma legge il file così com'è.
            Place::Choices | Place::Limits => format!("{why}. Ludus usa lo stesso {}, come è scritto nel file.", self.text(&self.now.value)),
        })
    }

    /// Il numero da cui si parte lasciando «nessun limite»: quello consigliato, o uno piccolo ma mai 0 senza dirlo.
    pub fn first_number(&self) -> Option<Value> {
        let Kind::Number { min, max, whole, .. } = self.setting.kind else { return None };
        let small = if max >= 1000.0 && whole { max / 100.0 } else { 3.0 };
        let n = self.start.as_f64().filter(|n| *n > 0.0).unwrap_or(if min > 0.0 { min } else { small.min(max) });
        Some(if whole { json!(n.ceil().min(max) as i64) } else { json!(n) })
    }

    /// Quando vale una modifica.
    pub fn when(&self) -> &'static str {
        match self.setting.applies {
            Applies::Now => "vale subito",
            Applies::NextRun => "vale dalla prossima corsa",
            Applies::Restart => "vale al riavvio di Ludus",
        }
    }

    /// Un valore di questa impostazione come si legge.
    pub fn text(&self, value: &Value) -> String {
        match (&self.setting.kind, value) {
            (Kind::Number { empty: Some(empty), .. }, Value::Null) => empty.clone(),
            (_, Value::Null) => "—".into(),
            (_, Value::Bool(on)) => if *on { "acceso" } else { "spento" }.into(),
            (Kind::Number { unit, .. }, n) => {
                // Un cursore dà 3.0, un file 3: si leggono uguali.
                let whole = n.as_f64().filter(|n| *n >= 0.0 && n.fract() == 0.0);
                // Un terzo si legge 0,3333.
                let short = || n.as_f64().map_or_else(|| n.to_string(), |n| ((n * 1e4).round() / 1e4).to_string());
                let number = whole.map_or_else(|| short().replace('.', ","), |n| grouped(n as u64));
                format!("{number} {unit}").trim_end().to_owned()
            }
            (Kind::Choice { options }, v) => options.iter().find(|o| v == o.value.as_str()).map_or(v.to_string(), |o| o.name.clone()),
            (_, Value::Array(all)) => all.iter().filter_map(Value::as_str).map(|v| self.item(v)).collect::<Vec<_>>().join(", "),
            (_, Value::String(text)) => text.clone(),
            (_, v) => v.to_string(),
        }
    }

    /// Il nome di una voce di un elenco.
    pub fn item<'a>(&'a self, value: &'a str) -> &'a str {
        let Kind::List { options } = &self.setting.kind else { return value };
        options.iter().find(|o| o.value == value).map_or(value, |o| &o.name)
    }

    /// Le voci che si possono ancora aggiungere a un elenco chiuso: (valore, nome). `None` = testo libero.
    pub fn addable(&self) -> Option<Vec<(String, String)>> {
        let Kind::List { options } = &self.setting.kind else { return None };
        let has = |v: &str| self.now.value.as_array().is_some_and(|all| all.iter().any(|x| x == v));
        (!options.is_empty()).then(|| options.iter().filter(|o| !has(&o.value)).map(|o| (o.value.clone(), o.name.clone())).collect())
    }

    fn says(&self, words: &str) -> bool {
        let all = plain(&format!("{} {}", self.setting.name, self.setting.help));
        plain(words).split_whitespace().all(|w| all.contains(w))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub simple: Vec<Row>,
    pub advanced: Vec<Row>,
}

impl Page {
    /// Le righe, anche avanzate, che hanno tutte le parole nel nome o nella spiegazione.
    pub fn search(&self, words: &str) -> Vec<&Row> {
        self.simple.iter().chain(&self.advanced).filter(|r| r.says(words)).collect()
    }
}

/// Passo e cifre decimali adatti a un numero del catalogo, senza elencare singole voci.
pub fn number_step(min: f64, max: f64, whole: bool) -> (f64, usize) {
    let span = (max - min).abs();
    if whole {
        let step = if span >= 5000.0 {
            10.0
        } else if span >= 500.0 {
            5.0
        } else {
            1.0
        };
        (step, 0)
    } else if span <= 1.0 || (min > 0.0 && min < 0.1) {
        // Dove si parte dai centesimi (la spesa dell'agente) un passo più largo la moltiplicherebbe senza dirlo.
        (0.01, 2)
    } else if span <= 1000.0 {
        (0.5, 1)
    } else {
        (1.0, 1)
    }
}

/// Un numero scelto con un cursore o un passo, nei limiti e con le sue cifre.
pub fn snap_number(value: f64, min: f64, max: f64, whole: bool, decimals: usize) -> Value {
    let clamped = value.clamp(min, max);
    if whole {
        json!(clamped.round() as i64)
    } else {
        let factor = 10f64.powi(decimals as i32);
        let snapped = ((clamped * factor).round() / factor).clamp(min, max);
        json!(snapped)
    }
}

/// Minuscole e senza accenti.
pub(crate) fn plain(text: &str) -> String {
    let bare = |c| match c {
        'à' | 'á' | 'â' | 'ä' => 'a',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ô' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        c => c,
    };
    // Un accento scritto a parte, dopo la sua lettera.
    text.to_lowercase().chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).map(bare).collect()
}

/// Cosa va scritto, e dove: lo fa [`Paths::save_settings`]. Le scelte no: passano dalla bozza e da [`Panel::save`].
#[derive(Clone, Copy, Debug)]
pub enum Saving<'a> {
    Limits(&'a str, &'a Limits),
    Game(&'a str, &'a Edits),
    Ludus(&'a Edits),
    Kept(&'a str, &'a [Kept]),
}

impl Paths {
    fn settings_path(&self, game: Option<&str>) -> std::path::PathBuf {
        game.map_or_else(|| self.data.with_file_name("settings.json"), |g| self.data.join(g).join("settings.json"))
    }

    /// Le modifiche per un gioco, o per tutto Ludus.
    pub fn load_settings(&self, game: Option<&str>) -> Loaded<Edits> {
        crate::data::read(&self.settings_path(game))
    }

    pub fn save_settings(&self, what: Saving) -> Result<(), String> {
        match what {
            Saving::Limits(game, limits) => self.save_limits(game, limits),
            Saving::Game(game, edits) => edits.save(&self.settings_path(Some(game))),
            Saving::Ludus(edits) => edits.save(&self.settings_path(None)),
            Saving::Kept(game, kept) => self.save_kept(game, kept),
        }
    }
}

/// Il valore di una voce in `choices.json`. `None` = non sta lì.
fn chosen(c: &Choices, id: &str) -> Option<Value> {
    Some(match id {
        "gear.scope" => json!(c.scope),
        "teams.strength" => json!(c.team_strength),
        "battle.energy" => json!(c.energy_limit),
        _ => return None,
    })
}

/// `value` ha già passato [`Setting::check`].
fn choose(c: &mut Choices, id: &str, value: &Value) -> Result<(), String> {
    let wrong = |e: serde_json::Error| e.to_string();
    match id {
        "gear.scope" => c.scope = serde_json::from_value(value.clone()).map_err(wrong)?,
        "teams.strength" => c.team_strength = serde_json::from_value(value.clone()).map_err(wrong)?,
        "battle.energy" => c.energy_limit = value.as_f64().map(|n| n as u32),
        _ => return Err(lost(id)),
    }
    Ok(())
}

/// Lo stesso per `limits.json`.
fn limit(l: &Limits, id: &str) -> Option<Value> {
    Some(match id {
        "limits.max_pieces" => json!(l.max_pieces),
        "limits.min_chance" => json!(l.min_chance),
        "limits.levelings" => json!(l.levelings),
        "limits.day_levelings" => json!(l.day.as_ref().and_then(|d| d.levelings)),
        _ => return None,
    })
}

fn set_limit(l: &mut Limits, id: &str, value: &Value) -> Result<(), String> {
    let n = value.as_f64();
    match (id, n) {
        ("limits.max_pieces", Some(n)) => l.max_pieces = n as usize,
        ("limits.min_chance", Some(n)) => l.min_chance = n,
        ("limits.levelings", _) => l.levelings = n,
        ("limits.day_levelings", _) => set_day_levelings(l, n),
        _ => return Err(lost(id)),
    }
    Ok(())
}

fn lost(id: &str) -> String {
    format!("questa versione di Ludus non sa dove sta «{id}»")
}

impl Panel {
    /// La pagina dal catalogo passato. Senza un gioco aperto ci sono solo le voci che valgono per tutto Ludus.
    pub fn settings_page(&self, catalog: &[Setting]) -> Page {
        // Le voci che dipendono dai dati del gioco diventano una riga per ogni cosa che ha.
        let all = self.game.as_ref().map_or_else(|| catalog.to_vec(), |g| tuning::entries(&g.data.base, catalog));
        let (simple, advanced) = all.iter().filter_map(|s| self.setting_row(s)).partition(|r| r.setting.level == Level::Simple);
        Page { simple, advanced }
    }

    pub fn setting_row(&self, setting: &Setting) -> Option<Row> {
        let game = self.game.as_ref();
        if setting.scope == Scope::Game && game.is_none() {
            return None;
        }
        let row = |start: Value, now: Current, broken: Option<String>| Row { setting: setting.clone(), start, now, broken, note: None, held: None };
        let plain = |value: &Value| Current { value: value.clone(), mine: false, advice_was: None, refused: None };
        if let Kind::Screen { .. } = setting.kind {
            return Some(row(Value::Null, plain(&Value::Null), None));
        }
        // Qui il file dice solo il valore: è dell'utente se non è quello di partenza.
        let written = |start: Option<Value>, value: Option<Value>, error: Option<&str>| {
            let (Some(start), Some(value)) = (start, value) else { return row(Value::Null, plain(&Value::Null), Some(lost(&setting.id))) };
            let now = Current { mine: value != start, refused: setting.check(&value).err(), ..plain(&value) };
            if let Some(error) = error { row(start.clone(), plain(&start), Some(error.to_owned())) } else { row(start, now, None) }
        };
        Some(match setting.place {
            Place::Choices => {
                let error = game.and_then(|g| g.data.book.error());
                written(chosen(&Choices::default(), &setting.id), chosen(&self.choices(), &setting.id), error)
            }
            Place::Limits => {
                let game = game?;
                let mut row = written(limit(&Limits::usual(&game.data.profile), &setting.id), limit(&game.limits, &setting.id), game.data.limits.error());
                if setting.id.ends_with("levelings") {
                    row.note = row.now.value.as_f64().map(|n| game.levelings_note(n));
                }
                row
            }
            Place::Daemon => {
                let first = setting.start.clone().unwrap_or_default();
                let stored = match &self.daemon_settings {
                    Some(Ok(all)) => all.rows.iter().find(|r| r.setting == setting.id).ok_or_else(|| "questo ludusd non la conosce: va aggiornato".to_owned()),
                    Some(Err(error)) => Err(error.clone()),
                    None => Err("ludusd non ha ancora risposto".into()),
                };
                match stored {
                    Err(error) => row(first.clone(), plain(&first), Some(error)),
                    Ok(r) => {
                        let now = Current { value: r.value.clone(), mine: r.mine, advice_was: r.advice_was.clone(), refused: r.refused.clone() };
                        let unset = r.value.is_null().then(|| "prima va collegata la PS5".to_owned());
                        Row { held: r.held.clone(), ..row(r.start.clone().unwrap_or_else(|| r.value.clone()), now, unset) }
                    }
                }
            }
            Place::Settings => {
                let start = match setting.scope {
                    Scope::Game => tuning::start(&game?.data.base, setting)?,
                    Scope::Ludus => setting.start.clone().unwrap_or_default(),
                };
                match self.edits(setting.scope) {
                    Ok(edits) => row(start.clone(), edits.current(setting, &start), None),
                    Err(error) => row(start.clone(), plain(&start), Some(error)),
                }
            }
        })
    }

    /// Le sicurezze in vigore in ludusd: si vedono e basta.
    pub fn safeguards(&self) -> &[Safeguard] {
        self.daemon_settings.as_ref().and_then(|s| s.as_ref().ok()).map_or(&[], |s| &s.safeguards)
    }

    /// Il comando che cambia una voce di ludusd; `None` come valore la ripristina. Nessun comando = non si può, e `notice` dice perché.
    pub fn ask_setting(&mut self, setting: &Setting, value: Option<Value>) -> Option<Command> {
        self.grip.setting = None;
        let row = self.setting_row(setting)?;
        let done = match (&row.broken, &value) {
            (Some(why), _) => Err(format!("«{}» non si può cambiare: {why}", setting.name)),
            (None, Some(value)) => setting.check(value),
            (None, None) => Ok(()),
        };
        self.told(done).then(|| Command::Setting { setting: setting.id.clone(), value })
    }

    fn edits(&self, scope: Scope) -> Result<Edits, String> {
        let stored = match scope {
            Scope::Ludus => self.settings.as_ref().ok_or(UNREAD)?,
            Scope::Game => &self.game.as_ref().ok_or("nessun gioco aperto")?.data.settings,
        };
        match stored {
            Loaded::Missing => Ok(Edits::default()),
            Loaded::Failed(error) => Err(error.clone()),
            Loaded::Ready(edits) => Ok(edits.clone()),
        }
    }

    /// Cambia una riga sola e la scrive con `write`; una scelta invece diventa una bozza, che si salva con [`Panel::save`] ed è un passo
    /// da annullare. Falso = non è cambiato niente, e `notice` dice perché.
    pub fn set_setting(&mut self, setting: &Setting, value: Value, write: impl FnOnce(Saving) -> Result<(), String>) -> bool {
        let done = self.put(setting, Some(value), write);
        self.told(done)
    }

    /// Torna al valore iniziale, che da lì segue gli aggiornamenti.
    pub fn reset_setting(&mut self, setting: &Setting, write: impl FnOnce(Saving) -> Result<(), String>) -> bool {
        let done = self.put(setting, None, write);
        self.told(done)
    }

    /// Cambia i limiti e li scrive. Se non si possono scrivere restano quelli di prima.
    pub fn edit_limits(&mut self, change: impl FnOnce(&mut Limits), write: impl FnOnce(Saving) -> Result<(), String>) -> bool {
        let change = |l: &mut Limits| {
            change(l);
            Ok(())
        };
        let done = self.put_limits(change, write);
        self.told(done)
    }

    /// Il cursore di un limite si muove: si vede subito, si scrive con [`Panel::release_limits`].
    pub fn drag_limits(&mut self, change: impl FnOnce(&mut Limits)) {
        let Some(game) = self.game.as_mut().filter(|g| g.data.limits.error().is_none()) else { return };
        self.grip.limits.get_or_insert_with(|| game.limits.clone());
        change(&mut game.limits);
    }

    /// Il cursore si lascia. Se non si può scrivere tornano i limiti di prima. Falso = niente di scritto: anche quando in mano non
    /// c'era niente, perché intanto si è aperto un altro gioco.
    pub fn release_limits(&mut self, write: impl FnOnce(Saving) -> Result<(), String>) -> bool {
        let Some(wanted) = self.grip.limits.as_ref().and(self.game.as_ref()).map(|g| g.limits.clone()) else { return false };
        let done = self.put_limits(
            |l| {
                *l = wanted;
                Ok(())
            },
            write,
        );
        self.told(done.map_err(|error| format!("Limiti non salvati: {error}")))
    }

    /// Lo stesso per il cursore di una voce: [`Panel::dragged`] dice dove sta.
    pub fn drag_setting(&mut self, id: &str, value: f64) {
        self.grip.setting = Some((id.to_owned(), value));
    }

    pub fn dragged(&self, id: &str) -> Option<f64> {
        self.grip.setting.as_ref().filter(|(held, _)| held == id).map(|(_, value)| *value)
    }

    pub fn release_setting(&mut self, setting: &Setting, value: Value, write: impl FnOnce(Saving) -> Result<(), String>) -> bool {
        self.grip.setting.take().is_some_and(|(held, _)| held == setting.id) && self.set_setting(setting, value, write)
    }

    pub(crate) fn told(&mut self, done: Result<(), String>) -> bool {
        let ok = done.is_ok();
        self.notice = done.err().or(self.notice.take());
        ok
    }

    fn put(&mut self, setting: &Setting, value: Option<Value>, write: impl FnOnce(Saving) -> Result<(), String>) -> Result<(), String> {
        let row = self.setting_row(setting).ok_or("Prima si apre un gioco.")?;
        if let Some(why) = row.broken {
            return Err(format!("«{}» non si può cambiare: {why}", setting.name));
        }
        // Il valore iniziale non si controlla; una schermata non si tocca da qui nemmeno per ripristinarla.
        if value.is_some() || row.opens().is_some() {
            setting.check(value.as_ref().unwrap_or(&row.start))?;
        }
        let wanted = value.clone().unwrap_or(row.start.clone());
        match setting.place {
            Place::Choices => {
                if self.edit.draft.as_ref().is_some_and(|d| d.kind() == Draft::Turn) {
                    return Err("Un annulla o un ripeti non è ancora finito.".into());
                }
                let done = self.change(|c, _| choose(c, &setting.id, &wanted));
                done.ok_or_else(|| self.notice.take().unwrap_or_default())
            }
            // La scrive ludusd: [`Panel::ask_setting`].
            Place::Daemon => Err(lost(&setting.id)),
            Place::Limits => self.put_limits(|l| set_limit(l, &setting.id, &wanted), write),
            Place::Settings => {
                let mut edits = self.edits(setting.scope)?;
                match value {
                    Some(value) => edits.set(setting, &row.start, value)?,
                    None => edits.reset(&setting.id),
                }
                match (setting.scope, &mut self.game) {
                    (Scope::Ludus, _) => {
                        write(Saving::Ludus(&edits))?;
                        self.settings = Some(Loaded::Ready(edits));
                    }
                    (Scope::Game, Some(game)) => {
                        // Prima di scrivere: due scelte che insieme non stanno in piedi fermerebbero anche la console.
                        tuning::tuned(&game.data.base, &edits)?;
                        write(Saving::Game(&game.id, &edits))?;
                        game.data.settings = Loaded::Ready(edits);
                        self.unsettled();
                    }
                    (Scope::Game, None) => {}
                }
                Ok(())
            }
        }
    }

    fn put_limits(&mut self, change: impl FnOnce(&mut Limits) -> Result<(), String>, write: impl FnOnce(Saving) -> Result<(), String>) -> Result<(), String> {
        let game = self.game.as_mut().ok_or("Prima si apre un gioco.")?;
        if let Some(error) = game.data.limits.error() {
            return Err(format!("Limiti illeggibili, non si possono cambiare: {error}"));
        }
        // Si parte da ciò che è scritto, non da un cursore ancora in mano.
        if let Some(before) = self.grip.limits.take() {
            game.limits = before;
        }
        let mut next = game.limits.clone();
        change(&mut next)?;
        write(Saving::Limits(&game.id, &next))?;
        game.limits = next;
        self.hunt_changed();
        self.replan();
        Ok(())
    }
}
