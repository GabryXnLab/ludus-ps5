//! Cambiare ciò che Ludus vuole da un personaggio. Ogni modifica è una bozza: si calcola cosa cambierebbe fuori dal filo della
//! finestra ([`Job`]), e solo dopo si può salvare. Annulla e ripeti passano dallo stesso calcolo.

use ludus_gear::choices::{BASE, Field, Scope, TeamStrength, Value};
use ludus_gear::effect::{Effect, Side, effect};
use ludus_gear::{Book, Choices, RoleGuide};

use crate::data::Loaded;
use crate::state::{Game, Panel};

#[derive(Clone, Debug, Default)]
pub struct Edit {
    /// La modalità che si sta guardando; non è per forza quella in uso.
    pub mode: String,
    pub draft: Option<Draft>,
    /// Cresce a ogni cambio: il risultato di un calcolo vecchio non vale più.
    turn: u64,
}

impl Edit {
    /// Un altro gioco. Il turno non riparte da zero: un calcolo di quello di prima, ancora in volo, varrebbe per questo.
    pub(crate) fn clear(&mut self) {
        *self = Self { turn: self.turn + 1, ..Default::default() };
    }
}

#[derive(Clone, Debug)]
pub struct Draft {
    /// Il libro come sarà dopo.
    next: Book,
    kind: Kind,
    asked: bool,
    outcome: Option<Box<Outcome>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Change,
    /// Annulla o ripeti: si salva da sé appena il calcolo è pronto.
    Turn,
}

impl Draft {
    pub fn choices(&self) -> &Choices {
        &self.next.now
    }

    pub(crate) fn book(&self) -> &Book {
        &self.next
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// Assente = si sta ancora calcolando.
    pub fn effect(&self) -> Option<&Effect> {
        self.outcome.as_ref().map(|o| &o.effect)
    }

    /// Il gioco come sarà dopo aver salvato.
    pub fn game(&self) -> Option<&Game> {
        self.outcome.as_ref().map(|o| &o.game)
    }
}

/// Un calcolo da fare altrove: porta con sé tutto ciò che gli serve.
pub struct Job {
    turn: u64,
    game: Game,
    next: Book,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    turn: u64,
    effect: Effect,
    game: Game,
}

impl Job {
    pub fn run(self) -> Outcome {
        let mut after = self.game.clone();
        let more = self.game.data.more.ready().map_or(&[][..], Vec::as_slice);
        let now = self.game.data.book.ready().map(|b| b.now.guides(more)).unwrap_or_else(|| more.to_vec());
        let next = self.next.now.guides(more);
        // Senza un'altra fonte non ci sono guide in più: quelle scritte solo dall'utente sono già nel catalogo.
        let (was, then) = if more.is_empty() { (&[][..], &[][..]) } else { (&now[..], &next[..]) };
        after.data.book = Loaded::Ready(self.next);
        after.choose();
        let effect = match (self.game.data.catalog.ready(), after.data.catalog.ready(), after.data.inventory.ready()) {
            (Some(before), Some(new), Some(inventory)) => effect(
                &after.data.profile,
                inventory,
                Side { catalog: before, more: was, others: &self.game.others() },
                Side { catalog: new, more: then, others: &after.others() },
                after.limits.min_chance,
            ),
            _ => Effect::default(),
        };
        Outcome { turn: self.turn, effect, game: after }
    }
}

impl Game {
    /// Le scelte salvate. `Err` = illeggibili: non si cambia niente, perché salvare le cancellerebbe.
    pub fn book(&self) -> Result<Book, String> {
        match &self.data.book {
            Loaded::Failed(error) => Err(format!("Scelte illeggibili, non si possono cambiare: {error}")),
            Loaded::Missing => Ok(Book::default()),
            Loaded::Ready(book) => Ok(book.clone()),
        }
    }

    pub(crate) fn calculated(&self, role: &str) -> Option<&RoleGuide> {
        self.calculated.iter().find(|g| g.role == role)
    }
}

impl Panel {
    /// Le scelte come si vedono adesso: la bozza, o quelle salvate.
    pub fn choices(&self) -> Choices {
        let saved = || self.game.as_ref()?.data.book.ready().map(|b| b.now.clone());
        self.edit.draft.as_ref().map(|d| d.next.now.clone()).or_else(saved).unwrap_or_default()
    }

