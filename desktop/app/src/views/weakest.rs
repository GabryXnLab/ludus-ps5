//! Classifica dei pezzi nella colonna da 480 px (scheda «Da migliorare»): indossati, liberi o tutti,
//! per punteggio o per fortuna, dal peggiore o dal migliore, a pagine.

use kosmos::prelude::*;
use ludus_panel::Loaded;
use ludus_panel::quality::{By, FREE_MEANING, MEANING, RankRow, Which};

use super::{luck_pill_with_why, no_odds_callout, quality_pill, thumb};
use crate::shell::Shell;

const PAGE_SIZE: usize = 15;
const WHICH_LABELS: [&str; 3] = ["Indossati", "Liberi", "Tutti"];
const BY_LABELS: [&str; 2] = ["Punteggio", "Fortuna"];
const DIR_LABELS: [&str; 2] = ["Peggiori", "Migliori"];

pub fn view(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    if let Some(wait) = super::opening(shell) {
        return wait;
    }
    let Some(game) = &shell.panel.game else {
        return EmptyState::new("Nessun gioco")
            .detail("Nella cartella games/ non c'è un profilo leggibile.")
            .into_any_element();
    };
    match &game.data.inventory {
        Loaded::Failed(error) => return ErrorState::new("Inventario illeggibile").detail(error.clone()).into_any_element(),
        Loaded::Missing => {
            return EmptyState::new("Pezzi non ancora letti")
                .detail("Servono i pezzi letti dal gioco e le guide del catalogo.")
                .into_any_element();
        }
        Loaded::Ready(_) => {}
    }

    let rows = game.quality.ranking(shell.rank_which, shell.rank_by, shell.rank_best_first);
    let no_odds = game.quality.sources.is_empty();
    let total = rows.len();
    let total_pages = total.div_ceil(PAGE_SIZE).max(1);
    let page = shell.rank_page.min(total_pages.saturating_sub(1));
    let start = page * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(total);
    let slice = &rows[start..end];

    let which_idx = match shell.rank_which {
        Which::Worn => 0,
        Which::Free => 1,
        Which::All => 2,
    };
    let by_idx = match shell.rank_by {
        By::Score => 0,
        By::Luck => 1,
    };
    let dir_idx = usize::from(shell.rank_best_first);

    let sh_which = cx.entity();
    let sh_by = cx.entity();
    let sh_dir = cx.entity();
    let sh_pg = cx.entity();
    let sh_rows = cx.entity();

    let controls = Stack::new()
        .gap(Spacing::S1_5)
        .child(
            Segmented::new("col-rk-which", WHICH_LABELS, which_idx).on_select(move |i, _, cx| {
                let next = match i {
                    1 => Which::Free,
                    2 => Which::All,
                    _ => Which::Worn,
                };
                sh_which.update(cx, |s, cx| {
                    s.rank_which = next;
                    s.rank_page = 0;
                    cx.notify();
                });
            }),
        )
        .child(
            Row::new()
                .gap(Spacing::S1_5)
                .items(Items::Center)
                .child(
                    Frame::new().grow().no_min_w().child(
                        Segmented::new("col-rk-by", BY_LABELS, by_idx).on_select(move |i, _, cx| {
                            sh_by.update(cx, |s, cx| {
                                s.rank_by = if i == 1 { By::Luck } else { By::Score };
                                s.rank_page = 0;
                                cx.notify();
                            });
                        }),
                    ),
                )
                .child(
                    Frame::new().grow().no_min_w().child(
                        Segmented::new("col-rk-dir", DIR_LABELS, dir_idx).on_select(move |i, _, cx| {
                            sh_dir.update(cx, |s, cx| {
                                s.rank_best_first = i == 1;
                                s.rank_page = 0;
                                cx.notify();
                            });
                        }),
                    ),
                ),
        );

    let body: AnyElement = if rows.is_empty() {
        EmptyState::new("Nessun pezzo da confrontare")
            .detail("Servono pezzi letti dal gioco e le guide del catalogo.")
            .into_any_element()
    } else {
        let range = format!("{}–{} di {}", fmt_int(start + 1), fmt_int(end), fmt_int(total));
        let pager = (total_pages > 1).then(|| {
            Pagination::new("col-rk-pg", page, total_pages).on_change(move |next, _, cx| {
                sh_pg.update(cx, |s, cx| {
                    s.rank_page = next;
                    cx.notify();
                });
            })
        });

        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .justify(Justify::Between)
                    .child(Text::caption(range).ink(Ink::Fg2))
                    .when(game.quality.unjudged > 0, |r| {
                        r.child(Text::caption(format!("{} senza guida", fmt_int(game.quality.unjudged))).ink(Ink::Fg3))
                    }),
            )
            .children(slice.iter().enumerate().map(|(i, r)| row_card(shell, game, i, start + i + 1, r, sh_rows.clone())))
            .when_some(pager, |s, p| s.child(Row::new().justify(Justify::Center).child(p)))
            .into_any_element()
    };

    Stack::new()
        .gap(Spacing::S2)
        .child(controls)
        .when(no_odds, |s| s.child(no_odds_callout()))
        .when(!no_odds, |s| s.child(Text::caption(MEANING).ink(Ink::Fg3)))
        .when(!no_odds && shell.rank_which != Which::Worn, |s| s.child(Text::caption(FREE_MEANING).ink(Ink::Fg2)))
        .child(body)
        .into_any_element()
}

