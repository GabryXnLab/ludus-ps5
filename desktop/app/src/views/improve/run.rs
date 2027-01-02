//! Vista «Durante» e «Dopo» di «Builda e migliora», condivisa tra la pagina del personaggio
//! e la scheda «Potenziamento» della colonna.

use kosmos::prelude::*;
use ludus_panel::Command;
use ludus_panel::improve::{Bought, Close, Story, Used};
use ludus_panel::state::{Activity, Game, points};

use super::confirm;
use super::{delta_pill, fmt_cost_inline, fmt_sub};
use crate::shell::Shell;
use crate::views::{quality_pill, score_tone, thumb};

/// Schermata breve mentre l'ordine è appena partito e il primo aggiornamento del registro non è ancora arrivato.
pub(super) fn starting_view(shell: &Shell, shell_ent: Entity<Shell>) -> AnyElement {
    let stopping = matches!(shell.panel.activity, Activity::Improving { stopping: true });
    let halt_btn = Button::new("imp-start-halt", "Ferma dopo questo passo")
        .danger()
        .icon(IconName::Square)
        .disabled(stopping)
        .on_click(move |_, _, cx| {
            shell_ent.update(cx, |s, cx| s.send(Command::Halt, cx));
        });

    Card::new()
        .aura(CardAura::Accent)
        .child(
            Stack::new()
                .gap(Spacing::S3)
                .child(
                    Row::new()
                        .gap(Spacing::S3)
                        .items(Items::Center)
                        .child(Spinner::new("imp-starting-spin"))
                        .child(
                            Stack::new()
                                .grow()
                                .no_min_w()
                                .gap(Spacing::S0_5)
                                .child(Text::h3(if stopping { "Mi sto fermando…" } else { "Avvio il lavoro nel gioco…" }))
                                .child(
                                    Text::caption("Ludus sta aprendo le schermate del gioco. Finirà il passo in corso se premi Ferma.")
                                        .ink(Ink::Fg2),
                                ),
                        ),
                )
                .child(halt_btn),
        )
        .into_any_element()
}

/// Vista completa di un lavoro in corso (`story.end.is_none()`) o concluso (`story.end.is_some()`).
pub(super) fn view(game: &Game, shell: &Shell, story: &Story, in_page: bool, shell_ent: Entity<Shell>) -> AnyElement {
    let running = story.end.is_none() || matches!(shell.panel.activity, Activity::Improving { .. });

    Stack::new()
        .gap(Spacing::S3)
        .child(if running {
            active_banner(shell, story, shell_ent.clone()).into_any_element()
        } else {
            after_banner(shell, story, in_page, shell_ent.clone()).into_any_element()
        })
        .child(spent_section(game, story))
        .child(bought_section(game, story, !running))
        .when(!story.moved.is_empty() || !story.left.is_empty(), |s| s.child(moved_section(story)))
        .into_any_element()
}

/// Testata «Durante»: avanzamento live, spiegazione chiara dello stop e comando `Command::Halt`.
fn active_banner(shell: &Shell, story: &Story, shell_ent: Entity<Shell>) -> impl IntoElement {
    let stopping = matches!(shell.panel.activity, Activity::Improving { stopping: true });
    let halt_btn = Button::new("imp-halt", if stopping { "Mi fermo dopo questo passo…" } else { "Ferma dopo questo passo" })
        .danger()
        .icon(IconName::Square)
        .disabled(stopping)
        .on_click(move |_, _, cx| {
            shell_ent.update(cx, |s, cx| s.send(Command::Halt, cx));
        });

    let title = if stopping {
        "Stop richiesto: finisco il passo in corso"
    } else if story.dry {
        "Prova in corso nel gioco (senza spendere)"
    } else {
        "Potenziamento in corso nel gioco"
    };

    let stats = StatRow::new()
        .stat(Stat::new(format!("{:.0}", story.before), "Partenza"))
        .stat(Stat::new(format!("{} / {}", story.pieces.0, story.pieces.1), "Pezzi toccati"))
        .stat(Stat::new(story.left.len().to_string(), "Scambi rimasti"));

    Card::new().aura(CardAura::Accent).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(
                Row::new()
                    .gap(Spacing::S3)
                    .items(Items::Center)
                    .child(if stopping {
                        IconTile::new(IconName::Hourglass).tone(Tone::Warn).size(TileSize::Md).into_any_element()
                    } else {
                        Spinner::new("imp-live-spin").into_any_element()
                    })
                    .child(
                        Stack::new()
                            .grow()
                            .no_min_w()
                            .gap(Spacing::S0_5)
                            .child(Text::h3(title))
                            .child(
                                Text::caption(if stopping {
                                    "Aspetto che l'azione nel gioco finisca e la rileggo prima di fermarmi, così niente resta incerto."
                                } else {
                                    "Puoi fermarlo quando vuoi: finirà il passo in corso e poi si fermerà."
                                })
                                .ink(Ink::Fg2),
                            ),
                    ),
            )
            .child(stats)
            .child(halt_btn),
    )
}

