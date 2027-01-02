//! Vista a tutta larghezza «Classifica pezzi» (`shell.studio_tab == 3`): tutti i pezzi del gioco
//! (indossati, liberi o tutti), ordinabili per punteggio o per fortuna nei due versi, a pagine fluide.

use std::collections::{BTreeMap, BTreeSet};

use kosmos::prelude::*;
use ludus_panel::Loaded;
use ludus_panel::quality::{By, FREE_MEANING, MEANING, RankRow, Which};
use ludus_panel::state::Game;

use crate::shell::Shell;
use crate::studio::Studio;
use crate::views::{
    luck_pill_with_why, luck_range_bar, no_odds_callout, quality_pill, score_tone, thumb,
};

const PAGE_SIZE: usize = 25;
const WHICH_LABELS: [&str; 3] = ["Indossati", "Liberi", "Tutti"];
const BY_LABELS: [&str; 2] = ["Punteggio", "Fortuna"];
const DIR_LABELS: [&str; 2] = ["Dal peggiore", "Dal migliore"];

pub fn view(studio: &Studio, cx: &mut Context<Studio>) -> AnyElement {
    let shell_ent = studio.shell.clone();
    let this = cx.entity();
    let shell = studio.shell.read(cx);
    let has_draft = shell.panel.edit.draft.is_some();

    if let Some(wait) = crate::views::opening(shell) {
        return wait;
    }
    let Some(game) = &shell.panel.game else {
        return Inset::new()
            .pad(Spacing::S4)
            .child(
                Card::new().child(
                    EmptyState::new("Nessun gioco caricato")
                        .icon(IconName::ListOrdered)
                        .detail("Seleziona un gioco per vedere la classifica dei pezzi."),
                ),
            )
            .into_any_element();
    };

    let body: AnyElement = match &game.data.inventory {
        Loaded::Failed(error) => Card::new()
            .child(ErrorState::new("Inventario illeggibile").detail(error.clone()))
            .into_any_element(),
        Loaded::Missing => Card::new()
            .child(
                EmptyState::new("Pezzi non ancora letti")
                    .icon(IconName::PackageOpen)
                    .detail("Avvia una lettura dal gioco per classificare i pezzi per qualità e fortuna."),
            )
            .into_any_element(),
        Loaded::Ready(_) => ranking_content(studio, game, shell_ent, this),
    };

    let total_all = game.quality.ranking(Which::All, By::Score, false).len();
    let unjudged = game.quality.unjudged;
    let blank = match game.quality.blank {
        0 => String::new(),
        n => format!(" · {} ancora senza secondarie, non in classifica", fmt_int(n)),
    };
    let eyebrow = match (total_all, unjudged) {
        (0, 0) => "Nessun pezzo giudicato dalle guide".to_owned(),
        (n, 0) => format!("{} pezzi giudicati · qualità dell'equipaggiamento e fortuna nelle secondarie", fmt_int(n)),
        (n, u) => format!("{} pezzi giudicati · {} con secondarie senza guida non classificati", fmt_int(n), fmt_int(u)),
    } + &blank;

    Scroll::new("studio-ranking-scroll")
        .fill()
        .pad_x(Spacing::S4)
        .pad_bottom(Spacing::S4)
        .pad_top(Spacing::S2)
        .gap(Spacing::S4)
        .child(
            Frame::new()
                .fixed()
                .child(SectionHeader::new(format!("Classifica pezzi · {}", game.data.profile.name)).eyebrow(eyebrow)),
        )
        .when(has_draft, |s| {
            s.child(
                Frame::new().fixed().child(
                    Callout::info("Hai una bozza non salvata: questa classifica riflette ancora le scelte salvate.")
                        .title("Bozza non ancora salvata"),
                ),
            )
        })
        .child(Frame::new().fixed().child(body))
        .child(Frame::new().fixed().child(super::kept::section(studio, game, cx.entity())))
        .into_any_element()
}

