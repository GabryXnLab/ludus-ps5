//! Pagina «Impostazioni», generata interamente dal catalogo (`ludus_settings::catalog()`):
//! nessun elenco scritto a mano, una voce nuova compare da sola con valore, origine, fonte,
//! quando vale, conversione, avvisi e ripristino.
//!
//! Vive sia nella vista grande (`studio_view`, con tastiera e ricerca testuale `page.search`)
//! sia nella colonna da 480 px (`narrow_view`, solo mouse: cursori, selettori e passi `−`/`+`).

use kosmos::prelude::*;
use ludus_panel::Panel;
use ludus_panel::settings::{Page as CatalogPage, Row as CatalogRow, Screen, number_step, snap_number};
use ludus_panel::sheet::Preview;
use ludus_settings::{Kind as SettingKind, Level as SettingLevel, Place, Scope as SettingScope};
use serde_json::{Value, json};

use super::studio::preview_card;
use crate::shell::Shell;
use crate::studio::Studio;

/// Vista nella colonna stretta (~480 px): non prende la tastiera, quindi usa solo controlli a clic e cursori.
pub(in crate::views) fn narrow_view(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    if let Some(wait) = super::opening(shell) {
        return wait;
    }
    let catalog = ludus_settings::catalog();
    let page = shell.panel.settings_page(&catalog);
    let shell_ent = cx.entity();
    let ctx = ViewCtx {
        shell_ent: shell_ent.clone(),
        studio_ent: None,
        list_target_id: None,
        list_input: None,
        panel: &shell.panel,
        in_studio: false,
    };

    let only_mine = shell.settings_only_mine;
    let advanced_open = shell.settings_advanced_open;
    let mine_count = count_mine(&page);
    let total_count = page.simple.len() + page.advanced.len();

    let open_studio = shell_ent.clone();
    let filter_shell = shell_ent.clone();
    let filter_bar = Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .justify(Justify::Between)
                    .child(
                        Segmented::new(
                            "set-narrow-filter",
                            [format!("Tutte ({total_count})"), format!("Scelte tue ({mine_count})")],
                            usize::from(only_mine),
                        )
                        .wrap(true)
                        .on_select(move |idx, _, cx| {
                            filter_shell.update(cx, |s, cx| {
                                s.settings_only_mine = idx == 1;
                                cx.notify();
                            });
                        }),
                    )
                    .child(
                        Button::new("set-open-studio", "Cerca")
                            .ghost()
                            .size(ButtonSize::Sm)
                            .icon(IconName::Search)
                            .on_click(move |_, window, cx| {
                                open_studio.update(cx, |s, cx| s.open_studio_tab(4, window, cx));
                            }),
                    ),
            )
            .child(
                Text::caption(
                    "Qui cambi tutto col mouse (i cursori salvano al rilascio). Per cercare per parola o scrivere un numero esatto apri la Vista grande.",
                )
                .ink(Ink::Fg3),
            ),
    );

    let toggle_adv_shell = shell_ent.clone();
    let body = if only_mine {
        let mine: Vec<&CatalogRow> = page.simple.iter().chain(&page.advanced).filter(|r| r.now.mine).collect();
        if mine.is_empty() {
            Card::new()
                .level(Level::Surface)
                .child(
                    EmptyState::new("Nessuna impostazione cambiata")
                        .icon(IconName::ShieldCheck)
                        .detail("Tutte le voci usano il valore consigliato."),
                )
                .into_any_element()
        } else {
            Stack::new()
                .gap(Spacing::S2_5)
                .children(mine.into_iter().map(|r| setting_card(r, &ctx, true)))
                .into_any_element()
        }
    } else {
        sections_body(&page, advanced_open, &ctx, move |_, cx| {
            toggle_adv_shell.update(cx, |s, cx| {
                s.settings_advanced_open = !s.settings_advanced_open;
                cx.notify();
            });
        })
    };

    Stack::new()
        .gap(Spacing::S3)
        .when_some(draft_banner(shell, shell_ent.clone()), |s, card| s.child(card))
        .when(shell.panel.game.is_none(), |s| s.child(no_game_callout()))
        .child(filter_bar)
        .child(body)
        .into_any_element()
}