/// Testata «Dopo»: prima e dopo, perché si è fermato, e azioni (riprendere, chiudere con conferma, o nuovo giro).
fn after_banner(shell: &Shell, story: &Story, in_page: bool, shell_ent: Entity<Shell>) -> impl IntoElement {
    let (close, why) = story
        .end
        .as_ref()
        .map(|(c, w)| (*c, w.as_str()))
        .unwrap_or((Close::Done, "Lavoro concluso."));

    let callout = match close {
        Close::Done if story.dry => Callout::info(why).title("Prova senza spesa"),
        Close::Done => Callout::success(why).title("Perché si è fermato"),
        Close::Open => Callout::warning(why).title("Rimasto a metà"),
        Close::Doubt => Callout::error(why).title("Controlla il gioco"),
    };

    let delta = story.after.map(|a| a - story.before);
    let improved = delta.is_some_and(|d| d > 0.05);

    let before_box = Card::new().level(Level::Raised).elevation(Elevation::Flat).fill().child(
        Stack::new()
            .gap(Spacing::S1_5)
            .child(Text::caption("Prima").ink(Ink::Fg3))
            .child(
                Row::new()
                    .gap(Spacing::S1)
                    .items(Items::End)
                    .child(Text::h2(format!("{:.0}", story.before)).tone(score_tone(Some(story.before))))
                    .child(Text::caption("/100").ink(Ink::Fg3)),
            )
            .child(ProgressBar::new(Some((story.before / 100.0).clamp(0.0, 1.0) as f32)).tone(score_tone(Some(story.before))).id("imp-end-before")),
    );

    let after_box = Card::new().level(Level::Raised).elevation(Elevation::Flat).fill().child(
        Stack::new()
            .gap(Spacing::S1_5)
            .child(
                Row::new()
                    .gap(Spacing::S1)
                    .items(Items::Center)
                    .justify(Justify::Between)
                    .child(Text::caption("Dopo").ink(Ink::Fg3))
                    .when_some(delta, |r, d| r.child(delta_pill(d))),
            )
            .child(
                Row::new()
                    .gap(Spacing::S1)
                    .items(Items::End)
                    .child(Text::h2(points(story.after)).tone(score_tone(story.after)))
                    .when(story.after.is_some(), |r| r.child(Text::caption("/100").ink(Ink::Fg3))),
            )
            .child(ProgressBar::new(story.after.map(|a| (a / 100.0).clamp(0.0, 1.0) as f32)).tone(score_tone(story.after)).id("imp-end-after"))
            .when(story.after.is_none(), |s| {
                s.child(Text::caption("Non ancora misurato").ink(Ink::Fg3))
            }),
    );

    let compare = Grid::new("imp-after-compare")
        .cell(Col::new(before_box).span(12).md(6))
        .cell(Col::new(after_box).span(12).md(6));

    let resume_cmd = shell.panel.resume_order();
    let close_cmd = shell.panel.close_order();
    let unfinished = close != Close::Done;

    let mut actions = Cluster::new().gap(Spacing::S2);
    if unfinished {
        if let Some(cmd) = resume_cmd {
            let resume_shell = shell_ent.clone();
            actions = actions.child(
                Button::new("imp-resume", story.resume.clone())
                    .primary()
                    .icon(IconName::Play)
                    .on_click(move |_, _, cx| {
                        resume_shell.update(cx, |s, cx| s.send(cmd.clone(), cx));
                    }),
            );
        }
        if let Some(cmd) = close_cmd {
            let close_shell = shell_ent.clone();
            let story_snap = story.clone();
            actions = actions.child(
                Button::new("imp-close-unfinished", "Chiudi lavoro")
                    .danger()
                    .icon(IconName::X)
                    .on_click(move |_, window, cx| {
                        confirm::close_unfinished(&story_snap, cmd.clone(), close_shell.clone(), window, cx);
                    }),
            );
        }
    } else if let Some(cmd) = close_cmd {
        let again_shell = shell_ent.clone();
        let label = if in_page { "Prepara un altro giro" } else { "Archivia resoconto" };
        actions = actions.child(
            Button::new("imp-close-done", label)
                .primary()
                .icon(IconName::RefreshCw)
                .on_click(move |_, _, cx| {
                    again_shell.update(cx, |s, cx| s.send(cmd.clone(), cx));
                }),
        );
    }

    if in_page {
        let back_shell = shell_ent;
        actions = actions.child(
            Button::new("imp-after-back", "Torna alla scheda")
                .ghost()
                .icon(IconName::ArrowLeft)
                .on_click(move |_, _, cx| {
                    back_shell.update(cx, |s, cx| {
                        s.panel.close_improve();
                        cx.notify();
                    });
                }),
        );
    }

    let card = if improved && close == Close::Done {
        Card::new().aura(CardAura::Accent)
    } else {
        Card::new().level(Level::Surface)
    };

    card.child(
        Stack::new()
            .gap(Spacing::S3)
            .child(callout)
            .child(compare)
            .child(actions),
    )
}

