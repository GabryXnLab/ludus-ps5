//! Colonna destra: anteprima viva della bozza (fissa in cima), build proposta e pezzi indossati.

use kosmos::prelude::*;
use ludus_gear::choices::Scope;
use ludus_panel::build::BuildView;
use ludus_panel::quality::RankRow;
use ludus_panel::sheet::{BuildChange, EffectView, Preview};
use ludus_panel::state::{Game, PieceRow, RoleDetail, points};

use super::scope::scope_label;
use crate::shell::Shell;
use crate::studio::Studio;
use crate::views::{
    luck_meaning_popover, luck_pill_with_why, quality_pill, shown_game, tagged, thumb,
};

pub fn view(studio: &Studio, cx: &mut Context<Studio>) -> AnyElement {
    let shell_ent = studio.shell.clone();
    let this = cx.entity();
    let shell = studio.shell.read(cx);

    let Some(game) = &shell.panel.game else {
        return Inset::new().into_any_element();
    };

    let preview = shell.panel.preview();
    let can_save = shell.panel.can_save();
    let Some(detail) = &shell.panel.detail else {
        if preview == Preview::Nothing {
            return Inset::new().into_any_element();
        }
        let saved_scope = game.scope();
        let draft_scope = shell.panel.choices().scope;
        return Scroll::new("studio-inspector-overview-scroll")
            .fill()
            .gap(Spacing::S3)
            .child(Frame::new().fixed().child(preview_card(game, &preview, "", can_save, shell_ent)))
            .when(draft_scope != saved_scope, |s| {
                s.child(Frame::new().fixed().child(scope_draft_card(game, saved_scope, draft_scope)))
            })
            .into_any_element();
    };

    let build = shell.panel.build();
    let worn = shell.panel.worn();
    let drafted = matches!(preview, Preview::Ready(_));
    let current_role = detail.row.id.as_str();
    let active_game = shown_game(&shell.panel).unwrap_or(game);
    let weakest = active_game.quality.weakest_of(current_role);

    // L'anteprima della bozza resta fissa in alto sopra lo scroll così non viene mai schiacciata né persa di vista.
    Stack::new()
        .fill()
        .gap(Spacing::S3)
        .when(preview != Preview::Nothing, |s| {
            s.child(Frame::new().fixed().child(preview_card(game, &preview, current_role, can_save, shell_ent.clone())))
        })
        .child(
            Scroll::new(SharedString::from(format!("studio-inspector-scroll-{}", detail.row.id)))
                .grow()
                .no_min_h()
                .gap(Spacing::S3)
                .child(Frame::new().fixed().child(build_card(game, build.as_ref(), drafted)))
                .child(Frame::new().fixed().child(worn_card(
                    studio,
                    game,
                    active_game,
                    &shell.panel,
                    detail,
                    &worn,
                    weakest,
                    shell_ent,
                    this,
                ))),
        )
        .into_any_element()
}

/// Scheda di anteprima della bozza: calcolo in corso o effetto completo con nota e azioni Salva / Scarta.
pub(in crate::views) fn preview_card(game: &Game, preview: &Preview, current_role: &str, can_save: bool, shell: Entity<Shell>) -> impl IntoElement {
    let save_shell = shell.clone();
    let discard_shell = shell.clone();

    let body: AnyElement = match preview {
        Preview::Nothing => Inset::new().into_any_element(),
        Preview::Computing => Row::new()
            .gap(Spacing::S2)
            .items(Items::Center)
            .child(Spinner::new("preview-spin"))
            .child(Text::body("Calcolo l'effetto delle scelte…").ink(Ink::Fg2))
            .into_any_element(),
        Preview::Ready(effect) => effect_body(game, effect, current_role, shell),
    };

    let computing = matches!(preview, Preview::Computing);
    let actions = Row::new()
        .gap(Spacing::S2)
        .items(Items::Center)
        .child(
            Button::new("studio-save", "Salva scelte")
                .primary()
                .icon(IconName::Check)
                .loading(computing)
                .disabled(!can_save)
                .on_click(move |_, _, cx| save_shell.update(cx, |s, cx| s.save_choices(cx))),
        )
        .child(
            Button::new("studio-discard", "Scarta")
                .ghost()
                .on_click(move |_, _, cx| discard_shell.update(cx, |s, cx| s.edit(|p| p.discard(), cx))),
        );

    Card::new().aura(CardAura::Accent).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .justify(Justify::Between)
                    .child(SectionLabel::new("Anteprima bozza"))
                    .child(Pill::new(if computing { "Calcolo…" } else { "Pronta" }).tone(if computing { Tone::Warn } else { Tone::Accent })),
            )
            .child(body)
            .child(actions),
    )
}

