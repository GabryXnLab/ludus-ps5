//! Area centrale: panoramica del gioco (nessun personaggio aperto) oppure scheda completa modificabile.

use kosmos::prelude::*;
use ludus_gear::choices::{BASE, Field as GearField, Scope, Value};
use ludus_panel::farm::FarmView;
use ludus_panel::quality::MEANING;
use ludus_panel::sheet::{Choice, Chosen, FloorRow, ModeTab, Origin, OtherSets, Sheet, Wants, WeightRow};
use ludus_panel::state::{Game, RoleDetail, points};
use ludus_panel::verdicts::Verdicts;

use super::{confirm_reset_role, lead, origin_pill, reset_field_button, verdicts, was_note};
use crate::shell::Shell;
use crate::studio::Studio;
use crate::views::{
    luck_meaning_popover, luck_pill, luck_range_bar, luck_tone, no_odds_callout, quality_pill, score_pill,
    score_tone, shown_game, tagged, tagged_line, thumb,
};

pub fn view(studio: &Studio, _window: &mut Window, cx: &mut Context<Studio>) -> AnyElement {
    let shell_ent = studio.shell.clone();
    let this = cx.entity();
    let shell = studio.shell.read(cx);

    if let Some(wait) = crate::views::opening(shell) {
        return wait;
    }
    let Some(game) = &shell.panel.game else {
        return Card::new()
            .fill()
            .child(EmptyState::new("Nessun gioco caricato").icon(IconName::Gamepad2).detail("Controlla i profili in games/ per iniziare."))
            .into_any_element();
    };

    if shell.panel.improve.is_some() {
        let key = shell.panel.detail.as_ref().map_or("none", |d| d.row.id.as_str());
        return Scroll::new(SharedString::from(format!("studio-improve-scroll-{}-{key}", game.id)))
            .fill()
            .gap(Spacing::S3)
            .child(Frame::new().fixed().child(crate::views::improve::page(&shell_ent, shell)))
            .into_any_element();
    }

    let (Some(sheet), Some(detail)) = (shell.panel.sheet(), shell.panel.detail.as_ref()) else {
        let choices = shell.panel.choices();
        let draft_verdicts = shell.panel.edit.draft.as_ref().and_then(|d| d.game()).map(|g| &g.verdicts);
        return overview(game, choices.roles.len(), choices.scope, draft_verdicts, shell_ent);
    };

    let current_mode = sheet.viewed();
    let extra_modes = sheet.modes.iter().filter(|m| m.id != BASE).count();
    let has_role_edits = shell.panel.choices().roles.contains_key(&sheet.role);
    let no_guide = sheet.source.is_empty();
    let active_game = shown_game(&shell.panel).unwrap_or(game);

    Scroll::new(SharedString::from(format!("studio-sheet-scroll-{}", sheet.role)))
        .fill()
        .gap(Spacing::S3)
        .child(Frame::new().fixed().child(hero_header(
            game,
            active_game,
            &shell.panel,
            detail,
            &sheet,
            current_mode,
            has_role_edits,
            extra_modes,
            shell_ent.clone(),
        )))
        .child(Frame::new().fixed().child(modes_strip(studio, &sheet, current_mode, shell_ent.clone(), this.clone())))
        .when_some(super::need::of_role(game, &shell.panel, &sheet.role, shell_ent.clone()), |s, mine| s.child(Frame::new().fixed().child(mine)))
        .when(no_guide, |s| {
            s.child(
                Frame::new().fixed().child(
                    Callout::info(
                        "Questo personaggio non ha ancora una guida nel catalogo: tutti i criteri qui sotto sono vuoti o a zero finché non li imposti tu.",
                    )
                    .title("Nessuna guida"),
                ),
            )
        })
        .when_some(sheet.lead.as_ref(), |s, lead_row| {
            s.child(Frame::new().fixed().child(lead::view(studio, game, lead_row, shell_ent.clone(), this.clone())))
        })
        .child(Frame::new().fixed().child(sets_section(studio, game, &sheet.sets, sheet.other_sets.as_ref(), shell_ent.clone(), this.clone())))
        .child(Frame::new().fixed().child(mains_section(game, &sheet.mains, shell_ent.clone())))
        .child(Frame::new().fixed().child(weights_section(studio, game, &sheet.weights, shell_ent.clone(), this.clone())))
        .child(Frame::new().fixed().child(weapons_section(studio, game, &sheet.weapons, shell_ent.clone(), this.clone())))
        .child(Frame::new().fixed().child(floors_section(game, &sheet.floors, sheet.floors_note.as_deref(), shell_ent)))
        .into_any_element()
}

