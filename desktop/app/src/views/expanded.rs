use kosmos::prelude::*;
use ludus_panel::place::Form;
use ludus_panel::{Command, Daemon};
use ludus_proto::{ConsoleState, StreamState};

use super::{controls, limits, quit, roles, search, shrink, tone, weakest};
use crate::shell::Shell;

const TABS: [&str; 4] = ["Personaggi", "Da migliorare", "Ricerca", "Limiti"];

pub fn view(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    let body = match shell.tab {
        1 => weakest::view(shell, cx),
        2 => search::view(shell, cx),
        3 => limits::view(shell, cx),
        _ => roles::view(shell, cx),
    };
    Stack::new()
        .fill()
        .pad(Spacing::S4)
        .gap(Spacing::S3)
        .child(header(shell, cx))
        .when(shell.panel.games.len() > 1, |s| s.child(games(shell, cx)))
        .when_some(shell.panel.notice.clone(), |s, notice| {
            let close = IconButton::new("notice-close", IconName::Close, "Chiudi").on_click(cx.listener(|s, _, _, cx| {
                s.panel.notice = None;
                cx.notify();
            }));
            s.child(Callout::error(notice).action(close))
        })
        .child(Tabs::new("tabs", TABS, shell.tab).on_select(cx.processor_tab()))
        .child(Scroll::new(("body", shell.tab)).grow().no_min_h().gap(Spacing::S3).child(body))
        .into_any_element()
}

/// Il cambio di scheda chiude il dettaglio aperto.
trait TabProcessor {
    fn processor_tab(&mut self) -> impl Fn(usize, &mut Window, &mut App) + 'static;
}

impl TabProcessor for Context<'_, Shell> {
    fn processor_tab(&mut self) -> impl Fn(usize, &mut Window, &mut App) + 'static {
        let shell = self.entity();
        move |tab, _, cx| {
            shell.update(cx, |s, cx| {
                s.tab = tab;
                s.panel.select(None);
                cx.notify();
            })
        }
    }
}

fn header(shell: &Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    let line = shell.panel.headline();
    let reload = shell.panel.game.as_ref().map(|g| Command::ReadAll { game: g.id.clone() });
    Stack::new()
        .gap(Spacing::S2)
        .child(
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .child(Frame::new().grow().no_min_w().child(Text::h2(line.game).lines(1)))
                .child(controls(shell, cx))
                .child(shrink(shell, cx))
                .child(IconButton::new("close", IconName::ChevronUp, "Riduci a barra").on_click(cx.listener(|s, _, window, cx| s.set_form(Form::Compact, window, cx))))
                .child(quit()),
        )
        .child(StatusDot::new(line.text, tone(line.mood)))
        .child(
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .justify(Justify::Between)
                .child(Frame::new().grow().no_min_w().child(Text::caption(daemon(&shell.panel.daemon)).ink(Ink::Fg3)))
                .child(Button::new("studio", "Vista grande").ghost().size(ButtonSize::Sm).icon(IconName::Maximize2).on_click(cx.listener(|s, _, window, cx| s.open_studio(window, cx))))
                .when_some(reload, |r, command| {
                    r.child(Button::new("read", "Leggi dal gioco").ghost().size(ButtonSize::Sm).on_click(cx.listener(move |s, _, _, cx| s.send(command.clone(), cx))))
                }),
        )
}

fn games(shell: &Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    let games = &shell.panel.games;
    let now = shell.panel.opening().or(shell.panel.game.as_ref().map(|g| g.id.as_str())).and_then(|id| games.iter().position(|e| e.id == id)).unwrap_or(usize::MAX);
    let ids: Vec<String> = games.iter().map(|g| g.id.clone()).collect();
    let shell = cx.entity();
    Segmented::new("games", games.iter().map(|g| g.name.clone()), now).wrap(true).on_select(move |i, _, cx| {
        shell.update(cx, |s, cx| {
            s.change_game(&ids[i], cx);
        })
    })
}

fn daemon(daemon: &Daemon) -> String {
    let status = match daemon {
        Daemon::Unknown => return "ludusd: —".into(),
        Daemon::Unreachable(why) => return why.clone(),
        Daemon::Up(status) => status,
    };
    let console = match status.console {
        ConsoleState::Unknown => "console —",
        ConsoleState::Ready => "console accesa",
        ConsoleState::Standby => "console a riposo",
        ConsoleState::Absent => "console assente",
    };
    let stream = match status.stream {
        StreamState::Connecting => "stream in collegamento",
        StreamState::Up => "stream attivo",
        StreamState::Down => "stream spento",
        StreamState::Reconnecting => "stream in ripresa",
    };
    format!("{console} · {stream}")
}