fn ranking_content(
    studio: &Studio,
    game: &Game,
    shell_ent: Entity<Shell>,
    this: Entity<Studio>,
) -> AnyElement {
    let no_odds = game.quality.sources.is_empty();
    let base_rows = game.quality.ranking(studio.rank_which, studio.rank_by, studio.rank_best_first);
    let query = studio.rank_query.trim().to_lowercase();
    let first_only = studio.rank_first_only && studio.rank_which != Which::Free;

    let filtered: Vec<(usize, &RankRow)> = base_rows
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            if first_only && !r.first {
                return false;
            }
            if !query.is_empty() {
                let hay = |s: &str| s.to_lowercase().contains(&query);
                if !hay(&r.name) && !hay(&r.role_name) && !hay(&r.set) && !hay(&r.slot) {
                    return false;
                }
            }
            true
        })
        .map(|(i, r)| (i + 1, *r))
        .collect();

    let meaning_band: AnyElement = if no_odds {
        no_odds_callout().into_any_element()
    } else {
        Card::new()
            .level(Level::Surface)
            .child(
                Row::new()
                    .gap(Spacing::S3)
                    .items(Items::Start)
                    .child(IconTile::new(IconName::Dices).tone(Tone::Highlight).size(TileSize::Sm))
                    .child(
                        Stack::new()
                            .grow()
                            .no_min_w()
                            .gap(Spacing::S1)
                            .child(Text::body(MEANING).ink(Ink::Fg2))
                            .when(studio.rank_which != Which::Worn, |s| s.child(Text::body(FREE_MEANING).ink(Ink::Fg2)))
                            .child(
                                Text::caption(format!("Fonti probabilità: {}", game.quality.sources.join(" · ")))
                                    .ink(Ink::Fg3),
                            ),
                    ),
            )
            .into_any_element()
    };

    let kpis = summary_kpis(&base_rows, game.quality.unjudged, no_odds);
    let toolbar = controls_bar(studio, &base_rows, filtered.len(), this.clone());

    let total_shown = filtered.len();
    let total_pages = total_shown.div_ceil(PAGE_SIZE).max(1);
    let page = studio.rank_page.min(total_pages.saturating_sub(1));
    let start = page * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(total_shown);
    let slice = &filtered[start..end];

    let ledger: AnyElement = if base_rows.is_empty() {
        let detail = match studio.rank_which {
            Which::Worn => "Nessun pezzo indossato ha una guida che possa valutarlo.".to_owned(),
            Which::Free => "Nessun pezzo libero nell'inventario ha un personaggio con guida a cui serva.".to_owned(),
            Which::All => {
                if game.quality.unjudged > 0 {
                    format!(
                        "Nessun pezzo ha una guida che sappia dargli un voto ({} pezzi con secondarie restano senza guida).",
                        fmt_int(game.quality.unjudged)
                    )
                } else {
                    "Servono pezzi letti e almeno una guida nel catalogo.".to_owned()
                }
            }
        };
        Card::new()
            .child(EmptyState::new("Nessun pezzo in questa vista").icon(IconName::ListOrdered).detail(detail))
            .into_any_element()
    } else if filtered.is_empty() {
        let clear_this = this.clone();
        Card::new()
            .child(
                EmptyState::new("Nessuna corrispondenza")
                    .icon(IconName::SearchX)
                    .detail("Nessun pezzo corrisponde ai filtri attivi.")
                    .action(
                        Button::new("rank-clear-empty", "Azzera filtri")
                            .ghost()
                            .size(ButtonSize::Sm)
                            .on_click(move |_, window, cx| clear_this.update(cx, |s, cx| s.clear_rank_filters(window, cx))),
                    ),
            )
            .into_any_element()
    } else {
        let range_text = format!(
            "Mostro {}–{} di {} · pagina {} di {}",
            fmt_int(start + 1),
            fmt_int(end),
            fmt_int(total_shown),
            page + 1,
            total_pages
        );

        let pager = |id: &'static str, target: Entity<Studio>| {
            (total_pages > 1).then(|| {
                Pagination::new(id, page, total_pages).on_change(move |next, _, cx| {
                    target.update(cx, |s, cx| {
                        s.rank_page = next;
                        cx.notify();
                    });
                })
            })
        };

        let sort_dir_icon = if studio.rank_best_first {
            IconName::ArrowDownWideNarrow
        } else {
            IconName::ArrowUpNarrowWide
        };

        let col_header = Inset::new().pad_x(Spacing::S3).pad_y(Spacing::S1).child(
            Row::new()
                .gap(Spacing::S3)
                .items(Items::Center)
                .child(Frame::new().w(Extent::Units(12)).fixed().child(Text::caption("#").ink(Ink::Fg3)))
                .child(Frame::new().grow().no_min_w().child(Text::caption("Pezzo · posto · set").ink(Ink::Fg3)))
                .child(
                    Frame::new().w(Extent::Units(52)).fixed().child(
                        Text::caption(match studio.rank_which {
                            Which::Worn => "Indossato da",
                            Which::Free => "Serve di più a",
                            Which::All => "Personaggio",
                        })
                        .ink(Ink::Fg3),
                    ),
                )
                .child(
                    Frame::new().w(Extent::Units(36)).fixed().child(
                        Row::new()
                            .gap(Spacing::S1)
                            .items(Items::Center)
                            .child(icon(IconName::Gauge))
                            .child(
                                Text::caption("Punteggio")
                                    .ink(if studio.rank_by == By::Score { Ink::Fg } else { Ink::Fg3 }),
                            )
                            .when(studio.rank_by == By::Score, |r| r.child(icon(sort_dir_icon))),
                    ),
                )
                .child(
                    Frame::new().w(Extent::Units(48)).fixed().child(
                        Row::new()
                            .gap(Spacing::S1)
                            .items(Items::Center)
                            .child(icon(IconName::Dices))
                            .child(
                                Text::caption("Fortuna")
                                    .ink(if studio.rank_by == By::Luck { Ink::Fg } else { Ink::Fg3 }),
                            )
                            .when(studio.rank_by == By::Luck, |r| r.child(icon(sort_dir_icon))),
                    ),
                )
                .child(Frame::new().w(Extent::Units(36)).fixed().child(Text::caption("Azione").ink(Ink::Fg3))),
        );

        // Fra i liberi, quali sono già tenuti.
        let free: BTreeMap<&str, bool> = match &game.data.inventory {
            Loaded::Ready(inventory) => {
                let shown: BTreeSet<&str> = slice.iter().filter(|(_, r)| !r.worn).map(|(_, r)| r.id.as_str()).collect();
                inventory.gear.iter().filter(|g| shown.contains(g.id.as_str())).map(|g| (g.id.as_str(), game.keeps(g))).collect()
            }
            _ => BTreeMap::new(),
        };
        let rows = slice.iter().enumerate().map(|(i, (rank_pos, r))| {
            rank_row_card(game, i, *rank_pos, r, studio.rank_which, free.get(r.id.as_str()).copied(), shell_ent.clone())
        });

        Card::new()
            .level(Level::Surface)
            .child(
                Stack::new()
                    .gap(Spacing::S2)
                    .child(
                        Row::new()
                            .gap(Spacing::S3)
                            .items(Items::Center)
                            .justify(Justify::Between)
                            .child(Text::caption(range_text).ink(Ink::Fg2))
                            .when_some(pager("rank-pg-top", this.clone()), |r, p| r.child(p)),
                    )
                    .child(col_header)
                    .child(Stack::new().gap(Spacing::S1_5).children(rows))
                    .when_some(pager("rank-pg-bot", this), |s, p| {
                        s.child(Row::new().pad_top(Spacing::S2).justify(Justify::End).child(p))
                    }),
            )
            .into_any_element()
    };

    Stack::new()
        .gap(Spacing::S4)
        .child(meaning_band)
        .child(kpis)
        .child(toolbar)
        .child(ledger)
        .into_any_element()
}

