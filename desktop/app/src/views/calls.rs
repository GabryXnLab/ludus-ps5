//! L'avviso per le righe di «Da farmare» nate da poco che Ludus non può fare da solo: una volta per riga, in cima alle due finestre.

use kosmos::prelude::*;
use ludus_panel::Panel;
use ludus_panel::need::NeedRow;

use crate::shell::Shell;

const SHOWN: usize = 3;

/// `open`: porta all'elenco, dalla finestra in cui si è.
pub fn banner(panel: &Panel, shell: Entity<Shell>, open: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static) -> Option<Callout> {
    let calls = panel.calls();
    if calls.is_empty() {
        return None;
    }
    let line = |r: &&NeedRow| format!("{}: {}, {}. {}", r.role_name, r.what, r.slot, r.places.first().map_or("Non so dove si trova.".into(), |p| p.text.clone()));
    let mut lines: Vec<String> = calls.iter().take(SHOWN).map(line).collect();
    match calls.len().saturating_sub(SHOWN) {
        0 => {}
        1 => lines.push("E un altro.".into()),
        n => lines.push(format!("E altri {n}.")),
    }
    let (see, close) = (shell.clone(), shell);
    let actions = Row::new()
        .gap(Spacing::S1)
        .items(Items::Center)
        .child(Button::new("calls-open", "Vedi").ghost().size(ButtonSize::Sm).on_click(move |_, window, cx| {
            see.update(cx, |s, cx| {
                s.panel.dismiss_calls();
                open(s, window, cx);
                cx.notify();
            })
        }))
        .child(IconButton::new("calls-close", IconName::Close, "Chiudi avviso").on_click(move |_, _, cx| {
            close.update(cx, |s, cx| {
                s.panel.dismiss_calls();
                cx.notify();
            })
        }));
    Some(Callout::info(lines.join("\n")).title("Da farmare: serve che giochi tu").action(actions))
}
