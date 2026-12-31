//! Impostazione di gioco: per quali personaggi si decide se un pezzo libero va tenuto o scartato (`Scope`).
//! Vale solo per le etichette (blocco e scarto): build, squadre e punteggi restano sempre sui personaggi posseduti.

use kosmos::prelude::*;
use ludus_gear::choices::Scope;
use ludus_panel::sheet::Origin;
use ludus_panel::state::Game;

use super::{origin_pill, was_note};
use crate::shell::Shell;

/// Etichetta breve della scelta `Scope`, riusata anche nell'ispettore della bozza.
pub fn scope_label(scope: Scope) -> &'static str {
    match scope {
        Scope::All => "Tutti quelli del gioco",
        Scope::Owned => "Solo i miei",
    }
}

/// Selettore modulare a due scelte affiancate, con conteggio dei personaggi per ciascuna scelta,
/// stato salvato/bozza e gestione delle scelte illeggibili (`Game::book()` in `Err`).
pub fn control(game: &Game, shown: Scope, shell: Entity<Shell>) -> impl IntoElement {
    let saved = game.scope();
    let is_draft = shown != saved;
    let book_err = game.book().err();
    let editable = book_err.is_none();

    let (owned, all) = game.cast();
    let inv_ready = game.data.inventory.ready().is_some();
    let cat_ready = game.data.catalog.ready().is_some();
    let all_count = (inv_ready && cat_ready).then_some(all);
    let owned_count = inv_ready.then_some(owned);

    let all_detail = match all_count {
        None => "personaggi non ancora letti".to_owned(),
        Some(0) => "nessun personaggio nel catalogo".to_owned(),
        Some(tot) if tot > owned => {
            let missing = tot - owned;
            if missing == 1 {
                "personaggi · 1 non ancora tuo".to_owned()
            } else {
                format!("personaggi · {missing} non ancora tuoi")
            }
        }
        Some(_) => "personaggi · li possiedi già tutti".to_owned(),
    };

    let owned_detail = match (owned_count, all_count) {
        (None, _) => "personaggi non ancora letti".to_owned(),
        (Some(own), Some(tot)) if tot > 0 => {
            let pct = ((own as f64 / tot as f64) * 100.0).round();
            format!("posseduti su {tot} · {pct:.0}% del gioco")
        }
        (Some(_), _) => "personaggi posseduti".to_owned(),
    };

    let all_coverage = all_count.filter(|&n| n > 0).map(|_| 1.0_f32);
    let owned_coverage = match (owned_count, all_count) {
        (Some(own), Some(tot)) if tot > 0 => Some((own as f32 / tot as f32).clamp(0.0, 1.0)),
        _ => None,
    };

    let reset_shell = shell.clone();
    let header_status = Row::new()
        .gap(Spacing::S1)
        .items(Items::Center)
        .when(!editable, |r| {
            r.child(Pill::new("Non leggibili").tone(Tone::Err).icon(IconName::TriangleAlert))
        })
        .when(editable && is_draft, |r| {
            r.child(was_note(scope_label(saved).to_owned()))
                .child(Pill::new("In bozza").tone(Tone::Accent).icon(IconName::Sparkles))
        })
        .when(editable && !is_draft && saved == Scope::Owned, |r| {
            r.child(origin_pill(Origin::Yours)).child(
                IconButton::new("scope-reset", IconName::RotateCcw, "Riporta a tutti quelli del gioco").on_click(
                    move |_, _, cx| {
                        reset_shell.update(cx, |s, cx| s.edit(|p| p.set_scope(Scope::All), cx));
                    },
                ),
            )
        })
        .when(editable && !is_draft && saved == Scope::All, |r| {
            r.child(Pill::new("Di partenza").tone(Tone::Neutral).icon(IconName::ShieldCheck))
        });

    let deck = Grid::new("ov-scope-grid")
        .cell(
            Col::new(choice_card(
                ChoiceSpec {
                    id: "scope-opt-all",
                    bar_id: "scope-bar-all",
                    target: Scope::All,
                    icon: IconName::Users,
                    count: all_count,
                    count_detail: all_detail,
                    rationale: "Di partenza: un pezzo riciclato non torna, e un personaggio può arrivare domani.",
                    coverage: all_coverage,
                    selected: shown == Scope::All,
                    is_saved: saved == Scope::All,
                    is_draft,
                    editable,
                },
                shell.clone(),
            ))
            .span(12)
            .sm(6),
        )
        .cell(
            Col::new(choice_card(
                ChoiceSpec {
                    id: "scope-opt-owned",
                    bar_id: "scope-bar-owned",
                    target: Scope::Owned,
                    icon: IconName::UserCheck,
                    count: owned_count,
                    count_detail: owned_detail,
                    rationale: "Ignora chi non possiedi: si scarta di più, tenendo pezzi solo per i tuoi.",
                    coverage: owned_coverage,
                    selected: shown == Scope::Owned,
                    is_saved: saved == Scope::Owned,
                    is_draft,
                    editable,
                },
                shell,
            ))
            .span(12)
            .sm(6),
        );

    Stack::new()
        .gap(Spacing::S2)
        .child(
            Row::new()
                .gap(Spacing::S3)
                .items(Items::Center)
                .child(
                    Stack::new()
                        .grow()
                        .no_min_w()
                        .gap(Spacing::S0_5)
                        .child(SectionLabel::new("Per quali personaggi si giudicano i pezzi"))
                        .child(
                            Text::caption(
                                "Vale per tutto il gioco, solo per le etichette (blocco e scarto): build, squadre e punteggi restano sui personaggi posseduti.",
                            )
                            .ink(Ink::Fg2),
                        ),
                )
                .child(Frame::new().fixed().child(header_status)),
        )
        .when_some(book_err, |s, error| {
            s.child(Callout::error(error).title("Impossibile cambiare la scelta"))
        })
        .child(deck)
}