fn summary_kpis(rows: &[&RankRow], unjudged: usize, no_odds: bool) -> Grid {
    let count = rows.len();
    let worn_n = rows.iter().filter(|r| r.worn).count();
    let free_n = count.saturating_sub(worn_n);

    let avg_score = (!rows.is_empty()).then(|| (rows.iter().map(|r| r.score).sum::<f64>() / rows.len() as f64).round());
    let score_range = if rows.is_empty() {
        "Nessun pezzo".to_owned()
    } else {
        let min = rows.iter().map(|r| r.score).fold(f64::INFINITY, f64::min);
        let max = rows.iter().map(|r| r.score).fold(f64::NEG_INFINITY, f64::max);
        format!("da {min:.0} a {max:.0} su 100")
    };

    let luck_vals: Vec<f64> = rows.iter().filter_map(|r| r.luck.points).collect();
    let avg_luck = (!luck_vals.is_empty()).then(|| (luck_vals.iter().sum::<f64>() / luck_vals.len() as f64).round());
    let luck_caption = if no_odds {
        "Probabilità assenti in questo gioco".to_owned()
    } else if luck_vals.is_empty() {
        "Nessuno con fortuna stimabile".to_owned()
    } else {
        format!("{} misurabili su {}", fmt_int(luck_vals.len()), fmt_int(count))
    };

    let first_n = rows.iter().filter(|r| r.first).count();
    let stopgap_n = rows.iter().filter(|r| r.stopgap).count();
    let priority_caption = match (stopgap_n, unjudged) {
        (0, 0) => "Il pezzo peggiore di ogni personaggio".to_owned(),
        (s, 0) => format!("{s} ripieghi nel posto principale"),
        (0, u) => format!("{} pezzi con secondarie senza guida", fmt_int(u)),
        (s, u) => format!("{s} ripieghi · {} senza guida", fmt_int(u)),
    };

    Grid::new("rank-kpis-grid")
        .cell(
            Col::new(
                MetricTile::new("Pezzi in elenco", Some(count as f64), "")
                    .caption(format!("{} indossati · {} liberi", fmt_int(worn_n), fmt_int(free_n)))
                    .icon(IconTile::new(IconName::ListOrdered).series(0)),
            )
            .span(12)
            .sm(6)
            .lg(3),
        )
        .cell(
            Col::new(
                MetricTile::new("Qualità media", avg_score, "/100")
                    .caption(score_range)
                    .icon(IconTile::new(IconName::Gauge).series(1)),
            )
            .span(12)
            .sm(6)
            .lg(3),
        )
        .cell(
            Col::new(
                MetricTile::new("Fortuna media", avg_luck, if avg_luck.is_some() { "/100" } else { "" })
                    .caption(luck_caption)
                    .icon(IconTile::new(IconName::Dices).series(2)),
            )
            .span(12)
            .sm(6)
            .lg(3),
        )
        .cell(
            Col::new(
                MetricTile::new("Primi da sostituire", Some(first_n as f64), "")
                    .caption(priority_caption)
                    .icon(IconTile::new(IconName::Target).series(3)),
            )
            .span(12)
            .sm(6)
            .lg(3),
        )
}

