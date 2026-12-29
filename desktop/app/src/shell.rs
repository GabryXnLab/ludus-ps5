//! Lo stato della finestra e il ponte coi comandi. Il disegno sta in `views/`.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{Styled as _, div};
use kosmos::prelude::*;
use kosmos_shell::{Expanding, Form};
use ludus_panel::place::{self, Place};
use ludus_panel::{Command, Executor, Panel, Paths, Update, demo};

use crate::views;

/// Ogni quanto si chiede a ludusd come sta: una pausa data altrove si vede entro un secondo.
const POLL: Duration = Duration::from_secs(1);

pub struct Shell {
    pub panel: Panel,
    pub tab: usize,
    paths: Paths,
    executor: Arc<dyn Executor>,
    demo: bool,
    /// Assente nella finestra normale, che non cambia misura.
    pub shape: Option<Expanding>,
    form: Form,
}

impl Shell {
    pub fn new(paths: Paths, executor: Arc<dyn Executor>, demo: bool, shape: Option<Expanding>, form: Form, cx: &mut Context<Self>) -> Self {
        let mut shell = Self { panel: Panel::default(), tab: 0, paths, executor, demo, shape, form };
        match shell.paths.list() {
            Ok(games) => shell.panel.games = games,
            Err(error) => shell.panel.notice = Some(error),
        }
        if let Some(first) = shell.panel.games.iter().find(|g| g.error.is_none()).or(shell.panel.games.first()) {
            let id = first.id.clone();
            shell.load(&id);
        }
        if demo {
            shell.panel.apply(Update::Daemon(demo::status(false)));
            let search = demo::search(&shell.panel);
            shell.panel.apply(Update::Activity(search));
            shell.tab = std::env::var("LUDUS_DESKTOP_TAB").ok().and_then(|t| t.parse().ok()).unwrap_or(0);
            shell.panel.select(std::env::var("LUDUS_DESKTOP_ROLE").ok().as_deref());
        } else {
            Self::poll(cx);
        }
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

    pub fn load(&mut self, game: &str) {
        let data = self.paths.load(game).map(|d| if self.demo { demo::data(d.profile) } else { d });
        self.panel.open(game, data);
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
        self.form = form;
        if let Some(shape) = &mut self.shape {
            shape.set_form(form, window, cx);
        }
        self.save_place(cx);
        cx.notify();
    }

    /// Forma e posizione dell'icona, per il prossimo avvio.
    pub fn save_place(&mut self, cx: &mut Context<Self>) {
        let Some(shape) = self.shape.as_ref().filter(|_| !self.demo) else { return };
        let at = shape.position();
        let form = match self.form {
            Form::Icon => place::Form::Icon,
            Form::Compact => place::Form::Compact,
            Form::Expanded => place::Form::Expanded,
        };
        if let Err(error) = self.paths.save_place(&Place { form, icon: Some((at.x.as_f32(), at.y.as_f32())) }) {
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

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let k = *Kosmos::get(cx);
        let p = *k.palette();
        if let Some(shape) = &mut self.shape {
            shape.settle(window, cx);
        }
        let content = match self.form {
            Form::Icon => views::icon::view(self, cx),
            Form::Compact => views::compact::view(self, cx),
            Form::Expanded => views::expanded::view(self, cx),
        };
        // Sotto non c'è una finestra: il fondo e i caratteri sono suoi.
        let body = div().size_full().overflow_hidden();
        let body = match self.form {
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
