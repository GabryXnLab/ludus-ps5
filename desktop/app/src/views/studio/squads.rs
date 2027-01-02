//! Vista a tutta larghezza «Squadre» (`shell.studio_tab == 2`): formazioni consigliate coi personaggi posseduti,
//! copertura elementale e sostituzioni, in ordine di forza e di debolezze aggiunte.

use kosmos::prelude::*;
use ludus_panel::sheet::Preview;
use ludus_panel::squads::{Element, MemberRow, SquadRow, SquadsView};
use ludus_panel::state::{Game, points};

use crate::shell::Shell;
use crate::studio::Studio;
use crate::views::{score_pill, score_tone, thumb};

pub fn view(studio: &Studio, cx: &mut Context<Studio>) -> AnyElement {
    let shell_ent = studio.shell.clone();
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
                        .icon(IconName::Users)
                        .detail("Seleziona un gioco per vedere le squadre consigliate."),
                ),
            )
            .into_any_element();
    };

    let view = game.squads_view();
    // La barra salva/scarta deve restare anche quando non resta nessuna squadra da mostrare.
    let preview = shell.panel.preview();
    let weighing = if matches!(view, SquadsView::Rows { .. }) {
        Some(super::strength::control(shell, shell_ent.clone()))
    } else {
        (preview != Preview::Nothing).then(|| super::preview_card(game, &preview, "", shell.panel.can_save(), shell_ent.clone()).into_any_element())
    };
    let teams = super::teams::section(studio, game, cx.entity(), cx);
    let body: AnyElement = match view {
        SquadsView::Unknown => state_card(
            EmptyState::new("Squadre non disponibili per questo gioco")
                .icon(IconName::Users)
                .detail("Il profilo di questo gioco non indica ancora i ruoli che compongono una squadra."),
        ),
        SquadsView::Unread => state_card(
            EmptyState::new("Personaggi o catalogo non ancora letti")
                .icon(IconName::BookOpen)
                .detail("Servono il catalogo del gioco e almeno una lettura dei personaggi per calcolare le squadre."),
        ),
        SquadsView::NotImported => state_card(
            EmptyState::new("Squadre consigliate mai importate")
                .icon(IconName::Download)
                .detail("Non è ancora stato importato l'elenco delle squadre consigliate per questo gioco."),
        ),
        SquadsView::Unreadable(error) => Card::new()
            .child(ErrorState::new("Squadre consigliate illeggibili").detail(error))
            .into_any_element(),
        SquadsView::Nothing => state_card(
            EmptyState::new("Nessuna squadra formabile")
                .icon(IconName::UserX)
                .detail("A ogni squadra consigliata manca almeno un personaggio che non possiedi ancora."),
        ),
        SquadsView::Rows { rows, uncovered } => squads_content(game, &rows, &uncovered, shell_ent),
    };

    Scroll::new("studio-squads-scroll")
        .fill()
        .pad_x(Spacing::S4)
        .pad_bottom(Spacing::S4)
        .pad_top(Spacing::S2)
        .gap(Spacing::S4)
        .child(
            Frame::new().fixed().child(
                SectionHeader::new(format!("Squadre · {}", game.data.profile.name))
                    .eyebrow("Le formazioni migliori coi personaggi che possiedi · prima la più forte, poi per copertura elementale"),
            ),
        )
        .when(has_draft, |s| {
            s.child(
                Frame::new().fixed().child(
                    Callout::info("Hai una bozza non salvata: questa vista mostra ancora le squadre calcolate sulle scelte salvate.")
                        .title("Bozza non ancora salvata"),
                ),
            )
        })
        .when_some(weighing, |s, control| s.child(Frame::new().fixed().child(control)))
        .child(Frame::new().fixed().child(body))
        .child(Frame::new().fixed().child(teams))
        .into_any_element()
}

fn state_card(empty: EmptyState) -> AnyElement {
    Card::new().child(empty).into_any_element()
}