fn controls_bar(studio: &Studio, base_rows: &[&RankRow], shown: usize, this: Entity<Studio>) -> impl IntoElement {
    let which_idx = match studio.rank_which {
        Which::Worn => 0,
        Which::Free => 1,
        Which::All => 2,
    };
    let by_idx = match studio.rank_by {
        By::Score => 0,
        By::Luck => 1,
    };
    let dir_idx = usize::from(studio.rank_best_first);

    let t_which = this.clone();
    let which_seg = Segmented::new("rank-which", WHICH_LABELS, which_idx).on_select(move |i, _, cx| {
        let next = match i {
            1 => Which::Free,
            2 => Which::All,
            _ => Which::Worn,
        };
        t_which.update(cx, |s, cx| {
            s.rank_which = next;
            s.rank_page = 0;
            cx.notify();
        });
    });

    let t_by = this.clone();
    let by_seg = Segmented::new("rank-by", BY_LABELS, by_idx).on_select(move |i, _, cx| {
        let next = if i == 1 { By::Luck } else { By::Score };
        t_by.update(cx, |s, cx| {
            s.rank_by = next;
            s.rank_page = 0;
            cx.notify();
        });
    });

    let t_dir = this.clone();
    let dir_seg = Segmented::new("rank-dir", DIR_LABELS, dir_idx).on_select(move |i, _, cx| {
        t_dir.update(cx, |s, cx| {
            s.rank_best_first = i == 1;
            s.rank_page = 0;
            cx.notify();
        });
    });

    let can_first_only = studio.rank_which != Which::Free;
    let first_only = studio.rank_first_only && can_first_only;
    let t_first = this.clone();
    let first_pill = can_first_only.then(|| {
        Pill::new("Solo 1° da sostituire")
            .id("rank-first-only")
            .tone(if first_only { Tone::Warn } else { Tone::Neutral })
            .icon(IconName::Target)
            .on_click(move |_, _, cx| {
                t_first.update(cx, |s, cx| {
                    s.rank_first_only = !s.rank_first_only;
                    s.rank_page = 0;
                    cx.notify();
                });
            })
    });

    let has_active_filter = !studio.rank_query.trim().is_empty() || first_only;
    let t_clear = this;
    let clear_btn = has_active_filter.then(|| {
        Button::new("rank-clear-filters", "Azzera filtri")
            .ghost()
            .size(ButtonSize::Sm)
            .icon(IconName::Close)
            .on_click(move |_, window, cx| t_clear.update(cx, |s, cx| s.clear_rank_filters(window, cx)))
    });

    let count_note = if shown == base_rows.len() {
        format!("{} pezzi", fmt_int(shown))
    } else {
        format!("{} di {}", fmt_int(shown), fmt_int(base_rows.len()))
    };

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Cluster::new()
                    .gap(Spacing::S3)
                    .child(
                        Row::new()
                            .gap(Spacing::S2)
                            .items(Items::Center)
                            .child(Text::caption("Pezzi:").ink(Ink::Fg3))
                            .child(which_seg),
                    )
                    .child(
                        Row::new()
                            .gap(Spacing::S2)
                            .items(Items::Center)
                            .child(Text::caption("Ordina:").ink(Ink::Fg3))
                            .child(by_seg),
                    )
                    .child(dir_seg)
                    .when_some(first_pill, |c, pill| c.child(pill)),
            )
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(
                        Frame::new()
                            .grow()
                            .no_min_w()
                            .child(Field::new(&studio.rank_search).icon(IconName::Search).clearable(true).full_width().label("Filtra classifica")),
                    )
                    .when_some(clear_btn, |r, b| r.child(Frame::new().fixed().child(b)))
                    .child(Frame::new().fixed().child(Text::caption(count_note).ink(Ink::Fg3))),
            ),
    )
}

