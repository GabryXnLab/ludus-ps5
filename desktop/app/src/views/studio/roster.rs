//! Colonna sinistra: ricerca, filtro e lista dei personaggi del gioco aperto.

use kosmos::prelude::*;
use ludus_panel::Loaded;
use ludus_panel::state::RoleRow;

use crate::shell::RoleSort;
use crate::studio::{RoleFilter, Studio};
use crate::views::{compare_roles, luck_pill, quality_pill, thumb};

const FILTERS: [&str; 3] = ["Tutti", "Modificati", "Senza guida"];
const SORTS: [&str; 2] = ["Qualità", "Fortuna"];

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

            // Ordine per qualità o fortuna nei due versi; con una ricerca testuale, prima chi inizia col testo.
            let sort = studio.role_sort;
            let best_first = studio.role_best_first;
            filtered.sort_by(|(a, _, _), (b, _, _)| {
                let prefix = if query.is_empty() {
                    std::cmp::Ordering::Equal
                } else {
                    (!a.name.to_lowercase().starts_with(&query)).cmp(&!b.name.to_lowercase().starts_with(&query))
                };
                prefix.then_with(|| compare_roles(a, b, sort, best_first))
            });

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
                            .when_some(element, |row, path| {
                                row.child(thumb(SharedString::from(format!("ro-el-{}", r.id)), Some(path), "elemento", TileSize::Xs))
                            });

                        let detail = if no_guide && !touched {
                            "senza guida".to_owned()
                        } else {
                            r.worn_short.clone()
                        };

                        let metrics = Row::new()
                            .gap(Spacing::S1)
                            .items(Items::Center)
                            .child(quality_pill(r.gear))
                            .child(luck_pill(r.luck));

                        ListRow::new(SharedString::from(format!("ro-{}", r.id)), r.name.clone())
                            .leading(thumb(SharedString::from(format!("ro-av-{}", r.id)), game.icon(|i| &i.roles, &r.id), &r.name, TileSize::Sm))
                            .detail(detail)
                            .below(metrics)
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
            let sort_ent = this.clone();
            let dir_ent = this;
            let overview_shell = shell_ent;
            let overview_selected = open_id.is_none();
            let dir_icon = if studio.role_best_first {
                IconName::ArrowDownWideNarrow
            } else {
                IconName::ArrowUpNarrowWide
            };
            let dir_label = if studio.role_best_first {
                "Ordine: dal migliore al peggiore (clicca per invertire)"
            } else {
                "Ordine: dal peggiore al migliore (clicca per invertire)"
            };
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
                .child(
                    Row::new()
                        .gap(Spacing::S1)
                        .items(Items::Center)
                        .child(
                            Frame::new().grow().no_min_w().child(
                                Segmented::new("studio-role-sort", SORTS, studio.role_sort.index()).on_select(move |i, _, cx| {
                                    sort_ent.update(cx, |s, cx| {
                                        s.role_sort = RoleSort::from_index(i);
                                        cx.notify();
                                    });
                                }),
                            ),
                        )
                        .child(
                            IconButton::new("studio-role-dir", dir_icon, dir_label).on_click(move |_, _, cx| {
                                dir_ent.update(cx, |s, cx| {
                                    s.role_best_first = !s.role_best_first;
                                    cx.notify();
                                });
                            }),
                        ),
                )
                .child(list)
                .into_any_element()
        }
    };

    Card::new().fill().level(Level::Surface).child(body).into_any_element()
}
