//! Vista «Prima» di «Builda e migliora»: previsione, differenza netta tra prova gratuita e spesa vera,
//! cruscotto tetti/risorse (riusando i cursori di `views/limits.rs`), pezzi da provare e pezzi degli altri.

use kosmos::prelude::*;
use ludus_gear::limits::NO_LIMIT;
use ludus_panel::improve::{Blocked, Offer, Purse, TakeRow, TryRow};
use ludus_panel::limits::{Cap, first_cap, set_cap};
use ludus_panel::state::{Game, RoleDetail, points};

use super::confirm;
use super::{delta_pill, fmt_cost_inline, fmt_dec, fmt_int};
use crate::shell::Shell;
use crate::views::{limits, score_tone, thumb};

const MAX_OUT_SHOWN: usize = 8;

pub(super) fn view(game: &Game, detail: &RoleDetail, shell: &Shell, shell_ent: Entity<Shell>) -> AnyElement {
    let Some((offer_res, stale)) = shell.panel.offer() else {
        return Card::new()
            .level(Level::Surface)
            .child(
                Row::new()
                    .gap(Spacing::S3)
                    .items(Items::Center)
                    .child(Spinner::new("imp-offer-loading"))
                    .child(
                        Stack::new()
                            .grow()
                            .no_min_w()
                            .gap(Spacing::S0_5)
                            .child(Text::h3("Calcolo la proposta…"))
                            .child(Text::caption("Sto valutando i pezzi liberi, le probabilità e i tuoi tetti.").ink(Ink::Fg2)),
                    ),
            )
            .into_any_element();
    };

    let offer = match offer_res {
        Ok(offer) => offer,
        Err(why) => {
            let back = shell_ent.clone();
            return Card::new()
                .level(Level::Surface)
                .child(
                    ErrorState::new("Impossibile preparare la proposta")
                        .icon(IconName::TriangleAlert)
                        .detail(why)
                        .action(
                            Button::new("imp-err-back", "Torna alla scheda")
                                .ghost()
                                .icon(IconName::ArrowLeft)
                                .on_click(move |_, _, cx| {
                                    back.update(cx, |s, cx| {
                                        s.panel.close_improve();
                                        cx.notify();
                                    });
                                }),
                        ),
                )
                .into_any_element();
        }
    };

    let blocked = shell.panel.blocked();
    let dry_cmd = shell.panel.improve(true);
    let real_cmd = shell.panel.improve(false);

    Stack::new()
        .gap(Spacing::S3)
        .child(forecast_card(&offer, stale))
        .child(launch_lanes(detail, &offer, &blocked, dry_cmd, real_cmd, shell_ent.clone()))
        .child(budget_section(game, &offer, shell_ent.clone()))
        .child(tries_section(game, &offer))
        .child(others_section(game, detail, &offer, shell, shell_ent))
        .into_any_element()
}