fn squads_content(game: &Game, rows: &[SquadRow], uncovered: &[Element], shell: Entity<Shell>) -> AnyElement {
    let mut covered_list: Vec<(usize, &Element)> = Vec::new();
    for (idx, row) in rows.iter().enumerate() {
        for el in &row.adds {
            covered_list.push((idx + 1, el));
        }
    }

    let first = rows.first();
    let rest = if rows.len() > 1 { &rows[1..] } else { &[] };

    Stack::new()
        .gap(Spacing::S4)
        .child(coverage_board(game, rows, &covered_list, uncovered))
        .when_some(first, |s, top| s.child(lead_squad_card(game, top, shell.clone())))
        .when(!rest.is_empty(), |s| {
            s.child(
                SectionHeader::new("Squadre di copertura")
                    .eyebrow("Ognuna entra in elenco perché colpisce almeno una debolezza non coperta da quelle sopra"),
            )
            .children(rest.iter().enumerate().map(|(i, row)| coverage_squad_card(game, i + 2, row, shell.clone())))
        })
        .into_any_element()
}

/// Plancia di copertura elementale in cima alla vista: riepilogo numerico + elementi coperti e scoperti a colpo d'occhio.
fn coverage_board(game: &Game, rows: &[SquadRow], covered: &[(usize, &Element)], uncovered: &[Element]) -> impl IntoElement {
    let total_elements = covered.len() + uncovered.len();
    let coverage_value = if total_elements == 0 {
        "—".to_owned()
    } else {
        format!("{}/{total_elements}", covered.len())
    };
    let top_strength = rows.first().map(|r| points(Some(r.strength))).unwrap_or_else(|| "—".to_owned());

    let covered_chips = Cluster::new().gap(Spacing::S2).children(covered.iter().enumerate().map(|(i, (rank, el))| {
        element_badge(
            game,
            SharedString::from(format!("sq-cov-{i}-{}", el.id)),
            el,
            Some(format!("#{rank}")),
            Tone::Ok,
        )
    }));

    let uncovered_block = (!uncovered.is_empty()).then(|| {
        let chips = Cluster::new().gap(Spacing::S2).children(uncovered.iter().enumerate().map(|(i, el)| {
            element_badge(
                game,
                SharedString::from(format!("sq-unc-{i}-{}", el.id)),
                el,
                None,
                Tone::Warn,
            )
        }));
        Callout::warning("Nessuna delle squadre disponibili colpisce queste debolezze.")
            .title(format!("Elementi scoperti ({})", uncovered.len()))
            .child(Inset::new().pad_top(Spacing::S1).child(chips))
    });

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(
                Row::new()
                    .gap(Spacing::S4)
                    .items(Items::Center)
                    .child(
                        Stack::new()
                            .grow()
                            .no_min_w()
                            .gap(Spacing::S1)
                            .child(SectionLabel::new("Copertura debolezze"))
                            .when(covered.is_empty(), |s| s.child(Text::caption("Nessun elemento coperto.").ink(Ink::Fg3)))
                            .when(!covered.is_empty(), |s| s.child(covered_chips)),
                    )
                    .child(
                        Frame::new().fixed().child(
                            StatRow::new()
                                .stat(Stat::new(rows.len().to_string(), "Squadre"))
                                .stat(Stat::new(coverage_value, "Elementi"))
                                .stat(Stat::new(top_strength, "Forza max")),
                        ),
                    ),
            )
            .when_some(uncovered_block, |s, callout| s.child(callout)),
    )
}

