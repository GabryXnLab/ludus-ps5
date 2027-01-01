//! Lo stato della finestra e il ponte coi comandi. Il disegno sta in `views/`.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{AnyWindowHandle, Styled as _, div};
use kosmos::prelude::*;
use kosmos_shell::Expanding;
use ludus_panel::place::{self, Form, Place, Stance};
use ludus_panel::{Command, Executor, Panel, Paths, Update, demo};

use crate::studio::Studio;
use crate::views;

/// Ogni quanto si chiede a ludusd come sta: una pausa data altrove si vede entro un secondo.
const POLL: Duration = Duration::from_secs(1);

pub struct Shell {
    pub panel: Panel,
    pub tab: usize,
    /// La scheda della vista grande: le due finestre ne hanno di diverse.
    pub studio_tab: usize,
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
        let mut shell = Self { panel: Panel::default(), tab: 0, studio_tab: 0, paths, executor, demo, shape, stance: Stance::new(form), studio: None, column: None };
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
        } else {
            Self::poll(cx);
        }
        // Per le catture, coi dati finti e con quelli veri.
        shell.tab = std::env::var("LUDUS_DESKTOP_TAB").ok().and_then(|t| t.parse().ok()).unwrap_or(0);
        shell.studio_tab = shell.tab;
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
                // Pezzi arrivati mentre si apriva.
                shell.recount(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Ciò che le variabili d'ambiente chiedono di mostrare appena aperto il primo gioco: serve alle catture.
    fn arrange(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            let search = demo::search(&self.panel);
            self.panel.apply(Update::Activity(search));
        }
        if let Ok(role) = std::env::var("LUDUS_DESKTOP_ROLE") {
            self.panel.select(Some(&role));
        }
        if let Ok(mode) = std::env::var("LUDUS_DESKTOP_MODE") {
            self.panel.edit.mode = mode;
        }
        if std::env::var_os("LUDUS_DESKTOP_DRAFT").is_some() {
            demo::draft(&mut self.panel);
            self.compute(cx);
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

    pub fn change_limits(&mut self, change: impl FnOnce(&mut ludus_gear::upgrade::Limits), cx: &mut Context<Self>) {
        if let Some(game) = &mut self.panel.game {
            change(&mut game.limits);
            cx.notify();
        }
    }

    /// Al rilascio del cursore, non a ogni passo.
    pub fn save_limits(&mut self, cx: &mut Context<Self>) {
        if let Some(game) = self.panel.game.as_ref().filter(|_| !self.demo)
            && let Err(error) = self.paths.save_limits(&game.id, &game.limits)
        {
            self.panel.notice = Some(format!("Limiti non salvati: {error}"));
            cx.notify();
        }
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