/// Panoramica del gioco quando nessun personaggio è selezionato: utile e subito azionabile.
fn overview(
    game: &Game,
    touched_roles: usize,
    shown_scope: Scope,
    draft_verdicts: Option<&Verdicts>,
    shell: Entity<Shell>,
) -> AnyElement {
    let total = game.roles.len();
    let gear_scores: Vec<f64> = game.roles.iter().filter_map(|r| r.gear).collect();
    let avg_gear = (!gear_scores.is_empty()).then(|| (gear_scores.iter().sum::<f64>() / gear_scores.len() as f64).round());
    let luck_scores: Vec<f64> = game.roles.iter().filter_map(|r| r.luck.points).collect();
    let avg_luck = (!luck_scores.is_empty()).then(|| (luck_scores.iter().sum::<f64>() / luck_scores.len() as f64).round());
    let no_odds = game.quality.sources.is_empty();
    let domains = match &game.farm {
        FarmView::Rows(rows) => Some(rows.len() as f64),
        FarmView::Nothing => Some(0.0),
        FarmView::Unknown => None,
    };

    let open_ranking_shell = shell.clone();
    let ranking_btn = Button::new("ov-open-ranking", "Classifica pezzi")
        .ghost()
        .icon(IconName::ListOrdered)
        .on_click(move |_, _, cx| {
            open_ranking_shell.update(cx, |s, cx| {
                s.studio_tab = 3;
                cx.notify();
            });
        });

    let open_farm_shell = shell.clone();
    let farm_btn = Button::new("ov-open-farm", "Piano di farm")
        .ghost()
        .icon(IconName::Compass)
        .on_click(move |_, _, cx| {
            open_farm_shell.update(cx, |s, cx| {
                s.studio_tab = 1;
                cx.notify();
            });
        });

    let hero = Frame::new().fixed().child(
        Card::new().aura(CardAura::Accent).child(
            Row::new()
                .gap(Spacing::S4)
                .items(Items::Center)
                .child(IconTile::new(IconName::Users).tone(Tone::Accent).size(TileSize::Lg))
                .child(
                    Stack::new()
                        .grow()
                        .no_min_w()
                        .gap(Spacing::S1)
                        .child(Text::h2(format!("Panoramica · {}", game.data.profile.name)))
                        .child(
                            Text::body("Seleziona un personaggio dall'elenco a sinistra per ispezionare qualità, fortuna nelle secondarie e criteri della build.")
                                .ink(Ink::Fg2),
                        ),
                )
                .child(
                    Frame::new().fixed().child(
                        Row::new()
                            .gap(Spacing::S2)
                            .items(Items::Center)
                            .child(ranking_btn)
                            .child(farm_btn),
                    ),
                ),
        ),
    );

    let luck_caption = if no_odds {
        "Probabilità assenti per questo gioco".to_owned()
    } else if avg_luck.is_some() {
        "50 è nella norma · secondarie".to_owned()
    } else {
        "Nessun personaggio misurabile".to_owned()
    };

    let kpis = Grid::new("ov-kpis-grid")
        .cell(
            Col::new(
                MetricTile::new("Personaggi letti", (total > 0).then_some(total as f64), "")
                    .caption(format!("{touched_roles} personalizzati"))
                    .icon(IconTile::new(IconName::Users).series(0)),
            )
            .span(12)
            .sm(6)
            .lg(3),
        )
        .cell(
            Col::new(
                MetricTile::new("Equipaggiamento medio", avg_gear, "/100")
                    .caption("Qualità pezzi indossati")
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
            Col::new(MetricTile::new("Domini di farm", domains, "").icon(IconTile::new(IconName::Compass).series(3)))
                .span(12)
                .sm(6)
                .lg(3),
        );

    let spotlight: AnyElement = if game.roles.is_empty() {
        Card::new()
            .child(EmptyState::new("Nessun personaggio disponibile").icon(IconName::Users).detail("Avvia una lettura dal gioco per popolare il roster."))
            .into_any_element()
    } else {
        let mut grid = Grid::new("ov-attention-grid");
        for r in game.roles.iter().take(6) {
            let id = r.id.clone();
            let pick_shell = shell.clone();
            let [worn, _] = r.lines();
            let element = game.icon(|i| &i.role_elements, &r.id);
            let weakest = game.quality.weakest_of(&r.id);
            let card = Card::new()
                .id(SharedString::from(format!("ov-role-{}", r.id)))
                .level(Level::Surface)
                .on_click(move |_, _, cx| {
                    pick_shell.update(cx, |s, cx| {
                        s.panel.select(Some(&id));
                        cx.notify();
                    });
                })
                .child(
                    Stack::new()
                        .gap(Spacing::S2)
                        .child(
                            Row::new()
                                .gap(Spacing::S2)
                                .items(Items::Center)
                                .child(thumb(SharedString::from(format!("ov-av-{}", r.id)), game.icon(|i| &i.roles, &r.id), &r.name, TileSize::Md))
                                .child(
                                    Stack::new()
                                        .grow()
                                        .no_min_w()
                                        .gap(Spacing::S0_5)
                                        .child(tagged_line(SharedString::from(format!("ov-el-{}", r.id)), element, "elemento", Text::h3(r.name.clone())))
                                        .child(Text::caption(worn).ink(Ink::Fg3).lines(1)),
                                )
                                .child(score_pill(r.total)),
                        )
                        .child(
                            Row::new()
                                .gap(Spacing::S2)
                                .items(Items::Center)
                                .child(Text::caption("Equip.").ink(Ink::Fg3))
                                .child(quality_pill(r.gear))
                                .child(Text::caption("Fortuna").ink(Ink::Fg3))
                                .child(luck_pill(r.luck)),
                        )
                        .when_some(weakest, |s, w| {
                            let label = if w.stopgap {
                                format!("1° da sostituire: {} ({:.0} · ripiego)", w.name, w.score)
                            } else {
                                format!("1° da sostituire: {} ({:.0})", w.name, w.score)
                            };
                            s.child(Text::caption(label).ink(Ink::Fg3).lines(1))
                        }),
                );
            grid = grid.cell(Col::new(card).span(12).md(6).xl(4));
        }

        Stack::new()
            .gap(Spacing::S2)
            .child(SectionHeader::new("Da cui conviene partire").eyebrow("Priorità"))
            .child(grid)
            .into_any_element()
    };

    let junk = verdicts::junk_alert(game, &game.verdicts, shell.clone());
    let labels = verdicts::labels_board(game, shown_scope, draft_verdicts, shell.clone());

    Scroll::new("studio-overview-scroll")
        .fill()
        .gap(Spacing::S4)
        .child(hero)
        .child(Frame::new().fixed().child(kpis))
        .when(no_odds, |s| s.child(Frame::new().fixed().child(no_odds_callout())))
        .when_some(junk, |s, alert| s.child(Frame::new().fixed().child(alert)))
        .child(Frame::new().fixed().child(labels))
        .child(Frame::new().fixed().child(spotlight))
        .into_any_element()
}

/// Testata del personaggio aperto: identità, plancia a due assi (Equipaggiamento + 1° da sostituire / Fortuna secondarie), fonte e ripristino.
#[allow(clippy::too_many_arguments)]
fn hero_header(
    game: &Game,
    active_game: &Game,
    _panel: &ludus_panel::Panel,
    detail: &RoleDetail,
    sheet: &Sheet,
    current_mode: Option<&ModeTab>,
    has_role_edits: bool,
    extra_modes: usize,
    shell: Entity<Shell>,
) -> impl IntoElement {
    let row = &detail.row;
    let ring_tone = score_tone(row.total);
    let source_text = if sheet.source.is_empty() {
        "Nessuna guida calcolata".to_owned()
    } else {
        format!("Guida base: {}", sheet.source)
    };
    let role_name = sheet.name.clone();
    let role_id = row.id.clone();
    let improve_shell = shell.clone();
    let improve_btn = Button::new(SharedString::from(format!("sheet-build-improve-{}", row.id)), "Builda e migliora")
        .primary()
        .icon(IconName::WandSparkles)
        .on_click(move |_, _, cx| {
            improve_shell.update(cx, |s, cx| s.improve_role(&role_id, cx));
        });
    let reset_shell = shell.clone();
    let reset_btn = Button::new("sheet-reset-role", "Ripristina personaggio")
        .ghost()
        .size(ButtonSize::Sm)
        .icon(IconName::RotateCcw)
        .disabled(!has_role_edits)
        .on_click(move |_, window, cx| confirm_reset_role(reset_shell.clone(), role_name.clone(), extra_modes, window, cx));

    let role_luck = active_game.quality.of_role(&row.id, &sheet.mode);
    let mode_diff = current_mode.filter(|m| !m.in_use).map(|m| m.name.clone());
    let weakest = active_game.quality.weakest_of(&row.id);
    let no_odds = active_game.quality.sources.is_empty();

    let weakest_block: AnyElement = match weakest {
        Some(w) => {
            let who = w.role.clone();
            let search_shell = shell.clone();
            Card::new()
                .level(Level::Surface)
                .elevation(Elevation::Flat)
                .child(
                    Stack::new()
                        .gap(Spacing::S1_5)
                        .child(
                            Row::new()
                                .gap(Spacing::S1_5)
                                .items(Items::Center)
                                .child(Pill::new("1° da sostituire").tone(Tone::Warn).icon(IconName::Target))
                                .when(w.stopgap, |r| r.child(Pill::new("Ripiego").tone(Tone::Err).icon(IconName::TriangleAlert)))
                                .child(Spacer::new())
                                .child(
                                    Button::new(SharedString::from(format!("sh-wk-srch-{}", w.id)), "Migliora")
                                        .size(ButtonSize::Sm)
                                        .icon(IconName::Sparkles)
                                        .on_click(move |_, _, cx| {
                                            search_shell.update(cx, |s, cx| s.improve_role(&who, cx));
                                        }),
                                ),
                        )
                        .child(
                            Row::new()
                                .gap(Spacing::S2)
                                .items(Items::Center)
                                .child(thumb(
                                    SharedString::from(format!("sh-wk-g-{}", w.id)),
                                    game.icon(|ic| &ic.gear, &w.name),
                                    &w.name,
                                    TileSize::Sm,
                                ))
                                .child(
                                    Stack::new()
                                        .grow()
                                        .no_min_w()
                                        .gap(Spacing::S0)
                                        .child(Text::body(w.name.clone()).weight(Weight::Medium).lines(1))
                                        .child(Text::caption(format!("{} · liv. {}", w.slot, w.level)).ink(Ink::Fg3).lines(1)),
                                )
                                .child(quality_pill(Some(w.score)))
                                .child(luck_pill(w.luck)),
                        ),
                )
                .into_any_element()
        }
        None => Text::caption("Nessun pezzo indossato giudicabile da sostituire.")
            .ink(Ink::Fg3)
            .into_any_element(),
    };

    let quality_panel = Card::new().level(Level::Raised).fill().child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(IconTile::new(IconName::Gauge).tone(score_tone(row.gear)).size(TileSize::Xs))
                    .child(Frame::new().grow().no_min_w().child(SectionLabel::new("Equipaggiamento")))
                    .child(Text::h2(points(row.gear)).tone(score_tone(row.gear)))
                    .when(row.gear.is_some(), |r| r.child(Text::caption("/100").ink(Ink::Fg3))),
            )
            .child(
                ProgressBar::new(row.gear.map(|g| (g / 100.0).clamp(0.0, 1.0) as f32))
                    .tone(score_tone(row.gear))
                    .id(SharedString::from(format!("sh-gear-bar-{}", row.id))),
            )
            .child(weakest_block),
    );

    let luck_panel = Card::new().level(Level::Raised).fill().child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(IconTile::new(IconName::Dices).tone(luck_tone(role_luck.points)).size(TileSize::Xs))
                    .child(Frame::new().grow().no_min_w().child(SectionLabel::new("Fortuna")))
                    .when_some(mode_diff, |r, m| r.child(Pill::new(m).tone(Tone::Highlight)))
                    .child(Text::h2(role_luck.text()).tone(luck_tone(role_luck.points)))
                    .when(role_luck.points.is_some(), |r| r.child(Text::caption("/100").ink(Ink::Fg3)))
                    .child(luck_meaning_popover(
                        SharedString::from(format!("sh-lk-info-{}", row.id)),
                        &active_game.quality.sources,
                    )),
            )
            .child(luck_range_bar(role_luck, true))
            .when(no_odds, |s| {
                s.child(
                    Text::caption("Per questo gioco non si conoscono le probabilità delle secondarie: la fortuna non si può stimare.")
                        .ink(Ink::Fg2),
                )
            })
            .when(!no_odds && role_luck.points.is_none(), |s| {
                s.when_some(role_luck.why, |s, why| s.child(Text::caption(why).ink(Ink::Fg2)))
            })
            .child(Text::caption(MEANING).ink(Ink::Fg3)),
    );

    let dual_bench = Grid::new(SharedString::from(format!("sh-dual-{}", row.id)))
        .cell(Col::new(quality_panel).span(12).lg(6))
        .cell(Col::new(luck_panel).span(12).lg(6));

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(
                Row::new()
                    .gap(Spacing::S3)
                    .items(Items::Center)
                    .child(thumb(SharedString::from(format!("sh-av-{}", row.id)), game.icon(|i| &i.roles, &row.id), &row.name, TileSize::Lg))
                    .child(
                        Stack::new()
                            .grow()
                            .no_min_w()
                            .gap(Spacing::S0_5)
                            .child(tagged_line(
                                SharedString::from(format!("sh-el-{}", row.id)),
                                game.icon(|i| &i.role_elements, &row.id),
                                "elemento",
                                Text::h2(row.name.clone()),
                            ))
                            .child(Text::caption(row.worn.clone()).ink(Ink::Fg3).lines(1)),
                    )
                    .child(
                        Frame::new().fixed().child(
                            Row::new()
                                .gap(Spacing::S3)
                                .items(Items::Center)
                                .child(
                                    StatRow::new()
                                        .stat(Stat::new(points(row.growth), "Crescita"))
                                        .stat(Stat::new(points(row.total), "Totale")),
                                )
                                .child(ProgressRing::maybe(row.total.map(|t| (t / 100.0) as f32)).tile_size(TileSize::Lg).tone(ring_tone)),
                        ),
                    ),
            )
            .child(dual_bench)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(Frame::new().grow().no_min_w().child(Text::caption(source_text).ink(Ink::Fg2)))
                    .child(Frame::new().fixed().child(reset_btn))
                    .child(Frame::new().fixed().child(improve_btn)),
            ),
    )
}