    /// Cambia la bozza. Un cambio rifiutato lascia tutto com'era e dice perché.
    pub(crate) fn change<T>(&mut self, act: impl FnOnce(&mut Choices, &Game) -> Result<T, String>) -> Option<T> {
        let game = self.game.as_ref()?;
        // Un annulla in corso si perderebbe sotto la modifica nuova.
        if self.edit.draft.as_ref().is_some_and(|d| d.kind == Kind::Turn) {
            return None;
        }
        let mut next = self.choices();
        let done = game.book().and_then(|book| Ok((act(&mut next, game)?, book)));
        let (value, mut book) = match done {
            Ok(done) => done,
            Err(error) => {
                self.notice = Some(error);
                return None;
            }
        };
        let changed = book.commit(next);
        self.start(changed.then_some((book, Kind::Change)));
        Some(value)
    }

    fn start(&mut self, draft: Option<(Book, Kind)>) {
        self.edit.turn += 1;
        self.edit.draft = draft.map(|(next, kind)| Draft { next, kind, asked: false, outcome: None });
        self.aims_changed();
    }

    /// Il personaggio aperto e la modalità che si guarda.
    fn target(&self) -> Option<(String, String)> {
        Some((self.detail.as_ref()?.row.id.clone(), self.edit.mode.clone()))
    }

    pub fn set(&mut self, value: Value) {
        let Some((role, mode)) = self.target() else { return };
        self.change(|c, game| c.set(&role, &mode, value, game.calculated(&role)));
    }

    /// I pezzi buoni per il posto principale, per nome senza l'aspetto: vale ogni aspetto di quelli scelti.
    pub fn set_leads(&mut self, names: &[String]) {
        let Some(game) = &self.game else { return };
        self.set(Value::Leads(game.with_looks(names)));
    }

    /// Un solo valore torna al principio.
    pub fn reset(&mut self, field: &Field) {
        let Some((role, mode)) = self.target() else { return };
        self.change(|c, _| Ok(c.reset(&role, &mode, field)));
    }

    pub fn reset_mode(&mut self) {
        let Some((role, mode)) = self.target() else { return };
        self.change(|c, _| Ok(c.reset_mode(&role, &mode)));
    }

    /// Via anche le altre modalità.
    pub fn reset_role(&mut self) {
        let Some((role, _)) = self.target() else { return };
        self.change(|c, _| Ok(c.reset_role(&role)));
        self.settle_mode();
    }

    /// Per quali personaggi si giudica se un pezzo va tenuto.
    pub fn set_scope(&mut self, scope: Scope) {
        self.change(|c, _| {
            c.scope = scope;
            Ok(())
        });
    }

    /// Come la forza dei membri fa quella della squadra.
    pub fn set_team_strength(&mut self, by: TeamStrength) {
        self.change(|c, _| {
            c.team_strength = by;
            Ok(())
        });
    }

    pub fn reset_all(&mut self) {
        self.change(|c, _| Ok(*c = Choices::default()));
        self.settle_mode();
    }

    /// Una modalità nuova, copia di quella che si guarda, e la si apre.
    pub fn add_mode(&mut self, name: Option<&str>) {
        let Some((role, mode)) = self.target() else { return };
        let made = self.change(|c, _| {
            let taken: Vec<String> = c.modes(&role).into_iter().map(|m| m.1).collect();
            let free = || (2..).map(|n| format!("Modalità {n}")).find(|n| !taken.contains(n)).unwrap_or_default();
            c.add_mode(&role, &name.map_or_else(free, str::to_owned), &mode)
        });
        if let Some(id) = made {
            self.edit.mode = id;
        }
    }

    pub fn rename_mode(&mut self, name: &str) {
        let Some((role, mode)) = self.target() else { return };
        self.change(|c, _| c.rename_mode(&role, &mode, name));
    }

    pub fn remove_mode(&mut self) {
        let Some((role, mode)) = self.target() else { return };
        self.change(|c, _| c.remove_mode(&role, &mode));
        self.settle_mode();
    }

