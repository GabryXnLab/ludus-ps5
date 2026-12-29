pub mod compact;
pub mod expanded;
pub mod icon;
mod limits;
mod roles;
mod search;
mod weakest;

use kosmos::prelude::*;
use kosmos_shell::Form;
use ludus_panel::Command;
use ludus_panel::state::Mood;

use crate::shell::Shell;

fn tone(mood: Mood) -> Tone {
    match mood {
        Mood::Quiet => Tone::Neutral,
        Mood::Working => Tone::Accent,
        Mood::Good => Tone::Ok,
        Mood::Warning => Tone::Warn,
        Mood::Bad => Tone::Err,
        Mood::Unknown => Tone::Unknown,
    }
}

/// Un punteggio 0-100 senza decimali, o «—».
fn points(score: Option<f64>) -> String {
    score.map_or("—".into(), |s| format!("{s:.0}"))
}

fn score_pill(score: Option<f64>) -> Pill {
    let tone = match score {
        None => Tone::Unknown,
        Some(s) if s < 40. => Tone::Err,
        Some(s) if s < 70. => Tone::Warn,
        Some(_) => Tone::Ok,
    };
    Pill::new(points(score)).tone(tone).mono(true)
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
