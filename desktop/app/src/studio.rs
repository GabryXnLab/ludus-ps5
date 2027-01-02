//! La vista grande: una finestra normale, che può prendere la tastiera. Lo stato dei dati è quello di [`Shell`],
//! mentre qui vive solo lo stato locale della vista (ricerca, filtro, rinomina, trascinamento cursori).

use std::collections::BTreeMap;

use gpui_kit::{AnyWindowHandle, AppContext as _, Styled as _, Subscription, Task, WindowBounds, WindowOptions, div, px, size};
use kosmos::overlays;
use kosmos::prelude::*;
use ludus_panel::compositor;
use ludus_panel::quality::{By, Which};
use ludus_settings::{Kind, Setting};

use crate::shell::{RoleSort, Shell};
use crate::teams_ui::TeamsUi;
use crate::views;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoleFilter {
    #[default]
    All,
    Touched,
    NoGuide,
}

impl RoleFilter {
    pub fn index(self) -> usize {
        match self {
            Self::All => 0,
            Self::Touched => 1,
            Self::NoGuide => 2,
        }
    }

    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::Touched,
            2 => Self::NoGuide,
            _ => Self::All,
        }
    }
}

pub struct Studio {
    pub shell: Entity<Shell>,
    pub search: Entity<InputState>,
    pub query: String,
    pub role_filter: RoleFilter,
    pub role_sort: RoleSort,
    pub role_best_first: bool,
    pub rank_which: Which,
    pub rank_by: By,
    pub rank_best_first: bool,
    pub rank_first_only: bool,
    pub rank_search: Entity<InputState>,
    pub rank_query: String,
    pub rank_page: usize,
    pub renaming: bool,
    pub mode_name: Entity<InputState>,
    /// Valori dei cursori secondarie mentre l'utente trascina: la bozza cambia solo al rilascio.
    pub dragging_weights: BTreeMap<String, f32>,
    pub leads_picker_open: bool,
    pub leads_search: Entity<InputState>,
    pub leads_query: String,
    pub sets_picker_open: bool,
    pub weapons_picker_open: bool,
    pub weapons_search: Entity<InputState>,
    pub weapons_query: String,
    pub settings_search: Entity<InputState>,
    pub settings_query: String,
    pub settings_advanced_open: bool,
    pub settings_list_target: Option<Setting>,
    pub settings_list_input: Entity<InputState>,
    pub worn_open: bool,
    pub teams: TeamsUi,
    pub kept_open: bool,
    last_game: Option<String>,
    last_role: Option<String>,
    last_mode: String,
    _subs: Vec<Subscription>,
}

impl Studio {
    pub fn open(shell: Entity<Shell>, cx: &mut App) -> Task<Result<AnyWindowHandle, String>> {
        // Senza la regola la vista si apre lo stesso, affiancata: lo stream perde lo schermo intero.
        if let Some(Err(error)) = std::env::var_os("XDG_RUNTIME_DIR").map(|dir| compositor::float_studio(dir.as_ref())) {
            eprintln!("vista grande non fluttuante: {error}");
        }
        let options = WindowOptions {
            app_id: Some(compositor::STUDIO.into()),
            window_bounds: Some(WindowBounds::centered(None, kosmos::window_size(size(px(1440.), px(900.))), cx)),
            ..Default::default()
        };
        let opened = gpui_kit::open_window(options, cx, move |window, cx| {
            window.set_window_title("Ludus");
            let studio = cx.new(|cx| Self::new(shell, window, cx));
            overlays::root(studio, window, cx)
        });
        cx.spawn(async move |_| opened.await.map(|(window, _)| window).map_err(|error| format!("{error:#}")))
    }