fn effect_body(game: &Game, effect: &EffectView, current_role: &str, shell: Entity<Shell>) -> AnyElement {
    let counts = Cluster::new()
        .gap(Spacing::S1)
        .child(
            Pill::new(format!("{} da bloccare", effect.lock))
                .tone(if effect.lock > 0 { Tone::Ok } else { Tone::Neutral })
                .icon(IconName::Lock)
                .mono(true),
        )
        .child(
            Pill::new(format!("{} da scartare", effect.discard))
                .tone(if effect.discard > 0 { Tone::Warn } else { Tone::Neutral })
                .icon(IconName::Trash)
                .mono(true),
        )
        .child(
            Pill::new(format!("{} senza verdetto", effect.leave))
                .tone(if effect.leave > 0 { Tone::Unknown } else { Tone::Neutral })
                .icon(IconName::CircleDashed)
                .mono(true),
        );

    let builds_el: AnyElement = if effect.builds.is_empty() {
        Text::caption("Nessuna build proposta cambia con questa bozza.").ink(Ink::Fg3).into_any_element()
    } else {
        let rows = effect
            .builds
            .iter()
            .enumerate()
            .map(|(i, b)| build_change_row(game, i, b, current_role, shell.clone()));
        let list: AnyElement = if effect.builds.len() > 3 {
            Scroll::new("ef-builds-scroll").max_h(Extent::Units(46)).gap(Spacing::S1).children(rows).into_any_element()
        } else {
            Stack::new().gap(Spacing::S1).children(rows).into_any_element()
        };
        Stack::new()
            .gap(Spacing::S1)
            .child(SectionLabel::new(format!("Build che cambiano ({})", effect.builds.len())))
            .child(list)
            .into_any_element()
    };

    Stack::new()
        .gap(Spacing::S2)
        .child(
            Stack::new()
                .gap(Spacing::S1)
                .child(Text::caption("Pezzi che passano a:").ink(Ink::Fg3))
                .child(counts),
        )
        .when_some(effect.note.as_ref(), |s, note| {
            s.child(Callout::warning(note.clone()).title("Etichette non lette"))
        })
        .child(builds_el)
        .into_any_element()
}

/// Riepilogo contestuale nella colonna destra quando la bozza cambia `Scope` senza personaggio aperto.
fn scope_draft_card(game: &Game, saved: Scope, draft: Scope) -> impl IntoElement {
    let (owned, all) = game.cast();
    let inv_ready = game.data.inventory.ready().is_some();
    let cat_ready = game.data.catalog.ready().is_some();
    let count_of = |s: Scope| match s {
        Scope::All => (inv_ready && cat_ready).then_some(all),
        Scope::Owned => inv_ready.then_some(owned),
    };
    let count_note = match (count_of(saved), count_of(draft)) {
        (Some(before), Some(after)) => format!("Contano {after} personaggi invece di {before}."),
        _ => "Cambia il gruppo di personaggi su cui si calcolano le etichette.".to_owned(),
    };

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(SectionHeader::new("Regola etichette in bozza").eyebrow("Tutto il gioco"))
            .child(
                Cluster::new()
                    .gap(Spacing::S1)
                    .child(Pill::new(scope_label(saved)).tone(Tone::Neutral))
                    .child(icon(IconName::ArrowRight))
                    .child(Pill::new(scope_label(draft)).tone(Tone::Accent)),
            )
            .child(Text::caption(count_note).ink(Ink::Fg2))
            .child(
                Text::caption(
                    "Cambiano solo le etichette (blocco e scarto) sui pezzi liberi: build, squadre e punteggi restano sui personaggi posseduti.",
                )
                .ink(Ink::Fg3),
            ),
    )
}

fn build_change_row(game: &Game, idx: usize, b: &BuildChange, current_role: &str, shell: Entity<Shell>) -> impl IntoElement {
    let other = b.role != current_role;
    let delta_tone = match (b.before, b.after) {
        (Some(before), Some(after)) if after > before + 0.05 => Tone::Ok,
        (Some(before), Some(after)) if after + 0.05 < before => Tone::Err,
        _ => Tone::Neutral,
    };

    let mut pieces_note = match b.pieces {
        0 => "stessi pezzi".to_owned(),
        1 => "1 pezzo diverso".to_owned(),
        n => format!("{n} pezzi diversi"),
    };
    if b.arm {
        pieces_note.push_str(" · arma");
    }
    let detail = if b.mode.is_empty() {
        pieces_note
    } else {
        format!("{} · {pieces_note}", b.mode)
    };

    let trailing = Row::new()
        .gap(Spacing::S1)
        .items(Items::Center)
        .child(Pill::new(b.scores()).tone(delta_tone).mono(true));

    if other {
        let role_id = b.role.clone();
        ListRow::new(SharedString::from(format!("ef-b-{idx}-{}", b.role)), b.name.clone())
            .leading(thumb(SharedString::from(format!("ef-av-{idx}-{}", b.role)), game.icon(|ic| &ic.roles, &b.role), &b.name, TileSize::Sm))
            .detail(detail)
            .trailing(trailing)
            .chevron(true)
            .on_click(move |_, _, cx| {
                shell.update(cx, |s, cx| {
                    s.panel.select(Some(&role_id));
                    cx.notify();
                });
            })
    } else {
        ListRow::new(SharedString::from(format!("ef-b-{idx}-{}", b.role)), b.name.clone())
            .leading(thumb(SharedString::from(format!("ef-av-{idx}-{}", b.role)), game.icon(|ic| &ic.roles, &b.role), &b.name, TileSize::Sm))
            .detail(detail)
            .trailing(trailing)
            .read_only()
    }
}