/// Le modalità da guardare; quella in uso è segnata.
pub(in crate::views) fn mode_pills(sheet: &Sheet, shell: Entity<Shell>) -> impl Iterator<Item = Pill> {
    sheet.modes.iter().map(move |m| {
        let active = m.id == sheet.mode;
        let id = m.id.clone();
        let sh = shell.clone();
        let label = if m.in_use { format!("{} · in uso", m.name) } else { m.name.clone() };
        let tone = if active {
            Tone::Accent
        } else if m.in_use {
            Tone::Ok
        } else {
            Tone::Neutral
        };
        let mut pill = Pill::new(label)
            .id(SharedString::from(format!("mode-tab-{}", m.id)))
            .tone(tone)
            .on_click(move |_, _, cx| {
                sh.update(cx, |s, cx| {
                    s.panel.edit.mode = id.clone();
                    cx.notify();
                });
            });
        if m.in_use {
            pill = pill.icon(IconName::Check);
        } else if m.touched {
            pill = pill.icon(IconName::Pencil);
        }
        pill
    })
}

/// Barra delle modalità del personaggio: selezione, stato «In uso», rinomina inline, aggiunta, ripristino e rimozione.
fn modes_strip(
    studio: &Studio,
    sheet: &Sheet,
    current: Option<&ModeTab>,
    shell: Entity<Shell>,
    this: Entity<Studio>,
) -> impl IntoElement {
    let is_in_use = current.is_some_and(|m| m.in_use);
    let can_remove = sheet.mode != BASE;
    let current_name = current.map_or_else(String::new, |m| m.name.clone());

    let add_shell = shell.clone();
    let add_btn = Button::new("mode-add", "Nuova modalità")
        .ghost()
        .size(ButtonSize::Sm)
        .icon(IconName::Plus)
        .on_click(move |_, _, cx| add_shell.update(cx, |s, cx| s.edit(|p| p.add_mode(None), cx)));

    let use_shell = shell.clone();
    let use_btn = Button::new("mode-use", "Metti in uso")
        .primary()
        .size(ButtonSize::Sm)
        .icon(IconName::Check)
        .on_click(move |_, _, cx| use_shell.update(cx, |s, cx| s.edit(|p| p.use_mode(), cx)));

    let rename_this = this.clone();
    let rename_name = current_name.clone();
    let rename_btn = IconButton::new("mode-rename", IconName::Pencil, "Rinomina modalità")
        .on_click(move |_, window, cx| rename_this.update(cx, |s, cx| s.begin_rename(&rename_name, window, cx)));

    let reset_shell = shell.clone();
    let reset_mode_btn = IconButton::new("mode-reset", IconName::RotateCcw, "Ripristina i valori di questa modalità")
        .enabled(sheet.touched)
        .on_click(move |_, _, cx| reset_shell.update(cx, |s, cx| s.edit(|p| p.reset_mode(), cx)));

    let remove_shell = shell.clone();
    let remove_btn = IconButton::new("mode-remove", IconName::Trash, "Elimina questa modalità")
        .enabled(can_remove)
        .on_click(move |_, _, cx| remove_shell.update(cx, |s, cx| s.edit(|p| p.remove_mode(), cx)));

    let rename_bar = studio.renaming.then(|| {
        let ok_this = this.clone();
        let cancel_this = this.clone();
        let input_ent = studio.mode_name.clone();
        Row::new()
            .gap(Spacing::S2)
            .items(Items::Center)
            .child(Frame::new().w(Extent::Units(64)).child(Field::new(&studio.mode_name).full_width().label("Nome modalità")))
            .child(
                Button::new("mode-rename-ok", "Applica")
                    .primary()
                    .size(ButtonSize::Sm)
                    .icon(IconName::Check)
                    .on_click(move |_, _, cx| {
                        let value = input_ent.read(cx).value().to_string();
                        ok_this.update(cx, |s, cx| s.commit_rename(&value, cx));
                    }),
            )
            .child(
                Button::new("mode-rename-cancel", "Annulla")
                    .ghost()
                    .size(ButtonSize::Sm)
                    .on_click(move |_, _, cx| cancel_this.update(cx, |s, cx| s.cancel_rename(cx))),
            )
    });

    let chosen_bar = (sheet.modes.len() > 1).then(|| chosen_note(&sheet.chosen, shell.clone()));

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(SectionLabel::new("Modalità"))
                    .child(Frame::new().grow().no_min_w().child(Cluster::new().gap(Spacing::S1).children(mode_pills(sheet, shell.clone()))))
                    .child(Frame::new().fixed().child(add_btn)),
            )
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(if is_in_use {
                        Pill::new("Modalità in uso").tone(Tone::Ok).icon(IconName::Check).into_any_element()
                    } else {
                        use_btn.into_any_element()
                    })
                    .child(rename_btn)
                    .child(reset_mode_btn)
                    .child(remove_btn)
                    .child(Spacer::new())
                    .child(
                        Row::new()
                            .gap(Spacing::S1)
                            .items(Items::Center)
                            .child(Text::caption("Origine:").ink(Ink::Fg3))
                            .child(origin_pill(Origin::Guide))
                            .child(origin_pill(Origin::Calculated))
                            .child(origin_pill(Origin::Yours)),
                    ),
            )
            .when_some(chosen_bar, |s, bar| s.child(bar))
            .when_some(rename_bar, |s, bar| s.child(bar)),
    )
}