fn row_card(
    shell: &Shell,
    game: &ludus_panel::state::Game,
    idx: usize,
    pos: usize,
    r: &RankRow,
    shell_ent: Entity<Shell>,
) -> impl IntoElement + use<> {
    let role_id = r.role.clone();
    let role_shell = shell_ent.clone();
    let role_prefix = if r.worn { "" } else { "per " };
    let role_btn = Button::new(SharedString::from(format!("col-rk-role-{idx}-{}", r.id)), format!("{role_prefix}{}", r.role_name))
        .ghost()
        .size(ButtonSize::Sm)
        .on_click(move |_, _, cx| {
            role_shell.update(cx, |s, cx| {
                s.panel.select(Some(&role_id));
                s.tab = 0;
                cx.notify();
            });
        });

    let search_btn = r.worn.then(|| {
        let who = r.role.clone();
        Button::new(SharedString::from(format!("col-rk-srch-{idx}-{}", r.id)), "Migliora")
            .size(ButtonSize::Sm)
            .icon(IconName::Sparkles)
            .on_click(move |_, _, cx| {
                shell_ent.update(cx, |s, cx| s.improve_role(&who, cx));
            })
    });

    let meta = if r.set.is_empty() {
        format!("#{pos} · {} · liv. {}", r.slot, r.level)
    } else {
        format!("#{pos} · {} · {} · liv. {}", r.slot, r.set, r.level)
    };

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S1_5)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(thumb(
                        SharedString::from(format!("col-rk-g-{idx}-{}", r.id)),
                        game.icon(|i| &i.gear, &r.name),
                        &r.name,
                        TileSize::Sm,
                    ))
                    .child(
                        Stack::new()
                            .grow()
                            .no_min_w()
                            .gap(Spacing::S0)
                            .child(Text::body(r.name.clone()).weight(Weight::Medium).lines(1))
                            .child(Text::caption(meta).ink(Ink::Fg3).lines(1)),
                    )
                    .child(quality_pill(Some(r.score)))
                    .child(luck_pill_with_why(SharedString::from(format!("col-rk-lk-{idx}-{}", r.id)), r.luck)),
            )
            .child(
                Row::new()
                    .gap(Spacing::S1_5)
                    .items(Items::Center)
                    .child(thumb(
                        SharedString::from(format!("col-rk-av-{idx}-{}", r.role)),
                        game.icon(|i| &i.roles, &r.role),
                        &r.role_name,
                        TileSize::Xs,
                    ))
                    .child(role_btn)
                    .child(Spacer::new())
                    .when_some(search_btn, |row, btn| row.child(btn)),
            )
            .when(r.first || r.stopgap || !r.worn, |s| {
                s.child(
                    Cluster::new()
                        .gap(Spacing::S1)
                        .when(r.first, |c| c.child(Pill::new("1° da sostituire").tone(Tone::Warn).icon(IconName::Target)))
                        .when(r.stopgap, |c| c.child(Pill::new("Ripiego").tone(Tone::Err).icon(IconName::TriangleAlert)))
                        .when(!r.worn, |c| c.child(Pill::new("Libero").tone(Tone::Accent))),
                )
            })
            .when(r.luck.points.is_none(), |s| {
                s.when_some(r.luck.why, |s, why| s.child(Text::caption(format!("Fortuna — · {why}")).ink(Ink::Fg3)))
            }),
    )
}

fn fmt_int(n: usize) -> String {
    format_number_in(n as f64, 0, None, ',')
}