/// Risorse spese contro tetto + pezzi toccati.
fn spent_section(game: &Game, story: &Story) -> impl IntoElement {
    let pieces_pill = Pill::new(format!("{} / {} pezzi", story.pieces.0, story.pieces.1))
        .tone(Tone::Neutral)
        .mono(true);

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2_5)
            .child(SectionHeader::new("Speso contro il tetto").eyebrow("Risorse").action(pieces_pill))
            .when(story.dry, |s| {
                s.child(Callout::info("È una prova senza spesa: nessuna risorsa è stata consumata nel gioco."))
            })
            .when(!story.dry && story.used.is_empty(), |s| {
                s.child(Text::caption("Nessuna risorsa registrata in questo giro.").ink(Ink::Fg3))
            })
            .when(!story.dry, |s| {
                s.children(story.used.iter().map(|u| used_row(game, u)))
            }),
    )
}

fn used_row(game: &Game, used: &Used) -> impl IntoElement {
    let share = used.cap.max().filter(|max| *max > 0).map(|max| (used.spent as f32 / max as f32).clamp(0.0, 1.0));
    let tone = if used.spent > 0 && share.is_some_and(|s| s >= 0.85) {
        Tone::Warn
    } else if used.spent > 0 {
        Tone::Accent
    } else {
        Tone::Neutral
    };

    Stack::new()
        .gap(Spacing::S1)
        .child(
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .child(thumb(
                    SharedString::from(format!("imp-used-{}", used.id)),
                    game.icon(|i| &i.resources, &used.id),
                    &used.name,
                    TileSize::Sm,
                ))
                .child(Frame::new().grow().no_min_w().child(Text::body(used.name.clone()).lines(1)))
                .child(Text::numeric(used.text()).tone(tone)),
        )
        .when(used.cap.max().is_some(), |s| s.child(ProgressBar::new(share).tone(tone).id(SharedString::from(format!("imp-used-bar-{}", used.id)))))
}