/// Plancia previsione: Oggi → Con soli scambi (gratis) → Stima media con potenziamento nei limiti.
fn forecast_card(offer: &Offer, stale: bool) -> impl IntoElement {
    let free_gain = offer.free - offer.now;
    let avg_gain: f64 = offer.tries.iter().take(offer.fit).map(|t| t.gain).sum();
    let expected = (offer.free.max(offer.now) + avg_gain).min(100.0);
    let has_upgrade = offer.fit > 0 || free_gain > 0.05;

    let now_tile = Card::new().level(Level::Raised).elevation(Elevation::Flat).fill().child(
        Stack::new()
            .gap(Spacing::S1_5)
            .child(Text::caption("Oggi").ink(Ink::Fg3))
            .child(
                Row::new()
                    .gap(Spacing::S1)
                    .items(Items::End)
                    .child(Text::h2(format!("{:.0}", offer.now)).tone(score_tone(Some(offer.now))))
                    .child(Text::caption("/100").ink(Ink::Fg3)),
            )
            .child(ProgressBar::new(Some((offer.now / 100.0).clamp(0.0, 1.0) as f32)).tone(score_tone(Some(offer.now))).id("imp-fc-now"))
            .child(Text::caption("Equipaggiamento attuale").ink(Ink::Fg3)),
    );

    let free_tile = Card::new().level(Level::Raised).elevation(Elevation::Flat).fill().child(
        Stack::new()
            .gap(Spacing::S1_5)
            .child(
                Row::new()
                    .gap(Spacing::S1)
                    .items(Items::Center)
                    .justify(Justify::Between)
                    .child(Text::caption("Solo scambi").ink(Ink::Fg3))
                    .child(delta_pill(free_gain)),
            )
            .child(
                Row::new()
                    .gap(Spacing::S1)
                    .items(Items::End)
                    .child(Text::h2(format!("{:.0}", offer.free)).tone(score_tone(Some(offer.free))))
                    .child(Text::caption("/100").ink(Ink::Fg3)),
            )
            .child(ProgressBar::new(Some((offer.free / 100.0).clamp(0.0, 1.0) as f32)).tone(score_tone(Some(offer.free))).id("imp-fc-free"))
            .child(
                Text::caption(if free_gain > 0.05 {
                    "Senza spendere risorse"
                } else {
                    "Nessun miglior pezzo già pronto"
                })
                .ink(Ink::Fg3),
            ),
    );

    let try_tile = Card::new().level(Level::Raised).elevation(Elevation::Flat).fill().child(
        Stack::new()
            .gap(Spacing::S1_5)
            .child(
                Row::new()
                    .gap(Spacing::S1)
                    .items(Items::Center)
                    .justify(Justify::Between)
                    .child(Text::caption("Potenziando").ink(Ink::Fg3))
                    .when(offer.fit > 0, |r| r.child(delta_pill(avg_gain))),
            )
            .child(
                Row::new()
                    .gap(Spacing::S1)
                    .items(Items::End)
                    .child(Text::h2(if offer.fit > 0 { format!("~{:.0}", expected) } else { "—".into() }).tone(if offer.fit > 0 {
                        score_tone(Some(expected))
                    } else {
                        Tone::Unknown
                    }))
                    .when(offer.fit > 0, |r| r.child(Text::caption("/100").ink(Ink::Fg3))),
            )
            .child(
                ProgressBar::new((offer.fit > 0).then(|| (expected / 100.0).clamp(0.0, 1.0) as f32))
                    .tone(if offer.fit > 0 { score_tone(Some(expected)) } else { Tone::Unknown })
                    .id("imp-fc-exp"),
            )
            .child(
                Text::caption(match offer.fit {
                    0 => "Nessun pezzo nei limiti".to_owned(),
                    1 => "Stima media su 1 pezzo · dipende dai tiri".to_owned(),
                    n => format!("Stima media su {n} pezzi · dipende dai tiri"),
                })
                .ink(Ink::Fg3),
            ),
    );

    let grid = Grid::new("imp-forecast-grid")
        .cell(Col::new(now_tile).span(12).md(4))
        .cell(Col::new(free_tile).span(12).md(4))
        .cell(Col::new(try_tile).span(12).md(4));

    let stale_badge = stale.then(|| {
        Row::new()
            .gap(Spacing::S1_5)
            .items(Items::Center)
            .child(Spinner::new("imp-replan-spin"))
            .child(Pill::new("Aggiorno i conti…").tone(Tone::Accent))
    });

    let card = if has_upgrade {
        Card::new().aura(CardAura::Accent)
    } else {
        Card::new().level(Level::Surface)
    };

    card.child(
        Stack::new()
            .gap(Spacing::S2_5)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .justify(Justify::Between)
                    .child(SectionHeader::new("Cosa può succedere").eyebrow("Previsione"))
                    .when_some(stale_badge, |r, badge| r.child(Frame::new().fixed().child(badge))),
            )
            .when(stale, |s| {
                s.child(Text::caption("I numeri sotto restano quelli di prima finché il nuovo calcolo non finisce.").ink(Ink::Fg3))
            })
            .child(grid)
            .when(offer.unread > 0, |s| {
                let text = if offer.unread == 1 {
                    "1 pezzo adatto è stato lasciato fuori perché non letto per intero.".to_owned()
                } else {
                    format!("{} pezzi adatti sono stati lasciati fuori perché non letti per intero.", offer.unread)
                };
                s.child(Callout::info(text))
            }),
    )
}

