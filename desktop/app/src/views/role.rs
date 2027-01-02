//! Il personaggio aperto nella colonna: ciò che Ludus vuole da lui, la build e cosa manca. Qui si guarda e si cambia modalità;
//! i valori si modificano nella vista grande, perché la colonna non prende la tastiera.

use kosmos::prelude::*;
use ludus_panel::quality::{MEANING, RankRow};
use ludus_panel::sheet::{FloorRow, LeadRow, Origin, Preview, Sheet, Wants};
use ludus_panel::state::{Game, PieceRow, Plan, RoleDetail, Trust, points};

use super::studio::{disambiguated_stat, format_stat, mode_pills, origin_pill, preview_card, was_note, weapon_owned_pill};
use super::{
    luck_pill, luck_pill_with_why, luck_range_bar, luck_tone, no_odds_callout, quality_pill, score_pill,
    score_tone, shown_game, tagged, tagged_line, thumb,
};
use crate::shell::Shell;

pub fn view(shell: &Shell, game: &Game, detail: &RoleDetail, cx: &mut Context<Shell>) -> AnyElement {
    let row = &detail.row;
    let [worn, _] = row.lines();
    let pieces = shell.panel.worn();
    let preview = shell.panel.preview();
    let sheet = shell.panel.sheet();
    let active_game = shown_game(&shell.panel).unwrap_or(game);
    let viewed_mode = sheet.as_ref().map_or(shell.panel.edit.mode.as_str(), |s| s.mode.as_str());
    let mode_diff = sheet.as_ref().and_then(|s| s.viewed()).filter(|m| !m.in_use).map(|m| m.name.clone());
    let role_luck = active_game.quality.of_role(&row.id, viewed_mode);
    let weakest = active_game.quality.weakest_of(&row.id);
    let build_title = if matches!(preview, Preview::Ready(_)) { "Build dopo aver salvato la bozza" } else { "Build ideale coi pezzi che hai" };
    Stack::new()
        .gap(Spacing::S3)
        .child(head(game, detail, cx))
        .child(quality_luck_card(shell, game, active_game, detail, role_luck, mode_diff, weakest, cx))
        .when_some(detail.weapon.as_ref(), |s, (id, name)| {
            s.child(ListRow::new("weapon", name.clone()).leading(thumb("weapon-icon", game.icon(|i| &i.weapons, id), name, TileSize::Md)).detail("Arma").read_only())
        })
        .when_some(sheet.as_ref().filter(|s| s.modes.len() > 1), |s, sheet| s.child(modes(sheet, cx)))
        .when(preview != Preview::Nothing, |s| s.child(preview_card(game, &preview, &row.id, shell.panel.can_save(), cx.entity())))
        .when_some(sheet.as_ref(), |s, sheet| s.child(wants(game, sheet, cx)))
        .when_some(shell.panel.build(), |s, build| {
            s.child(SectionLabel::new(build_title))
                .child(StatRow::new().stat(Stat::new(points(Some(build.now)), "Oggi")).stat(Stat::new(points(Some(build.then)), "Proposta")))
                .child(Text::caption(build.summary()).ink(Ink::Fg2))
                .when_some(build.lead.as_ref(), |s, gap| {
                    let title = if gap.unsure { "Pezzo principale incerto" } else { "Pezzo principale mancante" };
                    s.child(Callout::warning(gap.text()).title(title))
                })
                .children(build.changes.iter().map(|p| piece(game, "prop", p, None)))
        })
        .child(SectionLabel::new("Pezzi, dal peggiore"))
        .child(Text::caption(worn).ink(Ink::Fg2))
        .when(pieces.is_empty(), |s| s.child(Text::caption("Nessun pezzo letto").ink(Ink::Fg3)))
        .children(pieces.iter().map(|p| piece(game, "worn", p, weakest.filter(|w| w.id == p.id))))
        .child(SectionLabel::new("Cosa manca"))
        .child(plan(game, detail.plan.as_ref()))
        .into_any_element()
}

