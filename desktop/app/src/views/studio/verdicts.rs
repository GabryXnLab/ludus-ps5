//! Panoramica del gioco: etichette sui pezzi liberi (`Game::verdicts`) e avviso per chi indossa pezzi da scartare sempre.

use kosmos::prelude::*;
use ludus_gear::choices::Scope;
use ludus_panel::state::Game;
use ludus_panel::verdicts::Verdicts;

use super::scope;
use crate::shell::Shell;
use crate::views::thumb;

/// Avviso per i personaggi che indossano pezzi di una rarità da scartare sempre (`Verdicts::junk`).
/// Restituisce `None` quando nessuno ne indossa.
pub fn junk_alert(game: &Game, verdicts: &Verdicts, shell: Entity<Shell>) -> Option<AnyElement> {
    if verdicts.junk.is_empty() {
        return None;
    }
    let total_pieces: usize = verdicts.junk.iter().map(|j| j.2).sum();
    let roles_count = verdicts.junk.len();
    let summary = match (roles_count, total_pieces) {
        (1, 1) => "Un personaggio indossa un pezzo di una rarità che va sempre scartata.".to_owned(),
        (1, n) => format!("Un personaggio indossa {n} pezzi di una rarità che va sempre scartata."),
        (r, n) => format!("{r} personaggi indossano in tutto {n} pezzi di una rarità che va sempre scartata."),
    };

    let chips = Cluster::new().gap(Spacing::S2).children(verdicts.junk.iter().enumerate().map(|(i, (id, name, count))| {
        let role_id = id.clone();
        let sh = shell.clone();
        let count_text = if *count == 1 { "1 pezzo".to_owned() } else { format!("{count} pezzi") };
        Row::new()
            .gap(Spacing::S1)
            .items(Items::Center)
            .child(thumb(
                SharedString::from(format!("ov-jk-av-{i}-{id}")),
                game.icon(|ic| &ic.roles, id),
                name,
                TileSize::Xs,
            ))
            .child(
                Pill::new(format!("{name} · {count_text}"))
                    .id(SharedString::from(format!("ov-jk-pill-{i}-{id}")))
                    .tone(Tone::Err)
                    .on_click(move |_, _, cx| {
                        sh.update(cx, |s, cx| {
                            s.panel.select(Some(&role_id));
                            s.studio_tab = 0;
                            cx.notify();
                        });
                    }),
            )
    }));

    Some(
        Callout::error(summary)
            .title("Pezzi da scartare sempre indossati")
            .child(Inset::new().pad_top(Spacing::S2).child(chips))
            .into_any_element(),
    )
}