/// Due corsie ben distinte: provare senza spendere (reversibile/gratis) vs spendere davvero (irreversibile, con conferma).
fn launch_lanes(
    detail: &RoleDetail,
    offer: &Offer,
    blocked: &Blocked,
    dry_cmd: Option<ludus_panel::Command>,
    real_cmd: Option<ludus_panel::Command>,
    shell_ent: Entity<Shell>,
) -> impl IntoElement {
    let dry_shell = shell_ent.clone();
    let dry_btn = Button::new("imp-run-dry", "Avvia prova gratuita").icon(IconName::FlaskConical).disabled(dry_cmd.is_none()).on_click(move |_, _, cx| {
        let Some(cmd) = dry_cmd.clone() else { return };
        dry_shell.update(cx, |s, cx| s.send(cmd, cx));
    });

    let dry_card = Card::new().level(Level::Raised).elevation(Elevation::Flat).fill().child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(IconTile::new(IconName::FlaskConical).tone(Tone::Highlight).size(TileSize::Sm))
                    .child(Frame::new().grow().no_min_w().child(Text::h3("Prova senza spendere")))
                    .child(Pill::new("Gratis").tone(Tone::Ok).icon(IconName::ShieldCheck)),
            )
            .child(
                Text::caption(
                    "Ludus arriva fino alla conferma di ogni potenziamento e torna indietro: controlla che i comandi nel gioco rispondano bene senza consumare nulla.",
                )
                .ink(Ink::Fg2),
            )
            .child(dry_btn)
            .when_some(blocked.dry.clone(), |s, why| {
                s.child(Text::caption(why).ink(Ink::Fg3))
            }),
    );

    let max_spend_summary = {
        let items: Vec<(String, u64)> = offer.purses.iter().filter(|p| p.most > 0 && matches!(p.cap, Cap::Max(_))).map(|p| (p.name.clone(), p.most)).collect();
        let unlimited: Vec<(String, u64)> = offer.purses.iter().filter(|p| p.most > 0 && matches!(p.cap, Cap::Unlimited)).map(|p| (p.name.clone(), p.most)).collect();
        let free = if unlimited.is_empty() { String::new() } else { format!(" Senza limite: {}.", fmt_cost_inline(&unlimited)) };
        let undeclared: Vec<&str> = offer.purses.iter().filter(|p| p.cap == Cap::Undeclared).map(|p| p.name.as_str()).collect();
        let left_out = if undeclared.is_empty() { String::new() } else { format!(" Non dichiarate, non le spende: {}.", undeclared.join(", ")) };
        if items.is_empty() && !free.is_empty() {
            format!("Spesa prevista.{free}{left_out}")
        } else if items.is_empty() {
            format!("Spesa massima: nessuna risorsa (solo scambi).{left_out}")
        } else {
            format!("Spesa massima, mai oltre il tetto: {}.{free}{left_out}", fmt_cost_inline(&items))
        }
    };

    let real_ready = real_cmd.is_some();
    let (role_name, offer_snap) = (detail.row.name.clone(), offer.clone());
    let real_btn = Button::new("imp-run-real", "Parti davvero").primary().icon(IconName::WandSparkles).disabled(!real_ready).on_click(move |_, window, cx| {
        let Some(cmd) = real_cmd.clone() else { return };
        confirm::start_real(role_name.clone(), &offer_snap, cmd, shell_ent.clone(), window, cx);
    });

    let real_card = Card::new()
        .level(Level::Raised)
        .elevation(if real_ready { Elevation::AccentGlow } else { Elevation::Flat })
        .fill()
        .child(
            Stack::new()
                .gap(Spacing::S2)
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .child(IconTile::new(IconName::Flame).tone(Tone::Warn).size(TileSize::Sm))
                        .child(Frame::new().grow().no_min_w().child(Text::h3("Potenzia nel gioco")))
                        .child(Pill::new("Spende risorse").tone(Tone::Warn)),
                )
                .child(
                    Text::caption("Potenzia i pezzi ed equipaggia i migliori. Le risorse spese nel gioco non tornano indietro.")
                        .ink(Ink::Fg2),
                )
                .child(Text::caption(max_spend_summary).weight(Weight::Medium))
                .child(real_btn)
                .when_some(blocked.real.clone(), |s, why| {
                    s.child(Text::caption(why).ink(Ink::Fg3))
                }),
        );

    Grid::new("imp-launch-lanes")
        .cell(Col::new(dry_card).span(12).md(6))
        .cell(Col::new(real_card).span(12).md(6))
}