/// Spiega chi ha deciso la modalità in uso (solo quando ci sono più modalità): utente, squadra o nessuna.
fn chosen_note(chosen: &Chosen, shell: Entity<Shell>) -> impl IntoElement {
    match chosen {
        Chosen::You => {
            let free_shell = shell.clone();
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .child(Pill::new("Scelta da te").tone(Tone::Accent).icon(IconName::Pencil))
                .child(Frame::new().grow().no_min_w().child(Text::caption("La modalità in uso è fissata a mano e non segue le squadre.").ink(Ink::Fg2)))
                .child(
                    Frame::new().fixed().child(
                        Button::new("mode-free", "Ridai alle squadre")
                            .ghost()
                            .size(ButtonSize::Sm)
                            .icon(IconName::Sparkles)
                            .on_click(move |_, _, cx| free_shell.update(cx, |s, cx| s.edit(|p| p.free_mode(), cx))),
                    ),
                )
        }
        Chosen::Squad { place, others } => {
            let squads_shell = shell.clone();
            let detail = if others.is_empty() {
                format!("Modalità in uso decisa dalla Squadra #{}.", place + 1)
            } else {
                format!("Modalità in uso decisa dalla Squadra #{} (con {}).", place + 1, others.join(", "))
            };
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .child(Pill::new(format!("Squadra #{}", place + 1)).tone(Tone::Highlight).icon(IconName::Users))
                .child(Frame::new().grow().no_min_w().child(Text::caption(detail).ink(Ink::Fg2)))
                .child(
                    Frame::new().fixed().child(
                        Button::new("mode-goto-squads", "Vedi squadre")
                            .ghost()
                            .size(ButtonSize::Sm)
                            .icon(IconName::ArrowRight)
                            .on_click(move |_, _, cx| {
                                squads_shell.update(cx, |s, cx| {
                                    s.studio_tab = 2;
                                    cx.notify();
                                });
                            }),
                    ),
                )
        }
        Chosen::Nobody => Row::new()
            .gap(Spacing::S2)
            .items(Items::Center)
            .child(Pill::new("Nessuna squadra").tone(Tone::Unknown).icon(IconName::CircleDashed))
            .child(
                Frame::new()
                    .grow()
                    .no_min_w()
                    .child(Text::caption("Nessuna squadra usa questo personaggio: resta in uso la prima modalità.").ink(Ink::Fg3)),
            ),
    }
}