/// Scheda Build proposta: punteggio oggi vs proposta e pezzi consigliati.
fn build_card(game: &Game, build: Option<&BuildView>, drafted: bool) -> impl IntoElement {
    let body: AnyElement = match build {
        None => Text::caption("Nessuna build proposta per questo personaggio (serve una guida e un profilo completo).")
            .ink(Ink::Fg3)
            .into_any_element(),
        Some(b) => {
            let delta = b.then - b.now;
            let delta_pill = if delta.abs() >= 0.5 {
                let sign = if delta > 0.0 { "+" } else { "" };
                let tone = if delta > 0.0 { Tone::Ok } else { Tone::Err };
                Some(Pill::new(format!("{sign}{delta:.0}")).tone(tone).mono(true))
            } else {
                None
            };

            Stack::new()
                .gap(Spacing::S2)
                .child(
                    Row::new()
                        .gap(Spacing::S3)
                        .items(Items::Center)
                        .justify(Justify::Between)
                        .child(
                            StatRow::new()
                                .stat(Stat::new(points(Some(b.now)), "Oggi"))
                                .stat(Stat::new(points(Some(b.then)), "Proposta")),
                        )
                        .when_some(delta_pill, |r, p| r.child(p)),
                )
                .child(Text::caption(b.summary()).ink(Ink::Fg2))
                .when_some(b.lead.as_ref(), |s, gap| {
                    let title = if gap.unsure { "Pezzo principale incerto" } else { "Pezzo principale mancante" };
                    s.child(Callout::warning(gap.text()).title(title))
                })
                .children(b.changes.iter().enumerate().map(|(i, p)| compact_piece(game, "prop", i, p, None, None)))
                .into_any_element()
        }
    };

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(SectionHeader::new("Build proposta").eyebrow(if drafted { "Dopo aver salvato la bozza" } else { "Coi pezzi liberi che hai" }))
            .child(body),
    )
}

/// Equipaggiamento attualmente indossato (arma + pezzi dal peggiore), collassabile per non appesantire l'ispettore.
#[allow(clippy::too_many_arguments)]
fn worn_card(
    studio: &Studio,
    game: &Game,
    active_game: &Game,
    panel: &ludus_panel::Panel,
    detail: &RoleDetail,
    pieces: &[PieceRow],
    weakest: Option<&RankRow>,
    shell_ent: Entity<Shell>,
    this: Entity<Studio>,
) -> impl IntoElement {
    let open = studio.worn_open;
    let count = pieces.len();
    let junk_count = pieces.iter().filter(|p| p.junk).count();
    let toggle_label = if open {
        "Nascondi".to_owned()
    } else {
        format!("Mostra {count}")
    };
    let toggle = Button::new("worn-toggle", toggle_label)
        .ghost()
        .size(ButtonSize::Sm)
        .icon(if open { IconName::ChevronUp } else { IconName::ChevronDown })
        .on_click(move |_, _, cx| {
            this.update(cx, |s, cx| {
                s.worn_open = !s.worn_open;
                cx.notify();
            });
        });

    let header_actions = Row::new()
        .gap(Spacing::S1)
        .items(Items::Center)
        .child(luck_meaning_popover(
            SharedString::from(format!("insp-lk-info-{}", detail.row.id)),
            &active_game.quality.sources,
        ))
        .child(toggle);

    let junk_banner = (junk_count > 0).then(|| {
        let text = if junk_count == 1 {
            "Indossa 1 pezzo di una rarità che va sempre scartata.".to_owned()
        } else {
            format!("Indossa {junk_count} pezzi di una rarità che va sempre scartata.")
        };
        Callout::error(text).title("Rarità da scartare")
    });

    let list = Stack::new()
        .gap(Spacing::S2)
        .pad_top(Spacing::S2)
        .when(pieces.is_empty(), |s| s.child(Text::caption("Nessun pezzo letto.").ink(Ink::Fg3)))
        .children(pieces.iter().enumerate().map(|(i, p)| {
            let weak_match = weakest.filter(|w| w.id == p.id);
            let search = weak_match.map(|w| (w.role.clone(), shell_ent.clone()));
            compact_piece(game, "worn", i, p, weak_match, search)
        }));

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(SectionHeader::new("Pezzi indossati").eyebrow("Qualità e fortuna · dal peggiore").action(header_actions))
            .when(active_game.quality.sources.is_empty(), |s| {
                s.child(Text::caption("Questo gioco non ha probabilità per le secondarie: la fortuna non si stima.").ink(Ink::Fg3))
            })
            .when_some(junk_banner, |s, banner| s.child(banner))
            .when_some(detail.weapon.as_ref(), |s, (id, name)| {
                s.child(
                    ListRow::new("insp-weapon", name.clone())
                        .leading(thumb("insp-wp-ic", game.icon(|ic| &ic.weapons, id), name, TileSize::Sm))
                        .detail("Arma impugnata")
                        .read_only(),
                )
            })
            .child(Collapsible::new("insp-worn-box", open).content(list)),
    )
}

