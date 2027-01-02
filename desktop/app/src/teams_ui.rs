//! Lo stato locale della sezione «Squadre consigliate» della vista grande: ricerca, pagina e cosa si sta componendo.

use gpui_kit::{AppContext as _, Subscription};
use kosmos::prelude::*;

use crate::studio::Studio;

pub struct TeamsUi {
    pub search: Entity<InputState>,
    pub query: String,
    pub page: usize,
    /// La squadra di cui si stanno cambiando i posti.
    pub editing: Option<String>,
    /// La squadra nuova, un nome per posto.
    pub adding: Option<Vec<Option<String>>>,
    /// Il posto per cui si sta scegliendo un personaggio.
    pub picking: Option<usize>,
    pub find: Entity<InputState>,
    pub find_query: String,
}

impl TeamsUi {
    pub fn new(window: &mut Window, cx: &mut Context<Studio>) -> (Self, [Subscription; 2]) {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Cerca per nome di personaggio…"));
        let find = cx.new(|cx| InputState::new(window, cx).placeholder("Filtra personaggi…"));
        let on_search = cx.subscribe_in(&search, window, |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.teams.query = input.read(cx).value().to_string();
                this.teams.page = 0;
                cx.notify();
            }
        });
        let on_find = cx.subscribe_in(&find, window, |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.teams.find_query = input.read(cx).value().to_string();
                cx.notify();
            }
        });
        let ui = Self { search, query: String::new(), page: 0, editing: None, adding: None, picking: None, find, find_query: String::new() };
        (ui, [on_search, on_find])
    }

    /// Un altro gioco: ciò che si stava componendo non vale più.
    pub fn close(&mut self) {
        (self.editing, self.adding, self.picking, self.page) = (None, None, None, 0);
    }

    /// Apre l'elenco dei personaggi per un posto, col filtro vuoto.
    pub fn pick(&mut self, seat: usize, window: &mut Window, cx: &mut Context<Studio>) {
        self.picking = Some(seat);
        self.find_query.clear();
        self.find.update(cx, |input, cx| {
            input.set_value(String::new(), window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }
}