/// Sezione A: Set voluti — elenco compatto ordinato per priorità (#1 conta di più) + selettore espandibile.
fn sets_section(studio: &Studio, game: &Game, wants: &Wants, other: Option<&OtherSets>, shell: Entity<Shell>, this: Entity<Studio>) -> impl IntoElement {
    let wanted: Vec<&Choice> = wants.wanted().collect();
    let others: Vec<&Choice> = wants.options.iter().filter(|c| !c.on).collect();
    let wanted_len = wanted.len();

    let header_actions = Row::new()
        .gap(Spacing::S1)
        .items(Items::Center)
        .child(origin_pill(wants.origin))
        .when(wants.origin == Origin::Yours, |r| {
            r.child(reset_field_button("reset-sets", GearField::Sets, shell.clone()))
        });

    let active_rows = wanted.iter().enumerate().map(|(i, c)| {
        let id_up = c.id.clone();
        let id_dn = c.id.clone();
        let id_rm = c.id.clone();
        let w_up = wants.clone();
        let w_dn = wants.clone();
        let w_rm = wants.clone();
        let sh_up = shell.clone();
        let sh_dn = shell.clone();
        let sh_rm = shell.clone();
        let owned_text = format_set_owned(c.owned);
        let owned_tone = if c.owned.is_none() { Tone::Unknown } else { Tone::Neutral };

        Row::new()
            .gap(Spacing::S2)
            .items(Items::Center)
            .child(Pill::new(format!("{}°", i + 1)).tone(if i == 0 { Tone::Accent } else { Tone::Neutral }).mono(true))
            .child(thumb(SharedString::from(format!("set-on-{}", c.id)), game.icon(|ic| &ic.sets, &c.id), &c.name, TileSize::Xs))
            .child(Frame::new().grow().no_min_w().child(Text::body(c.name.clone()).when(i == 0, |t| t.weight(Weight::Semibold)).lines(1)))
            .when_some(c.pieces, |r, n| r.child(Pill::new(format!("{n} pezzi")).tone(Tone::Neutral).mono(true)))
            .child(Pill::new(owned_text).tone(owned_tone).mono(true))
            .child(
                IconButton::new(SharedString::from(format!("set-up-{i}")), IconName::ArrowUp, "Aumenta priorità")
                    .enabled(i > 0)
                    .on_click(move |_, _, cx| {
                        let next = w_up.moved(&id_up, i.saturating_sub(1));
                        sh_up.update(cx, |s, cx| s.edit(|p| p.set(Value::Sets(next)), cx));
                    }),
            )
            .child(
                IconButton::new(SharedString::from(format!("set-dn-{i}")), IconName::ArrowDown, "Abbassa priorità")
                    .enabled(i + 1 < wanted_len)
                    .on_click(move |_, _, cx| {
                        let next = w_dn.moved(&id_dn, i + 1);
                        sh_dn.update(cx, |s, cx| s.edit(|p| p.set(Value::Sets(next)), cx));
                    }),
            )
            .child(
                IconButton::new(SharedString::from(format!("set-rm-{i}")), IconName::Close, "Rimuovi set")
                    .enabled(wanted_len > 1)
                    .on_click(move |_, _, cx| {
                        let next = w_rm.toggled(&id_rm);
                        sh_rm.update(cx, |s, cx| s.edit(|p| p.set(Value::Sets(next)), cx));
                    }),
            )
    });

    let toggle_this = this.clone();
    let picker_open = studio.sets_picker_open;
    let picker = (!others.is_empty()).then(|| {
        let toggle = Button::new(
            "sets-picker-toggle",
            if picker_open {
                "Nascondi altri set".to_owned()
            } else {
                format!("Aggiungi set ({} disponibili)", others.len())
            },
        )
        .ghost()
        .size(ButtonSize::Sm)
        .icon(if picker_open { IconName::ChevronUp } else { IconName::Plus })
        .on_click(move |_, _, cx| {
            toggle_this.update(cx, |s, cx| {
                s.sets_picker_open = !s.sets_picker_open;
                cx.notify();
            });
        });

        let choices = Cluster::new().gap(Spacing::S1).children(others.into_iter().map(|c| {
            let id = c.id.clone();
            let w_add = wants.clone();
            let sh_add = shell.clone();
            let label = match c.owned {
                Some(n) => format!("+ {} ({n})", c.name),
                None => format!("+ {} (—)", c.name),
            };
            Pill::new(label)
                .id(SharedString::from(format!("set-add-{}", c.id)))
                .tone(Tone::Neutral)
                .on_click(move |_, _, cx| {
                    let next = w_add.toggled(&id);
                    sh_add.update(cx, |s, cx| s.edit(|p| p.set(Value::Sets(next)), cx));
                })
        }));

        Collapsible::new("sets-picker-box", picker_open).child(toggle).content(Inset::new().pad_top(Spacing::S2).child(choices))
    });

    let dissent = other.map(|other| {
        let (ids, shell) = (other.ids.clone(), shell.clone());
        let follow = Button::new("sets-follow-other", "Usa questi set").size(ButtonSize::Sm).icon(IconName::Check).on_click(move |_, _, cx| {
            shell.update(cx, |s, cx| s.edit(|p| p.set(Value::Sets(ids.clone())), cx));
        });
        Stack::new().gap(Spacing::S1).child(Callout::warning(other.text()).title("Set in disaccordo")).child(Row::new().child(follow))
    });

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(SectionHeader::new("Set voluti").eyebrow("Priorità · il primo conta di più").action(header_actions))
            .when_some(wants.was.as_ref(), |s, was| {
                let text = if was.is_empty() { "nessuno".to_owned() } else { was.join(", ") };
                s.child(was_note(text))
            })
            .when_some(dissent, |s, d| s.child(d))
            .when(wanted_len == 0, |s| s.child(Text::caption("Nessun set scelto.").ink(Ink::Fg3)))
            .when(wanted_len > 0, |s| {
                s.child(Card::new().level(Level::Raised).child(Stack::new().gap(Spacing::S1).children(active_rows)))
            })
            .when_some(picker, |s, p| s.child(p)),
    )
}

