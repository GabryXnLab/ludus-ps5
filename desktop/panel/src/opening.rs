//! Aprire un gioco e rifare i conti su un inventario nuovo costa da decimi di secondo a secondi: si calcola fuori dal filo della finestra,
//! e un risultato vale solo se nel frattempo non è cambiato ciò da cui parte.

use ludus_gear::Inventory;

use crate::data::{GameData, Loaded};
use crate::state::{Game, Panel};

/// Ciò che si sta calcolando altrove.
#[derive(Clone, Debug, Default)]
pub struct Pending {
    /// Il gioco in apertura.
    opening: Option<String>,
    /// Cresce quando `Panel::game` cambia per altra via: un calcolo partito prima non vale più.
    turn: u64,
    /// Il turno dell'apertura di adesso.
    since: u64,
    /// L'ultimo inventario arrivato e non ancora calcolato: quelli in mezzo non servono.
    fresh: Option<Box<Inventory>>,
    refreshing: bool,
}

/// Un'apertura da fare altrove.
pub struct Opening {
    turn: u64,
    id: String,
}

pub struct Opened {
    turn: u64,
    game: Result<Box<Game>, String>,
}

impl Opening {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn run(self, data: Result<GameData, String>) -> Opened {
        Opened { turn: self.turn, game: data.map(|data| Box::new(Game::new(self.id, data))) }
    }
}

/// I conti da rifare con pezzi nuovi.
pub struct Refresh {
    turn: u64,
    since: u64,
    game: Game,
    inventory: Box<Inventory>,
}

pub struct Refreshed {
    turn: u64,
    since: u64,
    game: Game,
}

impl Refresh {
    pub fn run(mut self) -> Refreshed {
        self.game.data.inventory = Loaded::Ready(*self.inventory);
        self.game.refresh();
        Refreshed { turn: self.turn, since: self.since, game: self.game }
    }
}

impl Panel {
    /// Il gioco in apertura: finché c'è, «nessun gioco» vuol dire «non ancora».
    pub fn opening(&self) -> Option<&str> {
        self.pending.opening.as_deref()
    }

    /// Svuota la finestra e dice cosa calcolare; [`Panel::opened`] ne mostra l'esito.
    pub fn begin(&mut self, id: &str) -> Opening {
        self.detail = None;
        self.edit.clear();
        self.game = None;
        self.notice = None;
        self.pending = Pending { opening: Some(id.to_owned()), turn: self.pending.turn + 1, since: self.pending.turn + 1, ..Default::default() };
        Opening { turn: self.pending.turn, id: id.to_owned() }
    }

    /// Falso se intanto si è aperto altro: l'esito si butta.
    pub fn opened(&mut self, opened: Opened) -> bool {
        if opened.turn != self.pending.turn || self.pending.opening.is_none() {
            return false;
        }
        self.pending.opening = None;
        match opened.game {
            Ok(game) => {
                let data = &game.data;
                let broken = [data.book.error(), data.catalog.error(), data.inventory.error(), data.limits.error(), data.more.error(), data.teams.error()];
                self.notice = broken.into_iter().flatten().next().map(str::to_owned);
                self.game = Some(*game);
            }
            Err(error) => self.notice = Some(error),
        }
        true
    }

    /// Tutto di seguito, dove si può aspettare.
    pub fn open(&mut self, id: &str, data: Result<GameData, String>) {
        let opened = self.begin(id).run(data);
        self.opened(opened);
    }

    /// Pezzi nuovi. Quelli di un gioco che non è più aperto si buttano: riaprendolo si rileggono dal suo file.
    pub(crate) fn arrived(&mut self, game: &str, inventory: Box<Inventory>) {
        if self.opening().or(self.game.as_ref().map(|g| g.id.as_str())) == Some(game) {
            self.pending.fresh = Some(inventory);
        }
    }

    /// I conti da lanciare adesso, uno alla volta.
    pub fn refresh(&mut self) -> Option<Refresh> {
        let game = self.game.as_ref().filter(|_| !self.pending.refreshing)?;
        let inventory = self.pending.fresh.take()?;
        self.pending.refreshing = true;
        Some(Refresh { turn: self.pending.turn, since: self.pending.since, game: game.clone(), inventory })
    }

    pub fn refreshed(&mut self, done: Refreshed) {
        // Di un'apertura precedente si butta tutto: `refreshing` e i pezzi in attesa sono già quelli di adesso.
        let Some(now) = self.game.as_ref().filter(|_| done.since == self.pending.since) else { return };
        self.pending.refreshing = false;
        if done.turn != self.pending.turn {
            // Le scelte sono state salvate intanto: si rifà coi pezzi più nuovi che ci sono.
            if let (None, Loaded::Ready(inventory)) = (&self.pending.fresh, done.game.data.inventory) {
                self.pending.fresh = Some(Box::new(inventory));
            }
            return;
        }
        self.game = Some(Game { limits: now.limits.clone(), ..done.game });
        self.outdated();
        self.reopen();
    }

    /// Il gioco mostrato non è più quello da cui è partito un calcolo in corso.
    pub(crate) fn moved_on(&mut self) {
        self.pending.turn += 1;
    }
}
