//! Sezione «Pezzo principale» della scheda modificabile (`Sheet::lead`): pezzi voluti in ordine nel posto
//! principale (il consigliato per primo) e catalogo filtrabile di alternative con immagine e possesso.

use kosmos::prelude::*;
use ludus_gear::choices::Field as GearField;
use ludus_panel::sheet::{Choice, LeadRow, Origin};
use ludus_panel::state::Game;

use super::sheet::weapon_owned_pill;
use super::{origin_pill, reset_field_button, was_note};
use crate::shell::Shell;
use crate::studio::Studio;
use crate::views::thumb;

pub fn view(studio: &Studio, game: &Game, lead: &LeadRow, shell: Entity<Shell>, this: Entity<Studio>) -> impl IntoElement {
    let wants = &lead.wants;
    let wanted: Vec<&Choice> = wants.wanted().collect();
    let others_all: Vec<&Choice> = wants.options.iter().filter(|c| !c.on).collect();
    let wanted_len = wanted.len();

    let header_actions = Row::new()
        .gap(Spacing::S1)
        .items(Items::Center)
        .child(origin_pill(wants.origin))
        .when(wants.origin == Origin::Yours, |r| {
            r.child(reset_field_button("reset-leads", GearField::Leads, shell.clone()))
        });

    let eyebrow = format!("Posto {} · conta quale pezzo è, il primo è il preferito", lead.slot_name);

    let active_block: AnyElement = if wanted.is_empty() {
        Callout::warning(format!(
            "Non si sa quale pezzo principale serve in {}: finché non ne scegli almeno uno, in questo posto non si scarta niente.",
            lead.slot_name
        ))
        .title("Pezzo principale non impostato")
        .into_any_element()
    } else {
        let primary = primary_card(game, wanted[0], wanted_len, wants, shell.clone());
        let backups: Vec<AnyElement> = wanted
            .iter()
            .enumerate()
            .skip(1)
            .map(|(i, c)| backup_row(game, i, c, wanted_len, wants, shell.clone()).into_any_element())
            .collect();

        Stack::new()
            .gap(Spacing::S2)
            .child(primary)
            .when(!backups.is_empty(), |s| {
                s.child(Card::new().level(Level::Raised).child(Stack::new().gap(Spacing::S1).children(backups)))
            })
            .into_any_element()
    };

    let picker_open = studio.leads_picker_open;
    let toggle_this = this.clone();
    let query = studio.leads_query.trim().to_lowercase();
    let others_filtered: Vec<&Choice> = others_all
        .iter()
        .copied()
        .filter(|c| query.is_empty() || c.name.to_lowercase().contains(&query))
        .collect();

    let picker = (!others_all.is_empty()).then(|| {
        let toggle_label = if picker_open {
            "Chiudi alternative".to_owned()
        } else if wanted.is_empty() {
            format!("Scegli pezzo principale ({} disponibili)", others_all.len())
        } else {
            format!("Aggiungi alternativa ({} disponibili)", others_all.len())
        };
        let mut toggle = Button::new("leads-picker-toggle", toggle_label)
            .size(ButtonSize::Sm)
            .icon(if picker_open { IconName::ChevronUp } else { IconName::Plus })
            .on_click(move |_, _, cx| {
                toggle_this.update(cx, |s, cx| {
                    s.leads_picker_open = !s.leads_picker_open;
                    cx.notify();
                });
            });
        if wanted.is_empty() && !picker_open {
            toggle = toggle.primary();
        } else {
            toggle = toggle.ghost();
        }

        let mut gallery = Grid::new("leads-picker-grid");
        for (i, c) in others_filtered.iter().enumerate() {
            let id = c.id.clone();
            let w_add = wants.clone();
            let sh_add = shell.clone();
            let tile = Card::new()
                .id(SharedString::from(format!("ld-add-{i}-{}", c.id)))
                .level(Level::Raised)
                .on_click(move |_, _, cx| {
                    let next = w_add.toggled(&id);
                    sh_add.update(cx, |s, cx| s.edit(|p| p.set_leads(&next), cx));
                })
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .child(thumb(
                            SharedString::from(format!("ld-ic-{i}-{}", c.id)),
                            game.icon(|ic| &ic.gear, &c.name),
                            &c.name,
                            TileSize::Sm,
                        ))
                        .child(Frame::new().grow().no_min_w().child(Text::body(c.name.clone()).lines(2)))
                        .child(Frame::new().fixed().child(weapon_owned_pill(c.owned)))
                        .child(Frame::new().fixed().child(IconTile::new(IconName::Plus).size(TileSize::Xs).tone(Tone::Accent))),
                );
            gallery = gallery.cell(Col::new(tile).span(12).md(6));
        }

        let list = Scroll::new("leads-picker-scroll")
            .max_h(Extent::Units(72))
            .gap(Spacing::S2)
            .when(others_filtered.is_empty(), |s| s.child(Text::caption("Nessun pezzo trovato con questo filtro.").ink(Ink::Fg3)))
            .when(!others_filtered.is_empty(), |s| s.child(Frame::new().fixed().child(gallery)));

        let picker_body = Stack::new()
            .gap(Spacing::S2)
            .pad_top(Spacing::S2)
            .child(Field::new(&studio.leads_search).icon(IconName::Search).clearable(true).full_width().label("Filtra pezzi principali"))
            .child(list);

        Collapsible::new("leads-picker-box", picker_open).child(toggle).content(picker_body)
    });

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(SectionHeader::new("Pezzo principale").eyebrow(eyebrow).action(header_actions))
            .when(lead.doubled || !lead.source.is_empty(), |s| {
                s.child(
                    Cluster::new()
                        .gap(Spacing::S2)
                        .when(lead.doubled, |c| {
                            c.child(Pill::new("2 posti · secondo libero").tone(Tone::Highlight).icon(IconName::Layers))
                        })
                        .when(!lead.source.is_empty(), |c| {
                            c.child(Text::caption(format!("Consiglio: {}", lead.source)).ink(Ink::Fg3))
                        }),
                )
            })
            .when_some(wants.was.as_ref(), |s, was| {
                let text = if was.is_empty() { "nessuno".to_owned() } else { was.join(", ") };
                s.child(was_note(text))
            })
            .child(active_block)
            .when_some(picker, |s, p| s.child(p)),
    )
}