/// Sezione B: Statistiche principali per posto — griglia modulare adattiva (una mini-card per slot).
fn mains_section(game: &Game, mains: &[(String, String, Wants)], shell: Entity<Shell>) -> impl IntoElement {
    let mut grid = Grid::new("sheet-mains-grid");
    for (slot_id, slot_name, wants) in mains {
        let wanted: Vec<&Choice> = wants.wanted().collect();
        let others: Vec<&Choice> = wants.options.iter().filter(|c| !c.on).collect();
        let wanted_len = wanted.len();
        let only_choice = wanted_len == 1 && others.is_empty();

        let slot_actions = Row::new()
            .gap(Spacing::S1)
            .items(Items::Center)
            .child(origin_pill(wants.origin))
            .when(wants.origin == Origin::Yours, |r| {
                r.child(reset_field_button(
                    SharedString::from(format!("reset-main-{slot_id}")),
                    GearField::Mains(slot_id.clone()),
                    shell.clone(),
                ))
            });

        let active_list = wanted.iter().enumerate().map(|(i, c)| {
            let sid_up = slot_id.clone();
            let sid_dn = slot_id.clone();
            let sid_rm = slot_id.clone();
            let id_up = c.id.clone();
            let id_dn = c.id.clone();
            let id_rm = c.id.clone();
            let w_up = wants.clone();
            let w_dn = wants.clone();
            let w_rm = wants.clone();
            let sh_up = shell.clone();
            let sh_dn = shell.clone();
            let sh_rm = shell.clone();

            let display_name = disambiguated_stat(game, &c.id, &c.name);
            Row::new()
                .gap(Spacing::S1)
                .items(Items::Center)
                .child(Text::numeric(format!("{}.", i + 1)).ink(if i == 0 { Ink::Fg } else { Ink::Fg3 }))
                .child(Frame::new().grow().no_min_w().child(tagged(
                    SharedString::from(format!("mn-{slot_id}-{}", c.id)),
                    game.icon(|ic| &ic.stats, &c.id),
                    &display_name,
                    // Su due righe se serve: accanto ai pulsanti «Fusion DMG Bonus» si tagliava.
                    Frame::new().grow().no_min_w().child(Text::body(display_name.clone())),
                )))
                .when(wanted_len > 1, |r| {
                    r.child(
                        IconButton::new(SharedString::from(format!("mn-up-{slot_id}-{i}")), IconName::ArrowUp, "Su")
                            .enabled(i > 0)
                            .on_click(move |_, _, cx| {
                                let next = w_up.moved(&id_up, i.saturating_sub(1));
                                sh_up.update(cx, |s, cx| s.edit(|p| p.set(Value::Mains(sid_up.clone(), next)), cx));
                            }),
                    )
                    .child(
                        IconButton::new(SharedString::from(format!("mn-dn-{slot_id}-{i}")), IconName::ArrowDown, "Giù")
                            .enabled(i + 1 < wanted_len)
                            .on_click(move |_, _, cx| {
                                let next = w_dn.moved(&id_dn, i + 1);
                                sh_dn.update(cx, |s, cx| s.edit(|p| p.set(Value::Mains(sid_dn.clone(), next)), cx));
                            }),
                    )
                    .child(
                        IconButton::new(SharedString::from(format!("mn-rm-{slot_id}-{i}")), IconName::Close, "Rimuovi")
                            .on_click(move |_, _, cx| {
                                let next = w_rm.toggled(&id_rm);
                                sh_rm.update(cx, |s, cx| s.edit(|p| p.set(Value::Mains(sid_rm.clone(), next)), cx));
                            }),
                    )
                })
        });

        let add_pills = (!others.is_empty()).then(|| {
            Cluster::new().gap(Spacing::S1).children(others.into_iter().map(|c| {
                let sid = slot_id.clone();
                let id = c.id.clone();
                let w_add = wants.clone();
                let sh_add = shell.clone();
                let display_name = disambiguated_stat(game, &c.id, &c.name);
                Pill::new(format!("+ {display_name}"))
                    .id(SharedString::from(format!("mn-add-{slot_id}-{}", c.id)))
                    .tone(Tone::Neutral)
                    .on_click(move |_, _, cx| {
                        let next = w_add.toggled(&id);
                        sh_add.update(cx, |s, cx| s.edit(|p| p.set(Value::Mains(sid.clone(), next)), cx));
                    })
            }))
        });

        let slot_card = Card::new().level(Level::Raised).child(
            Stack::new()
                .gap(Spacing::S1_5)
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .child(Frame::new().grow().no_min_w().child(Text::h3(slot_name.clone()).lines(1)))
                        .child(slot_actions),
                )
                .when_some(wants.was.as_ref(), |s, was| {
                    let text = if was.is_empty() { "nessuna".to_owned() } else { was.join(", ") };
                    s.child(was_note(text))
                })
                .when(wanted_len == 0, |s| s.child(Text::caption("Nessuna principale scelta.").ink(Ink::Fg3)))
                .children(active_list)
                .when(only_choice, |s| s.child(Text::caption("Unica principale possibile per questo posto.").ink(Ink::Fg3)))
                .when_some(add_pills, |s, pills| s.child(pills)),
        );

        grid = grid.cell(Col::new(slot_card).span(12).md(6).xl(4));
    }

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(SectionHeader::new("Statistiche principali").eyebrow("Per ogni posto"))
            .child(grid),
    )
}

/// Sezione C: Pesi delle secondarie — banco di cursori (rilascio differito: mai ricalcolo a ogni passo).
fn weights_section(studio: &Studio, game: &Game, weights: &[WeightRow], shell: Entity<Shell>, this: Entity<Studio>) -> impl IntoElement {
    let edited_count = weights.iter().filter(|w| w.origin == Origin::Yours).count();
    let base_origin = weights
        .iter()
        .find(|w| w.origin != Origin::Yours)
        .map_or(Origin::Silent, |w| w.origin);

    let header_badge = Row::new()
        .gap(Spacing::S1)
        .items(Items::Center)
        .child(origin_pill(base_origin))
        .when(edited_count > 0, |r| {
            let label = if edited_count == 1 {
                "1 modificato".to_owned()
            } else {
                format!("{edited_count} modificati")
            };
            r.child(Pill::new(label).tone(Tone::Accent).icon(IconName::Pencil))
        });

    let mut grid = Grid::new("sheet-weights-grid");
    for w in weights {
        let shown = studio.dragging_weights.get(&w.stat).copied().unwrap_or(w.value as f32);
        let stat_change = w.stat.clone();
        let stat_release = w.stat.clone();
        let this_change = this.clone();
        let this_release = this.clone();
        let shell_release = shell.clone();
        let is_zero = shown <= 0.001;

        let slider = ControlledSlider::new(SharedString::from(format!("w-sl-{}", w.stat)), shown)
            .range(0.0, 1.0)
            .step(0.05)
            .label(w.name.clone())
            .on_change(move |val, _, cx| {
                this_change.update(cx, |s, cx| {
                    s.dragging_weights.insert(stat_change.clone(), val);
                    cx.notify();
                });
            })
            .on_release(move |val, _, cx| {
                this_release.update(cx, |s, _| {
                    s.dragging_weights.remove(&stat_release);
                });
                let rounded = (f64::from(val) * 100.0).round() / 100.0;
                let key = stat_release.clone();
                shell_release.update(cx, |s, cx| s.edit(|p| p.set(Value::Weight(key, rounded)), cx));
            });

        let label = disambiguated_stat(game, &w.stat, &w.name);
        let val_text = format_number_in(f64::from(shown), 2, None, ',');
        let was_text = format_number_in(w.was, 2, None, ',');
        let title_text = Text::body(label.clone()).ink(if is_zero { Ink::Fg3 } else { Ink::Fg }).lines(1);

        let row_card = Card::new().level(Level::Raised).child(
            Stack::new()
                .gap(Spacing::S1)
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .child(Frame::new().grow().no_min_w().child(tagged_line(
                            SharedString::from(format!("w-ic-{}", w.stat)),
                            game.icon(|ic| &ic.stats, &w.stat),
                            &label,
                            title_text,
                        )))
                        .when(w.origin == Origin::Silent, |r| r.child(origin_pill(w.origin)))
                        .child(Text::numeric(val_text).ink(if is_zero { Ink::Fg3 } else { Ink::Fg }))
                        .when(w.origin == Origin::Yours, |r| {
                            r.child(reset_field_button(
                                SharedString::from(format!("w-rst-{}", w.stat)),
                                GearField::Weight(w.stat.clone()),
                                shell.clone(),
                            ))
                        }),
                )
                .child(slider)
                .when(w.origin == Origin::Yours, |s| {
                    // Accanto al nome la pillola lo tagliava.
                    s.child(Row::new().gap(Spacing::S2).items(Items::Center).child(origin_pill(w.origin)).child(was_note(was_text)))
                }),
        );

        grid = grid.cell(Col::new(row_card).span(12).md(6));
    }

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                SectionHeader::new("Pesi delle secondarie")
                    .eyebrow("Da 0 (ignorata) a 1 (massima priorità) · si applica al rilascio")
                    .action(header_badge),
            )
            .child(grid),
    )
}

