//! Limiti di spesa del potenziamento: ogni risorsa del gioco con i tre stati ben distinti
//! (`Tetto`, `Nessun limite`, `Non dichiarata: Ludus non la spende`), sia per singola ricerca
//! sia per le ultime 24 ore, insieme ai livellamenti completi con la loro conversione.
//!
//! I cursori e i badge sono esportati per essere riusati in `views/improve/before.rs`.

use kosmos::prelude::*;
use ludus_gear::limits::NO_LIMIT;
use ludus_gear::upgrade::Limits;
use ludus_panel::limits::{Cap, CapRow, grouped, set_cap, set_day_cap, set_day_levelings, undeclare};
use ludus_panel::state::Game;

use super::thumb;
use crate::shell::Shell;
use crate::studio::Studio;

/// Vista nella colonna stretta (~480 px): solo mouse (selettori e cursori che salvano al rilascio).
pub fn view(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    if let Some(wait) = super::opening(shell) {
        return wait;
    }
    let Some(game) = &shell.panel.game else {
        return EmptyState::new("Nessun gioco").into_any_element();
    };
    limits_body(game, cx.entity(), false)
}

/// Vista nella finestra grande (Studio): stessa logica, griglia a 2 colonne e campi numerici accanto ai cursori.
pub(in crate::views) fn studio_view(studio: &Studio, cx: &mut Context<Studio>) -> AnyElement {
    let shell_ent = studio.shell.clone();
    let shell = studio.shell.read(cx);
    if let Some(wait) = super::opening(shell) {
        return wait;
    }
    let Some(game) = &shell.panel.game else {
        return Inset::new()
            .pad(Spacing::S4)
            .child(
                Card::new().child(
                    EmptyState::new("Nessun gioco caricato")
                        .icon(IconName::SlidersHorizontal)
                        .detail("Seleziona un gioco per impostare i limiti di spesa."),
                ),
            )
            .into_any_element();
    };

    // Un gioco diverso ha campi e cursori suoi: un numero scritto a metà non passa all'altro.
    Scroll::new(SharedString::from(format!("studio-limits-scroll-{}", game.id)))
        .fill()
        .items(Items::Center)
        .pad_x(Spacing::S4)
        .pad_bottom(Spacing::S4)
        .pad_top(Spacing::S2)
        .gap(Spacing::S3)
        .child(
            Frame::new().fill_w().max_w(Extent::Units(260)).fixed().child(
                Stack::new()
                    .gap(Spacing::S3)
                    .child(studio_header(game))
                    .child(limits_body(game, shell_ent, true)),
            ),
        )
        .into_any_element()
}

fn studio_header(game: &Game) -> impl IntoElement {
    let caps = game.caps();
    let capped = caps.iter().filter(|r| matches!(r.cap, Cap::Max(_))).count();
    let unlimited = caps.iter().filter(|r| matches!(r.cap, Cap::Unlimited)).count();
    let undeclared = caps.iter().filter(|r| matches!(r.cap, Cap::Undeclared)).count();

    Card::new().aura(CardAura::Accent).child(
        Row::new()
            .gap(Spacing::S3)
            .items(Items::Center)
            .child(IconTile::new(IconName::SlidersHorizontal).tone(Tone::Accent).size(TileSize::Lg))
            .child(
                Stack::new()
                    .grow()
                    .no_min_w()
                    .gap(Spacing::S0_5)
                    .child(Text::h2(format!("Limiti di spesa · {}", game.data.profile.name)))
                    .child(
                        Text::body(
                            "Valgono per ogni potenziamento, dal prossimo: al primo limite raggiunto Ludus si ferma. Una risorsa non dichiarata non viene mai spesa.",
                        )
                        .ink(Ink::Fg2),
                    ),
            )
            .child(
                Cluster::new()
                    .gap(Spacing::S1_5)
                    .child(Pill::new(format!("{capped} con tetto")).tone(Tone::Accent).icon(IconName::Gauge).mono(true))
                    .when(unlimited > 0, |c| {
                        c.child(Pill::new(format!("{unlimited} senza limite")).tone(Tone::Warn).icon(IconName::Infinity).mono(true))
                    })
                    .when(undeclared > 0, |c| {
                        c.child(Pill::new(format!("{undeclared} non dichiarate")).tone(Tone::Unknown).icon(IconName::Ban).mono(true))
                    }),
            ),
    )
}