/// Cruscotto spesa massima e tetti: mostra TUTTE le risorse della proposta — con tetto, senza limite
/// e non dichiarate — riusando badge e cursori di `views/limits.rs`.
fn budget_section(game: &Game, offer: &Offer, shell_ent: Entity<Shell>) -> impl IntoElement {
    let l = &game.limits;
    let broken = game.data.limits.error().is_some();
    let no_limit = !broken && !l.any(&game.data.profile);

    let purse_rows: Vec<AnyElement> = offer
        .purses
        .iter()
        .map(|p| purse_row(game, offer, p, broken, shell_ent.clone()).into_any_element())
        .collect();

    let mut active_levelings: Vec<String> = Vec::new();
    if let Some(n) = l.levelings {
        active_levelings.push(format!("Per ricerca: {}", game.levelings_note(n)));
    }
    if let Some(n) = l.day.as_ref().and_then(|d| d.levelings) {
        active_levelings.push(format!("Ultime 24 ore: {}", game.levelings_note(n)));
    }

    let pieces_ctrl = limits::slider_line(
        None,
        "Pezzi massimi".to_owned(),
        l.max_pieces.to_string(),
        limits::pieces_slider("imp", l.max_pieces, shell_ent.clone()).disabled(broken),
    );
    let chance_ctrl = limits::slider_line(
        None,
        "Probabilità minima".to_owned(),
        format!("{:.0} %", l.min_chance * 100.),
        limits::chance_slider("imp", l.min_chance, shell_ent).disabled(broken),
    );

    let prudence_grid = Grid::new("imp-prudence-grid")
        .cell(Col::new(pieces_ctrl).span(12).md(6))
        .cell(Col::new(chance_ctrl).span(12).md(6));

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(
                Stack::new()
                    .gap(Spacing::S0_5)
                    .child(SectionHeader::new("Quanto può costare al massimo").eyebrow("Budget e limiti"))
                    .child(
                        Text::caption(
                            "Sposta i cursori o cambia lo stato di una risorsa: al rilascio la proposta si ricalcola da sola.",
                        )
                        .ink(Ink::Fg2),
                    ),
            )
            .when(no_limit, |s| {
                s.child(
                    Callout::warning(format!(
                        "L'avvio è bloccato: {NO_LIMIT}. Metti almeno un tetto qui sotto o nei Limiti."
                    ))
                    .title("Nessun limite attivo"),
                )
            })
            .when(!active_levelings.is_empty(), |s| {
                s.child(
                    Card::new().level(Level::Raised).elevation(Elevation::Flat).child(
                        Stack::new()
                            .gap(Spacing::S1)
                            .child(SectionLabel::new("Limiti in livellamenti completi"))
                            .children(active_levelings.into_iter().map(|line| Text::caption(line).ink(Ink::Fg2))),
                    ),
                )
            })
            .when(purse_rows.is_empty(), |s| {
                s.child(Text::caption("Nessuna risorsa richiesta dai pezzi da provare.").ink(Ink::Fg3))
            })
            .children(purse_rows)
            .child(SectionLabel::new("Prudenza"))
            .child(prudence_grid),
    )
}