/// Plancia compatta a 480 px: Equipaggiamento + 1° da sostituire + Fortuna secondarie con spiegazione.
#[allow(clippy::too_many_arguments)]
fn quality_luck_card(
    _shell: &Shell,
    game: &Game,
    active_game: &Game,
    detail: &RoleDetail,
    role_luck: ludus_panel::quality::LuckView,
    mode_diff: Option<String>,
    weakest: Option<&RankRow>,
    cx: &mut Context<Shell>,
) -> impl IntoElement {
    let row = &detail.row;
    let no_odds = active_game.quality.sources.is_empty();

    let weakest_block = weakest.map(|w| {
        let who = w.role.clone();
        let search_btn = Button::new(SharedString::from(format!("col-wk-srch-{}", w.id)), "Migliora")
            .size(ButtonSize::Sm)
            .icon(IconName::Sparkles)
            .on_click(cx.listener(move |s, _, _, cx| {
                s.improve_role(&who, cx);
            }));
        Card::new().level(Level::Raised).child(
            Stack::new()
                .gap(Spacing::S1_5)
                .child(
                    Row::new()
                        .gap(Spacing::S1_5)
                        .items(Items::Center)
                        .child(Pill::new("1° da sostituire").tone(Tone::Warn).icon(IconName::Target))
                        .when(w.stopgap, |r| r.child(Pill::new("Ripiego").tone(Tone::Err).icon(IconName::TriangleAlert)))
                        .child(Spacer::new())
                        .child(search_btn),
                )
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .child(thumb(SharedString::from(format!("col-wk-g-{}", w.id)), game.icon(|i| &i.gear, &w.name), &w.name, TileSize::Sm))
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
    });

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(IconTile::new(IconName::Gauge).tone(score_tone(row.gear)).size(TileSize::Xs))
                    .child(Frame::new().grow().no_min_w().child(Text::body("Equipaggiamento").weight(Weight::Medium)))
                    .child(Text::caption(format!("crescita {}", points(row.growth))).ink(Ink::Fg3))
                    .child(quality_pill(row.gear)),
            )
            .child(ProgressBar::new(row.gear.map(|g| (g / 100.0).clamp(0.0, 1.0) as f32)).tone(score_tone(row.gear)))
            .when_some(weakest_block, |s, card| s.child(card))
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(IconTile::new(IconName::Dices).tone(luck_tone(role_luck.points)).size(TileSize::Xs))
                    .child(Frame::new().grow().no_min_w().child(Text::body("Fortuna secondarie").weight(Weight::Medium)))
                    .when_some(mode_diff, |r, m| r.child(Pill::new(m).tone(Tone::Highlight)))
                    .child(luck_pill_with_why(SharedString::from(format!("col-role-lk-{}", row.id)), role_luck)),
            )
            .child(luck_range_bar(role_luck, true))
            .when(no_odds, |s| s.child(no_odds_callout()))
            .when(!no_odds && role_luck.points.is_none(), |s| {
                s.when_some(role_luck.why, |s, why| s.child(Text::caption(why).ink(Ink::Fg2)))
            })
            .child(Text::caption(MEANING).ink(Ink::Fg3)),
    )
}

fn head(game: &Game, detail: &RoleDetail, cx: &mut Context<Shell>) -> impl IntoElement {
    let row = &detail.row;
    let role_id = row.id.clone();
    let back = IconButton::new("back", IconName::ArrowLeft, "Tutti i personaggi").on_click(cx.listener(|s, _, _, cx| {
        s.panel.select(None);
        cx.notify();
    }));
    let improve_btn = Button::new(SharedString::from(format!("col-role-improve-{}", row.id)), "Builda e migliora")
        .primary()
        .size(ButtonSize::Sm)
        .icon(IconName::WandSparkles)
        .on_click(cx.listener(move |s, _, _, cx| {
            s.improve_role(&role_id, cx);
        }));
    Stack::new()
        .gap(Spacing::S2)
        .child(
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .child(back)
                .child(thumb("head", game.icon(|i| &i.roles, &row.id), &row.name, TileSize::Md))
                .child(
                    Frame::new()
                        .grow()
                        .no_min_w()
                        .child(tagged_line("head-element", game.icon(|i| &i.role_elements, &row.id), "elemento", Text::h3(row.name.clone()))),
                )
                .child(score_pill(row.total)),
        )
        .child(
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .justify(Justify::Between)
                .child(Frame::new().grow().no_min_w().child(Text::caption("Potenzia ed equipaggia entro i tuoi limiti").ink(Ink::Fg3)))
                .child(Frame::new().fixed().child(improve_btn)),
        )
}

