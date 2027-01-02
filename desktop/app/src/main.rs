//! `ludus-desktop [--demo] [--light] [--window]`: la finestra di Ludus sopra il gioco.
//!
//! `--window` apre una finestra normale (catture, X11). Le stesse scelte da ambiente, per `scatta.sh` di Kosmos:
//! `LUDUS_DESKTOP_DEMO=1`, `KOSMOS_LIGHT=1`, `LUDUS_DESKTOP_WINDOW=icon|compact|open|studio`, `LUDUS_DESKTOP_TAB=n|impostazioni|limiti`,
//! `LUDUS_DESKTOP_GAME=<id>`, `LUDUS_DESKTOP_ROLE=<id>`, `LUDUS_DESKTOP_MODE=<id>`, `LUDUS_DESKTOP_DRAFT=1` (una bozza col suo effetto),
//! `LUDUS_DESKTOP_IMPROVE=vero|prima|durante|fine` («Migliora» sul personaggio aperto; `LUDUS_DESKTOP_TAKE=1` coi pezzi degli altri),
//! `LUDUS_DESKTOP_ADVANCED=1` e `LUDUS_DESKTOP_SEARCH=<testo>` («Impostazioni»), `LUDUS_DESKTOP_CAPS=1` (in demo, i tre stati delle risorse).

mod display;
mod shell;
mod studio;
mod teams_ui;
mod views;

use std::process::ExitCode;
use std::sync::Arc;

use gpui_kit::{AppContext as _, WindowBounds, WindowOptions, point, px, size};
use kosmos::presets;
use kosmos_shell::{Edge, Expanding};
use ludus_panel::command::Live;
use ludus_panel::demo::DemoExecutor;
use ludus_panel::place::Form;
use ludus_panel::{Executor, Loaded, Ludusd, Paths};
use shell::{Shell, surface_form};

const ICON: f32 = 40.;

/// La finestra com'era l'ultima volta.
fn remembered(paths: &Paths) -> (Expanding, Form) {
    let shape = Expanding::new((Edge::Top, Edge::Right), px(12.), size(px(480.), px(76.)), size(px(480.), px(940.))).icon(px(ICON));
    let place = match paths.load_place() {
        Loaded::Ready(place) => place,
        Loaded::Missing => return (shape, Form::default()),
        Loaded::Failed(error) => {
            eprintln!("posizione della finestra non letta: {error}");
            return (shape, Form::default());
        }
    };
    let shape = match place.icon {
        Some((x, y)) => shape.at(point(px(x), px(y))),
        None => shape,
    };
    (shape.starting(surface_form(place.form)), place.form)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(unknown) = args.iter().find(|a| !["--demo", "--light", "--window"].contains(&a.as_str())) {
        eprintln!("opzione sconosciuta: {unknown}\nuso: ludus-desktop [--demo] [--light] [--window]");
        return ExitCode::from(2);
    }
    let on = |flag: &str, var: &str| args.iter().any(|a| a == flag) || std::env::var_os(var).is_some();
    let (demo, light) = (on("--demo", "LUDUS_DESKTOP_DEMO"), on("--light", "KOSMOS_LIGHT"));
    let window = std::env::var("LUDUS_DESKTOP_WINDOW").ok().or_else(|| on("--window", "LUDUS_DESKTOP_WINDOW").then(|| "open".into()));

    if let Some(why) = display::missing(|name| std::env::var_os(name)) {
        eprintln!("finestra non aperta: {why}");
        return ExitCode::FAILURE;
    }

    let here = std::env::current_exe().unwrap_or_default();
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut paths = Paths::from_env(&cwd);
    if !paths.games.is_dir() {
        paths = Paths::from_env(&here);
    }
    let executor: Arc<dyn Executor> = if demo {
        Arc::new(DemoExecutor::default())
    } else {
        Arc::new(Live {
            ludusd: Ludusd { socket: ludus_proto::socket_path() },
            paths: paths.clone(),
            reading: Default::default(),
            halt: Default::default(),
        })
    };

    gpui_kit::platform::application().with_assets(kosmos::AllAssets).run(move |cx| {
        gpui_kit::init(cx);
        kosmos::register_fonts(cx);
        kosmos::install(presets::athena(), !light, cx);
        let opened = match window {
            // La vista grande da sola, senza la colonna.
            Some(form) if form == "studio" => {
                let shell = cx.new(|cx| Shell::new(paths, executor, demo, None, Form::Expanded, cx));
                let opened = studio::Studio::open(shell, cx);
                cx.spawn(async move |_| {
                    if let Err(error) = opened.await {
                        eprintln!("finestra non aperta: {error}");
                        std::process::exit(1);
                    }
                })
                .detach();
                return;
            }
            Some(form) => {
                let (form, size) = match form.as_str() {
                    "icon" => (Form::Icon, size(px(ICON), px(ICON))),
                    "compact" => (Form::Compact, size(px(480.), px(76.))),
                    _ => (Form::Expanded, size(px(480.), px(940.))),
                };
                let options = WindowOptions {
                    window_bounds: Some(WindowBounds::centered(None, kosmos::window_size(size), cx)),
                    ..Default::default()
                };
                let task = gpui_kit::open_window(options, cx, move |_, cx| cx.new(|cx| Shell::new(paths, executor, demo, None, form, cx)));
                cx.spawn(async move |_| task.await.map(|(window, _)| window))
            }
            None => {
                let (shape, form) = remembered(&paths);
                let surface = shape.surface("ludus");
                match surface.open(cx, move |_, cx| cx.new(|cx| Shell::new(paths, executor, demo, Some(shape), form, cx))) {
                    Ok(task) => cx.spawn(async move |_| task.await.map(Into::into)),
                    Err(error) => {
                        eprintln!("finestra non aperta: {error}");
                        std::process::exit(1);
                    }
                }
            }
        };
        cx.spawn(async move |_| {
            if let Err(error) = opened.await {
                eprintln!("finestra non aperta: {error:#}\n(serve un compositore Wayland con wlr-layer-shell; altrove: --window)");
                std::process::exit(1);
            }
        })
        .detach();
    });
    ExitCode::SUCCESS
}