/// Il pezzo #1 (consigliato): card dedicata con immagine più grande e controlli di priorità.
fn primary_card(
    game: &Game,
    c: &Choice,
    wanted_len: usize,
    wants: &ludus_panel::sheet::Wants,
    shell: Entity<Shell>,
) -> impl IntoElement {
    let id_dn = c.id.clone();
    let id_rm = c.id.clone();
    let w_dn = wants.clone();
    let w_rm = wants.clone();
    let sh_dn = shell.clone();
    let sh_rm = shell;

    Card::new().level(Level::Raised).child(
        Row::new()
            .gap(Spacing::S3)
            .items(Items::Center)
            .child(thumb(
                SharedString::from(format!("ld-main-{}", c.id)),
                game.icon(|ic| &ic.gear, &c.name),
                &c.name,
                TileSize::Md,
            ))
            .child(
                Stack::new()
                    .grow()
                    .no_min_w()
                    .gap(Spacing::S0_5)
                    .child(
                        Cluster::new()
                            .gap(Spacing::S2)
                            .child(Pill::new(if wants.origin == Origin::Yours { "1° · Scelto da te" } else { "1° · Consigliato" }).tone(Tone::Accent).icon(IconName::Star))
                            .child(weapon_owned_pill(c.owned)),
                    )
                    .child(Text::body(c.name.clone()).weight(Weight::Semibold)),
            )
            .child(
                Frame::new().fixed().child(
                    Row::new()
                        .gap(Spacing::S1)
                        .items(Items::Center)
                        .child(
                            IconButton::new("ld-dn-0", IconName::ArrowDown, "Abbassa priorità")
                                .enabled(wanted_len > 1)
                                .on_click(move |_, _, cx| {
                                    let next = w_dn.moved(&id_dn, 1);
                                    sh_dn.update(cx, |s, cx| s.edit(|p| p.set_leads(&next), cx));
                                }),
                        )
                        .child(
                            IconButton::new("ld-rm-0", IconName::Close, "Rimuovi pezzo principale")
                                .enabled(wanted_len > 1)
                                .on_click(move |_, _, cx| {
                                    let next = w_rm.toggled(&id_rm);
                                    sh_rm.update(cx, |s, cx| s.edit(|p| p.set_leads(&next), cx));
                                }),
                        ),
                ),
            ),
    )
}

/// Alternative #2..#N volute nel posto principale.
fn backup_row(
    game: &Game,
    i: usize,
    c: &Choice,
    wanted_len: usize,
    wants: &ludus_panel::sheet::Wants,
    shell: Entity<Shell>,
) -> impl IntoElement {
    let id_up = c.id.clone();
    let id_dn = c.id.clone();
    let id_rm = c.id.clone();
    let w_up = wants.clone();
    let w_dn = wants.clone();
    let w_rm = wants.clone();
    let sh_up = shell.clone();
    let sh_dn = shell.clone();
    let sh_rm = shell;

    Row::new()
        .gap(Spacing::S2)
        .items(Items::Center)
        .child(Pill::new(format!("{}°", i + 1)).tone(Tone::Neutral).mono(true))
        .child(thumb(
            SharedString::from(format!("ld-on-{i}-{}", c.id)),
            game.icon(|ic| &ic.gear, &c.name),
            &c.name,
            TileSize::Sm,
        ))
        .child(Frame::new().grow().no_min_w().child(Text::body(c.name.clone())))
        .child(Frame::new().fixed().child(weapon_owned_pill(c.owned)))
        .child(
            IconButton::new(SharedString::from(format!("ld-up-{i}")), IconName::ArrowUp, "Aumenta priorità")
                .enabled(i > 0)
                .on_click(move |_, _, cx| {
                    let next = w_up.moved(&id_up, i.saturating_sub(1));
                    sh_up.update(cx, |s, cx| s.edit(|p| p.set_leads(&next), cx));
                }),
        )
        .child(
            IconButton::new(SharedString::from(format!("ld-dn-{i}")), IconName::ArrowDown, "Abbassa priorità")
                .enabled(i + 1 < wanted_len)
                .on_click(move |_, _, cx| {
                    let next = w_dn.moved(&id_dn, i + 1);
                    sh_dn.update(cx, |s, cx| s.edit(|p| p.set_leads(&next), cx));
                }),
        )
        .child(
            IconButton::new(SharedString::from(format!("ld-rm-{i}")), IconName::Close, "Rimuovi alternativa")
                .enabled(wanted_len > 1)
                .on_click(move |_, _, cx| {
                    let next = w_rm.toggled(&id_rm);
                    sh_rm.update(cx, |s, cx| s.edit(|p| p.set_leads(&next), cx));
                }),
        )
}