/// Le modalità, se ce n'è più di una. Metterne in uso un'altra è una bozza come ogni cambio.
fn modes(sheet: &Sheet, cx: &mut Context<Shell>) -> impl IntoElement {
    let in_use = sheet.viewed().is_some_and(|m| m.in_use);
    let switch = Button::new("mode-use", "Metti in uso")
        .size(ButtonSize::Sm)
        .icon(IconName::Check)
        .on_click(cx.listener(|s, _, _, cx| s.edit(|p| p.use_mode(), cx)));
    Row::new()
        .gap(Spacing::S2)
        .items(Items::Center)
        .child(Frame::new().grow().no_min_w().child(Cluster::new().gap(Spacing::S1).children(mode_pills(sheet, cx.entity()))))
        .when(!in_use, |r| r.child(Frame::new().fixed().child(switch)))
}

fn wants(game: &Game, sheet: &Sheet, cx: &mut Context<Shell>) -> impl IntoElement {
    let edit = Button::new("open-studio", "Modifica")
        .ghost()
        .size(ButtonSize::Sm)
        .icon(IconName::Pencil)
        .on_click(cx.listener(|s, _, window, cx| {
            s.studio_tab = 0;
            s.open_studio(window, cx);
        }));
    let source = if sheet.source.is_empty() { "Nessuna guida: conta solo ciò che scegli tu.".to_owned() } else { format!("Guida: {}", sheet.source) };
    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(
                Stack::new()
                    .gap(Spacing::S0_5)
                    .child(SectionHeader::new("Cosa vuole").action(edit))
                    .child(Text::caption(source).ink(Ink::Fg3)),
            )
            .when_some(sheet.lead.as_ref(), |s, row| s.child(lead_block(game, row)))
            .child(block("Set", Some(sheet.sets.origin), &sheet.sets, ranked(game, "set", &sheet.sets)))
            .when_some(sheet.other_sets.as_ref(), |s, other| s.child(Callout::warning(other.text()).title("Set in disaccordo")))
            .child(mains(game, sheet))
            .child(weights(game, sheet))
            .child(block("Armi", Some(sheet.weapons.origin), &sheet.weapons, ranked(game, "weapon", &sheet.weapons)))
            .child(floors(game, sheet)),
    )
}

/// Pezzo principale nella colonna da 480 (sola lettura): posto, consigliato, alternative e avviso se ignoto.
fn lead_block(game: &Game, lead: &LeadRow) -> Stack {
    let slot_note = if lead.doubled {
        format!("Posto {} · ne porta due, il secondo è libero", lead.slot_name)
    } else {
        format!("Posto {}", lead.slot_name)
    };
    let rows: Vec<AnyElement> = lead
        .wants
        .wanted()
        .enumerate()
        .map(|(i, c)| {
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .child(Text::numeric(format!("{}°", i + 1)).ink(if i == 0 { Ink::Fg } else { Ink::Fg3 }))
                .child(Frame::new().grow().no_min_w().child(tagged_line(
                    ("lead", i),
                    game.icon(|ic| &ic.gear, &c.name),
                    &c.name,
                    Text::caption(c.name.clone()).ink(if i == 0 { Ink::Fg } else { Ink::Fg2 }),
                )))
                .child(weapon_owned_pill(c.owned))
                .into_any_element()
        })
        .collect();

    Stack::new()
        .gap(Spacing::S1)
        .child(title("Pezzo principale", Some(lead.wants.origin)))
        .child(Text::caption(slot_note).ink(Ink::Fg3))
        .when(!lead.source.is_empty(), |s| {
            s.child(Text::caption(format!("Consiglio: {}", lead.source)).ink(Ink::Fg3))
        })
        .when(rows.is_empty(), |s| {
            s.child(Callout::warning(format!(
                "Non si sa quale pezzo principale serve in {}: in quel posto non si scarta niente finché non lo scegli.",
                lead.slot_name
            )))
        })
        .children(rows)
        .when_some(before(&lead.wants), |s, was| s.child(was))
}