/// Squadra #1: formazione di punta con aura d'accento, elementi colpiti in linea, forza ad anello e tessere membro affiancate.
fn lead_squad_card(game: &Game, row: &SquadRow, shell: Entity<Shell>) -> impl IntoElement {
    let tone = score_tone(Some(row.strength));
    let header_left = Cluster::new()
        .gap(Spacing::S2)
        .child(Pill::new("Squadra #1 · La più forte").tone(Tone::Accent).icon(IconName::Trophy))
        .when(!row.hits.is_empty(), |c| {
            c.child(Text::caption("Colpisce:").ink(Ink::Fg3)).children(row.hits.iter().enumerate().map(|(i, el)| {
                element_badge(
                    game,
                    SharedString::from(format!("sq1-hit-{i}-{}", el.id)),
                    el,
                    None,
                    Tone::Accent,
                )
            }))
        })
        .when(row.hits.is_empty(), |c| c.child(Text::caption("Nessuna debolezza dichiarata.").ink(Ink::Fg3)));

    Card::new().aura(CardAura::Accent).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(
                Row::new()
                    .gap(Spacing::S3)
                    .items(Items::Center)
                    .child(Frame::new().grow().no_min_w().child(header_left))
                    .child(
                        Frame::new().fixed().child(
                            Row::new()
                                .gap(Spacing::S2)
                                .items(Items::Center)
                                .child(
                                    Stack::new()
                                        .hug()
                                        .items(Items::End)
                                        .gap(Spacing::S0)
                                        .child(Text::caption("Forza").ink(Ink::Fg3))
                                        .child(Text::h2(points(Some(row.strength))).tone(tone)),
                                )
                                .child(ProgressRing::new((row.strength / 100.0) as f32).tile_size(TileSize::Sm).tone(tone).label(false)),
                        ),
                    ),
            )
            .child(members_row(game, 1, &row.members, shell))
            .when(!row.source.is_empty(), |s| s.child(Text::caption(row.source.clone()).ink(Ink::Fg3))),
    )
}

/// Squadre #2..#N: fascia a tutta larghezza con motivo di copertura (`adds`), elementi extra (`hits`) e membri.
fn coverage_squad_card(game: &Game, rank: usize, row: &SquadRow, shell: Entity<Shell>) -> impl IntoElement {
    let tone = score_tone(Some(row.strength));
    let extra_hits: Vec<&Element> = row
        .hits
        .iter()
        .filter(|h| !row.adds.iter().any(|a| a.id == h.id))
        .collect();

    let adds_cluster = Cluster::new()
        .gap(Spacing::S2)
        .child(Pill::new(format!("Squadra #{rank}")).tone(Tone::Neutral).mono(true))
        .when(!row.adds.is_empty(), |c| {
            c.child(Text::caption("Aggiunge:").ink(Ink::Fg3)).children(row.adds.iter().enumerate().map(|(i, el)| {
                element_badge(
                    game,
                    SharedString::from(format!("sq{rank}-add-{i}-{}", el.id)),
                    el,
                    None,
                    Tone::Accent,
                )
            }))
        })
        .when(!extra_hits.is_empty(), |c| {
            c.child(Text::caption("colpisce anche:").ink(Ink::Fg3)).children(extra_hits.iter().enumerate().map(|(i, el)| {
                element_badge(
                    game,
                    SharedString::from(format!("sq{rank}-hit-{i}-{}", el.id)),
                    el,
                    None,
                    Tone::Neutral,
                )
            }))
        });

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(
                Row::new()
                    .gap(Spacing::S3)
                    .items(Items::Center)
                    .child(Frame::new().grow().no_min_w().child(adds_cluster))
                    .child(
                        Frame::new().fixed().child(
                            Row::new()
                                .gap(Spacing::S2)
                                .items(Items::Center)
                                .child(Text::caption("Forza").ink(Ink::Fg3))
                                .child(score_pill(Some(row.strength)))
                                .child(ProgressRing::new((row.strength / 100.0) as f32).tile_size(TileSize::Xs).tone(tone).label(false)),
                        ),
                    ),
            )
            .child(members_row(game, rank, &row.members, shell))
            .when(!row.source.is_empty(), |s| s.child(Text::caption(row.source.clone()).ink(Ink::Fg3))),
    )
}