/// Vista nella finestra grande (Studio): prende la tastiera, con ricerca istantanea `page.search` (anche fra le avanzate),
/// `NumberInput` numerici e aggiunta di voci negli elenchi ordinati.
pub(in crate::views) fn studio_view(studio: &Studio, _window: &mut Window, cx: &mut Context<Studio>) -> AnyElement {
    let shell_ent = studio.shell.clone();
    let studio_ent = cx.entity();
    let shell = studio.shell.read(cx);

    if let Some(wait) = super::opening(shell) {
        return wait;
    }

    let catalog = ludus_settings::catalog();
    let page = shell.panel.settings_page(&catalog);
    let query = studio.settings_query.trim();
    let searching = !query.is_empty();
    let mine_count = count_mine(&page);
    let total_count = page.simple.len() + page.advanced.len();
    let game_label = shell
        .panel
        .game
        .as_ref()
        .map(|g| g.data.profile.name.clone())
        .unwrap_or_else(|| "Solo impostazioni generali".to_owned());

    let ctx = ViewCtx {
        shell_ent: shell_ent.clone(),
        studio_ent: Some(studio_ent.clone()),
        list_target_id: studio.settings_list_target.as_ref().map(|s| s.id.as_str()),
        list_input: Some(&studio.settings_list_input),
        panel: &shell.panel,
        in_studio: true,
    };

    let hero = Card::new().aura(CardAura::Accent).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(
                Row::new()
                    .gap(Spacing::S3)
                    .items(Items::Center)
                    .child(IconTile::new(IconName::Settings).tone(Tone::Accent).size(TileSize::Lg))
                    .child(
                        Stack::new()
                            .grow()
                            .no_min_w()
                            .gap(Spacing::S0_5)
                            .child(Text::h2("Impostazioni"))
                            .child(
                                Text::body("Trova una voce, leggi cosa cambia e tornala al valore consigliato quando vuoi.")
                                    .ink(Ink::Fg2),
                            ),
                    )
                    .child(
                        Cluster::new()
                            .gap(Spacing::S1_5)
                            .child(Pill::new(game_label).tone(Tone::Neutral).icon(IconName::Gamepad2))
                            .child(Pill::new(format!("{total_count} voci")).tone(Tone::Neutral).mono(true))
                            .when(mine_count > 0, |c| {
                                c.child(Pill::new(format!("{mine_count} scelte tue")).tone(Tone::Accent).icon(IconName::Pencil).mono(true))
                            }),
                    ),
            )
            .child(
                Field::new(&studio.settings_search)
                    .icon(IconName::Search)
                    .clearable(true)
                    .full_width()
                    .label("Cerca un'impostazione"),
            ),
    );

    let content: AnyElement = if searching {
        let found = page.search(query);
        let adv_hits = found.iter().filter(|r| r.setting.level == SettingLevel::Advanced).count();
        let clear_studio = studio_ent.clone();
        if found.is_empty() {
            Card::new()
                .level(Level::Surface)
                .child(
                    EmptyState::new("Nessuna impostazione trovata")
                        .icon(IconName::Search)
                        .detail(format!("Nessuna voce corrisponde a «{query}» nel nome o nella spiegazione."))
                        .action(
                            Button::new("set-clear-search", "Mostra tutte le impostazioni")
                                .ghost()
                                .icon(IconName::RotateCcw)
                                .on_click(move |_, window, cx| {
                                    clear_studio.update(cx, |s, cx| s.clear_settings_search(window, cx));
                                }),
                        ),
                )
                .into_any_element()
        } else {
            let summary = if adv_hits > 0 {
                format!("{} risultati (di cui {adv_hits} fra le avanzate)", found.len())
            } else if found.len() == 1 {
                "1 risultato".to_owned()
            } else {
                format!("{} risultati", found.len())
            };
            Stack::new()
                .gap(Spacing::S2_5)
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .justify(Justify::Between)
                        .child(SectionLabel::new(summary))
                        .child(
                            Button::new("set-clear-search-top", "Svuota ricerca")
                                .ghost()
                                .size(ButtonSize::Sm)
                                .on_click(move |_, window, cx| {
                                    clear_studio.update(cx, |s, cx| s.clear_settings_search(window, cx));
                                }),
                        ),
                )
                .children(found.into_iter().map(|r| setting_card(r, &ctx, true)))
                .into_any_element()
        }
    } else {
        let toggle_adv_studio = studio_ent.clone();
        sections_body(&page, studio.settings_advanced_open, &ctx, move |_, cx| {
            toggle_adv_studio.update(cx, |s, cx| {
                s.settings_advanced_open = !s.settings_advanced_open;
                cx.notify();
            });
        })
    };

    let game_id = shell.panel.game.as_ref().map_or("", |g| g.id.as_str());
    Scroll::new(SharedString::from(format!("studio-settings-scroll-{game_id}")))
        .fill()
        .items(Items::Center)
        .pad_x(Spacing::S4)
        .pad_bottom(Spacing::S4)
        .pad_top(Spacing::S2)
        .gap(Spacing::S3)
        .child(
            Frame::new().fill_w().max_w(Extent::Units(240)).fixed().child(
                Stack::new()
                    .gap(Spacing::S3)
                    .child(hero)
                    .when_some(draft_banner(shell, shell_ent), |s, card| s.child(card))
                    .when(shell.panel.game.is_none(), |s| s.child(no_game_callout()))
                    .child(content),
            ),
        )
        .into_any_element()
}