/// Sezione D: Armi o coni voluti — ordine di preferenza + possesso (`×N`, `0`, `—`) + catalogo ricercabile.
fn weapons_section(studio: &Studio, game: &Game, wants: &Wants, shell: Entity<Shell>, this: Entity<Studio>) -> impl IntoElement {
    let wanted: Vec<&Choice> = wants.wanted().collect();
    let others_all: Vec<&Choice> = wants.options.iter().filter(|c| !c.on).collect();
    let wanted_len = wanted.len();

    let header_actions = Row::new()
        .gap(Spacing::S1)
        .items(Items::Center)
        .child(origin_pill(wants.origin))
        .when(wants.origin == Origin::Yours, |r| {
            r.child(reset_field_button("reset-weapons", GearField::Weapons, shell.clone()))
        });

    let active_rows = wanted.iter().enumerate().map(|(i, c)| {
        let id_up = c.id.clone();
        let id_dn = c.id.clone();
        let id_rm = c.id.clone();
        let w_up = wants.clone();
        let w_dn = wants.clone();
        let w_rm = wants.clone();
        let sh_up = shell.clone();
        let sh_dn = shell.clone();
        let sh_rm = shell.clone();

        Row::new()
            .gap(Spacing::S2)
            .items(Items::Center)
            .child(Pill::new(format!("{}°", i + 1)).tone(if i == 0 { Tone::Accent } else { Tone::Neutral }).mono(true))
            .child(thumb(SharedString::from(format!("wp-on-{}", c.id)), game.icon(|ic| &ic.weapons, &c.id), &c.name, TileSize::Xs))
            .child(Frame::new().grow().no_min_w().child(Text::body(c.name.clone()).when(i == 0, |t| t.weight(Weight::Semibold)).lines(1)))
            .child(weapon_owned_pill(c.owned))
            .child(
                IconButton::new(SharedString::from(format!("wp-up-{i}")), IconName::ArrowUp, "Aumenta priorità")
                    .enabled(i > 0)
                    .on_click(move |_, _, cx| {
                        let next = w_up.moved(&id_up, i.saturating_sub(1));
                        sh_up.update(cx, |s, cx| s.edit(|p| p.set(Value::Weapons(next)), cx));
                    }),
            )
            .child(
                IconButton::new(SharedString::from(format!("wp-dn-{i}")), IconName::ArrowDown, "Abbassa priorità")
                    .enabled(i + 1 < wanted_len)
                    .on_click(move |_, _, cx| {
                        let next = w_dn.moved(&id_dn, i + 1);
                        sh_dn.update(cx, |s, cx| s.edit(|p| p.set(Value::Weapons(next)), cx));
                    }),
            )
            .child(
                IconButton::new(SharedString::from(format!("wp-rm-{i}")), IconName::Close, "Rimuovi")
                    .on_click(move |_, _, cx| {
                        let next = w_rm.toggled(&id_rm);
                        sh_rm.update(cx, |s, cx| s.edit(|p| p.set(Value::Weapons(next)), cx));
                    }),
            )
    });

    let picker_open = studio.weapons_picker_open;
    let toggle_this = this.clone();
    let wq = studio.weapons_query.trim().to_lowercase();
    let others_filtered: Vec<&Choice> = others_all
        .iter()
        .copied()
        .filter(|c| wq.is_empty() || c.name.to_lowercase().contains(&wq))
        .collect();

    let picker = (!others_all.is_empty()).then(|| {
        let toggle = Button::new(
            "weapons-picker-toggle",
            if picker_open {
                "Chiudi elenco".to_owned()
            } else {
                format!("Scegli fra altre {} compatibili", others_all.len())
            },
        )
        .ghost()
        .size(ButtonSize::Sm)
        .icon(if picker_open { IconName::ChevronUp } else { IconName::Plus })
        .on_click(move |_, _, cx| {
            toggle_this.update(cx, |s, cx| {
                s.weapons_picker_open = !s.weapons_picker_open;
                cx.notify();
            });
        });

        let list = Scroll::new("weapons-picker-scroll")
            .max_h(Extent::Units(64))
            .gap(Spacing::S1)
            .when(others_filtered.is_empty(), |s| s.child(Text::caption("Nessuna corrispondenza.").ink(Ink::Fg3)))
            .children(others_filtered.into_iter().map(|c| {
                let id = c.id.clone();
                let w_add = wants.clone();
                let sh_add = shell.clone();
                ListRow::new(SharedString::from(format!("wp-add-{}", c.id)), c.name.clone())
                    .leading(thumb(SharedString::from(format!("wp-ic-{}", c.id)), game.icon(|ic| &ic.weapons, &c.id), &c.name, TileSize::Sm))
                    .trailing(
                        Row::new()
                            .gap(Spacing::S2)
                            .items(Items::Center)
                            .child(weapon_owned_pill(c.owned))
                            .child(Pill::new("Aggiungi").tone(Tone::Accent).icon(IconName::Plus)),
                    )
                    .on_click(move |_, _, cx| {
                        let next = w_add.toggled(&id);
                        sh_add.update(cx, |s, cx| s.edit(|p| p.set(Value::Weapons(next)), cx));
                    })
            }));

        let picker_body = Stack::new()
            .gap(Spacing::S2)
            .pad_top(Spacing::S2)
            .when(others_all.len() > 8, |s| {
                s.child(Field::new(&studio.weapons_search).icon(IconName::Search).clearable(true).full_width().label("Filtra armi"))
            })
            .child(list);

        Collapsible::new("weapons-picker-box", picker_open).child(toggle).content(picker_body)
    });

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(SectionHeader::new("Armi / equipaggiamento").eyebrow("In ordine di preferenza").action(header_actions))
            .when_some(wants.was.as_ref(), |s, was| {
                let text = if was.is_empty() { "nessuna".to_owned() } else { was.join(", ") };
                s.child(was_note(text))
            })
            .when(wanted_len == 0, |s| s.child(Text::caption("Nessuna preferenza impostata.").ink(Ink::Fg3)))
            .when(wanted_len > 0, |s| {
                s.child(Card::new().level(Level::Raised).child(Stack::new().gap(Spacing::S1).children(active_rows)))
            })
            .when_some(picker, |s, p| s.child(p)),
    )
}

