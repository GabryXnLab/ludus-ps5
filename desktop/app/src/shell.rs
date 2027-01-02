//! Lo stato della finestra e il ponte coi comandi. Il disegno sta in `views/`.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{AnyWindowHandle, Styled as _, div};
use kosmos::prelude::*;
use kosmos_shell::Expanding;
use ludus_gear::upgrade::Limits;
use ludus_panel::kept::KeptRow;
use ludus_panel::place::{self, Form, Place, Stance};
use ludus_panel::quality::{By, Which};
use ludus_panel::settings::{Saving, Screen};
use ludus_panel::{Command, Executor, Loaded, Panel, Paths, Update, demo};
use ludus_settings::{Place as Kept, Setting};
use serde_json::Value;

use crate::studio::Studio;
use crate::views;

/// Ordinamento dell'elenco personaggi: per qualità dell'equipaggiamento o per fortuna nelle secondarie.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoleSort {
    #[default]
    Quality,
    Luck,
}

impl RoleSort {
    pub fn index(self) -> usize {
        match self {
            Self::Quality => 0,
            Self::Luck => 1,
        }
    }

    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::Luck,
            _ => Self::Quality,
        }
    }
}

/// Ogni quanto si chiede a ludusd come sta: una pausa data altrove si vede entro un secondo.
const POLL: Duration = Duration::from_secs(1);

pub struct Shell {
    pub panel: Panel,
    pub tab: usize,
    /// La scheda della vista grande: le due finestre ne hanno di diverse.
    pub studio_tab: usize,
    /// Ordinamento dell'elenco personaggi (colonna 480 e punto di partenza della vista grande).
    pub role_sort: RoleSort,
    pub role_best_first: bool,
    /// Stato della classifica pezzi nella colonna 480 (e valori iniziali per le catture).
    pub rank_which: Which,
    pub rank_by: By,
    pub rank_best_first: bool,
    pub rank_page: usize,
    /// Stato locale della pagina «Impostazioni» nella colonna da 480 px (senza tastiera).
    pub settings_advanced_open: bool,
    pub settings_only_mine: bool,
    paths: Paths,
    executor: Arc<dyn Executor>,
    demo: bool,
    /// Assente nella finestra normale, che non cambia misura.
    pub shape: Option<Expanding>,
    stance: Stance,
    /// La vista grande, se è aperta.
    studio: Option<AnyWindowHandle>,
    /// La finestra della colonna, finché la vista grande è aperta.
    column: Option<AnyWindowHandle>,
}

impl Shell {
    pub fn new(paths: Paths, executor: Arc<dyn Executor>, demo: bool, shape: Option<Expanding>, form: Form, cx: &mut Context<Self>) -> Self {
        let flag = |name: &str| std::env::var(name).ok().is_some_and(|v| !v.is_empty() && v != "0");
        let role_sort = match std::env::var("LUDUS_DESKTOP_ROLE_SORT").as_deref() {
            Ok("luck") => RoleSort::Luck,
            _ => RoleSort::Quality,
        };
        let rank_which = match std::env::var("LUDUS_DESKTOP_RANK_WHICH").as_deref() {
            Ok("free") => Which::Free,
            Ok("all") => Which::All,
            _ => Which::Worn,
        };
        let rank_by = match std::env::var("LUDUS_DESKTOP_RANK_BY").as_deref() {
            Ok("luck") => By::Luck,
            _ => By::Score,
        };
        let mut shell = Self {
            panel: Panel::default(),
            tab: 0,
            studio_tab: 0,
            role_sort,
            role_best_first: flag("LUDUS_DESKTOP_ROLE_BEST"),
            rank_which,
            rank_by,
            rank_best_first: flag("LUDUS_DESKTOP_RANK_BEST"),
            rank_page: 0,
            settings_advanced_open: flag("LUDUS_DESKTOP_ADVANCED"),
            settings_only_mine: false,
            paths,
            executor,
            demo,
            shape,
            stance: Stance::new(form),
            studio: None,
            column: None,
        };
        shell.panel.settings = Some(if demo { Loaded::Missing } else { shell.paths.load_settings(None) });
        match shell.paths.list() {
            Ok(games) => shell.panel.games = games,
            Err(error) => shell.panel.notice = Some(error),
        }
        let asked = std::env::var("LUDUS_DESKTOP_GAME").ok();
        if let Some(first) = shell.panel.games.iter().find(|g| Some(&g.id) == asked.as_ref()).or(shell.panel.games.iter().find(|g| g.error.is_none())).or(shell.panel.games.first()) {
            let id = first.id.clone();
            shell.load(&id, true, cx);
        }
        if demo {
            shell.panel.apply(Update::Daemon(demo::status(false)));
            shell.panel.apply(Update::Settings(Ok(Box::new(demo::settings(&Default::default())))));
        } else {
            Self::poll(cx);
        }
        // Per le catture, coi dati finti e con quelli veri.
        let (tab, studio_tab) = match std::env::var("LUDUS_DESKTOP_TAB").as_deref() {
            Ok("impostazioni") => (4, 4),
            Ok("limiti") => (3, 5),
            Ok(t) => {
                let n = t.parse().unwrap_or(0);
                (n, n)
            }
            Err(_) => (0, 0),
        };
        shell.tab = tab;
        shell.studio_tab = studio_tab;
        shell
    }