fn limits_body(game: &Game, shell_ent: Entity<Shell>, in_studio: bool) -> AnyElement {
    let broken_err = game.data.limits.error().map(str::to_owned);
    let broken = broken_err.is_some();
    let l = &game.limits;
    let no_limit = !broken && !l.any(&game.data.profile);

    let caps = game.caps();
    let cap_cards: Vec<AnyElement> = caps
        .into_iter()
        .map(|row| resource_card(game, row, broken, in_studio, shell_ent.clone()))
        .collect();

    let levelings_block = levelings_section(game, broken, in_studio, shell_ent.clone());

    let pieces = pieces_slider("lim", l.max_pieces, shell_ent.clone()).disabled(broken);
    let chance = chance_slider("lim", l.min_chance, shell_ent).disabled(broken);

    let prudence = Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(SectionHeader::new("Prudenza").eyebrow("Quanti pezzi e con quale probabilità"))
            .child(
                Grid::new("lim-prudence-grid")
                    .cell(Col::new(slider_line(None, "Pezzi massimi".into(), l.max_pieces.to_string(), pieces)).span(12).md(6))
                    .cell(Col::new(slider_line(None, "Probabilità minima".into(), format!("{:.0} %", l.min_chance * 100.), chance)).span(12).md(6)),
            ),
    );

    let resources_section: AnyElement = if cap_cards.is_empty() {
        Card::new()
            .level(Level::Surface)
            .child(EmptyState::new("Nessuna risorsa di potenziamento").detail("Questo profilo non dichiara costi in risorse."))
            .into_any_element()
    } else if in_studio {
        let mut grid = Grid::new("lim-resources-grid");
        for card in cap_cards {
            grid = grid.cell(Col::new(card).span(12).lg(6));
        }
        grid.into_any_element()
    } else {
        Stack::new().gap(Spacing::S2_5).children(cap_cards).into_any_element()
    };

    Stack::new()
        .gap(Spacing::S4)
        .when(!in_studio, |s| {
            s.child(
                Text::caption("Valgono per ogni «Migliora», dal prossimo: al primo limite raggiunto si ferma. Le risorse non dichiarate non si spendono.")
                    .ink(Ink::Fg2),
            )
        })
        .when_some(broken_err, |s, err| {
            s.child(Callout::error(err).title("Limiti illeggibili: il potenziamento non parte e non si possono cambiare"))
        })
        .when(no_limit, |s| {
            s.child(
                Callout::warning(format!(
                    "Il potenziamento non parte: {NO_LIMIT}. Imposta almeno un tetto su una risorsa o un limite di livellamenti completi."
                ))
                .title("Nessun limite attivo"),
            )
        })
        .child(levelings_block)
        .child(
            Stack::new()
                .gap(Spacing::S2)
                .child(SectionHeader::new("Spesa per risorsa").eyebrow("Per singola ricerca e nelle ultime 24 ore"))
                .child(resources_section),
        )
        .child(prudence)
        .into_any_element()
}

/// Badge semantico riusabile per i tre stati di `Cap`: distinti per icona, tono e testo.
/// «Non dichiarata» non viene mai presentata come «senza limite».
pub(in crate::views) fn cap_badge(cap: Cap) -> Pill {
    match cap {
        Cap::Max(n) => Pill::new(format!("Tetto: {}", grouped(n))).tone(Tone::Accent).icon(IconName::Gauge).mono(true),
        Cap::Unlimited => Pill::new("Nessun limite").tone(Tone::Warn).icon(IconName::Infinity),
        Cap::Undeclared => Pill::new("Non dichiarata · non la spende").tone(Tone::Unknown).icon(IconName::Ban),
    }
}