fn purse_row(game: &Game, offer: &Offer, purse: &Purse, broken: bool, shell_ent: Entity<Shell>) -> impl IntoElement {
    let over_owned = !matches!(purse.cap, Cap::Undeclared) && purse.owned.is_some_and(|o| purse.most > o);
    let owned_text = match purse.owned {
        Some(v) => Text::numeric(format!("hai {}", fmt_int(v))).ink(if over_owned { Ink::Fg } else { Ink::Fg2 }),
        None => Text::caption("posseduto: non letto").ink(Ink::Fg3),
    };

    let header = Row::new()
        .gap(Spacing::S2)
        .items(Items::Center)
        .child(thumb(
            SharedString::from(format!("imp-res-{}", purse.id)),
            game.icon(|i| &i.resources, &purse.id),
            &purse.name,
            TileSize::Sm,
        ))
        .child(Frame::new().grow().no_min_w().child(Text::body(purse.name.clone()).weight(Weight::Medium).lines(1)))
        .when(over_owned, |r| {
            r.child(Pill::new("Oltre il posseduto").tone(Tone::Warn).icon(IconName::TriangleAlert))
        })
        .child(Frame::new().fixed().child(limits::cap_badge(purse.cap)));

    let body: AnyElement = match purse.cap {
        Cap::Max(cap) => {
            let share = (cap > 0).then(|| (purse.most as f32 / cap as f32).clamp(0.0, 1.0));
            let bar_tone = if over_owned {
                Tone::Err
            } else if share.is_some_and(|s| s >= 0.85) {
                Tone::Warn
            } else if purse.most > 0 {
                Tone::Accent
            } else {
                Tone::Neutral
            };
            let slider = limits::cap_slider("imp", &purse.id, &purse.name, cap, purse.top, shell_ent.clone()).disabled(broken);
            let id_unlim = purse.id.clone();
            let sh_unlim = shell_ent;
            Stack::new()
                .gap(Spacing::S2)
                .child(
                    Cluster::new()
                        .gap(Spacing::S3)
                        .child(
                            Row::new()
                                .gap(Spacing::S1)
                                .items(Items::Center)
                                .child(Text::caption("Massimo:").ink(Ink::Fg3))
                                .child(Text::numeric(fmt_int(purse.most)).tone(if purse.most > 0 { Tone::Warn } else { Tone::Neutral })),
                        )
                        .child(
                            Row::new()
                                .gap(Spacing::S1)
                                .items(Items::Center)
                                .child(Text::caption("Tetto:").ink(Ink::Fg3))
                                .child(Text::numeric(fmt_int(cap)).ink(Ink::Fg2)),
                        )
                        .child(owned_text),
                )
                .when(offer.fit > 0 && purse.need > 0, |s| {
                    s.child(
                        Text::caption(need_text(purse, offer.fit)).ink(if purse.covers.is_some_and(|n| n >= offer.fit) {
                            Ink::Fg3
                        } else {
                            Ink::Fg
                        }),
                    )
                })
                .child(ProgressBar::new(share).tone(bar_tone).id(SharedString::from(format!("imp-purse-bar-{}", purse.id))))
                .child(slider)
                .child(
                    Row::new().justify(Justify::End).child(
                        Button::new(SharedString::from(format!("imp-unlim-{}", purse.id)), "Togli tetto (nessun limite)")
                            .ghost()
                            .size(ButtonSize::Sm)
                            .icon(IconName::Infinity)
                            .disabled(broken)
                            .on_click(move |_, _, cx| {
                                let key = id_unlim.clone();
                                sh_unlim.update(cx, |s, cx| s.edit_limits(|l| set_cap(l, &key, None), cx));
                            }),
                    ),
                )
                .into_any_element()
        }
        Cap::Unlimited => {
            let id_cap = purse.id.clone();
            let first = first_cap(purse.top, purse.most);
            let sh_cap = shell_ent;
            Stack::new()
                .gap(Spacing::S2)
                .child(
                    Cluster::new()
                        .gap(Spacing::S3)
                        .child(
                            Row::new()
                                .gap(Spacing::S1)
                                .items(Items::Center)
                                .child(Text::caption("Spesa prevista:").ink(Ink::Fg3))
                                .child(Text::numeric(fmt_int(purse.most)).tone(if purse.most > 0 { Tone::Warn } else { Tone::Neutral })),
                        )
                        .child(owned_text),
                )
                .when(offer.fit > 0 && purse.need > 0, |s| {
                    s.child(Text::caption(unlimited_need_text(purse, offer.fit)).ink(Ink::Fg2))
                })
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .justify(Justify::Between)
                        .child(Frame::new().grow().no_min_w().child(Text::caption("Nessun tetto su questa risorsa (scelta tua).").ink(Ink::Fg3)))
                        .child(
                            Button::new(SharedString::from(format!("imp-add-cap-{}", purse.id)), "Metti un tetto")
                                .ghost()
                                .size(ButtonSize::Sm)
                                .icon(IconName::Gauge)
                                .disabled(broken)
                                .on_click(move |_, _, cx| {
                                    let key = id_cap.clone();
                                    sh_cap.update(cx, |s, cx| s.edit_limits(|l| set_cap(l, &key, Some(first)), cx));
                                }),
                        ),
                )
                .into_any_element()
        }
        Cap::Undeclared => {
            let id_cap = purse.id.clone();
            let id_unlim = purse.id.clone();
            let first = first_cap(purse.top, 0);
            let sh_cap = shell_ent.clone();
            let sh_unlim = shell_ent;
            Stack::new()
                .gap(Spacing::S2)
                .child(
                    Text::caption(
                        "Non dichiarata nei limiti: Ludus non la spende e lascia fuori i pezzi che la richiedono.",
                    )
                    .ink(Ink::Fg2),
                )
                .child(
                    Cluster::new()
                        .gap(Spacing::S2)
                        .child(owned_text)
                        .child(
                            Button::new(SharedString::from(format!("imp-decl-cap-{}", purse.id)), "Metti un tetto")
                                .size(ButtonSize::Sm)
                                .icon(IconName::Gauge)
                                .disabled(broken)
                                .on_click(move |_, _, cx| {
                                    let key = id_cap.clone();
                                    sh_cap.update(cx, |s, cx| s.edit_limits(|l| set_cap(l, &key, Some(first)), cx));
                                }),
                        )
                        .child(
                            Button::new(SharedString::from(format!("imp-decl-unlim-{}", purse.id)), "Nessun limite")
                                .ghost()
                                .size(ButtonSize::Sm)
                                .icon(IconName::Infinity)
                                .disabled(broken)
                                .on_click(move |_, _, cx| {
                                    let key = id_unlim.clone();
                                    sh_unlim.update(cx, |s, cx| s.edit_limits(|l| set_cap(l, &key, None), cx));
                                }),
                        ),
                )
                .into_any_element()
        }
    };

    Card::new().level(Level::Raised).elevation(Elevation::Flat).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(header)
            .child(body)
            .when_some(day_text(purse), |s, text| s.child(Text::caption(text).ink(Ink::Fg2))),
    )
}

/// Il tetto delle 24 ore frena anche qui, e da solo non fa spendere una risorsa non dichiarata.
fn day_text(purse: &Purse) -> Option<String> {
    let max = fmt_int(purse.day.max()?);
    Some(match purse.cap {
        Cap::Undeclared => format!("Il tetto di {max} nelle ultime 24 ore non basta a sbloccarla: va dichiarata anche per la ricerca."),
        _ => format!("Nelle ultime 24 ore al più {max}, contando anche le altre ricerche."),
    })
}