/// Plancia delle etichette sui pezzi liberi dell'intero gioco (`Game::verdicts`) con la scelta dei personaggi
/// su cui si giudica (`scope::control`). Sempre visibile così la scelta resta raggiungibile anche senza inventario.
pub fn labels_board(
    game: &Game,
    shown_scope: Scope,
    draft_verdicts: Option<&Verdicts>,
    shell: Entity<Shell>,
) -> AnyElement {
    let verdicts = &game.verdicts;
    let total = verdicts.total();
    let total_label = format_number_in(total as f64, 0, None, ',');
    let saved_scope = game.scope();

    let eyebrow = if total == 0 {
        "Nessun pezzo libero nell'inventario · regola per blocco e scarto".to_owned()
    } else if shown_scope != saved_scope {
        format!("{total_label} pezzi liberi · conti salvati (anteprima della bozza a destra)")
    } else {
        format!("{total_label} pezzi liberi giudicati con le scelte salvate")
    };

    let counts_body: AnyElement = if total == 0 {
        Text::caption("Nessun pezzo libero da giudicare nell'inventario: i conti appariranno dopo la lettura.")
            .ink(Ink::Fg3)
            .into_any_element()
    } else {
        let leave_total: usize = verdicts.leave.iter().map(|l| l.1).sum();
        let draft_leave: Option<usize> = draft_verdicts.map(|v| v.leave.iter().map(|l| l.1).sum());
        let total_f = total as f32;

        let tiles = Grid::new("ov-verdicts-grid")
            .cell(
                Col::new(bucket_tile(
                    "v-keep",
                    "Già bloccati a ragione",
                    verdicts.keep,
                    draft_verdicts.map(|v| v.keep),
                    total_f,
                    IconName::ShieldCheck,
                    Tone::Ok,
                ))
                .span(12)
                .sm(6)
                .lg(3),
            )
            .cell(
                Col::new(bucket_tile(
                    "v-lock",
                    "Da bloccare",
                    verdicts.lock,
                    draft_verdicts.map(|v| v.lock),
                    total_f,
                    IconName::Lock,
                    if verdicts.lock > 0 { Tone::Accent } else { Tone::Neutral },
                ))
                .span(12)
                .sm(6)
                .lg(3),
            )
            .cell(
                Col::new(bucket_tile(
                    "v-discard",
                    "Da scartare",
                    verdicts.discard,
                    draft_verdicts.map(|v| v.discard),
                    total_f,
                    IconName::Trash,
                    if verdicts.discard > 0 { Tone::Warn } else { Tone::Neutral },
                ))
                .span(12)
                .sm(6)
                .lg(3),
            )
            .cell(
                Col::new(bucket_tile(
                    "v-leave",
                    "Senza verdetto",
                    leave_total,
                    draft_leave,
                    total_f,
                    IconName::CircleDashed,
                    if leave_total > 0 { Tone::Unknown } else { Tone::Neutral },
                ))
                .span(12)
                .sm(6)
                .lg(3),
            );

        let reasons_block = (!verdicts.leave.is_empty()).then(|| {
            let rows = verdicts.leave.iter().enumerate().map(|(i, (why, count))| {
                let share_text = format_share(*count, total);
                let count_str = format_number_in(*count as f64, 0, None, ',');
                Card::new()
                    .level(Level::Raised)
                    .child(
                        Row::new()
                            .gap(Spacing::S3)
                            .items(Items::Center)
                            .child(Frame::new().grow().no_min_w().child(Text::body(why.clone()).ink(Ink::Fg2)))
                            .child(
                                Frame::new().fixed().child(
                                    Row::new()
                                        .gap(Spacing::S2)
                                        .items(Items::Center)
                                        .child(Text::caption(share_text).ink(Ink::Fg3))
                                        .child(Pill::new(count_str).tone(Tone::Unknown).mono(true)),
                                ),
                            ),
                    )
                    .id(SharedString::from(format!("v-why-{i}")))
            });

            Stack::new()
                .gap(Spacing::S2)
                .child(SectionLabel::new(format!("Perché restano senza verdetto ({leave_total})")))
                .children(rows)
        });

        Stack::new()
            .gap(Spacing::S3)
            .child(tiles)
            .when_some(reasons_block, |s, block| s.child(block))
            .into_any_element()
    };

    Card::new()
        .level(Level::Surface)
        .child(
            Stack::new()
                .gap(Spacing::S4)
                .child(SectionHeader::new("Etichette sui pezzi liberi").eyebrow(eyebrow))
                .child(scope::control(game, shown_scope, shell))
                .child(counts_body),
        )
        .into_any_element()
}

fn bucket_tile(
    id: &'static str,
    label: &'static str,
    count: usize,
    after: Option<usize>,
    total: f32,
    icon: IconName,
    tone: Tone,
) -> impl IntoElement {
    let share = (count as f32 / total).clamp(0.0, 1.0);
    let share_text = format_share(count, total as usize);
    let count_str = format_number_in(count as f64, 0, None, ',');
    let next_pill = after.filter(|&n| n != count).map(|next| {
        let next_str = format_number_in(next as f64, 0, None, ',');
        Pill::new(format!("→ {next_str}")).tone(Tone::Accent).mono(true)
    });

    Card::new().level(Level::Raised).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(IconTile::new(icon).tone(tone).size(TileSize::Xs))
                    .child(Frame::new().grow().no_min_w().child(Text::caption(label).ink(Ink::Fg2).lines(1))),
            )
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::End)
                    .justify(Justify::Between)
                    .child(
                        Row::new()
                            .gap(Spacing::S1)
                            .items(Items::Center)
                            .child(Text::h2(count_str).tone(if count > 0 { tone } else { Tone::Neutral }))
                            .when_some(next_pill, |r, pill| r.child(pill)),
                    )
                    .child(Text::numeric(share_text).ink(Ink::Fg3)),
            )
            .child(ProgressBar::new(Some(share)).tone(tone).id(id)),
    )
}

fn format_share(count: usize, total: usize) -> String {
    if count == 0 || total == 0 {
        return "0%".to_owned();
    }
    let pct = (count as f64 / total as f64) * 100.0;
    if pct < 1.0 {
        "<1%".to_owned()
    } else {
        format!("{pct:.0}%")
    }
}