/// Card completa per una singola risorsa (`CapRow`): stato per ricerca + stato ultime 24 ore.
fn resource_card(game: &Game, row: CapRow, broken: bool, in_studio: bool, shell_ent: Entity<Shell>) -> AnyElement {
    let icon_el = thumb(
        SharedString::from(format!("cap-{}", row.id)),
        game.icon(|i| &i.resources, &row.id),
        &row.name,
        TileSize::Sm,
    );

    let state_idx = match row.cap {
        Cap::Max(_) => 0,
        Cap::Unlimited => 1,
        Cap::Undeclared => 2,
    };

    let first = row.first();
    let mut mode_seg = Segmented::new(
        SharedString::from(format!("lim-state-{}", row.id)),
        ["Tetto", "Nessun limite", "Non dichiarata"],
        state_idx,
    )
    .wrap(true);
    if !broken {
        let id = row.id.clone();
        let sh = shell_ent.clone();
        mode_seg = mode_seg.on_select(move |idx, _, cx| {
            let key = id.clone();
            sh.update(cx, |s, cx| {
                s.edit_limits(
                    |l| match idx {
                        0 => {
                            let keep = l.budget.get(&key).copied().unwrap_or(first);
                            set_cap(l, &key, Some(keep));
                        }
                        1 => set_cap(l, &key, None),
                        _ => undeclare(l, &key),
                    },
                    cx,
                );
            });
        });
    }

    let order_body: AnyElement = match row.cap {
        Cap::Max(max) => {
            let slider = cap_slider("lim", &row.id, &row.name, max, row.top, shell_ent.clone()).disabled(broken);
            let mut block = Stack::new().gap(Spacing::S1_5).child(slider);
            if in_studio {
                let id_num = row.id.clone();
                let sh_num = shell_ent.clone();
                let top_f = (row.top.max(max) as f64).max(1.0);
                let step = (top_f / 100.0).round().max(1.0);
                let mut num = NumberInput::new(SharedString::from(format!("lim-cap-num-{}", row.id)), Some(max as f64))
                    .range(0.0, top_f * 10.0)
                    .step(step)
                    .decimals(0)
                    .label(format!("Tetto per {}", row.name))
                    .disabled(broken);
                if !broken {
                    num = num.on_change(move |v, _, cx| {
                        let key = id_num.clone();
                        sh_num.update(cx, |s, cx| s.edit_limits(|l| set_cap(l, &key, Some(v.max(0.0).round() as u64)), cx));
                    });
                }
                block = block.child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .child(Text::caption("Valore esatto:").ink(Ink::Fg3))
                        .child(Frame::new().w(Extent::Units(44)).fixed().child(num)),
                );
            }
            block.into_any_element()
        }
        Cap::Unlimited => Text::caption("Scelta esplicita: Ludus può spendere questa risorsa senza un tetto dedicato (finché un altro limite frena il giro).")
            .ink(Ink::Fg2)
            .into_any_element(),
        Cap::Undeclared => Text::caption("Non dichiarata: Ludus non spende questa risorsa e lascia fuori i pezzi che la richiedono.")
            .ink(Ink::Fg2)
            .into_any_element(),
    };

    let day_block = day_cap_block(&row, broken, in_studio, shell_ent);

    Card::new()
        .level(Level::Surface)
        .fill()
        .child(
            Stack::new()
                .gap(Spacing::S2_5)
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .child(icon_el)
                        .child(Frame::new().grow().no_min_w().child(Text::h3(row.name.clone()).lines(1)))
                        .when(in_studio, |r| r.child(Frame::new().fixed().child(cap_badge(row.cap)))),
                )
                // Nella colonna stretta accanto al nome lo taglierebbe: due risorse diverse parrebbero la stessa.
                .when(!in_studio, |s| s.child(Row::new().child(cap_badge(row.cap))))
                .child(
                    Stack::new()
                        .gap(Spacing::S1_5)
                        .child(Text::caption("Per singola ricerca").ink(Ink::Fg3))
                        .child(mode_seg)
                        .child(order_body),
                )
                .child(day_block),
        )
        .into_any_element()
}