fn unlimited_need_text(purse: &Purse, fit: usize) -> String {
    let who = if fit == 1 { "Per il pezzo nei limiti".to_owned() } else { format!("Per tutti i {fit} pezzi nei limiti") };
    let need = fmt_int(purse.need);
    match purse.worst {
        Some(worst) => format!("{who}: {need} in teoria, {} nel caso peggiore.", fmt_int(worst)),
        None => format!("{who}: {need} in teoria; il caso peggiore in questo gioco non è misurato."),
    }
}

/// Su cosa si decide il tetto: il costo teorico, quello coi materiali interi, e quanti pezzi il tetto copre davvero.
fn need_text(purse: &Purse, fit: usize) -> String {
    let who = if fit == 1 { "Per il pezzo nei limiti".to_owned() } else { format!("Per tutti i {fit} pezzi nei limiti") };
    let need = fmt_int(purse.need);
    match (purse.worst, purse.covers) {
        (Some(worst), Some(covers)) => {
            let covers = match covers {
                n if n >= fit => "il tetto basta".to_owned(),
                0 => "il tetto può fermare a metà il primo".to_owned(),
                1 => "il tetto basta per 1".to_owned(),
                n => format!("il tetto basta per {n}"),
            };
            format!("{who}: {need} in teoria, {} nel caso peggiore. Nel caso peggiore {covers}.", fmt_int(worst))
        }
        _ => format!("{who}: {need} in teoria; il caso peggiore in questo gioco non è misurato."),
    }
}

/// Pezzi da provare: netta separazione fra quelli inclusi nei limiti (`0..fit`) e quelli esclusi (`fit..`).
fn tries_section(game: &Game, offer: &Offer) -> impl IntoElement {
    let total = offer.tries.len();
    let fit = offer.fit.min(total);
    let (included, excluded) = offer.tries.split_at(fit);
    let undeclared = offer.purses.iter().any(|p| p.cap == Cap::Undeclared);

    let summary_pill = Pill::new(format!("{fit} di {total} nei limiti"))
        .tone(if fit > 0 { Tone::Ok } else { Tone::Neutral })
        .mono(true);

    let body: AnyElement = if total == 0 {
        EmptyState::new("Nessun pezzo da provare")
            .icon(IconName::Package)
            .detail("Con la probabilità minima scelta, nessun pezzo libero o incompleto conviene abbastanza. Puoi abbassare la probabilità minima o accendere i pezzi degli altri.")
            .into_any_element()
    } else {
        Stack::new()
            .gap(Spacing::S3)
            .when(included.is_empty(), |s| {
                s.child(Callout::warning(if undeclared {
                    "Ci sono pezzi promettenti, ma nessuno entra nei limiti attuali: dichiara qui sopra le risorse non dichiarate, o alza un cursore."
                } else {
                    "Ci sono pezzi promettenti, ma nessuno entra nei tetti o nel limite di pezzi attuali: alza un cursore qui sopra per includerli."
                }))
            })
            .when(!included.is_empty(), |s| {
                s.child(
                    Stack::new()
                        .gap(Spacing::S2)
                        .children(included.iter().enumerate().map(|(i, t)| try_card(game, i, t))),
                )
            })
            .when(!excluded.is_empty(), |s| {
                let shown = excluded.len().min(MAX_OUT_SHOWN);
                let rest = excluded.len().saturating_sub(shown);
                s.child(
                    Stack::new()
                        .gap(Spacing::S1_5)
                        .child(
                            Row::new()
                                .gap(Spacing::S2)
                                .items(Items::Center)
                                .child(SectionLabel::new("Fuori dai limiti attuali"))
                                .child(Pill::new(format!("{} esclusi", excluded.len())).tone(Tone::Neutral)),
                        )
                        .child(
                            Text::caption(if undeclared {
                                "Restano fermi finché non dichiari le risorse che costano, o non alzi il tetto di spesa o il numero di pezzi massimi."
                            } else {
                                "Restano fermi finché non alzi il tetto di spesa o il numero di pezzi massimi."
                            })
                                .ink(Ink::Fg3),
                        )
                        .children(excluded.iter().take(shown).enumerate().map(|(i, t)| out_row(game, fit + i, t)))
                        .when(rest > 0, |s| {
                            s.child(Text::caption(format!("… e altri {rest} pezzi oltre i limiti.")).ink(Ink::Fg3))
                        }),
                )
            })
            .into_any_element()
    };

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(SectionHeader::new("Pezzi da provare").eyebrow("Ordine per convenienza").action(summary_pill))
            .child(body),
    )
}