struct ViewCtx<'a> {
    shell_ent: Entity<Shell>,
    studio_ent: Option<Entity<Studio>>,
    list_target_id: Option<&'a str>,
    list_input: Option<&'a Entity<InputState>>,
    panel: &'a Panel,
    in_studio: bool,
}

fn count_mine(page: &CatalogPage) -> usize {
    page.simple.iter().chain(&page.advanced).filter(|r| r.now.mine).count()
}

fn draft_banner(shell: &Shell, shell_ent: Entity<Shell>) -> Option<AnyElement> {
    let game = shell.panel.game.as_ref()?;
    let preview = shell.panel.preview();
    (preview != Preview::Nothing).then(|| preview_card(game, &preview, "", shell.panel.can_save(), shell_ent).into_any_element())
}

fn no_game_callout() -> Callout {
    Callout::info("Nessun gioco aperto: vedi solo le impostazioni valide per tutto Ludus.")
        .title("Impostazioni di gioco nascoste")
}

/// Sezione delle voci semplici in vista + blocco «Avanzate» chiuso finché non si apre.
fn sections_body(
    page: &CatalogPage,
    advanced_open: bool,
    ctx: &ViewCtx<'_>,
    on_toggle_advanced: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    if page.simple.is_empty() && page.advanced.is_empty() {
        return Card::new()
            .level(Level::Surface)
            .child(
                EmptyState::new("Nessuna impostazione disponibile")
                    .icon(IconName::Settings)
                    .detail("Apri un gioco per vedere anche le sue impostazioni."),
            )
            .into_any_element();
    }

    let adv_count = page.advanced.len();
    let adv_label = match adv_count {
        0 => "Nessuna voce".to_owned(),
        1 => "1 voce".to_owned(),
        n => format!("{n} voci"),
    };
    let toggle_text = if advanced_open { "Chiudi" } else { "Apri" };
    let adv_toggle = Button::new("set-adv-toggle", toggle_text)
        .ghost()
        .size(ButtonSize::Sm)
        .icon(if advanced_open { IconName::ChevronUp } else { IconName::ChevronDown })
        .on_click(move |_, window, cx| on_toggle_advanced(window, cx));

    let adv_header = Row::new()
        .gap(Spacing::S2)
        .items(Items::Center)
        .child(
            Stack::new()
                .grow()
                .no_min_w()
                .gap(Spacing::S0_5)
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .child(SectionLabel::new("Avanzate"))
                        .child(Pill::new(adv_label).tone(Tone::Neutral).mono(true)),
                )
                .child(Text::caption("Impostazioni rare o di dettaglio: restano chiuse finché non ti servono.").ink(Ink::Fg3)),
        )
        .when(adv_count > 0, |r| r.child(Frame::new().fixed().child(adv_toggle)));

    let adv_content: AnyElement = if page.advanced.is_empty() {
        Inset::new()
            .pad_top(Spacing::S2)
            .child(Text::caption("Al momento non ci sono impostazioni avanzate in questo contesto.").ink(Ink::Fg3))
            .into_any_element()
    } else {
        Stack::new()
            .pad_top(Spacing::S3)
            .gap(Spacing::S2_5)
            .children(page.advanced.iter().map(|r| setting_card(r, ctx, false)))
            .into_any_element()
    };

    Stack::new()
        .gap(Spacing::S3)
        .when(!page.simple.is_empty(), |s| {
            s.child(
                Stack::new()
                    .gap(Spacing::S2_5)
                    .children(page.simple.iter().map(|r| setting_card(r, ctx, false))),
            )
        })
        .child(
            Card::new().level(Level::Surface).child(
                Collapsible::new("set-advanced-box", advanced_open)
                    // Largo quanto la scheda: se no nella colonna stretta il pulsante finiva fuori e «Avanzate» non si apriva.
                    .child(Frame::new().fill_w().child(adv_header))
                    .content(adv_content),
            ),
        )
        .when_some(safeguards_card(ctx.panel), |s, card| s.child(card))
        .into_any_element()
}