/// Sezione «Ultime 24 ore» di una risorsa: stessi tre stati (`Max`, `Unlimited`, `Undeclared`).
fn day_cap_block(row: &CapRow, broken: bool, in_studio: bool, shell_ent: Entity<Shell>) -> impl IntoElement {
    let day_badge = match row.day {
        Cap::Max(n) => Pill::new(format!("24h: {}", grouped(n))).tone(Tone::Accent).icon(IconName::Clock).mono(true),
        Cap::Unlimited => Pill::new("24h: nessun limite").tone(Tone::Warn).icon(IconName::Infinity),
        Cap::Undeclared => Pill::new("24h: non dichiarata").tone(Tone::Unknown).icon(IconName::Ban),
    };

    let body: AnyElement = match (row.cap, row.day) {
        (Cap::Undeclared, Cap::Undeclared) => Text::caption(
            "Finché la risorsa non è dichiarata per la ricerca, Ludus non la spende nemmeno nelle ultime 24 ore.",
        )
        .ink(Ink::Fg3)
        .into_any_element(),
        (Cap::Undeclared, Cap::Max(day_max)) => {
            let id_clr = row.id.clone();
            let sh_clr = shell_ent.clone();
            let slider = day_cap_slider("lim-day", &row.id, &row.name, day_max, row.top.max(day_max), shell_ent).disabled(broken);
            Stack::new()
                .gap(Spacing::S1_5)
                .child(Text::caption("Ha un tetto giornaliero scritto, ma resta bloccata finché non la dichiari per la ricerca.").ink(Ink::Fg2))
                .child(slider)
                .child(
                    Button::new(SharedString::from(format!("lim-day-clr-{}", row.id)), "Rimuovi tetto 24h")
                        .ghost()
                        .size(ButtonSize::Sm)
                        .disabled(broken)
                        .on_click(move |_, _, cx| {
                            let key = id_clr.clone();
                            sh_clr.update(cx, |s, cx| s.edit_limits(|l| set_day_cap(l, &key, None), cx));
                        }),
                )
                .into_any_element()
        }
        (_, day_state) => {
            let day_idx = usize::from(!matches!(day_state, Cap::Max(_)));
            let first_day = row.first_day();
            let mut seg = Segmented::new(
                SharedString::from(format!("lim-day-mode-{}", row.id)),
                ["Tetto 24h", "Nessun limite 24h"],
                day_idx,
            )
            .wrap(true);
            if !broken {
                let id = row.id.clone();
                let sh = shell_ent.clone();
                seg = seg.on_select(move |idx, _, cx| {
                    let key = id.clone();
                    sh.update(cx, |s, cx| {
                        s.edit_limits(
                            |l| match idx {
                                0 => {
                                    let keep = l.day.as_ref().and_then(|d| d.budget.get(&key)).copied().unwrap_or(first_day);
                                    set_day_cap(l, &key, Some(keep));
                                }
                                _ => set_day_cap(l, &key, None),
                            },
                            cx,
                        );
                    });
                });
            }

            let detail: Option<AnyElement> = match day_state {
                Cap::Max(day_max) => {
                    let slider = day_cap_slider("lim-day", &row.id, &row.name, day_max, row.top.max(day_max), shell_ent.clone()).disabled(broken);
                    let mut st = Stack::new().gap(Spacing::S1_5).child(slider);
                    if in_studio {
                        let id_num = row.id.clone();
                        let sh_num = shell_ent;
                        let top_f = (row.top.max(day_max) as f64).max(1.0);
                        let step = (top_f / 100.0).round().max(1.0);
                        let mut num = NumberInput::new(SharedString::from(format!("lim-day-num-{}", row.id)), Some(day_max as f64))
                            .range(0.0, top_f * 10.0)
                            .step(step)
                            .decimals(0)
                            .label(format!("Tetto 24h per {}", row.name))
                            .disabled(broken);
                        if !broken {
                            num = num.on_change(move |v, _, cx| {
                                let key = id_num.clone();
                                sh_num.update(cx, |s, cx| s.edit_limits(|l| set_day_cap(l, &key, Some(v.max(0.0).round() as u64)), cx));
                            });
                        }
                        st = st.child(
                            Row::new()
                                .gap(Spacing::S2)
                                .items(Items::Center)
                                .child(Text::caption("Valore esatto 24h:").ink(Ink::Fg3))
                                .child(Frame::new().w(Extent::Units(44)).fixed().child(num)),
                        );
                    }
                    Some(st.into_any_element())
                }
                _ => None,
            };

            Stack::new()
                .gap(Spacing::S1_5)
                .child(seg)
                .when_some(detail, |st, d| st.child(d))
                .into_any_element()
        }
    };

    Card::new().level(Level::Raised).elevation(Elevation::Flat).child(
        Stack::new()
            .gap(Spacing::S1_5)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .justify(Justify::Between)
                    .child(Text::caption("Ultime 24 ore").weight(Weight::Medium).ink(Ink::Fg2))
                    .child(day_badge),
            )
            .child(body),
    )
}