fn try_card(game: &Game, index: usize, row: &TryRow) -> impl IntoElement {
    let chance_pct = (row.chance * 100.0).clamp(0.0, 100.0);
    let chance_tone = if chance_pct >= 50.0 {
        Tone::Ok
    } else if chance_pct >= 25.0 {
        Tone::Accent
    } else {
        Tone::Warn
    };

    let role_badge: AnyElement = if row.own {
        Pill::new("Già indossato · da finire").tone(Tone::Highlight).into_any_element()
    } else if let Some((old_name, old_score)) = &row.instead_of {
        Text::caption(format!("Sfida {} ({})", old_name, points(*old_score))).ink(Ink::Fg2).into_any_element()
    } else {
        Pill::new("Posto vuoto").tone(Tone::Ok).into_any_element()
    };

    let cost_line = fmt_cost_inline(&row.cost);

    Card::new().level(Level::Raised).elevation(Elevation::Flat).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(Pill::new(format!("#{}", index + 1)).tone(Tone::Accent).mono(true))
                    .child(thumb(
                        SharedString::from(format!("imp-try-g-{}", row.id)),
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
                            .child(Text::caption(format!("{} · liv. {}/{}", row.slot, row.level, row.max_level)).ink(Ink::Fg3).lines(1)),
                    )
                    .child(delta_pill(row.gain)),
            )
            .child(role_badge)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(Text::caption("Probabilità di migliorare").ink(Ink::Fg3))
                    .child(Frame::new().grow().no_min_w().child(
                        ProgressBar::new(Some((row.chance as f32).clamp(0.0, 1.0)))
                            .tone(chance_tone)
                            .id(SharedString::from(format!("imp-try-ch-{}", row.id))),
                    ))
                    .child(Text::numeric(format!("{chance_pct:.0}%")).tone(chance_tone)),
            )
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .justify(Justify::Between)
                    .child(Text::caption("Costo teorico").ink(Ink::Fg3))
                    .child(Text::caption(cost_line).ink(Ink::Fg2)),
            )
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .justify(Justify::Between)
                    .child(Text::caption("Nel caso peggiore").ink(Ink::Fg3))
                    .child(Text::caption(row.worst.as_deref().map_or("non misurato".to_owned(), fmt_cost_inline)).ink(Ink::Fg2)),
            ),
    )
}

fn out_row(game: &Game, index: usize, row: &TryRow) -> impl IntoElement {
    let chance_pct = (row.chance * 100.0).clamp(0.0, 100.0);
    ListRow::new(SharedString::from(format!("imp-out-{}-{}", index, row.id)), row.name.clone())
        .read_only()
        .leading(thumb(
            SharedString::from(format!("imp-out-g-{}", row.id)),
            game.icon(|i| &i.gear, &row.name),
            &row.name,
            TileSize::Sm,
        ))
        .detail(format!("{} · liv. {}/{} · {}", row.slot, row.level, row.max_level, fmt_cost_inline(&row.cost)))
        .trailing(
            Row::new()
                .gap(Spacing::S1)
                .items(Items::Center)
                .child(Pill::new(format!("{chance_pct:.0}%")).tone(Tone::Neutral).mono(true))
                .child(Pill::new(format!("+{}", fmt_dec(row.gain))).tone(Tone::Neutral).mono(true)),
        )
}