    fn new(shell: Entity<Shell>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Cerca personaggio…"));
        let rank_search = cx.new(|cx| InputState::new(window, cx).placeholder("Filtra pezzo, personaggio, set o posto…"));
        let mode_name = cx.new(|cx| InputState::new(window, cx).placeholder("Nome modalità"));
        let leads_search = cx.new(|cx| InputState::new(window, cx).placeholder("Filtra pezzi principali…"));
        let weapons_search = cx.new(|cx| InputState::new(window, cx).placeholder("Filtra armi…"));
        let settings_search = cx.new(|cx| InputState::new(window, cx).placeholder("Cerca un'impostazione (anche fra le avanzate)…"));
        // Per le catture.
        let settings_query = std::env::var("LUDUS_DESKTOP_SEARCH").unwrap_or_default();
        settings_search.update(cx, |input, cx| input.set_value(settings_query.clone(), window, cx));
        let settings_list_input = cx.new(|cx| InputState::new(window, cx).placeholder("Scrivi qui…"));

        let sub_closed = cx.on_release(|this, cx| this.shell.update(cx, |shell, cx| shell.studio_closed(cx)));
        let sub_shell = cx.observe(&shell, |_, _, cx| cx.notify());
        let sub_search = cx.subscribe_in(&search, window, |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.query = input.read(cx).value().to_string();
                cx.notify();
            }
        });
        let sub_rank_search = cx.subscribe_in(&rank_search, window, |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.rank_query = input.read(cx).value().to_string();
                this.rank_page = 0;
                cx.notify();
            }
        });
        let sub_leads = cx.subscribe_in(&leads_search, window, |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.leads_query = input.read(cx).value().to_string();
                cx.notify();
            }
        });
        let sub_weapons = cx.subscribe_in(&weapons_search, window, |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.weapons_query = input.read(cx).value().to_string();
                cx.notify();
            }
        });
        let sub_rename = cx.subscribe_in(&mode_name, window, |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                let name = input.read(cx).value().to_string();
                this.commit_rename(&name, cx);
            }
        });
        let sub_settings_search = cx.subscribe_in(&settings_search, window, |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.settings_query = input.read(cx).value().to_string();
                cx.notify();
            }
        });
        let sub_settings_list = cx.subscribe_in(&settings_list_input, window, |this, input, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                let text = input.read(cx).value().to_string();
                this.commit_list_add(&text, window, cx);
            }
        });

        let (teams, [sub_teams, sub_team_find]) = TeamsUi::new(window, cx);

        let (role_sort, role_best_first, rank_which, rank_by, rank_best_first, settings_advanced_open, last_game, last_role, last_mode) = {
            let s = shell.read(cx);
            (
                s.role_sort,
                s.role_best_first,
                s.rank_which,
                s.rank_by,
                s.rank_best_first,
                s.settings_advanced_open,
                s.panel.game.as_ref().map(|g| g.id.clone()),
                s.panel.detail.as_ref().map(|d| d.row.id.clone()),
                s.panel.edit.mode.clone(),
            )
        };

        Self {
            shell,
            search,
            query: String::new(),
            role_filter: RoleFilter::All,
            role_sort,
            role_best_first,
            rank_which,
            rank_by,
            rank_best_first,
            rank_first_only: false,
            rank_search,
            rank_query: String::new(),
            rank_page: 0,
            renaming: false,
            mode_name,
            dragging_weights: BTreeMap::new(),
            leads_picker_open: false,
            leads_search,
            leads_query: String::new(),
            sets_picker_open: false,
            weapons_picker_open: false,
            weapons_search,
            weapons_query: String::new(),
            settings_search,
            settings_query,
            settings_advanced_open,
            settings_list_target: None,
            settings_list_input,
            worn_open: true,
            teams,
            kept_open: false,
            last_game,
            last_role,
            last_mode,
            _subs: vec![
                sub_closed,
                sub_shell,
                sub_search,
                sub_rank_search,
                sub_leads,
                sub_weapons,
                sub_rename,
                sub_settings_search,
                sub_settings_list,
                sub_teams,
                sub_team_find,
            ],
        }
    }

    pub fn begin_rename(&mut self, current: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.renaming = true;
        let current = current.to_owned();
        self.mode_name.update(cx, |input, cx| {
            input.set_value(current, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub fn cancel_rename(&mut self, cx: &mut Context<Self>) {
        self.renaming = false;
        cx.notify();
    }

    pub fn commit_rename(&mut self, name: &str, cx: &mut Context<Self>) {
        let trimmed = name.trim().to_owned();
        self.renaming = false;
        if !trimmed.is_empty() {
            self.shell.update(cx, |shell, cx| shell.edit(|p| p.rename_mode(&trimmed), cx));
        }
        cx.notify();
    }

    pub fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.query.clear();
        self.role_filter = RoleFilter::All;
        self.search.update(cx, |input, cx| input.set_value(String::new(), window, cx));
        cx.notify();
    }

    pub fn clear_rank_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rank_query.clear();
        self.rank_first_only = false;
        self.rank_page = 0;
        self.rank_search.update(cx, |input, cx| input.set_value(String::new(), window, cx));
        cx.notify();
    }

    pub fn clear_settings_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_query.clear();
        self.settings_search.update(cx, |input, cx| input.set_value(String::new(), window, cx));
        cx.notify();
    }

    pub fn begin_list_add(&mut self, setting: Setting, now: String, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_list_target = Some(setting);
        self.settings_list_input.update(cx, |input, cx| {
            input.set_value(now, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub fn cancel_list_add(&mut self, cx: &mut Context<Self>) {
        self.settings_list_target = None;
        cx.notify();
    }

    pub fn commit_list_add(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let trimmed = text.trim().to_owned();
        let Some(setting) = self.settings_list_target.clone() else { return };
        if trimmed.is_empty() {
            self.settings_list_target = None;
            cx.notify();
            return;
        }
        self.settings_list_input.update(cx, |input, cx| input.set_value(String::new(), window, cx));
        self.settings_list_target = None;
        self.shell.update(cx, |shell, cx| {
            if setting.kind == Kind::Text {
                return shell.set_setting(&setting, trimmed.into(), cx);
            }
            let mut items: Vec<String> = shell
                .panel
                .setting_row(&setting)
                .and_then(|r| r.now.value.as_array().cloned())
                .map(|arr| arr.into_iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
                .unwrap_or_default();
            items.push(trimmed);
            shell.set_setting(&setting, serde_json::json!(items), cx);
        });
        cx.notify();
    }

    fn sync_target(&mut self, cx: &App) {
        let s = self.shell.read(cx);
        let game = s.panel.game.as_ref().map(|g| g.id.clone());
        let role = s.panel.detail.as_ref().map(|d| d.row.id.clone());
        let mode = s.panel.edit.mode.clone();
        if game != self.last_game {
            self.rank_page = 0;
            // Una voce nuova per un elenco del gioco di prima non va in quello di adesso.
            self.settings_list_target = None;
            self.teams.close();
            self.last_game = game;
        }
        if role != self.last_role || mode != self.last_mode {
            self.dragging_weights.clear();
            self.renaming = false;
            if role != self.last_role {
                self.leads_picker_open = false;
                self.sets_picker_open = false;
                self.weapons_picker_open = false;
            }
            self.last_role = role;
            self.last_mode = mode;
        }
    }
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_target(cx);
        let k = *Kosmos::get(cx);
        let p = *k.palette();
        let content = views::studio::view(self, window, cx);
        div().size_full().bg(p.bg).text_color(p.fg).font_family(k.theme.fonts.ui).child(content)
    }
}