/// Scheda di una singola impostazione del catalogo: leggibile in un colpo d'occhio.
fn setting_card(row: &CatalogRow, ctx: &ViewCtx<'_>, show_level_badge: bool) -> AnyElement {
    let s = &row.setting;
    let broken = row.broken.is_some();
    let is_screen = row.opens().is_some();
    let displayed_value = dragged_value_text(row, ctx.panel);

    let origin_pill = if broken {
        Pill::new(if s.place == Place::Daemon { "Non disponibile" } else { "File illeggibile" }).tone(Tone::Err).icon(IconName::TriangleAlert)
    } else if is_screen {
        Pill::new("Schermata dedicata").tone(Tone::Neutral).icon(IconName::SlidersHorizontal)
    } else if row.now.mine {
        Pill::new("Scelta tua").tone(Tone::Accent).icon(IconName::Pencil)
    } else {
        Pill::new("Consigliato").tone(Tone::Neutral).icon(IconName::ShieldCheck)
    };

    let value_pill = (!is_screen).then(|| {
        let is_num = matches!(s.kind, SettingKind::Number { .. });
        let tone = if broken {
            Tone::Err
        } else if row.now.refused.is_some() {
            Tone::Warn
        } else if row.now.mine {
            Tone::Accent
        } else {
            Tone::Neutral
        };
        Pill::new(displayed_value).tone(tone).mono(is_num)
    });

    let reset_btn = row.resettable().then(|| {
        let setting = s.clone();
        let sh = ctx.shell_ent.clone();
        let id = SharedString::from(format!("set-rst-{}", s.id));
        Button::new(id, "Ripristina")
            .ghost()
            .size(ButtonSize::Sm)
            .icon(IconName::RotateCcw)
            .on_click(move |_, _, cx| {
                sh.update(cx, |shell, cx| shell.reset_setting(&setting, cx));
            })
    });

    let scope_pill = (s.scope == SettingScope::Ludus).then(|| {
        Pill::new("Tutto Ludus").tone(Tone::Highlight).icon(IconName::Globe)
    });

    let level_pill = (show_level_badge && s.level == SettingLevel::Advanced).then(|| {
        Pill::new("Avanzata").tone(Tone::Neutral)
    });

    let control = setting_control(row, ctx);

    let mut meta = vec![row.when().to_owned(), format!("Fonte: {}", s.source)];
    if row.now.mine && !is_screen {
        meta.push(format!("Consigliato: {}", row.text(&row.start)));
    }

    Card::new()
        .level(Level::Surface)
        .child(
            Stack::new()
                .gap(Spacing::S2)
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .child(
                            Stack::new()
                                .grow()
                                .no_min_w()
                                .gap(Spacing::S1)
                                .child(
                                    Cluster::new()
                                        .gap(Spacing::S1_5)
                                        .child(Text::h3(s.name.clone()))
                                        .when_some(scope_pill, |c, p| c.child(p))
                                        .when_some(level_pill, |c, p| c.child(p)),
                                )
                                .child(Text::body(s.help.clone()).ink(Ink::Fg2)),
                        )
                        .when_some(reset_btn, |r, btn| r.child(Frame::new().fixed().child(btn))),
                )
                .child(
                    Cluster::new()
                        .gap(Spacing::S1_5)
                        .when_some(value_pill, |c, p| c.child(p))
                        .child(origin_pill),
                )
                .when_some(row.commanded(), |st, why| st.child(Callout::info(why).title("Comanda una variabile d'ambiente")))
                .when_some(row.broken.as_ref(), |st, err| {
                    st.child(
                        Callout::error(err.clone())
                            .title(row.trouble()),
                    )
                })
                .when_some(row.refusal(), |st, why| {
                    st.child(Callout::warning(format!("{why} Scegli un altro valore o ripristina.")).title("Valore salvato fuori dai limiti"))
                })
                .when_some(row.now.advice_was.as_ref().filter(|_| row.now.mine), |st, was| {
                    st.child(
                        Callout::info(format!(
                            "Il consiglio è cambiato da {} a {}. La tua scelta resta finché non premi Ripristina.",
                            row.text(was),
                            row.text(&row.start)
                        ))
                        .title("Consiglio aggiornato"),
                    )
                })
                .child(control)
                .when_some(row.note.as_ref(), |st, note| {
                    st.child(
                        Row::new()
                            .gap(Spacing::S1_5)
                            .items(Items::Center)
                            .child(icon(IconName::Calculator))
                            .child(Frame::new().grow().no_min_w().child(Text::caption(note.clone()).ink(Ink::Fg2))),
                    )
                })
                .child(Text::caption(meta.join(" · ")).ink(Ink::Fg3)),
        )
        .into_any_element()
}