/// Pezzi degli altri personaggi: interruttore `take`, protezione per personaggio (`spare`) senza campi di testo,
/// e anteprima trasparente degli scambi (`offer.takes`).
fn others_section(
    game: &Game,
    detail: &RoleDetail,
    offer: &Offer,
    shell: &Shell,
    shell_ent: Entity<Shell>,
) -> impl IntoElement {
    let others = &shell.panel.others;
    let take_on = others.take;
    let toggle_shell = shell_ent.clone();

    let header = Row::new()
        .gap(Spacing::S3)
        .items(Items::Center)
        .child(
            Stack::new()
                .grow()
                .no_min_w()
                .gap(Spacing::S0_5)
                .child(Text::h3("Pezzi degli altri personaggi"))
                .child(
                    Text::caption(if take_on {
                        "Acceso: Ludus può prendere pezzi già indossati da chi non è protetto."
                    } else {
                        "Spento (di partenza): nessun altro personaggio viene toccato."
                    })
                    .ink(Ink::Fg2),
                ),
        )
        .child(
            Switch::new("imp-others-take", take_on, "Permetti di togliere pezzi ad altri personaggi").on_click(move |_, _, cx| {
                toggle_shell.update(cx, |s, cx| s.change_others(|o| o.take = !o.take, cx));
            }),
        );

    let clear_shell = shell_ent.clone();
    let spare_count = others.spare.len();

    // Mettiamo in testa chi verrebbe toccato o è già protetto, così chi conta è subito raggiungibile.
    let mut candidates: Vec<(&str, &str, bool, bool)> = game
        .roles
        .iter()
        .filter(|r| r.id != detail.row.id)
        .map(|r| {
            let spared = others.spare.contains(&r.id);
            let targeted = offer.takes.iter().any(|t| t.from == r.id);
            (r.id.as_str(), r.name.as_str(), targeted, spared)
        })
        .collect();
    candidates.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.3.cmp(&a.3)).then_with(|| a.1.cmp(b.1)));

    let spare_chips: Vec<Pill> = candidates
        .into_iter()
        .map(|(id, name, _, spared)| {
            let role_id = id.to_owned();
            let chip_shell = shell_ent.clone();
            Pill::new(name.to_owned())
                .id(SharedString::from(format!("imp-spare-{id}")))
                .tone(if spared { Tone::Accent } else { Tone::Neutral })
                .icon(if spared { IconName::ShieldCheck } else { IconName::Shield })
                .on_click(move |_, _, cx| {
                    chip_shell.update(cx, |s, cx| {
                        s.change_others(
                            |o| {
                                if !o.spare.remove(&role_id) {
                                    o.spare.insert(role_id.clone());
                                }
                            },
                            cx,
                        );
                    });
                })
        })
        .collect();

    let takes_list: Vec<AnyElement> = offer
        .takes
        .iter()
        .map(|t| take_card(game, &detail.row.name, t, shell_ent.clone()).into_any_element())
        .collect();

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(header)
            .when(take_on, |s| {
                s.child(
                    Stack::new()
                        .gap(Spacing::S1_5)
                        .child(
                            Row::new()
                                .gap(Spacing::S2)
                                .items(Items::Center)
                                .justify(Justify::Between)
                                .child(SectionLabel::new("Personaggi da non toccare mai"))
                                .when(spare_count > 0, |r| {
                                    r.child(
                                        Button::new("imp-spare-clear", format!("Sblocca tutti ({spare_count})"))
                                            .ghost()
                                            .size(ButtonSize::Sm)
                                            .on_click(move |_, _, cx| {
                                                clear_shell.update(cx, |s, cx| s.change_others(|o| o.spare.clear(), cx));
                                            }),
                                    )
                                }),
                        )
                        .child(Text::caption("Tocca un nome per proteggerlo con lo scudo (o liberarlo).").ink(Ink::Fg3))
                        .child(Cluster::new().gap(Spacing::S1).children(spare_chips)),
                )
            })
            .when(take_on && takes_list.is_empty(), |s| {
                s.child(Text::caption("Nessun pezzo verrebbe tolto ad altri con queste impostazioni.").ink(Ink::Fg3))
            })
            .when(!takes_list.is_empty(), |s| {
                s.child(
                    Stack::new()
                        .gap(Spacing::S2)
                        .child(SectionLabel::new("Pezzi che verrebbero spostati"))
                        .children(takes_list),
                )
            }),
    )
}

fn take_card(game: &Game, receiver_name: &str, row: &TakeRow, shell_ent: Entity<Shell>) -> impl IntoElement {
    let protect_id = row.from.clone();
    let protect_btn = Button::new(SharedString::from(format!("imp-protect-{}-{}", row.gear, row.from)), format!("Proteggi {}", row.from_name))
        .ghost()
        .size(ButtonSize::Sm)
        .icon(IconName::ShieldCheck)
        .on_click(move |_, _, cx| {
            shell_ent.update(cx, |s, cx| {
                s.change_others(
                    |o| {
                        o.spare.insert(protect_id.clone());
                    },
                    cx,
                );
            });
        });

    let loss_pill = match row.loses {
        Some(loss) => Pill::new(format!("{} perde -{} pt", row.from_name, fmt_dec(loss))).tone(Tone::Warn).mono(true),
        None => Pill::new(format!("{}: perdita ignota (senza guida)", row.from_name)).tone(Tone::Unknown),
    };

    let replacement: AnyElement = match &row.instead {
        Some(instead) => Text::caption(format!("{} indosserà «{instead}».", row.from_name)).ink(Ink::Fg2).into_any_element(),
        None => Pill::new(format!("{} resta col posto vuoto", row.from_name)).tone(Tone::Err).icon(IconName::TriangleAlert).into_any_element(),
    };

    Card::new().level(Level::Raised).elevation(Elevation::Flat).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(thumb(
                        SharedString::from(format!("imp-tk-g-{}", row.gear)),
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
                            .child(Text::caption(format!("Da {} → {receiver_name}", row.from_name)).ink(Ink::Fg3).lines(1)),
                    )
                    .child(Frame::new().fixed().child(protect_btn)),
            )
            .child(
                Cluster::new()
                    .gap(Spacing::S1_5)
                    .child(Pill::new(format!("{receiver_name} +{} pt", fmt_dec(row.gains))).tone(Tone::Ok).mono(true))
                    .child(loss_pill),
            )
            .child(replacement),
    )
}