/// Sezione E: Soglie minime (`FloorRow`) — misuratori di obiettivo rispetto alla build proposta.
fn floors_section(game: &Game, floors: &[FloorRow], note: Option<&str>, shell: Entity<Shell>) -> impl IntoElement {
    let rows = floors.iter().map(|f| {
        let stat_change = f.stat.clone();
        let stat_clear = f.stat.clone();
        let sh_change = shell.clone();
        let sh_clear = shell.clone();
        let step = if f.percent { 1.0 } else { 50.0 };
        let decimals = usize::from(f.percent);

        let mut input = NumberInput::new(SharedString::from(format!("fl-in-{}", f.stat)), f.min)
            .range(0.0, f.top)
            .step(step)
            .decimals(decimals)
            .label(f.name.clone())
            .on_change(move |v, _, cx| {
                let next = (v > 0.0).then_some(v);
                let key = stat_change.clone();
                sh_change.update(cx, |s, cx| s.edit(|p| p.set(Value::Floor(key, next)), cx));
            })
            .on_clear(move |_, cx| {
                let key = stat_clear.clone();
                sh_clear.update(cx, |s, cx| s.edit(|p| p.set(Value::Floor(key, None)), cx));
            });
        if f.percent {
            input = input.unit("%");
        }

        let (reached_el, bar_el): (AnyElement, Option<ProgressBar>) = match &f.reached {
            Some(Ok(val)) => {
                let formatted = format_stat(*val, f.percent);
                let (tone, ratio) = match f.min {
                    Some(min) if min > 0.0 => {
                        let ok = *val >= min;
                        (if ok { Tone::Ok } else { Tone::Warn }, Some((*val / min).clamp(0.0, 1.0) as f32))
                    }
                    _ => (Tone::Neutral, None),
                };
                let pill = Pill::new(format!("build: {formatted}"))
                    .tone(tone)
                    .mono(true)
                    .when(tone == Tone::Ok, |p| p.icon(IconName::Check))
                    .when(tone == Tone::Warn, |p| p.icon(IconName::TriangleAlert))
                    .into_any_element();
                let bar = ratio.map(|r| ProgressBar::new(Some(r)).tone(tone).id(SharedString::from(format!("fl-bar-{}", f.stat))));
                (pill, bar)
            }
            Some(Err(why)) => (
                Pill::new(why.clone()).tone(Tone::Unknown).icon(IconName::CircleAlert).into_any_element(),
                None,
            ),
            None => (
                Text::caption(if f.min.is_some() { "raggiunto: —" } else { "nessuna soglia" }).ink(Ink::Fg3).into_any_element(),
                None,
            ),
        };

        let was_label = f.was.map(|v| format_stat(v, f.percent)).unwrap_or_else(|| "nessuna".to_owned());

        Card::new().level(Level::Raised).child(
            Stack::new()
                .gap(Spacing::S2)
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .child(Frame::new().grow().no_min_w().child(tagged_line(
                            SharedString::from(format!("fl-ic-{}", f.stat)),
                            game.icon(|ic| &ic.stats, &f.stat),
                            &f.name,
                            Text::body(disambiguated_stat(game, &f.stat, &f.name)).weight(Weight::Medium),
                        )))
                        .child(origin_pill(f.origin))
                        .when(f.origin == Origin::Yours, |r| {
                            r.child(reset_field_button(
                                SharedString::from(format!("fl-rst-{}", f.stat)),
                                GearField::Floor(f.stat.clone()),
                                shell.clone(),
                            ))
                        })
                        .child(Frame::new().w(Extent::Units(48)).fixed().child(input)),
                )
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .justify(Justify::Between)
                        .child(reached_el)
                        .when(f.origin == Origin::Yours, |r| r.child(was_note(was_label))),
                )
                .when_some(bar_el, |s, bar| s.child(bar)),
        )
    });

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(SectionHeader::new("Soglie minime").eyebrow("Obiettivi per la build proposta"))
            .when_some(note, |s, text| s.child(Callout::info(text.to_owned())))
            .when(floors.is_empty(), |s| {
                s.child(Text::caption("Nessuna soglia configurabile per questo personaggio.").ink(Ink::Fg3))
            })
            .children(rows),
    )
}

pub(in crate::views) fn weapon_owned_pill(owned: Option<usize>) -> Pill {
    match owned {
        None => Pill::new("—").tone(Tone::Unknown).mono(true),
        Some(0) => Pill::new("0").tone(Tone::Neutral).mono(true),
        Some(n) => Pill::new(format!("×{n}")).tone(Tone::Ok).mono(true),
    }
}

fn format_set_owned(owned: Option<usize>) -> String {
    match owned {
        None => "—".to_owned(),
        Some(1) => "1 pezzo".to_owned(),
        Some(n) => format!("{n} pezzi"),
    }
}

pub(in crate::views) fn format_stat(v: f64, percent: bool) -> String {
    let decimals = usize::from(percent && v.fract().abs() > 0.05);
    format_number_in(v, decimals, percent.then_some("%"), ',')
}

/// Se nel profilo due statistiche condividono lo stesso nome (una fissa e una percentuale), aggiunge «%» a quella percentuale.
pub(in crate::views) fn disambiguated_stat(game: &Game, stat_id: &str, name: &str) -> String {
    let stats = &game.data.profile.stats;
    let is_percent = stats.iter().any(|s| s.id == stat_id && s.percent);
    let duplicate = stats.iter().filter(|s| s.names.first().map(String::as_str) == Some(name)).count() > 1;
    if is_percent && duplicate && !name.ends_with('%') {
        format!("{name} %")
    } else {
        name.to_owned()
    }
}
