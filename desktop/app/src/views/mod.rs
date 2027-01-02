mod calls;
pub mod compact;
pub mod expanded;
pub mod icon;
mod improve;
mod limits;
mod role;
mod roles;
mod settings;
pub mod studio;
mod weakest;

use std::cmp::Ordering;
use std::path::PathBuf;

use kosmos::prelude::*;
use ludus_panel::place::Form;
use ludus_panel::quality::{LuckView, MEANING};
use ludus_panel::state::{Game, Mood, RoleRow, points};
use ludus_panel::{Command, Panel};

use crate::shell::{RoleSort, Shell};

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

/// Punteggio di qualità/equipaggiamento: icona `Gauge` sempre presente così si distingue dalla fortuna anche senza colore.
pub(in crate::views) fn quality_pill(score: Option<f64>) -> Pill {
    Pill::new(points(score)).tone(score_tone(score)).icon(IconName::Gauge).mono(true)
}

pub(in crate::views) fn score_tone(score: Option<f64>) -> Tone {
    match score {
        None => Tone::Unknown,
        Some(s) if s < 40. => Tone::Err,
        Some(s) if s < 70. => Tone::Warn,
        Some(_) => Tone::Ok,
    }
}

/// Scala della fortuna (0–100, 50 è nella norma): distinta dal semaforo del punteggio anche nel tono.
pub(in crate::views) fn luck_tone(points: Option<f64>) -> Tone {
    match points {
        None => Tone::Unknown,
        Some(v) if v < 30. => Tone::Warn,
        Some(v) if v < 70. => Tone::Neutral,
        Some(_) => Tone::Highlight,
    }
}

/// Fortuna nelle secondarie: icona `Dices` sempre presente così si distingue dalla qualità anche senza colore.
pub(in crate::views) fn luck_pill(luck: LuckView) -> Pill {
    Pill::new(luck.text()).tone(luck_tone(luck.points)).icon(IconName::Dices).mono(true)
}

/// Pillola di fortuna: se il numero manca ma esiste `why`, un clic apre la spiegazione completa.
pub(in crate::views) fn luck_pill_with_why(id: impl Into<ElementId>, luck: LuckView) -> AnyElement {
    let pill = luck_pill(luck);
    let Some(why) = luck.why.filter(|_| luck.points.is_none()) else {
        return pill.into_any_element();
    };
    Popover::new(id)
        .trigger(pill)
        .placement(Placement::Bottom)
        .align(Align::End)
        .content(move |_, _| {
            Frame::new().w(Extent::Units(72)).child(
                Stack::new()
                    .gap(Spacing::S1_5)
                    .child(SectionLabel::new("Fortuna non calcolata"))
                    .child(Text::body(why))
                    .child(Text::caption(MEANING).ink(Ink::Fg3)),
            )
        })
        .into_any_element()
}

/// Barra della fortuna 0–100 con fascia centrale di normalità (35–65 attorno a 50): forma distinta dalla `ProgressBar` della qualità.
pub(in crate::views) fn luck_range_bar(luck: LuckView, with_ends: bool) -> RangeBar {
    let bar = RangeBar::new(0.0, 100.0)
        .maybe_value(luck.points.map(|v| v as f32))
        .interval(35.0, 65.0)
        .tone(luck_tone(luck.points));
    if with_ends { bar.ends("0", "100") } else { bar }
}

/// Popover di spiegazione della fortuna (`MEANING`) e provenienza delle probabilità (`Game::quality.sources`).
pub(in crate::views) fn luck_meaning_popover(id: impl Into<SharedString>, sources: &[String]) -> Popover {
    let sources_text = if sources.is_empty() {
        "Questo gioco non ha ancora le probabilità delle secondarie: la fortuna non si può stimare.".to_owned()
    } else {
        format!("Probabilità: {}", sources.join(" · "))
    };
    let key: SharedString = id.into();
    let btn_id = SharedString::from(format!("{key}-btn"));
    Popover::new(key)
        .trigger(Button::new(btn_id, "Cos'è").ghost().size(ButtonSize::Sm).icon(IconName::CircleQuestionMark))
        .placement(Placement::Bottom)
        .align(Align::End)
        .content(move |_, _| {
            Frame::new().w(Extent::Units(80)).child(
                Stack::new()
                    .gap(Spacing::S2)
                    .child(SectionLabel::new("Come si legge la fortuna"))
                    .child(Text::body(MEANING))
                    .child(Text::caption(sources_text.clone()).ink(Ink::Fg3)),
            )
        })
}

/// Avviso esplicito quando un gioco non ha probabilità delle secondarie (mai solo trattini muti).
pub(in crate::views) fn no_odds_callout() -> Callout {
    Callout::info(
        "Per questo gioco non si conoscono le probabilità delle secondarie: i punteggi dei pezzi restano validi, mentre la fortuna non si può stimare.",
    )
    .title("Fortuna non disponibile per questo gioco")
}

/// Il gioco su cui sono calcolati i valori mostrati (bozza pronta se c'è, altrimenti quello salvato).
pub(in crate::views) fn shown_game(panel: &Panel) -> Option<&Game> {
    panel.edit.draft.as_ref().and_then(|d| d.game()).or(panel.game.as_ref())
}

/// Confronto per ordinare personaggi per qualità o per fortuna: i non misurati (`None`) stanno sempre in fondo.
pub(in crate::views) fn compare_roles(a: &RoleRow, b: &RoleRow, sort: RoleSort, best_first: bool) -> Ordering {
    let primary = |r: &RoleRow| match sort {
        RoleSort::Quality => r.gear,
        RoleSort::Luck => r.luck.points,
    };
    compare_opt(primary(a), primary(b), best_first)
        .then_with(|| compare_opt(a.total, b.total, best_first))
        .then_with(|| a.name.cmp(&b.name))
}

fn compare_opt(a: Option<f64>, b: Option<f64>, best_first: bool) -> Ordering {
    match (a, b) {
        (Some(x), Some(y)) => {
            let ord = x.total_cmp(&y);
            if best_first { ord.reverse() } else { ord }
        }
        (x, y) => y.is_some().cmp(&x.is_some()),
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