#[allow(clippy::too_many_arguments)]
fn rank_row_card(
    game: &Game,
    idx: usize,
    rank_pos: usize,
    r: &RankRow,
    which: Which,
    // Assente = pezzo indossato.
    kept: Option<bool>,
    shell_ent: Entity<Shell>,
) -> impl IntoElement {
    let role_id = r.role.clone();
    let role_shell = shell_ent.clone();
    let role_hint = if r.worn { "Indossa" } else { "Serve di più a" };

    let role_cell = Card::new()
        .id(SharedString::from(format!("rk-role-{idx}-{}", r.id)))
        .level(Level::Surface)
        .elevation(Elevation::Flat)
        .on_click(move |_, _, cx| {
            role_shell.update(cx, |s, cx| {
                s.panel.select(Some(&role_id));
                s.studio_tab = 0;
                cx.notify();
            });
        })
        .child(
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .child(thumb(
                    SharedString::from(format!("rk-av-{idx}-{}", r.role)),
                    game.icon(|ic| &ic.roles, &r.role),
                    &r.role_name,
                    TileSize::Xs,
                ))
                .child(
                    Stack::new()
                        .grow()
                        .no_min_w()
                        .gap(Spacing::S0)
                        .child(Text::caption(role_hint).ink(Ink::Fg3).lines(1))
                        .child(Text::body(r.role_name.clone()).weight(Weight::Medium).lines(1)),
                )
                .child(icon(IconName::ChevronRight)),
        );

    let tags = Cluster::new()
        .gap(Spacing::S1)
        .when(r.first, |c| {
            c.child(Pill::new("1° da sostituire").tone(Tone::Warn).icon(IconName::Target))
        })
        .when(r.stopgap, |c| {
            c.child(Pill::new("Ripiego").tone(Tone::Err).icon(IconName::TriangleAlert))
        })
        .when(which == Which::All, |c| {
            if r.worn {
                c.child(Pill::new("Indossato").tone(Tone::Neutral))
            } else {
                c.child(Pill::new("Libero").tone(Tone::Accent))
            }
        });

    let piece_meta = if r.set.is_empty() {
        format!("{} · liv. {}", r.slot, r.level)
    } else {
        format!("{} · {} · liv. {}", r.slot, r.set, r.level)
    };

    let score_cell = Stack::new()
        .gap(Spacing::S1)
        .child(Row::new().child(quality_pill(Some(r.score))))
        .child(ProgressBar::new(Some((r.score / 100.0).clamp(0.0, 1.0) as f32)).tone(score_tone(Some(r.score))));

    let luck_cell: AnyElement = if r.luck.points.is_some() {
        Stack::new()
            .gap(Spacing::S1)
            .child(Row::new().child(luck_pill_with_why(SharedString::from(format!("rk-lk-{idx}-{}", r.id)), r.luck)))
            .child(luck_range_bar(r.luck, false))
            .into_any_element()
    } else {
        Stack::new()
            .gap(Spacing::S0_5)
            .child(luck_pill_with_why(SharedString::from(format!("rk-lk-{idx}-{}", r.id)), r.luck))
            .when_some(r.luck.why, |s, why| s.child(Text::caption(why).ink(Ink::Fg3).lines(2)))
            .into_any_element()
    };

    let action_cell: AnyElement = if r.worn {
        let who = r.role.clone();
        let search_shell = shell_ent;
        Button::new(SharedString::from(format!("rk-srch-{idx}-{}", r.id)), "Migliora")
            .size(ButtonSize::Sm)
            .icon(IconName::Sparkles)
            .on_click(move |_, _, cx| {
                search_shell.update(cx, |s, cx| s.improve_role(&who, cx));
            })
            .into_any_element()
    } else {
        let open_id = r.role.clone();
        let open_shell = shell_ent;
        let keep_button = kept.map(|kept| {
            let (gear, shell) = (r.id.clone(), open_shell.clone());
            let label = if kept { "Non tenerlo più" } else { "Tieni comunque" };
            Button::new(SharedString::from(format!("rk-keep-{idx}-{}", r.id)), label)
                .ghost()
                .size(ButtonSize::Sm)
                .on_click(move |_, _, cx| shell.update(cx, |s, cx| s.keep(&gear, !kept, cx)))
        });
        let open_button = Button::new(SharedString::from(format!("rk-open-{idx}-{}", r.id)), "Scheda")
            .ghost()
            .size(ButtonSize::Sm)
            .icon(IconName::ArrowRight)
            .on_click(move |_, _, cx| {
                open_shell.update(cx, |s, cx| {
                    s.panel.select(Some(&open_id));
                    s.studio_tab = 0;
                    cx.notify();
                });
            });
        Stack::new()
            .gap(Spacing::S1)
            .child(open_button)
            .when_some(keep_button, |s, b| s.child(b))
            .into_any_element()
    };

    Card::new().level(Level::Raised).child(
        Row::new()
            .gap(Spacing::S3)
            .items(Items::Center)
            .child(
                Frame::new()
                    .w(Extent::Units(12))
                    .fixed()
                    .child(Text::numeric(format!("#{rank_pos}")).ink(if rank_pos <= 3 { Ink::Fg } else { Ink::Fg3 })),
            )
            .child(
                Row::new()
                    .grow()
                    .no_min_w()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(thumb(
                        SharedString::from(format!("rk-g-{idx}-{}", r.id)),
                        game.icon(|ic| &ic.gear, &r.name),
                        &r.name,
                        TileSize::Sm,
                    ))
                    .child(
                        Stack::new()
                            .grow()
                            .no_min_w()
                            .gap(Spacing::S0_5)
                            .child(Text::body(r.name.clone()).weight(Weight::Medium).lines(1))
                            .child(Text::caption(piece_meta).ink(Ink::Fg3).lines(1))
                            .when(r.first || r.stopgap || which == Which::All, |s| s.child(tags)),
                    ),
            )
            .child(Frame::new().w(Extent::Units(52)).fixed().child(role_cell))
            .child(Frame::new().w(Extent::Units(36)).fixed().child(score_cell))
            .child(Frame::new().w(Extent::Units(48)).fixed().child(luck_cell))
            .child(Frame::new().w(Extent::Units(36)).fixed().child(action_cell)),
    )
}

fn fmt_int(n: usize) -> String {
    format_number_in(n as f64, 0, None, ',')
}