fn title(label: &str, origin: Option<Origin>) -> Row {
    Row::new()
        .gap(Spacing::S2)
        .items(Items::Center)
        .justify(Justify::Between)
        .child(SectionLabel::new(label.to_owned()))
        .when_some(origin, |r, origin| r.child(origin_pill(origin)))
}

fn block(label: &str, origin: Option<Origin>, wants: &Wants, rows: Vec<AnyElement>) -> Stack {
    Stack::new()
        .gap(Spacing::S1)
        .child(title(label, origin))
        .when(rows.is_empty(), |s| s.child(Text::caption("Nessuna preferenza").ink(Ink::Fg3)))
        .children(rows)
        .when_some(before(wants), |s, was| s.child(was))
}

fn before(wants: &Wants) -> Option<Text> {
    let was = wants.was.as_ref()?;
    Some(was_note(if was.is_empty() { "niente".into() } else { was.join(", ") }))
}

/// Un elenco in ordine di preferenza, col numero di quelli che si hanno.
fn ranked(game: &Game, what: &'static str, wants: &Wants) -> Vec<AnyElement> {
    let weapon = what == "weapon";
    let row = |(i, c): (usize, &ludus_panel::sheet::Choice)| {
        let path = if weapon { game.icon(|i| &i.weapons, &c.id) } else { game.icon(|i| &i.sets, &c.id) };
        Row::new()
            .gap(Spacing::S2)
            .items(Items::Center)
            .child(Text::numeric(format!("{}°", i + 1)).ink(Ink::Fg3))
            .child(Frame::new().grow().no_min_w().child(tagged_line((what, i), path, &c.name, Text::caption(c.name.clone()).ink(Ink::Fg2))))
            .when_some(c.pieces, |r, n| r.child(Text::numeric(format!("{n} pz")).ink(Ink::Fg3)))
            .when(weapon, |r| r.child(weapon_owned_pill(c.owned)))
            .into_any_element()
    };
    wants.wanted().enumerate().map(row).collect()
}

/// L'origine sta nel titolo se è una sola, altrimenti accanto a ogni posto che ne ha una diversa.
fn mains(game: &Game, sheet: &Sheet) -> impl IntoElement {
    let common = sheet.mains.iter().map(|m| m.2.origin).find(|o| *o != Origin::Yours).unwrap_or(Origin::Yours);
    Stack::new().gap(Spacing::S1).child(title("Principali", Some(common))).children(sheet.mains.iter().map(|(slot, name, wants)| {
        let stats = wants.wanted().map(|c| {
            let label = disambiguated_stat(game, &c.id, &c.name);
            tagged(SharedString::from(format!("main-{slot}-{}", c.id)), game.icon(|i| &i.stats, &c.id), &label, Text::caption(label.clone()).ink(Ink::Fg2))
        });
        let line = Row::new()
            .gap(Spacing::S2)
            .items(Items::Center)
            .child(Frame::new().w(Extent::Units(18)).fixed().child(Text::caption(name.clone()).ink(Ink::Fg3).lines(1)))
            .child(
                Frame::new().grow().no_min_w().child(
                    Cluster::new()
                        .gap(Spacing::S2)
                        .when(wants.wanted().next().is_none(), |c| c.child(Text::caption("—").ink(Ink::Fg3)))
                        .children(stats),
                ),
            )
            .when(wants.origin != common, |r| r.child(Frame::new().fixed().child(origin_pill(wants.origin))));
        Stack::new().gap(Spacing::S0_5).child(line).when_some(before(wants), |s, was| s.child(was))
    }))
}