    fn poll(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            while let Ok(done) = this.update(cx, |shell, cx| shell.run(Command::Status, cx)) {
                // La domanda dopo parte solo a risposta arrivata: un ludusd muto non accumula fili.
                let _ = done.recv().await;
                cx.background_executor().timer(POLL).await;
            }
        })
        .detach();
    }

    /// Il gioco scelto a mano: una bozza aperta non si perde.
    pub fn change_game(&mut self, game: &str, cx: &mut Context<Self>) {
        if self.panel.can_leave() {
            self.rank_page = 0;
            self.load(game, false, cx);
        }
        cx.notify();
    }

    /// Ogni cambio alla bozza passa di qui: dopo, parte il calcolo del suo effetto.
    pub fn edit(&mut self, act: impl FnOnce(&mut Panel), cx: &mut Context<Self>) {
        self.panel.notice = None;
        act(&mut self.panel);
        self.compute(cx);
        cx.notify();
    }

    /// Apre «Builda e migliora» su un personaggio, in entrambe le finestre. Non spende: mostra la proposta.
    pub fn improve_role(&mut self, role: &str, cx: &mut Context<Self>) {
        self.panel.open_improve(role);
        (self.tab, self.studio_tab) = (0, 0);
        self.replan(cx);
        cx.notify();
    }

    /// Chi prestare e chi no.
    pub fn change_others(&mut self, change: impl FnOnce(&mut ludus_gear::improve::Others), cx: &mut Context<Self>) {
        self.panel.change_others(change);
        self.replan(cx);
        cx.notify();
    }

    fn replan(&mut self, cx: &mut Context<Self>) {
        self.hunt(cx);
        let Some(job) = self.panel.plan_job() else { return };
        let work = cx.background_executor().spawn(async move { job.run() });
        cx.spawn(async move |this, cx| {
            let done = work.await;
            let _ = this.update(cx, |shell, cx| {
                shell.panel.planned(done);
                // Qualcosa è cambiato mentre si calcolava.
                shell.replan(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Cosa farmare, coi tentativi di ognuno: secondi, fuori da qui.
    fn hunt(&mut self, cx: &mut Context<Self>) {
        let Some(job) = self.panel.hunt_job() else { return };
        let work = cx.background_executor().spawn(async move { job.run() });
        cx.spawn(async move |this, cx| {
            let done = work.await;
            let _ = this.update(cx, |shell, cx| {
                shell.panel.hunted(done);
                shell.see_calls();
                // Qualcosa è cambiato mentre si calcolava.
                shell.hunt(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Gli avvisi contano come visti solo dove si leggono: a icona e a barra non ci sono.
    fn see_calls(&mut self) {
        let form = if self.shape.is_some() { self.stance.form() } else { self.stance.chosen() };
        if self.studio.is_none() && form != Form::Expanded {
            return;
        }
        let (paths, demo) = (&self.paths, self.demo);
        self.panel.calls_shown(|game, noticed| if demo { Ok(()) } else { paths.save_noticed(game, noticed) });
    }

    fn compute(&mut self, cx: &mut Context<Self>) {
        let Some(job) = self.panel.job() else { return };
        let work = cx.background_executor().spawn(async move { job.run() });
        cx.spawn(async move |this, cx| {
            let outcome = work.await;
            let _ = this.update(cx, |shell, cx| {
                // Annulla e ripeti si salvano da sé.
                if shell.panel.computed(outcome) {
                    shell.save_choices(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn save_choices(&mut self, cx: &mut Context<Self>) {
        let (paths, demo) = (&self.paths, self.demo);
        self.panel.save(|game, book| if demo { Ok(()) } else { paths.save_choices(game, book) });
        self.replan(cx);
        cx.notify();
    }

    /// Apre la vista grande, o porta davanti quella che c'è già.
    pub fn open_studio(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raised = self.studio.is_some_and(|w| w.update(cx, |_, window, _| window.activate_window()).is_ok());
        if raised {
            self.stance.studio_opened();
            self.reshape(window, cx);
            return;
        }
        let (opened, column) = (Studio::open(cx.entity(), cx), window.window_handle());
        cx.spawn(async move |this, cx| {
            let opened = opened.await;
            let _ = this.update(cx, |shell, cx| {
                match opened {
                    Ok(window) => {
                        shell.studio = Some(window);
                        shell.stance.studio_opened();
                        Self::reshape_later(column, cx);
                        shell.column = Some(column);
                        shell.see_calls();
                    }
                    Err(error) => shell.panel.notice = Some(format!("Vista grande non aperta: {error:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// La vista grande si è chiusa: la colonna torna com'era.
    pub fn studio_closed(&mut self, cx: &mut Context<Self>) {
        self.studio = None;
        self.stance.studio_closed();
        if let Some(column) = self.column.take() {
            Self::reshape_later(column, cx);
        }
    }

    /// Da fuori dalla finestra della colonna, a stato libero: la sua finestra serve per cambiarle misura.
    fn reshape_later(column: AnyWindowHandle, cx: &mut Context<Self>) {
        let shell = cx.entity();
        cx.defer(move |cx| {
            let _ = column.update(cx, |_, window, cx| shell.update(cx, |shell, cx| shell.reshape(window, cx)));
        });
    }

    /// Legge e calcola fuori dal filo della finestra: con migliaia di pezzi ci vogliono decimi di secondo.
    fn load(&mut self, game: &str, first: bool, cx: &mut Context<Self>) {
        let (opening, paths, demo) = (self.panel.begin(game), self.paths.clone(), self.demo);
        let work = cx.background_executor().spawn(async move {
            let data = paths.load(opening.id()).map(|d| if demo { demo::data(d.profile) } else { d });
            opening.run(data)
        });
        cx.spawn(async move |this, cx| {
            let opened = work.await;
            let _ = this.update(cx, |shell, cx| {
                if shell.panel.opened(opened) && first {
                    shell.arrange(cx);
                }
                shell.hunt(cx);
                // Pezzi arrivati mentre si apriva.
                shell.recount(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Ciò che le variabili d'ambiente chiedono di mostrare appena aperto il primo gioco: serve alle catture.
    fn arrange(&mut self, cx: &mut Context<Self>) {
        if let Ok(role) = std::env::var("LUDUS_DESKTOP_ROLE") {
            self.panel.select(Some(&role));
        }
        if self.demo && std::env::var_os("LUDUS_DESKTOP_CAPS").is_some() {
            demo::caps(&mut self.panel);
        }
        if let Ok(stage) = std::env::var("LUDUS_DESKTOP_IMPROVE") {
            self.pose(&stage, cx);
        }
        if let Ok(mode) = std::env::var("LUDUS_DESKTOP_MODE") {
            self.panel.edit.mode = mode;
        }
        if std::env::var_os("LUDUS_DESKTOP_DRAFT").is_some() {
            demo::draft(&mut self.panel);
            self.compute(cx);
        }
    }

    /// «Migliora» prima, durante e dopo, per le catture. Anche se qui il comando risulta pronto, l'esecutore vero rifiuta ciò che non è registrato.
    fn pose(&mut self, stage: &str, cx: &mut Context<Self>) {
        let Some(role) = self.panel.detail.as_ref().map(|d| d.row.id.clone()) else { return };
        self.panel.others.take = std::env::var_os("LUDUS_DESKTOP_TAKE").is_some();
        self.panel.open_improve(&role);
        if stage == "vero" {
            return self.replan(cx);
        }
        self.panel.game.iter_mut().for_each(|g| g.data.missing = Default::default());
        if let Some(job) = self.panel.plan_job() {
            self.panel.planned(job.run());
        }
        let Some(journal) = (stage != "prima").then(|| demo::journal(&self.panel, stage == "fine")).flatten() else { return };
        self.panel.apply(Update::Journal { game: journal.order.game.clone(), journal: Some(Box::new(journal)) });
        if stage == "durante" {
            self.panel.apply(Update::Activity(ludus_panel::state::Activity::Improving { stopping: false }));
        }
    }

    /// I conti sull'ultimo inventario arrivato, uno alla volta; finito uno, quello dopo.
    fn recount(&mut self, cx: &mut Context<Self>) {
        let Some(job) = self.panel.refresh() else { return };
        let work = cx.background_executor().spawn(async move { job.run() });
        cx.spawn(async move |this, cx| {
            let done = work.await;
            let _ = this.update(cx, |shell, cx| {
                shell.panel.refreshed(done);
                // Pezzi nuovi sotto una bozza: il suo effetto va rifatto.
                shell.compute(cx);
                shell.replan(cx);
                shell.recount(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        self.panel.notice = None;
        self.run(command, cx);
        cx.notify();
    }

    /// Un filo per comando; il canale reso si chiude quando il comando è finito e tutto è stato applicato.
    fn run(&mut self, command: Command, cx: &mut Context<Self>) -> async_channel::Receiver<()> {
        let (updates, arrived) = async_channel::unbounded();
        let (finished, done) = async_channel::bounded(1);
        let executor = self.executor.clone();
        std::thread::spawn(move || {
            executor.run(command, &|update| {
                let _ = updates.try_send(update);
            })
        });
        cx.spawn(async move |this, cx| {
            while let Ok(update) = arrived.recv().await {
                let applied = this.update(cx, |shell, cx| {
                    shell.panel.apply(update);
                    shell.recount(cx);
                    shell.replan(cx);
                    cx.notify();
                });
                if applied.is_err() {
                    break;
                }
            }
            drop(finished);
        })
        .detach();
        done
    }

    pub fn set_form(&mut self, form: Form, window: &mut Window, cx: &mut Context<Self>) {
        self.stance.choose(form);
        self.reshape(window, cx);
        self.save_place(cx);
    }

    fn reshape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(shape) = &mut self.shape {
            shape.set_form(surface_form(self.stance.form()), window, cx);
        }
        self.see_calls();
        cx.notify();
    }

    /// Forma e posizione dell'icona, per il prossimo avvio.
    pub fn save_place(&mut self, cx: &mut Context<Self>) {
        let Some(shape) = self.shape.as_ref().filter(|_| !self.demo) else { return };
        let at = shape.position();
        if let Err(error) = self.paths.save_place(&Place { form: self.stance.chosen(), icon: Some((at.x.as_f32(), at.y.as_f32())) }) {
            self.panel.notice = Some(format!("Posizione non salvata: {error}"));
            cx.notify();
        }
    }

    /// Apre la vista grande su una scheda precisa, o la porta davanti.
    pub fn open_studio_tab(&mut self, tab: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.studio_tab = tab;
        self.open_studio(window, cx);
        cx.notify();
    }

    /// Un'azione che scrive impostazioni o limiti; in demo non si scrive nessun file. Poi riparte ciò che ne dipende.
    fn write(&mut self, act: impl FnOnce(&mut Panel, &dyn Fn(Saving) -> Result<(), String>), cx: &mut Context<Self>) {
        self.panel.notice = None;
        let (paths, demo) = (&self.paths, self.demo);
        act(&mut self.panel, &|what| if demo { Ok(()) } else { paths.save_settings(what) });
        self.compute(cx);
        self.replan(cx);
        // Un'impostazione o un pezzo tenuto fa rifare i conti.
        self.recount(cx);
        cx.notify();
    }

    /// Tiene comunque un pezzo, o smette.
    pub fn keep(&mut self, gear: &str, on: bool, cx: &mut Context<Self>) {
        self.write(|p, write| _ = p.keep(gear, on, write), cx);
    }

    pub fn drop_kept(&mut self, row: &KeptRow, cx: &mut Context<Self>) {
        self.write(|p, write| _ = p.drop_kept(row, write), cx);
    }

    /// Cambia un'impostazione del catalogo.
    pub fn set_setting(&mut self, setting: &Setting, value: Value, cx: &mut Context<Self>) {
        if setting.place == Kept::Daemon {
            return self.ask_setting(setting, Some(value), cx);
        }
        self.write(|p, write| _ = p.set_setting(setting, value, write), cx);
    }

    /// Riporta un'impostazione al valore consigliato.
    pub fn reset_setting(&mut self, setting: &Setting, cx: &mut Context<Self>) {
        if setting.place == Kept::Daemon {
            return self.ask_setting(setting, None, cx);
        }
        self.write(|p, write| _ = p.reset_setting(setting, write), cx);
    }

    /// Una voce custodita da ludusd: la scrive lui, e la finestra non aspetta.
    fn ask_setting(&mut self, setting: &Setting, value: Option<Value>, cx: &mut Context<Self>) {
        self.panel.notice = None;
        if let Some(command) = self.panel.ask_setting(setting, value) {
            self.run(command, cx);
        }
        cx.notify();
    }

    /// Il cursore di un'impostazione si muove, e si lascia.
    pub fn drag_setting(&mut self, id: &str, value: f64, cx: &mut Context<Self>) {
        self.panel.drag_setting(id, value);
        cx.notify();
    }

    pub fn release_setting(&mut self, setting: &Setting, value: Value, cx: &mut Context<Self>) {
        if setting.place == Kept::Daemon {
            // Il rilascio può arrivare senza niente in mano, come per le altre.
            return if self.panel.dragged(&setting.id).is_some() { self.ask_setting(setting, Some(value), cx) };
        }
        self.write(|p, write| _ = p.release_setting(setting, value, write), cx);
    }

    /// Cambia i limiti con salvataggio immediato (stato risorsa, tetto 24h, livellamenti).
    pub fn edit_limits(&mut self, change: impl FnOnce(&mut Limits), cx: &mut Context<Self>) {
        self.write(|p, write| _ = p.edit_limits(change, write), cx);
    }

    /// Il cursore di un limite si muove, e si lascia: si scrive solo al rilascio.
    pub fn drag_limits(&mut self, change: impl FnOnce(&mut Limits), cx: &mut Context<Self>) {
        self.panel.drag_limits(change);
        cx.notify();
    }

    pub fn release_limits(&mut self, cx: &mut Context<Self>) {
        self.write(|p, write| _ = p.release_limits(write), cx);
    }

    /// Porta alla schermata dichiarata da una voce del catalogo, nella finestra da cui si preme.
    pub fn open_screen(&mut self, screen: Screen, in_studio: bool, window: &mut Window, cx: &mut Context<Self>) {
        match (screen, in_studio) {
            (Screen::Limits, true) => self.studio_tab = 5,
            (Screen::Limits, false) => self.tab = 3,
            (Screen::Role, true) => self.studio_tab = 0,
            (Screen::Role, false) => self.tab = 0,
            (Screen::Squads, true) => self.studio_tab = 2,
            // La colonna stretta non ha queste schede: si apre la vista grande.
            (Screen::Squads, false) => self.open_studio_tab(2, window, cx),
            (Screen::Ranking, true) => self.studio_tab = 3,
            (Screen::Ranking, false) => self.open_studio_tab(3, window, cx),
            (Screen::Farm, true) => self.studio_tab = 1,
            (Screen::Farm, false) => self.open_studio_tab(1, window, cx),
        }
        cx.notify();
    }
}

/// La stessa forma, per la superficie di Kosmos.
pub fn surface_form(form: place::Form) -> kosmos_shell::Form {
    match form {
        place::Form::Icon => kosmos_shell::Form::Icon,
        place::Form::Compact => kosmos_shell::Form::Compact,
        place::Form::Expanded => kosmos_shell::Form::Expanded,
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let k = *Kosmos::get(cx);
        let p = *k.palette();
        if let Some(shape) = &mut self.shape {
            shape.settle(window, cx);
        }
        // La finestra normale non cambia misura: a icona non si riduce.
        let form = if self.shape.is_some() { self.stance.form() } else { self.stance.chosen() };
        let content = match form {
            Form::Icon => views::icon::view(self, cx),
            Form::Compact => views::compact::view(self, cx),
            Form::Expanded => views::expanded::view(self, cx),
        };
        // Sotto non c'è una finestra: il fondo e i caratteri sono suoi.
        let body = div().size_full().overflow_hidden();
        let body = match form {
            Form::Icon => body.rounded_full().border_2().border_color(views::icon::look(self).1.color(&p)),
            _ => body.rounded(k.theme.shape.r_xl).border_1().border_color(p.line_strong),
        };
        body
            .bg(p.bg)
            .text_color(p.fg)
            .font_family(k.theme.fonts.ui)
            .child(content)
    }
}