/// Livellamenti completi (per ricerca e nelle ultime 24 ore) con la conversione in risorse sempre visibile accanto.
fn levelings_section(game: &Game, broken: bool, in_studio: bool, shell_ent: Entity<Shell>) -> impl IntoElement {
    let order_val = game.limits.levelings;
    let day_val = game.limits.day.as_ref().and_then(|d| d.levelings);

    let order_card = leveling_card(
        game,
        "lim-lvl-order",
        "Per singola ricerca",
        "Quanti pezzi interi (da 0 al massimo) si possono pagare in una ricerca.",
        order_val,
        false,
        broken,
        in_studio,
        shell_ent.clone(),
    );
    let day_card = leveling_card(
        game,
        "lim-lvl-day",
        "Nelle ultime 24 ore",
        "Sommando tutte le ricerche dello stesso gioco nelle ultime 24 ore.",
        day_val,
        true,
        broken,
        in_studio,
        shell_ent,
    );

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(
                SectionHeader::new("Livellamenti completi")
                    .eyebrow("Un tetto unico, in pezzi interi"),
            )
            .child(
                Grid::new("lim-levelings-grid")
                    .cell(Col::new(order_card).span(12).md(6))
                    .cell(Col::new(day_card).span(12).md(6)),
            ),
    )
}

#[allow(clippy::too_many_arguments)]
fn leveling_card(
    game: &Game,
    id: &'static str,
    title: &'static str,
    help: &'static str,
    value: Option<f64>,
    is_day: bool,
    broken: bool,
    in_studio: bool,
    shell_ent: Entity<Shell>,
) -> impl IntoElement {
    let badge = match value {
        Some(n) => Pill::new(format_levelings(n)).tone(Tone::Accent).icon(IconName::Layers).mono(true),
        None => Pill::new("Nessun limite").tone(Tone::Warn).icon(IconName::Infinity),
    };

    let mut seg = Segmented::new(
        SharedString::from(format!("{id}-mode")),
        ["Nessun limite", "Con limite"],
        usize::from(value.is_some()),
    )
    .wrap(true);
    if !broken {
        let sh = shell_ent.clone();
        seg = seg.on_select(move |idx, _, cx| {
            // Premere la scelta già fatta non riporta il numero a quello di partenza.
            let next = (idx == 1).then(|| value.unwrap_or(3.0));
            sh.update(cx, |s, cx| {
                s.edit_limits(
                    |l| {
                        if is_day {
                            set_day_levelings(l, next);
                        } else {
                            l.levelings = next;
                        }
                    },
                    cx,
                );
            });
        });
    }

    let control: Option<AnyElement> = value.map(|n| {
        let top = n.max(20.0);
        let slider = levelings_slider(id, title, n, top, is_day, shell_ent.clone()).disabled(broken);
        let mut st = Stack::new().gap(Spacing::S1_5).child(slider);
        if in_studio {
            let sh_num = shell_ent;
            // Campo svuotato per riscriverlo: il limite resta, «nessun limite» si sceglie qui sopra.
            let mut num = NumberInput::new(SharedString::from(format!("{id}-num")), Some(n))
                .range(0.0, 1000.0)
                .step(0.5)
                .decimals(1)
                .unit("livellamenti")
                .label(title)
                .disabled(broken);
            if !broken {
                num = num.on_change(move |v, _, cx| {
                    let snapped = ((v * 2.0).round() / 2.0).clamp(0.0, 1000.0);
                    sh_num.update(cx, |s, cx| {
                        s.edit_limits(
                            |l| {
                                if is_day {
                                    set_day_levelings(l, Some(snapped));
                                } else {
                                    l.levelings = Some(snapped);
                                }
                            },
                            cx,
                        );
                    });
                });
            }
            st = st.child(Frame::new().w(Extent::Units(54)).fixed().child(num));
        }
        st.into_any_element()
    });

    let conversion = match value {
        Some(n) => Row::new()
            .gap(Spacing::S1_5)
            .items(Items::Center)
            .child(icon(IconName::Calculator))
            .child(Frame::new().grow().no_min_w().child(Text::caption(game.levelings_note(n)).ink(Ink::Fg2))),
        None => Row::new()
            .gap(Spacing::S1_5)
            .items(Items::Center)
            .child(icon(IconName::Info))
            .child(
                Frame::new()
                    .grow()
                    .no_min_w()
                    .child(Text::caption(format!("Riferimento: {}", game.levelings_note(1.0))).ink(Ink::Fg3)),
            ),
    };

    Card::new().level(Level::Raised).elevation(Elevation::Flat).fill().child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .justify(Justify::Between)
                    .child(Text::h3(title))
                    .child(badge),
            )
            .child(Text::caption(help).ink(Ink::Fg2))
            .child(seg)
            .when_some(control, |st, c| st.child(c))
            .child(conversion),
    )
}