fn weights(game: &Game, sheet: &Sheet) -> impl IntoElement {
    let common = sheet.weights.iter().map(|w| w.origin).find(|o| *o != Origin::Yours).unwrap_or(Origin::Yours);
    let counted = sheet.counted();
    Stack::new()
        .gap(Spacing::S1)
        .child(title("Peso delle secondarie", Some(common)))
        .when(counted.is_empty(), |s| s.child(Text::caption("Nessuna conta").ink(Ink::Fg3)))
        .child(Cluster::new().gap(Spacing::S1).children(counted.into_iter().map(|w| {
            let value = format_number_in(w.value, 2, None, ',');
            let yours = w.origin == Origin::Yours;
            Pill::new(format!("{} {value}", disambiguated_stat(game, &w.stat, &w.name)))
                .tone(if yours { Tone::Accent } else { Tone::Neutral })
                .when(yours, |p| p.icon(IconName::Pencil))
        })))
}

fn floors(game: &Game, sheet: &Sheet) -> impl IntoElement {
    let set = sheet.floors_set();
    let row = |f: &FloorRow| {
        let label = disambiguated_stat(game, &f.stat, &f.name);
        let least = f.min.map_or("nessuna".into(), |m| format!("almeno {}", format_stat(m, f.percent)));
        let reached = match (&f.reached, f.min) {
            (Some(Ok(value)), Some(min)) => {
                let (tone, icon) = if *value >= min { (Tone::Ok, IconName::Check) } else { (Tone::Warn, IconName::TriangleAlert) };
                Some(Pill::new(format!("build {}", format_stat(*value, f.percent))).tone(tone).icon(icon))
            }
            (Some(Err(why)), _) => Some(Pill::new(why.clone()).tone(Tone::Unknown)),
            _ => None,
        };
        Stack::new()
            .gap(Spacing::S0_5)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(Frame::new().grow().no_min_w().child(tagged_line(
                        SharedString::from(format!("floor-{}", f.stat)),
                        game.icon(|i| &i.stats, &f.stat),
                        &label,
                        Text::caption(format!("{label}: {least}")).ink(Ink::Fg2),
                    )))
                    .child(origin_pill(f.origin)),
            )
            .when_some(reached, |s, pill| s.child(Cluster::new().child(pill)))
    };
    Stack::new()
        .gap(Spacing::S1)
        .child(title("Soglie", None))
        .when(set.is_empty(), |s| s.child(Text::caption("Nessuna soglia").ink(Ink::Fg3)))
        .children(set.iter().map(|f| row(f)))
        .when_some(sheet.floors_note.clone().filter(|_| !set.is_empty()), |s, note| s.child(Text::caption(note).ink(Ink::Fg3)))
}