    pub fn use_mode(&mut self) {
        let Some((role, mode)) = self.target() else { return };
        self.change(|c, _| c.use_mode(&role, &mode));
    }

    /// La modalità in uso torna a sceglierla il calcolo.
    pub fn free_mode(&mut self) {
        let Some((role, _)) = self.target() else { return };
        self.change(|c, _| Ok(c.free_mode(&role)));
    }

    /// La modalità che si guardava può non esserci più.
    pub(crate) fn settle_mode(&mut self) {
        let Some((role, mode)) = self.target() else { return };
        let modes = self.choices().modes(&role);
        if !modes.iter().any(|m| m.0 == mode) {
            self.edit.mode = modes.first().map_or(BASE.to_owned(), |m| m.0.clone());
        }
    }

    /// Falso, e dice perché, se cambiando gioco si perderebbe una bozza.
    pub fn can_leave(&mut self) -> bool {
        let free = self.edit.draft.is_none();
        if !free {
            self.notice = Some("C'è una modifica non salvata: salvala o buttala prima di cambiare gioco.".into());
        }
        free
    }

    pub fn discard(&mut self) {
        self.start(None);
        self.settle_mode();
    }

    pub fn can_undo(&self) -> bool {
        self.edit.draft.is_none() && self.saved().is_some_and(Book::can_undo)
    }

    pub fn can_redo(&self) -> bool {
        self.edit.draft.is_none() && self.saved().is_some_and(Book::can_redo)
    }

    fn saved(&self) -> Option<&Book> {
        self.game.as_ref()?.data.book.ready()
    }

    pub fn undo(&mut self) {
        self.turn(Book::undo);
    }

    pub fn redo(&mut self) {
        self.turn(Book::redo);
    }

    fn turn(&mut self, act: fn(&mut Book) -> bool) {
        if self.edit.draft.is_some() {
            return;
        }
        let Some(mut book) = self.saved().cloned() else { return };
        if act(&mut book) {
            self.start(Some((book, Kind::Turn)));
        }
    }

    /// Il calcolo da lanciare adesso, una volta sola per ogni bozza.
    pub fn job(&mut self) -> Option<Job> {
        let turn = self.edit.turn;
        let draft = self.edit.draft.as_mut().filter(|d| !d.asked)?;
        draft.asked = true;
        Some(Job { turn, game: self.game.clone()?, next: draft.next.clone() })
    }

    /// Rende vero se ora va salvato senza chiedere: era un annulla o un ripeti.
    pub fn computed(&mut self, outcome: Outcome) -> bool {
        let current = outcome.turn == self.edit.turn;
        let Some(draft) = self.edit.draft.as_mut().filter(|_| current) else { return false };
        draft.outcome = Some(Box::new(outcome));
        draft.kind == Kind::Turn
    }

    pub fn can_save(&self) -> bool {
        self.edit.draft.as_ref().is_some_and(|d| d.outcome.is_some())
    }

    /// Salva con `write` e poi mostra il risultato già calcolato. Se non si scrive, la bozza resta.
    pub fn save(&mut self, write: impl FnOnce(&str, &Book) -> Result<(), String>) {
        let Some(game) = &self.game else { return };
        let Some(draft) = self.edit.draft.take_if(|d| d.outcome.is_some()) else { return };
        if let Err(error) = write(&game.id, &draft.next) {
            self.notice = Some(format!("Scelte non salvate: {error}"));
            // Un annulla non riuscito non resta a metà: si torna a ciò che è salvato.
            self.edit.draft = Some(draft).filter(|d| d.kind == Kind::Change);
            return;
        }
        let (limits, settings, kept) = (game.limits.clone(), game.data.settings.clone(), game.data.kept.clone());
        self.game = draft.outcome.map(|o| Game { limits, ..o.game });
        self.game.iter_mut().for_each(|g| (g.data.settings, g.data.kept) = (settings.clone(), kept.clone()));
        self.edit.turn += 1;
        self.moved_on();
        self.reopen();
    }

    /// L'inventario è cambiato sotto la bozza: l'effetto va rifatto.
    pub(crate) fn outdated(&mut self) {
        self.edit.turn += 1;
        if let Some(draft) = &mut self.edit.draft {
            (draft.asked, draft.outcome) = (false, None);
        }
    }
}
