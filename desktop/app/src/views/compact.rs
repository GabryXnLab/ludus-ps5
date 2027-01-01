use kosmos::prelude::*;

use ludus_panel::place::Form;

use super::{controls, quit, shrink, tone};
use crate::shell::Shell;

pub fn view(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    let line = shell.panel.headline();
    // Un comando non riuscito conta più di ciò che era in corso.
    let (text, mood) = match &shell.panel.notice {
        Some(notice) => (notice.clone(), Tone::Err),
        None => (line.text, tone(line.mood)),
    };
    Row::new()
        .fill()
        .pad_x(Spacing::S4)
        .gap(Spacing::S3)
        .items(Items::Center)
        .child(Dot::new(mood))
        .child(
            Stack::new()
                .grow()
                .no_min_w()
                .gap(Spacing::S0_5)
                .child(Text::caption(line.game).ink(Ink::Fg3).lines(1))
                .child(Text::body(text).lines(1))
                .when_some(line.progress, |s, share| s.child(ProgressBar::new(Some(share)).tone(mood).id("progress"))),
        )
        .child(controls(shell, cx))
        .child(shrink(shell, cx))
        .child(IconButton::new("open", IconName::ChevronDown, "Apri il pannello").on_click(cx.listener(|s, _, window, cx| s.set_form(Form::Expanded, window, cx))))
        .child(quit())
        .into_any_element()
}