/// Le sicurezze di ludusd: si vedono, non c'è un comando che le cambi.
fn safeguards_card(panel: &Panel) -> Option<AnyElement> {
    let all = panel.safeguards();
    (!all.is_empty()).then(|| {
        Card::new()
            .level(Level::Surface)
            .child(
                Stack::new()
                    .gap(Spacing::S3)
                    .child(
                        Stack::new()
                            .gap(Spacing::S0_5)
                            .child(SectionLabel::new("Sicurezze"))
                            .child(Text::caption("Sono sempre in vigore e non si possono allentare.").ink(Ink::Fg3)),
                    )
                    .children(all.iter().map(|g| {
                        Stack::new()
                            .gap(Spacing::S0_5)
                            .child(Text::body(format!("{}: {}", g.name, g.value)))
                            .child(Text::caption(g.why.clone()).ink(Ink::Fg3))
                    })),
            )
            .into_any_element()
    })
}

fn dragged_value_text(row: &CatalogRow, panel: &Panel) -> String {
    if let Some(v) = panel.dragged(&row.setting.id)
        && let SettingKind::Number { min, max, whole, .. } = &row.setting.kind
    {
        let (_, decimals) = number_step(*min, *max, *whole);
        return row.text(&snap_number(v, *min, *max, *whole, decimals));
    }
    row.text(&row.now.value)
}

/// Controllo interattivo per ognuno dei tipi del catalogo.
fn setting_control(row: &CatalogRow, ctx: &ViewCtx<'_>) -> AnyElement {
    let s = &row.setting;
    let broken = row.broken.is_some();

    match &s.kind {
        SettingKind::Switch => switch_control(row, broken, ctx.shell_ent.clone()),
        SettingKind::Number { min, max, unit, whole, empty } => {
            number_control(row, *min, *max, unit, *whole, empty.as_deref(), broken, ctx)
        }
        SettingKind::Choice { options } => choice_control(row, options, broken, ctx.shell_ent.clone()),
        SettingKind::List { .. } => list_control(row, broken, ctx),
        SettingKind::Text if broken => Inset::new().into_any_element(),
        SettingKind::Text => typed_bar(s, row.text(&row.now.value), ("Cambia", "Salva", "Cambia"), ctx),
        SettingKind::Screen { view } => screen_control(row, view, ctx.in_studio, ctx.shell_ent.clone()),
    }
}

