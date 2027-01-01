pub mod compact;
pub mod expanded;
pub mod icon;
mod limits;
mod role;
mod roles;
mod search;
pub mod studio;
mod weakest;

use std::path::PathBuf;

use kosmos::prelude::*;
use ludus_panel::place::Form;
use ludus_panel::Command;
use ludus_panel::state::{Mood, points};

use crate::shell::Shell;

pub(in crate::views) fn tone(mood: Mood) -> Tone {
    match mood {
        Mood::Quiet => Tone::Neutral,
        Mood::Working => Tone::Accent,
        Mood::Good => Tone::Ok,
        Mood::Warning => Tone::Warn,
        Mood::Bad => Tone::Err,
        Mood::Unknown => Tone::Unknown,
    }
}

/// L'icona di ciò che si nomina; senza file, o con un file rotto, l'iniziale nella stessa misura. GPUI legge e
/// decodifica fuori dal filo della finestra e tiene l'immagine pronta: ridisegnare non rilegge.
pub(in crate::views) fn thumb(id: impl Into<ElementId>, path: Option<PathBuf>, name: &str, size: TileSize) -> AnyElement {
    let name = SharedString::from(name.to_owned());
    let alt = name.clone();
    let letter = move || IconTile::letter(name.clone()).size(size).tone(Tone::Neutral).into_any_element();
    let Some(path) = path else { return letter() };
    Frame::new()
        .fixed()
        .child(Picture::new(id, path, alt).w(size.side()).h(size.side()).contain().fallback(move |_, _| letter()))
        .into_any_element()
}

/// Icona e testo sulla stessa riga; senza icona resta il solo testo (un set o una statistica non hanno iniziale).
pub(in crate::views) fn tagged(id: impl Into<ElementId>, path: Option<PathBuf>, label: &str, content: impl IntoElement) -> Row {
    Row::new()
        .gap(Spacing::S1)
        .items(Items::Center)
        .when_some(path, |row, path| row.child(thumb(id, Some(path), label, TileSize::Xs)))
        .child(content)
}

/// Come `tagged`, con un testo su una riga sola: senza la larghezza della riga si taglierebbe anche con spazio libero.
pub(in crate::views) fn tagged_line(id: impl Into<ElementId>, path: Option<PathBuf>, label: &str, text: Text) -> Row {
    tagged(id, path, label, Frame::new().grow().no_min_w().child(text.lines(1)))
}

/// L'attesa al posto di «nessun gioco», mentre se ne apre uno.
pub(in crate::views) fn opening(shell: &Shell) -> Option<AnyElement> {
    let id = shell.panel.opening()?;
    let name = shell.panel.games.iter().find(|g| g.id == id).map_or(id, |g| &g.name);
    let wait = Row::new().gap(Spacing::S2).items(Items::Center).child(Spinner::new("opening")).child(Text::body(format!("Apro {name}…")).ink(Ink::Fg2));
    Some(Inset::new().pad(Spacing::S4).child(wait).into_any_element())
}

pub(in crate::views) fn score_pill(score: Option<f64>) -> Pill {
    Pill::new(points(score)).tone(score_tone(score)).mono(true)
}

pub(in crate::views) fn score_tone(score: Option<f64>) -> Tone {
    match score {
        None => Tone::Unknown,
        Some(s) if s < 40. => Tone::Err,
        Some(s) if s < 70. => Tone::Warn,
        Some(_) => Tone::Ok,
    }
}

/// Spento nella finestra normale, che non è sopra il gioco.
fn shrink(shell: &Shell, cx: &mut Context<Shell>) -> IconButton {
    let shrink = cx.listener(|s: &mut Shell, _, window, cx| s.set_form(Form::Icon, window, cx));
    IconButton::new("shrink", IconName::Minimize2, "Riduci a icona").enabled(shell.shape.is_some()).on_click(shrink)
}

/// Pausa o ripresa, e lo stop: sempre insieme, sempre a un clic.
fn controls(shell: &Shell, cx: &mut Context<Shell>) -> Row {
    let paused = shell.panel.paused();
    let pause = if paused {
        IconButton::new("resume", IconName::Play, "Riprendi").on_click(cx.listener(|s, _, _, cx| s.send(Command::Resume, cx)))
    } else {
        IconButton::new("pause", IconName::Pause, "Pausa").on_click(cx.listener(|s, _, _, cx| s.send(Command::Pause, cx)))
    };
    Row::new()
        .fixed()
        .gap(Spacing::S1)
        .items(Items::Center)
        // Senza ludusd non c'è nulla da mettere in pausa; lo stop resta: se non arriva, lo dice.
        .child(pause.enabled(shell.panel.daemon.status().is_some()))
        .child(Button::new("stop", "Ferma").danger().size(ButtonSize::Sm).on_click(cx.listener(|s, _, _, cx| s.send(Command::Stop, cx))))
}

/// La finestra non ha bordo né voce nella barra delle applicazioni: senza questo non si chiude col mouse. `ludusd` prosegue.
fn quit() -> IconButton {
    IconButton::new("quit", IconName::Close, "Chiudi Ludus").on_click(|_, _, cx| cx.quit())
}
