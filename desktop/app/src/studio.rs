//! La vista grande: una finestra normale, che può prendere la tastiera. Lo stato dei dati è quello di [`Shell`],
//! mentre qui vive solo lo stato locale della vista (ricerca, filtro, rinomina, trascinamento cursori).

use std::collections::BTreeMap;

use gpui_kit::{AnyWindowHandle, AppContext as _, Styled as _, Subscription, Task, WindowBounds, WindowOptions, div, px, size};
use kosmos::overlays;
use kosmos::prelude::*;
use ludus_panel::compositor;

use crate::shell::Shell;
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
    pub worn_open: bool,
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
        let mode_name = cx.new(|cx| InputState::new(window, cx).placeholder("Nome modalità"));
        let leads_search = cx.new(|cx| InputState::new(window, cx).placeholder("Filtra pezzi principali…"));
        let weapons_search = cx.new(|cx| InputState::new(window, cx).placeholder("Filtra armi…"));

        let sub_closed = cx.on_release(|this, cx| this.shell.update(cx, |shell, cx| shell.studio_closed(cx)));
        let sub_shell = cx.observe(&shell, |_, _, cx| cx.notify());
        let sub_search = cx.subscribe_in(&search, window, |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.query = input.read(cx).value().to_string();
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

        let (last_role, last_mode) = {
            let s = shell.read(cx);
            (s.panel.detail.as_ref().map(|d| d.row.id.clone()), s.panel.edit.mode.clone())
        };

        Self {
            shell,
            search,
            query: String::new(),
            role_filter: RoleFilter::All,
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
            worn_open: false,
            last_role,
            last_mode,
            _subs: vec![sub_closed, sub_shell, sub_search, sub_leads, sub_weapons, sub_rename],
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

    fn sync_target(&mut self, cx: &App) {
        let s = self.shell.read(cx);
        let role = s.panel.detail.as_ref().map(|d| d.row.id.clone());
        let mode = s.panel.edit.mode.clone();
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