fn format_levelings(n: f64) -> String {
    let num = if n.fract() == 0.0 {
        grouped(n.max(0.0).round() as u64)
    } else {
        format!("{n:.1}").replace('.', ",")
    };
    let word = if (n - 1.0).abs() < 1e-6 { "livellamento" } else { "livellamenti" };
    format!("{num} {word}")
}

/// Riga riusabile etichetta + valore numerico + cursore.
pub(in crate::views) fn slider_line(icon: Option<AnyElement>, name: String, value: String, slider: ControlledSlider) -> Stack {
    Stack::new()
        .gap(Spacing::S1)
        .child(
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .when_some(icon, |row, icon| row.child(icon))
                .child(Frame::new().grow().no_min_w().child(Text::body(name)))
                .child(Text::numeric(value).ink(Ink::Fg2)),
        )
        .child(slider)
}

/// Cursore del tetto per una singola risorsa: aggiorna mentre si muove e salva al rilascio.
pub(in crate::views) fn cap_slider(prefix: &str, id: &str, name: &str, cap: u64, top: u64, shell: Entity<Shell>) -> ControlledSlider {
    // Quaranta tacche: mezzo pezzo intero l'una.
    let key = id.to_owned();
    let max = top.max(cap).max(1);
    let step = (max as f32 / 40.).max(1.);
    slider(SharedString::from(format!("{prefix}-cap-{id}")), name, cap as f32, (0., max as f32, step), shell, move |l, v| {
        set_cap(l, &key, Some(v.max(0.).round() as u64));
    })
}

/// Cursore del tetto giornaliero (24h) per una singola risorsa: salva al rilascio.
fn day_cap_slider(prefix: &str, id: &str, name: &str, cap: u64, top: u64, shell: Entity<Shell>) -> ControlledSlider {
    let key = id.to_owned();
    let max = top.max(cap).max(1);
    let step = (max as f32 / 40.).max(1.);
    slider(
        SharedString::from(format!("{prefix}-cap-{id}")),
        &format!("{name} (24 ore)"),
        cap as f32,
        (0., max as f32, step),
        shell,
        move |l, v| {
            set_day_cap(l, &key, Some(v.max(0.).round() as u64));
        },
    )
}

/// Cursore dei livellamenti completi: salva al rilascio.
fn levelings_slider(id: &str, name: &str, value: f64, top: f64, is_day: bool, shell: Entity<Shell>) -> ControlledSlider {
    slider(
        SharedString::from(format!("{id}-sl")),
        name,
        value as f32,
        (0., (top as f32).max(1.), 0.5),
        shell,
        move |l, v| {
            let snapped = (f64::from(v) * 2.0).round() / 2.0;
            if is_day {
                set_day_levelings(l, Some(snapped));
            } else {
                l.levelings = Some(snapped);
            }
        },
    )
}

/// Cursore del numero massimo di pezzi da provare.
pub(in crate::views) fn pieces_slider(prefix: &str, max_pieces: usize, shell: Entity<Shell>) -> ControlledSlider {
    slider(SharedString::from(format!("{prefix}-max-pieces")), "Pezzi massimi", max_pieces as f32, (1., 50., 1.), shell, |l, v| {
        l.max_pieces = v.max(1.).round() as usize;
    })
}

/// Cursore della probabilità minima richiesta per provare un pezzo.
pub(in crate::views) fn chance_slider(prefix: &str, min_chance: f64, shell: Entity<Shell>) -> ControlledSlider {
    slider(
        SharedString::from(format!("{prefix}-min-chance")),
        "Probabilità minima",
        min_chance as f32 * 100.,
        (0., 100., 1.),
        shell,
        |l, v| {
            l.min_chance = (f64::from(v) / 100.).clamp(0., 1.);
        },
    )
}

fn slider(
    id: SharedString,
    name: &str,
    value: f32,
    (min, top, step): (f32, f32, f32),
    shell: Entity<Shell>,
    set: impl Fn(&mut Limits, f32) + 'static,
) -> ControlledSlider {
    let released = shell.clone();
    ControlledSlider::new(id, value)
        .range(min, top.max(min + 1.))
        .step(step)
        .label(name.to_owned())
        .on_change(move |v, _, cx| shell.update(cx, |s, cx| s.drag_limits(|l| set(l, v), cx)))
        .on_release(move |_, _, cx| released.update(cx, |s, cx| s.release_limits(cx)))
}
