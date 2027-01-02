//! Sezione richiudibile «Pezzi da tenere comunque» della scheda Classifica.

use kosmos::prelude::*;
use ludus_panel::state::Game;

use crate::shell::Shell;
use crate::studio::Studio;

pub fn section(studio: &Studio, game: &Game, this: Entity<Studio>) -> AnyElement {
    let rows = game.kept_rows();
    let open = studio.kept_open;
    let header = Row::new()
        .gap(Spacing::S2)
        .items(Items::Center)
        .child(
            Row::new()
                .grow()
                .no_min_w()
                .gap(Spacing::S2)
                .items(Items::Center)
                .child(SectionLabel::new("Pezzi da tenere comunque"))
                .child(Pill::new(rows.len().to_string()).tone(Tone::Neutral).mono(true)),
        )
        .child(
            Frame::new().fixed().child(
                Button::new("kept-toggle", if open { "Chiudi" } else { "Apri" })
                    .ghost()
                    .size(ButtonSize::Sm)
                    .icon(if open { IconName::ChevronUp } else { IconName::ChevronDown })
                    .on_click(move |_, _, cx| {
                        this.update(cx, |s, cx| {
                            s.kept_open = !s.kept_open;
                            cx.notify();
                        })
                    }),
            ),
        );

    let content = Stack::new()
        .pad_top(Spacing::S2)
        .gap(Spacing::S1_5)
        .when_some(game.data.kept.error(), |s, error| s.child(Callout::error(error.to_owned()).title("L'elenco non si legge")))
        .when(rows.is_empty() && game.data.kept.error().is_none(), |s| {
            s.child(Text::caption("Nessuno: usa «Tieni comunque» su un pezzo libero della classifica.").ink(Ink::Fg3))
        })
        .children(rows.into_iter().map(|row| row_view(row, studio.shell.clone())));

    Card::new()
        .level(Level::Surface)
        .child(Collapsible::new("kept-box", open).child(Frame::new().fill_w().child(header)).content(content))
        .into_any_element()
}

fn row_view(row: ludus_panel::kept::KeptRow, shell: Entity<Shell>) -> impl IntoElement {
    let meta = [row.slot.as_str(), row.set.as_str(), row.main.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    let (name, found, at) = (row.name.clone(), row.found, row.at);
    Card::new().level(Level::Raised).elevation(Elevation::Flat).child(
        Stack::new()
            .gap(Spacing::S1)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(
                        Stack::new()
                            .grow()
                            .no_min_w()
                            .gap(Spacing::S0_5)
                            .child(Text::body(name).weight(Weight::Medium).lines(1))
                            .child(Text::caption(meta).ink(Ink::Fg3).lines(1)),
                    )
                    .child(
                        Button::new(SharedString::from(format!("kept-drop-{at}")), "Togli")
                            .ghost()
                            .size(ButtonSize::Sm)
                            .icon(IconName::Close)
                            .on_click(move |_, _, cx| shell.update(cx, |s, cx| s.drop_kept(&row, cx))),
                    ),
            )
            .when(!found, |s| s.child(Callout::warning("Non si trova fra i pezzi letti, o ce n'è più d'uno uguale."))),
    )
}