fn piece(game: &Game, prefix: &'static str, p: &PieceRow, weak: Option<&RankRow>) -> impl IntoElement + use<> {
    let key = |what: &str| SharedString::from(format!("{prefix}-{what}-{}", p.id));
    let level = p.max_level.map_or("—".into(), |max| max.to_string());
    let subs: Vec<String> = p.subs.iter().map(|(name, v, percent)| format!("{name} {}", format_number_in(*v, usize::from(*percent), percent.then_some("%"), ','))).collect();
    let check = |label: &str, ok: Option<bool>| {
        let (tone, icon) = match ok {
            None => (Tone::Unknown, None),
            Some(true) => (Tone::Ok, Some(IconName::Check)),
            Some(false) => (Tone::Warn, Some(IconName::Close)),
        };
        Pill::new(label.to_owned()).tone(tone).when_some(icon, |p, i| p.icon(i))
    };
    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(thumb(key("gear"), game.icon(|i| &i.gear, &p.name), &p.name, TileSize::Md))
                    .child(
                        Stack::new()
                            .grow()
                            .no_min_w()
                            .gap(Spacing::S0)
                            .child(Text::body(p.name.clone()).weight(Weight::Medium).lines(1))
                            .child(Text::caption(format!("{} · liv. {} di {level}", p.slot, p.level)).ink(Ink::Fg3).lines(1)),
                    )
                    .child(quality_pill(p.score))
                    .child(luck_pill_with_why(key("luck"), p.luck)),
            )
            .child(
                Cluster::new()
                    .gap(Spacing::S1_5)
                    .when(weak.is_some(), |c| {
                        c.child(Pill::new("1° da sostituire").tone(Tone::Warn).icon(IconName::Target))
                    })
                    .when(weak.is_some_and(|w| w.stopgap), |c| {
                        c.child(Pill::new("Ripiego").tone(Tone::Err).icon(IconName::TriangleAlert))
                    })
                    .when(p.junk, |c| {
                        c.child(Pill::new("Rarità da scartare").tone(Tone::Err).icon(IconName::TriangleAlert))
                    })
                    .child(tagged(key("main"), game.icon(|i| &i.stats, &p.main_id), &p.main, check(&p.main, p.main_ok)))
                    .child(tagged(key("set"), game.icon(|i| &i.sets, &p.set), &p.set, check(&p.set, p.set_ok))),
            )
            .child(Text::caption(if subs.is_empty() { "secondarie —".into() } else { subs.join(" · ") }).ink(Ink::Fg2))
            .when(p.luck.points.is_none(), |s| {
                s.when_some(p.luck.why, |s, why| {
                    s.child(Text::caption(format!("Fortuna — · {why}")).ink(Ink::Fg3))
                })
            }),
    )
}

fn plan(game: &Game, plan: Option<&Plan>) -> AnyElement {
    let stamina = &game.data.profile.stamina.name;
    let Some(plan) = plan else {
        return Text::caption("— (il catalogo non ha i costi di questo personaggio)").ink(Ink::Fg3).into_any_element();
    };
    let about = match plan.trust {
        Trust::Exact => "",
        Trust::AtLeast => "almeno ",
        Trust::Rough => "circa ",
    };
    let energy = plan.stamina.map_or("—".into(), |s| format!("{about}{}", format_number_in(s as f64, 0, None, ',')));
    let days = plan.days.map_or("—".into(), |d| format!("{about}{}", format_number_in(d, 1, None, ',')));
    let done = plan.needs.is_empty() && plan.unread.is_empty();
    Stack::new()
        .gap(Spacing::S1)
        .when(done, |s| s.child(Text::caption("Niente: tutto al massimo.").tone(Tone::Ok)))
        .when(!done, |s| s.child(StatRow::new().stat(Stat::new(energy, stamina.clone())).stat(Stat::new(days, "Giorni"))))
        .when(plan.trust == Trust::Rough, |s| s.child(Text::caption("Quanto possiedi non è stato letto: si conta tutto il fabbisogno.").ink(Ink::Fg3)))
        .when_some(plan.unread_note(), |s, note| s.child(Text::caption(note).tone(Tone::Warn)))
        .children(plan.needs.iter().enumerate().map(|(i, n)| {
            let energy = n.stamina.map_or("—".into(), |s| format!("{s} {stamina}"));
            ListRow::new(("need", i), n.name.clone())
                .leading(thumb(("need-icon", i), game.icon(|i| &i.resources, &n.id), &n.name, TileSize::Sm))
                .detail(format!("{} · {energy}", n.place.as_deref().unwrap_or("luogo —")))
                .value(format!("{}{}", if n.owned_known { "" } else { "fino a " }, format_number_in(n.missing as f64, 0, None, ',')))
                .read_only()
        }))
        .into_any_element()
}
