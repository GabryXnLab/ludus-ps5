//! Colonna sinistra: ricerca, filtro e lista dei personaggi del gioco aperto.

use kosmos::prelude::*;
use ludus_panel::Loaded;
use ludus_panel::state::RoleRow;

use crate::studio::{RoleFilter, Studio};
use crate::views::{score_pill, tagged, thumb};

const FILTERS: [&str; 3] = ["Tutti", "Modificati", "Senza guida"];

pub fn view(studio: &Studio, cx: &mut Context<Studio>) -> AnyElement {
    let shell_ent = studio.shell.clone();
    let this = cx.entity();
    let shell = studio.shell.read(cx);

    // L'attesa la mostra la parte centrale: qui sarebbe la seconda.
    if shell.panel.opening().is_some() {
        return Inset::new().into_any_element();
    }
    let Some(game) = &shell.panel.game else {
        return Card::new()
            .fill()
            .child(EmptyState::new("Nessun gioco").icon(IconName::Gamepad2).detail("Nessun profilo leggibile in games/."))
            .into_any_element();
    };

    let body: AnyElement = match &game.data.inventory {
        Loaded::Failed(error) => ErrorState::new("Inventario illeggibile").detail(error.clone()).into_any_element(),
        Loaded::Missing => EmptyState::new("Personaggi non letti")
            .icon(IconName::Users)
            .detail("Compaiono dopo la prima lettura dal gioco.")
            .into_any_element(),
        Loaded::Ready(_) => {
            let choices = shell.panel.choices();
            let open_id = shell.panel.detail.as_ref().map(|d| d.row.id.as_str());
            let query = studio.query.trim().to_lowercase();
            let filter = studio.role_filter;

            let mut filtered: Vec<(&RoleRow, bool, bool)> = game
                .roles
                .iter()
                .filter_map(|r| {
                    let touched = choices.roles.contains_key(&r.id);
                    let no_guide = game.calculated.iter().all(|g| g.role != r.id);
                    let matches_filter = match filter {
                        RoleFilter::All => true,
                        RoleFilter::Touched => touched,
                        RoleFilter::NoGuide => no_guide,
                    };
                    if !matches_filter {
                        return None;
                    }
                    if !query.is_empty() && !r.name.to_lowercase().contains(&query) {
                        return None;
                    }
                    Some((r, touched, no_guide))
                })
                .collect();

            // Se si cerca per nome, priorità a chi inizia con la query.
            if !query.is_empty() {
                filtered.sort_by_key(|(r, _, _)| !r.name.to_lowercase().starts_with(&query));
            }

            let shown = filtered.len();
            let total = game.roles.len();
            let count_text = if shown == total {
                format!("{total} personaggi")
            } else {
                format!("{shown} di {total}")
            };

            let list: AnyElement = if filtered.is_empty() {
                let clear_ent = this.clone();
                EmptyState::new("Nessun personaggio")
                    .icon(IconName::SearchX)
                    .detail("Nessuna corrispondenza con la ricerca o il filtro attivo.")
                    .action(
                        Button::new("roster-clear", "Mostra tutti")
                            .ghost()
                            .size(ButtonSize::Sm)
                            .on_click(move |_, window, cx| clear_ent.update(cx, |s, cx| s.clear_search(window, cx))),
                    )
                    .into_any_element()
            } else {
                Scroll::new("studio-roster-scroll")
                    .grow()
                    .no_min_h()
                    .gap(Spacing::S1)
                    .children(filtered.into_iter().map(|(r, touched, no_guide)| {
                        let selected = open_id == Some(r.id.as_str());
                        let id = r.id.clone();
                        let click_shell = shell_ent.clone();
                        let element = game.icon(|i| &i.role_elements, &r.id);

                        let trailing = Row::new()
                            .gap(Spacing::S1)
                            .items(Items::Center)
                            .when(touched, |row| row.child(Dot::new(Tone::Accent)))
                            .child(tagged(SharedString::from(format!("ro-el-{}", r.id)), element, "elemento", score_pill(r.total)));

                        let detail = if no_guide && !touched {
                            "senza guida".to_owned()
                        } else {
                            r.worn_short.clone()
                        };

                        ListRow::new(SharedString::from(format!("ro-{}", r.id)), r.name.clone())
                            .leading(thumb(SharedString::from(format!("ro-av-{}", r.id)), game.icon(|i| &i.roles, &r.id), &r.name, TileSize::Sm))
                            .detail(detail)
                            .trailing(trailing)
                            .selected(selected)
                            .on_click(move |_, _, cx| {
                                click_shell.update(cx, |s, cx| {
                                    s.panel.select(Some(&id));
                                    cx.notify();
                                });
                            })
                    }))
                    .into_any_element()
            };

            let filter_ent = this.clone();
            let overview_shell = shell_ent.clone();
            let overview_selected = open_id.is_none();
            let overview_row = ListRow::new("ro-overview", "Panoramica")
                .leading(
                    IconTile::new(IconName::LayoutDashboard)
                        .tone(if overview_selected { Tone::Accent } else { Tone::Neutral })
                        .size(TileSize::Sm),
                )
                .detail("Etichette e riepilogo")
                .selected(overview_selected)
                .on_click(move |_, _, cx| {
                    overview_shell.update(cx, |s, cx| {
                        s.panel.select(None);
                        cx.notify();
                    });
                });

            Stack::new()
                .fill()
                .gap(Spacing::S2)
                .child(overview_row)
                .child(
                    Row::new()
                        .items(Items::Center)
                        .justify(Justify::Between)
                        .child(SectionLabel::new("Personaggi"))
                        .child(Text::caption(count_text).ink(Ink::Fg3)),
                )
                .child(Field::new(&studio.search).icon(IconName::Search).clearable(true).full_width().label("Cerca personaggio"))
                .child(
                    Segmented::new("studio-role-filter", FILTERS, filter.index()).wrap(true).on_select(move |i, _, cx| {
                        filter_ent.update(cx, |s, cx| {
                            s.role_filter = RoleFilter::from_index(i);
                            cx.notify();
                        });
                    }),
                )
                .child(list)
                .into_any_element()
        }
    };

    Card::new().fill().level(Level::Surface).child(body).into_any_element()
}