/// Riga dei 3 o 4 membri di una squadra: colonne uguali stirate alla stessa altezza così le tessere restano allineate.
fn members_row(game: &Game, rank: usize, members: &[MemberRow], shell: Entity<Shell>) -> impl IntoElement {
    Row::new()
        .gap(Spacing::S3)
        .items(Items::Stretch)
        .children(members.iter().enumerate().map(|(idx, member)| {
            let card = member_tile(game, rank, idx, member, shell.clone());
            Row::new().grow().no_min_w().items(Items::Stretch).child(card)
        }))
}

/// Tessera di un singolo membro: cliccabile per aprire la scheda; nessun nome di personaggio viene troncato.
fn member_tile(game: &Game, rank: usize, idx: usize, m: &MemberRow, shell: Entity<Shell>) -> impl IntoElement {
    let role_id = m.id.clone();
    let role_summary = if m.does.is_empty() {
        "—".to_owned()
    } else {
        m.does.join(" · ")
    };

    let mode_pill: Option<Pill> = match (&m.mode, m.by_hand) {
        (Some(name), true) => Some(Pill::new(format!("{name} · scelta tua")).tone(Tone::Accent).icon(IconName::Pencil)),
        (Some(name), false) => Some(Pill::new(name.clone()).tone(Tone::Highlight).icon(IconName::Cpu)),
        (None, true) => Some(Pill::new("Principale · scelta tua").tone(Tone::Accent).icon(IconName::Pencil)),
        (None, false) => None,
    };

    let instead_block = m.instead_of.as_ref().map(|(sub_id, sub_name)| {
        Row::new()
            .gap(Spacing::S1)
            .items(Items::Center)
            .child(Text::caption("al posto di").ink(Ink::Fg3))
            .child(thumb(
                SharedString::from(format!("sq{rank}-sub-{idx}-{sub_id}")),
                game.icon(|ic| &ic.roles, sub_id),
                sub_name,
                TileSize::Xs,
            ))
            .child(Frame::new().grow().no_min_w().child(Text::caption(sub_name.clone()).ink(Ink::Fg2)))
    });

    Card::new()
        .id(SharedString::from(format!("sq{rank}-m-{idx}-{}", m.id)))
        .level(Level::Raised)
        .fill()
        .on_click(move |_, _, cx| {
            shell.update(cx, |s, cx| {
                s.panel.select(Some(&role_id));
                s.studio_tab = 0;
                cx.notify();
            });
        })
        .child(
            Stack::new()
                .gap(Spacing::S2)
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Start)
                        .child(thumb(
                            SharedString::from(format!("sq{rank}-av-{idx}-{}", m.id)),
                            game.icon(|ic| &ic.roles, &m.id),
                            &m.name,
                            TileSize::Md,
                        ))
                        .child(
                            Stack::new()
                                .grow()
                                .no_min_w()
                                .gap(Spacing::S0_5)
                                .child(Text::body(m.name.clone()).weight(Weight::Semibold))
                                .child(Text::caption(role_summary).ink(Ink::Fg2)),
                        )
                        .child(Frame::new().fixed().child(score_pill(Some(m.strength)))),
                )
                .when(m.main || mode_pill.is_some(), |s| {
                    let main = m.main.then(|| Pill::new("Attaccante principale").tone(Tone::Neutral).icon(IconName::Crosshair));
                    s.child(Cluster::new().gap(Spacing::S1).when_some(main, |c, pill| c.child(pill)).when_some(mode_pill, |c, pill| c.child(pill)))
                })
                .when_some(instead_block, |s, block| s.child(block)),
        )
}

/// Badge di un elemento con icona (`Icons::stats`), nome completo e tag opzionale (es. `#1`).
fn element_badge(game: &Game, id: SharedString, el: &Element, suffix: Option<String>, tone: Tone) -> Row {
    let icon = game.icon(|ic| &ic.stats, &el.id);
    let label = match suffix {
        Some(tag) => format!("{} · {tag}", el.name),
        None => el.name.clone(),
    };
    Row::new()
        .gap(Spacing::S1)
        .items(Items::Center)
        .when_some(icon, |r, path| r.child(thumb(id, Some(path), &el.name, TileSize::Xs)))
        .child(Pill::new(label).tone(tone))
}