struct ChoiceSpec {
    id: &'static str,
    bar_id: &'static str,
    target: Scope,
    icon: IconName,
    count: Option<usize>,
    count_detail: String,
    rationale: &'static str,
    coverage: Option<f32>,
    selected: bool,
    is_saved: bool,
    is_draft: bool,
    editable: bool,
}

fn choice_card(spec: ChoiceSpec, shell: Entity<Shell>) -> AnyElement {
    let active_visual = spec.selected && spec.editable;
    let tone = if active_visual { Tone::Accent } else { Tone::Neutral };

    let status_pill = if !spec.editable {
        Pill::new("Non modificabile").tone(Tone::Neutral)
    } else if spec.selected && spec.is_draft {
        Pill::new("In bozza").tone(Tone::Accent).icon(IconName::Sparkles)
    } else if spec.selected {
        Pill::new("In uso").tone(Tone::Ok).icon(IconName::Check)
    } else if spec.is_saved {
        Pill::new("Salvata").tone(Tone::Neutral)
    } else if spec.target == Scope::All {
        Pill::new("Di partenza").tone(Tone::Neutral)
    } else {
        Pill::new("Più stretto").tone(Tone::Neutral)
    };

    let count_el = match spec.count {
        Some(n) => Text::h2(format_number_in(n as f64, 0, None, ',')).tone(tone),
        None => Text::h2("—").ink(Ink::Fg3),
    };

    let body = Stack::new()
        .gap(Spacing::S2)
        .child(
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .child(IconTile::new(spec.icon).tone(tone).size(TileSize::Sm))
                .child(
                    Frame::new()
                        .grow()
                        .no_min_w()
                        .child(Text::h3(scope_label(spec.target)).ink(if active_visual { Ink::Fg } else { Ink::Fg2 }).lines(1)),
                )
                .child(Frame::new().fixed().child(status_pill)),
        )
        .child(
            Row::new()
                .gap(Spacing::S2)
                .items(Items::End)
                .child(count_el)
                .child(Frame::new().grow().no_min_w().child(Text::caption(spec.count_detail).ink(Ink::Fg2))),
        )
        .child(ProgressBar::new(spec.coverage).tone(tone).id(spec.bar_id))
        .child(Text::caption(spec.rationale).ink(Ink::Fg2));

    let target = spec.target;
    if spec.editable && !spec.selected {
        Card::new()
            .id(spec.id)
            .level(Level::Raised)
            .elevation(Elevation::Flat)
            .fill()
            .on_click(move |_, _, cx| {
                shell.update(cx, |s, cx| s.edit(|p| p.set_scope(target), cx));
            })
            .child(body)
            .into_any_element()
    } else {
        Card::new()
            .id(spec.id)
            .level(Level::Raised)
            .elevation(if active_visual { Elevation::AccentGlow } else { Elevation::Flat })
            .fill()
            .child(body)
            .into_any_element()
    }
}
