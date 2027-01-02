use kosmos::prelude::*;
use ludus_panel::Loaded;
use ludus_panel::state::RoleRow;

use super::{compare_roles, luck_pill, quality_pill, score_pill, tagged, tagged_line, thumb};
use crate::shell::{RoleSort, Shell};

const SORTS: [&str; 2] = ["Qualità", "Fortuna"];

pub fn view(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    if let Some(wait) = super::opening(shell) {
        return wait;
    }
    let Some(game) = &shell.panel.game else {
        return EmptyState::new("Nessun gioco").detail("Nella cartella games/ non c'è un profilo leggibile.").into_any_element();
    };
    if shell.panel.improve.is_some() {
        return super::improve::page(&cx.entity(), shell);
    }
    if let Some(detail) = &shell.panel.detail {
        return super::role::view(shell, game, detail, cx);
    }
    match &game.data.inventory {
        Loaded::Failed(error) => ErrorState::new("Inventario illeggibile").detail(error.clone()).into_any_element(),
        Loaded::Missing => EmptyState::new("Personaggi non ancora letti").detail("Compaiono dopo la prima lettura dal gioco.").into_any_element(),
        Loaded::Ready(_) => {
            let mut roles: Vec<&RoleRow> = game.roles.iter().collect();
            roles.sort_by(|a, b| compare_roles(a, b, shell.role_sort, shell.role_best_first));

            let sort_shell = cx.entity();
            let dir_icon = if shell.role_best_first {
                IconName::ArrowDownWideNarrow
            } else {
                IconName::ArrowUpNarrowWide
            };
            let dir_label = if shell.role_best_first {
                "Dal migliore al peggiore (clicca per invertire)"
            } else {
                "Dal peggiore al migliore (clicca per invertire)"
            };

            let controls = Row::new()
                .gap(Spacing::S1)
                .items(Items::Center)
                .child(
                    Frame::new().grow().no_min_w().child(
                        Segmented::new("col-role-sort", SORTS, shell.role_sort.index()).on_select(move |i, _, cx| {
                            sort_shell.update(cx, |s, cx| {
                                s.role_sort = RoleSort::from_index(i);
                                cx.notify();
                            });
                        }),
                    ),
                )
                .child(
                    IconButton::new("col-role-dir", dir_icon, dir_label).on_click(cx.listener(|s, _, _, cx| {
                        s.role_best_first = !s.role_best_first;
                        cx.notify();
                    })),
                );

            let missing = game.needs.rows.len();
            let farm = (missing > 0).then(|| {
                Button::new("col-farm", if missing == 1 { "Da farmare: 1 riga".to_owned() } else { format!("Da farmare: {missing} righe") })
                    .ghost()
                    .size(ButtonSize::Sm)
                    .icon(IconName::Map)
                    .on_click(cx.listener(|s, _, window, cx| s.open_studio_tab(1, window, cx)))
            });

            Stack::new()
                .gap(Spacing::S2)
                .child(controls)
                .children(farm)
                .child(
                    Stack::new().gap(Spacing::S1).children(roles.into_iter().map(|r| {
                        let weakest = game.quality.weakest_of(&r.id);
                        let worst = weakest
                            .map(|w| {
                                let suffix = if w.stopgap { " · ripiego" } else { "" };
                                let text = Text::caption(format!("1° da sostituire: {} ({:.0}{suffix})", w.name, w.score)).ink(Ink::Fg3);
                                tagged_line(SharedString::from(format!("worst-{}", r.id)), game.icon(|i| &i.gear, &w.name), "pezzo", text)
                            })
                            .or_else(|| {
                                r.worst.as_ref().map(|(name, s)| {
                                    let text = Text::caption(format!("peggiore: {name} ({s:.0})")).ink(Ink::Fg3);
                                    tagged_line(SharedString::from(format!("worst-{}", r.id)), game.icon(|i| &i.gear, name), "pezzo", text)
                                })
                            });
                        let element = game.icon(|i| &i.role_elements, &r.id);
                        let id = r.id.clone();
                        let dual = Row::new()
                            .gap(Spacing::S1_5)
                            .items(Items::Center)
                            .child(quality_pill(r.gear))
                            .child(luck_pill(r.luck));
                        ListRow::new(SharedString::from(r.id.clone()), r.name.clone())
                            .leading(thumb(SharedString::from(format!("role-{}", r.id)), game.icon(|i| &i.roles, &r.id), &r.name, TileSize::Md))
                            .below(
                                Stack::new()
                                    .gap(Spacing::S0_5)
                                    .child(Text::caption(r.worn.clone()).ink(Ink::Fg3))
                                    .child(dual)
                                    .children(worst),
                            )
                            .trailing(tagged(SharedString::from(format!("element-{}", r.id)), element, "elemento", score_pill(r.total)))
                            .chevron(true)
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.panel.select(Some(&id));
                                cx.notify();
                            }))
                    })),
                )
                .into_any_element()
        }
    }
}