/// Pezzo per pezzo: cosa è costato e cosa ne è uscito (livello, secondarie, punteggio, indossato o no).
fn bought_section(game: &Game, story: &Story, finished: bool) -> impl IntoElement {
    let count_pill = Pill::new(format!("{}", story.bought.len())).tone(Tone::Neutral).mono(true);

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2_5)
            .child(SectionHeader::new("Cosa ha comprato, pezzo per pezzo").eyebrow("Potenziamenti").action(count_pill))
            .when(story.bought.is_empty(), |s| {
                s.child(Text::caption(if story.dry {
                    "Nessun pezzo potenziato: era una prova senza spesa."
                } else {
                    "Nessun pezzo è stato potenziato in questo lavoro."
                })
                .ink(Ink::Fg3))
            })
            .children(story.bought.iter().enumerate().map(|(i, b)| bought_card(game, i, b, finished))),
    )
}

fn bought_card(game: &Game, index: usize, row: &Bought, finished: bool) -> impl IntoElement {
    let outcome_pill = if row.worn {
        Pill::new("Indossato").tone(Tone::Ok).icon(IconName::Check)
    } else if finished {
        Pill::new("Non è bastato").tone(Tone::Neutral)
    } else {
        Pill::new("In attesa").tone(Tone::Accent)
    };

    let subs_chips: Vec<Pill> = row
        .subs
        .iter()
        .map(|(name, val, pct)| Pill::new(fmt_sub(name, *val, *pct)).tone(Tone::Highlight).mono(true))
        .collect();

    Card::new().level(Level::Raised).elevation(Elevation::Flat).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(thumb(
                        SharedString::from(format!("imp-bgt-{index}-{}", row.id)),
                        game.icon(|i| &i.gear, &row.name),
                        &row.name,
                        TileSize::Sm,
                    ))
                    .child(
                        Stack::new()
                            .grow()
                            .no_min_w()
                            .gap(Spacing::S0)
                            .child(Text::body(row.name.clone()).weight(Weight::Medium).lines(1))
                            .child(Text::caption(row.slot.clone()).ink(Ink::Fg3).lines(1)),
                    )
                    .child(Pill::new(format!("+{} → +{}", row.from, row.to)).tone(Tone::Neutral).mono(true)),
            )
            .child(
                Row::new()
                    .gap(Spacing::S1_5)
                    .items(Items::Center)
                    .child(quality_pill(row.score))
                    .child(outcome_pill)
                    .child(Spacer::new())
                    .child(Text::caption(fmt_cost_inline(&row.cost)).ink(Ink::Fg2)),
            )
            .when(!subs_chips.is_empty(), |s| {
                s.child(
                    Stack::new()
                        .gap(Spacing::S1)
                        .child(Text::caption("Secondarie uscite:").ink(Ink::Fg3))
                        .child(Cluster::new().gap(Spacing::S1).children(subs_chips)),
                )
            }),
    )
}

/// Scambi eseguiti (e quanti restano da fare).
fn moved_section(story: &Story) -> impl IntoElement {
    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(SectionHeader::new(if story.moved.is_empty() { "Scambi da fare" } else { "Scambi fatti" }).eyebrow("Equipaggiamento"))
            .children(story.moved.iter().enumerate().map(|(i, line)| {
                ListRow::new(SharedString::from(format!("imp-mv-{i}")), line.clone())
                    .read_only()
                    .icon(IconName::ArrowRightLeft)
            }))
            .when(!story.left.is_empty(), |s| {
                let text = if story.left.len() == 1 {
                    "Resta ancora 1 pezzo da equipaggiare.".to_owned()
                } else {
                    format!("Restano ancora {} pezzi da equipaggiare.", story.left.len())
                };
                s.child(Callout::warning(text)).children(story.left.iter().enumerate().map(|(i, line)| {
                    ListRow::new(SharedString::from(format!("imp-left-{i}")), line.clone()).read_only().icon(IconName::ArrowRightLeft)
                }))
            }),
    )
}