fn compact_piece(
    game: &Game,
    prefix: &'static str,
    idx: usize,
    p: &PieceRow,
    weak: Option<&RankRow>,
    search: Option<(String, Entity<Shell>)>,
) -> impl IntoElement {
    let key = |what: &str| SharedString::from(format!("{prefix}-{what}-{idx}-{}", p.id));
    let level = p.max_level.map_or("—".to_owned(), |max| max.to_string());
    let subs: Vec<String> = p
        .subs
        .iter()
        .map(|(name, v, percent)| format!("{name} {}", format_number_in(*v, usize::from(*percent), percent.then_some("%"), ',')))
        .collect();
    let check = |label: &str, ok: Option<bool>| {
        let (tone, icon) = match ok {
            None => (Tone::Unknown, None),
            Some(true) => (Tone::Ok, Some(IconName::Check)),
            Some(false) => (Tone::Warn, Some(IconName::Close)),
        };
        Pill::new(label.to_owned()).tone(tone).when_some(icon, |pill, i| pill.icon(i))
    };

    Card::new().level(Level::Raised).child(
        Stack::new()
            .gap(Spacing::S1)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(thumb(key("gear"), game.icon(|ic| &ic.gear, &p.name), &p.name, TileSize::Sm))
                    .child(
                        Stack::new()
                            .grow()
                            .no_min_w()
                            .gap(Spacing::S0)
                            .child(Text::body(p.name.clone()).weight(Weight::Medium).lines(1))
                            .child(Text::caption(format!("{} · liv. {}/{level}", p.slot, p.level)).ink(Ink::Fg3).lines(1)),
                    ),
            )
            .child(
                Row::new()
                    .gap(Spacing::S1_5)
                    .items(Items::Center)
                    .child(quality_pill(p.score))
                    .child(luck_pill_with_why(key("luck"), p.luck))
                    .child(Spacer::new())
                    .when_some(search, |r, (who, sh)| {
                        r.child(
                            Button::new(key("srch"), "Migliora")
                                .size(ButtonSize::Sm)
                                .icon(IconName::Sparkles)
                                .on_click(move |_, _, cx| {
                                    sh.update(cx, |s, cx| s.improve_role(&who, cx));
                                }),
                        )
                    }),
            )
            .child(
                Cluster::new()
                    .gap(Spacing::S1)
                    .when(weak.is_some(), |c| {
                        c.child(Pill::new("1° da sostituire").tone(Tone::Warn).icon(IconName::Target))
                    })
                    .when(weak.is_some_and(|w| w.stopgap), |c| {
                        c.child(Pill::new("Ripiego").tone(Tone::Err).icon(IconName::TriangleAlert))
                    })
                    .when(p.junk, |c| {
                        c.child(Pill::new("Rarità da scartare").tone(Tone::Err).icon(IconName::TriangleAlert))
                    })
                    .child(tagged(key("main"), game.icon(|ic| &ic.stats, &p.main_id), &p.main, check(&p.main, p.main_ok)))
                    .child(tagged(key("set"), game.icon(|ic| &ic.sets, &p.set), &p.set, check(&p.set, p.set_ok))),
            )
            .child(Text::caption(if subs.is_empty() { "secondarie —".to_owned() } else { subs.join(" · ") }).ink(Ink::Fg2))
            .when(p.luck.points.is_none(), |s| {
                s.when_some(p.luck.why, |s, why| {
                    s.child(Text::caption(format!("Fortuna — · {why}")).ink(Ink::Fg3))
                })
            }),
    )
}