fn switch_control(row: &CatalogRow, broken: bool, shell: Entity<Shell>) -> AnyElement {
    let on = row.now.value.as_bool().unwrap_or(false);
    let setting = row.setting.clone();
    let label = if on { "Acceso" } else { "Spento" };

    Row::new()
        .gap(Spacing::S2)
        .items(Items::Center)
        .child(
            Switch::new(SharedString::from(format!("set-sw-{}", setting.id)), on, setting.name.clone())
                .enabled(!broken)
                .on_click(move |_, _, cx| {
                    let s = setting.clone();
                    shell.update(cx, |sh, cx| sh.set_setting(&s, json!(!on), cx));
                }),
        )
        .child(Text::body(label).ink(Ink::Fg2))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn number_control(
    row: &CatalogRow,
    min: f64,
    max: f64,
    unit: &str,
    whole: bool,
    empty: Option<&str>,
    broken: bool,
    ctx: &ViewCtx<'_>,
) -> AnyElement {
    let s = &row.setting;
    let (step, decimals) = number_step(min, max, whole);
    let current = ctx.panel.dragged(&s.id).or_else(|| row.now.value.as_f64());

    if ctx.in_studio {
        let mut input = NumberInput::new(SharedString::from(format!("set-num-{}", s.id)), current)
            .range(min, max)
            .step(step)
            .decimals(decimals)
            .label(s.name.clone())
            .disabled(broken)
            .invalid(row.now.refused.is_some());
        if !unit.is_empty() {
            input = input.unit(unit.to_owned());
        }
        if !broken {
            let setting_chg = s.clone();
            let sh_chg = ctx.shell_ent.clone();
            input = input.on_change(move |v, _, cx| {
                let val = snap_number(v, min, max, whole, decimals);
                sh_chg.update(cx, |sh, cx| sh.set_setting(&setting_chg, val, cx));
            });
        }

        // Con `empty` («nessun limite») c'è un selettore accanto al campo: svuotare il campo per riscriverlo non toglie il limite.
        let empty_toggle = empty.map(|empty_label| {
            let is_empty = current.is_none();
            let sh = ctx.shell_ent.clone();
            let setting = s.clone();
            let first = row.first_number();
            let mut seg = Segmented::new(
                SharedString::from(format!("set-num-mode-{}", s.id)),
                [empty_label.to_owned(), "Imposta numero".to_owned()],
                usize::from(!is_empty),
            )
            .wrap(true);
            if !broken {
                seg = seg.on_select(move |idx, _, cx| {
                    // La scelta già fatta tiene il suo numero.
                    if (idx == 0) == is_empty {
                        return;
                    }
                    let next = if idx == 0 { Value::Null } else { first.clone().unwrap_or_default() };
                    sh.update(cx, |shell, cx| shell.set_setting(&setting, next, cx));
                });
            }
            seg
        });

        let range_hint = format!(
            "Intervallo: {} – {}{}",
            format_plain_number(min, whole, decimals),
            format_plain_number(max, whole, decimals),
            if unit.is_empty() { String::new() } else { format!(" {unit}") }
        );

        return Stack::new()
            .gap(Spacing::S1_5)
            .child(
                Cluster::new()
                    .gap(Spacing::S2)
                    .when_some(empty_toggle, |c, seg| c.child(seg))
                    .when(empty.is_none() || current.is_some(), |c| {
                        c.child(Frame::new().w(Extent::Units(54)).fixed().child(input))
                    }),
            )
            .child(Text::caption(range_hint).ink(Ink::Fg3))
            .into_any_element();
    }

    // Colonna stretta (480 px, senza tastiera): selettore esplicito per `empty` + cursore che salva al rilascio + `−`/`+`.
    let empty_toggle = empty.map(|empty_label| {
        let is_empty = current.is_none();
        let sh = ctx.shell_ent.clone();
        let setting = s.clone();
        let first = row.first_number();
        let mut seg = Segmented::new(
            SharedString::from(format!("set-num-mode-n-{}", s.id)),
            [empty_label.to_owned(), "Con limite".to_owned()],
            usize::from(!is_empty),
        )
        .wrap(true);
        if !broken {
            seg = seg.on_select(move |idx, _, cx| {
                if (idx == 0) == is_empty {
                    return;
                }
                let next = if idx == 0 { Value::Null } else { first.clone().unwrap_or_default() };
                sh.update(cx, |shell, cx| shell.set_setting(&setting, next, cx));
            });
        }
        seg
    });

    let slider_block = current.map(|val| {
        let slider_step = narrow_slider_step(min, max, step, whole);
        let id_drag = s.id.clone();
        let sh_drag = ctx.shell_ent.clone();
        let setting_rel = s.clone();
        let sh_rel = ctx.shell_ent.clone();

        let slider = ControlledSlider::new(SharedString::from(format!("set-sl-{}", s.id)), val as f32)
            .range(min as f32, (max as f32).max(min as f32 + 0.001))
            .step(slider_step as f32)
            .label(s.name.clone())
            .disabled(broken)
            .on_change(move |v, _, cx| {
                sh_drag.update(cx, |sh, cx| sh.drag_setting(&id_drag, f64::from(v), cx));
            })
            .on_release(move |v, _, cx| {
                let next = snap_number(f64::from(v), min, max, whole, decimals);
                sh_rel.update(cx, |sh, cx| sh.release_setting(&setting_rel, next, cx));
            });

        let setting_dec = s.clone();
        let sh_dec = ctx.shell_ent.clone();
        let dec = IconButton::new(SharedString::from(format!("set-dec-{}", s.id)), IconName::Minus, format!("Riduci {}", s.name))
            .enabled(!broken && val > min)
            .on_click(move |_, _, cx| {
                let next = snap_number(val - step, min, max, whole, decimals);
                sh_dec.update(cx, |sh, cx| sh.set_setting(&setting_dec, next, cx));
            });

        let setting_inc = s.clone();
        let sh_inc = ctx.shell_ent.clone();
        let inc = IconButton::new(SharedString::from(format!("set-inc-{}", s.id)), IconName::Plus, format!("Aumenta {}", s.name))
            .enabled(!broken && val < max)
            .on_click(move |_, _, cx| {
                let next = snap_number(val + step, min, max, whole, decimals);
                sh_inc.update(cx, |sh, cx| sh.set_setting(&setting_inc, next, cx));
            });

        Row::new()
            .gap(Spacing::S1_5)
            .items(Items::Center)
            .child(dec)
            .child(Frame::new().grow().no_min_w().child(slider))
            .child(inc)
    });

    Stack::new()
        .gap(Spacing::S1_5)
        .when_some(empty_toggle, |st, seg| st.child(seg))
        .when_some(slider_block, |st, b| st.child(b))
        .into_any_element()
}

fn choice_control(row: &CatalogRow, options: &[ludus_settings::Choice], broken: bool, shell: Entity<Shell>) -> AnyElement {
    let selected = options.iter().position(|o| row.now.value == o.value.as_str()).unwrap_or(usize::MAX);
    let mut seg = Segmented::new(
        SharedString::from(format!("set-ch-{}", row.setting.id)),
        options.iter().map(|o| o.name.clone()),
        selected,
    )
    .wrap(true);
    if !broken {
        let setting = row.setting.clone();
        let values: Vec<String> = options.iter().map(|o| o.value.clone()).collect();
        seg = seg.on_select(move |idx, _, cx| {
            let Some(chosen) = values.get(idx) else { return };
            shell.update(cx, |sh, cx| sh.set_setting(&setting, json!(chosen), cx));
        });
    }
    seg.into_any_element()
}

fn list_control(row: &CatalogRow, broken: bool, ctx: &ViewCtx<'_>) -> AnyElement {
    let s = &row.setting;
    let items: Vec<String> = row
        .now
        .value
        .as_array()
        .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    let count = items.len();

    let rows = items.iter().enumerate().map(|(i, item)| {
        let up_items = items.clone();
        let up_setting = s.clone();
        let up_shell = ctx.shell_ent.clone();

        let dn_items = items.clone();
        let dn_setting = s.clone();
        let dn_shell = ctx.shell_ent.clone();

        let rm_items = items.clone();
        let rm_setting = s.clone();
        let rm_shell = ctx.shell_ent.clone();

        Row::new()
            .gap(Spacing::S2)
            .items(Items::Center)
            .child(Pill::new(format!("{}°", i + 1)).tone(if i == 0 { Tone::Accent } else { Tone::Neutral }).mono(true))
            .child(Frame::new().grow().no_min_w().child(Text::body(row.item(item).to_owned()).lines(1)))
            .child(
                IconButton::new(SharedString::from(format!("set-ls-up-{}-{i}", s.id)), IconName::ArrowUp, "Sposta su")
                    .enabled(!broken && i > 0)
                    .on_click(move |_, _, cx| {
                        let mut next = up_items.clone();
                        next.swap(i, i - 1);
                        up_shell.update(cx, |sh, cx| sh.set_setting(&up_setting, json!(next), cx));
                    }),
            )
            .child(
                IconButton::new(SharedString::from(format!("set-ls-dn-{}-{i}", s.id)), IconName::ArrowDown, "Sposta giù")
                    .enabled(!broken && i + 1 < count)
                    .on_click(move |_, _, cx| {
                        let mut next = dn_items.clone();
                        next.swap(i, i + 1);
                        dn_shell.update(cx, |sh, cx| sh.set_setting(&dn_setting, json!(next), cx));
                    }),
            )
            .child(
                IconButton::new(SharedString::from(format!("set-ls-rm-{}-{i}", s.id)), IconName::Close, "Rimuovi")
                    .enabled(!broken)
                    .on_click(move |_, _, cx| {
                        let mut next = rm_items.clone();
                        next.remove(i);
                        rm_shell.update(cx, |sh, cx| sh.set_setting(&rm_setting, json!(next), cx));
                    }),
            )
    });

    let add_bar: AnyElement = if broken {
        Inset::new().into_any_element()
    } else if let Some(addable) = row.addable() {
        // Elenco chiuso: un pulsante per voce, senza tastiera.
        Cluster::new()
            .gap(Spacing::S1_5)
            .children(addable.into_iter().map(|(value, name)| {
                let (setting, shell) = (s.clone(), ctx.shell_ent.clone());
                let mut next = items.clone();
                next.push(value.clone());
                Button::new(SharedString::from(format!("set-ls-pick-{}-{value}", s.id)), name)
                    .ghost()
                    .size(ButtonSize::Sm)
                    .icon(IconName::Plus)
                    .on_click(move |_, _, cx| shell.update(cx, |sh, cx| sh.set_setting(&setting, json!(next), cx)))
            }))
            .into_any_element()
    } else {
        typed_bar(s, String::new(), ("Aggiungi a", "Aggiungi", "Aggiungi voce"), ctx)
    };

    Stack::new()
        .gap(Spacing::S2)
        .when(items.is_empty(), |st| {
            st.child(Text::caption("Elenco vuoto.").ink(Ink::Fg3))
        })
        .when(!items.is_empty(), |st| {
            st.child(Card::new().level(Level::Raised).elevation(Elevation::Flat).child(Stack::new().gap(Spacing::S1).children(rows)))
        })
        .child(add_bar)
        .into_any_element()
}

fn screen_control(row: &CatalogRow, view: &str, in_studio: bool, shell: Entity<Shell>) -> AnyElement {
    let Some(screen) = Screen::of(view) else {
        return Text::caption(format!("Questa versione di Ludus non ha la schermata «{view}».")).ink(Ink::Fg2).into_any_element();
    };
    let (label, btn_icon) = match screen {
        Screen::Limits => ("Apri Limiti di spesa", IconName::SlidersHorizontal),
        Screen::Role => ("Apri scheda Personaggi", IconName::Users),
        Screen::Squads => ("Apri scheda Squadre", IconName::Users),
        Screen::Ranking => ("Apri Classifica pezzi", IconName::ListOrdered),
        Screen::Farm => ("Apri Piano di farm", IconName::Map),
    };

    Row::new()
        .gap(Spacing::S2)
        .items(Items::Center)
        .child(
            Button::new(SharedString::from(format!("set-open-{}", row.setting.id)), label)
                .icon(btn_icon)
                .on_click(move |_, window, cx| shell.update(cx, |sh, cx| sh.open_screen(screen, in_studio, window, cx))),
        )
        .into_any_element()
}

/// Passo del cursore nella colonna stretta, così resta scorrevole anche su intervalli larghi.
fn narrow_slider_step(min: f64, max: f64, step: f64, whole: bool) -> f64 {
    let span = (max - min).abs();
    let coarse = span / 100.0;
    if whole {
        coarse.max(step).round().max(1.0)
    } else {
        step.max((coarse * 2.0).round() / 2.0)
    }
}

fn format_plain_number(value: f64, whole: bool, decimals: usize) -> String {
    let sign = if value < 0.0 { "-" } else { "" };
    let abs = value.abs();
    if whole || abs.fract() == 0.0 {
        format!("{sign}{}", ludus_panel::limits::grouped(abs.round() as u64))
    } else {
        format!("{sign}{abs:.decimals$}").replace('.', ",")
    }
}

/// Il testo scritto a mano: un pulsante che apre il campo, e nella colonna stretta, che non ha la tastiera, la via per la vista grande.
fn typed_bar(s: &ludus_settings::Setting, now: String, (label, confirm, open): (&'static str, &'static str, &'static str), ctx: &ViewCtx<'_>) -> AnyElement {
    if let (Some(studio_ent), Some(input)) = (ctx.studio_ent.as_ref(), ctx.list_input) {
        if ctx.list_target_id == Some(s.id.as_str()) {
            let add_studio = studio_ent.clone();
            let cancel_studio = studio_ent.clone();
            let input_read = input.clone();
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .child(Frame::new().grow().no_min_w().child(Field::new(input).full_width().label(format!("{label} {}", s.name))))
                .child(
                    Button::new(SharedString::from(format!("set-ls-ok-{}", s.id)), confirm)
                        .primary()
                        .size(ButtonSize::Sm)
                        .on_click(move |_, window, cx| {
                            let text = input_read.read(cx).value().to_string();
                            add_studio.update(cx, |st, cx| st.commit_list_add(&text, window, cx));
                        }),
                )
                .child(
                    Button::new(SharedString::from(format!("set-ls-no-{}", s.id)), "Annulla")
                        .ghost()
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            cancel_studio.update(cx, |st, cx| st.cancel_list_add(cx));
                        }),
                )
                .into_any_element()
        } else {
            let open_studio = studio_ent.clone();
            let setting = s.clone();
            // In una riga: da solo nella scheda il pulsante si allarga e la scritta va al centro.
            Row::new()
                .child(
                    Button::new(SharedString::from(format!("set-ls-add-{}", s.id)), open)
                        .ghost()
                        .size(ButtonSize::Sm)
                        .icon(IconName::Pencil)
                        .on_click(move |_, window, cx| {
                            open_studio.update(cx, |st, cx| st.begin_list_add(setting.clone(), now.clone(), window, cx));
                        }),
                )
                .into_any_element()
        }
    } else {
        let sh = ctx.shell_ent.clone();
        Row::new()
            .gap(Spacing::S2)
            .items(Items::Center)
            .child(Frame::new().grow().no_min_w().child(Text::caption("Per scrivere serve la tastiera.").ink(Ink::Fg3)))
            .child(
                Button::new(SharedString::from(format!("set-ls-studio-{}", s.id)), "Apri Vista grande")
                    .ghost()
                    .size(ButtonSize::Sm)
                    .icon(IconName::Maximize2)
                    .on_click(move |_, window, cx| {
                        sh.update(cx, |shell, cx| shell.open_studio_tab(4, window, cx));
                    }),
            )
            .into_any_element()
    }
}
