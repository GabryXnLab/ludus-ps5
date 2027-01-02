//! Vista a tutta larghezza del Piano di farm (`shell.studio_tab == 1`): riguarda il gioco intero, non un singolo personaggio.

use kosmos::prelude::*;
use ludus_panel::farm::{FarmRow, FarmView};
use ludus_panel::sheet::Preview;
use ludus_panel::state::Game;
use ludus_panel::wanted::Counsel;

use crate::shell::Shell;
use crate::studio::Studio;
use crate::views::{tagged, thumb};

pub fn view(studio: &Studio, cx: &mut Context<Studio>) -> AnyElement {
    let shell_ent = studio.shell.clone();
    let shell = studio.shell.read(cx);

    if let Some(wait) = crate::views::opening(shell) {
        return wait;
    }
    let Some(game) = &shell.panel.game else {
        return Inset::new()
            .pad(Spacing::S4)
            .child(Card::new().child(EmptyState::new("Nessun gioco caricato").icon(IconName::Compass).detail("Seleziona un gioco per vedere il piano di farm.")))
            .into_any_element();
    };

    let preview = shell.panel.preview();
    let stamina = &game.data.profile.stamina.name;
    let body: AnyElement = match &game.farm {
        FarmView::Unknown => Card::new()
            .child(
                EmptyState::new("Piano di farm non disponibile")
                    .icon(IconName::Compass)
                    .detail("Il profilo o il catalogo di questo gioco non dicono ancora quali domini esistono o come comporre le squadre."),
            )
            .into_any_element(),
        FarmView::Nothing => Card::new()
            .child(
                EmptyState::new("Nessun dominio necessario")
                    .icon(IconName::CircleCheck)
                    .detail("Nessun personaggio ha bisogno di pezzi nuovi dai domini conosciuti."),
            )
            .into_any_element(),
        FarmView::Rows(rows) => farm_content(game, rows, stamina, shell_ent),
    };

    Scroll::new("studio-farm-scroll")
        .fill()
        .pad_x(Spacing::S4)
        .pad_bottom(Spacing::S4)
        .pad_top(Spacing::S2)
        .gap(Spacing::S4)
        .child(
            Frame::new().fixed().child(
                SectionHeader::new(format!("Piano di farm · {}", game.data.profile.name))
                    .eyebrow("Strategia per l'intero gioco · dove andare, per chi e con quale squadra"),
            ),
        )
        .when(preview != Preview::Nothing, |s| {
            s.child(Frame::new().fixed().child(super::preview_card(game, &preview, "", shell.panel.can_save(), studio.shell.clone())))
        })
        .child(Frame::new().fixed().child(super::need::section(game, &shell.panel, studio.shell.clone())))
        .child(Frame::new().fixed().child(body))
        .into_any_element()
}

fn farm_content(game: &Game, rows: &[FarmRow], stamina: &str, shell: Entity<Shell>) -> AnyElement {
    let next = rows.iter().find(|r| r.next);
    let ready_count = rows.iter().filter(|r| r.squad.is_ok()).count();

    let (title, why) = match &game.counsel {
        Counsel::Computing => ("Sto ancora calcolando", "Guardo prima chi ha finito i tentativi coi pezzi che ha"),
        Counsel::Failed(_) => ("Non si può dire", "Il motivo è scritto in «Quale set farmare»"),
        Counsel::Ready(_) => ("Nessuna squadra pronta", "Controlla i motivi nei domini qui sotto"),
    };
    let next_tile = match next {
        Some(r) => Card::new().level(Level::Surface).child(
            Stack::new()
                .gap(Spacing::S2)
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .child(IconTile::new(IconName::Star).tone(Tone::Ok).size(TileSize::Sm))
                        .child(Text::caption("Da fare per primo").ink(Ink::Fg2)),
                )
                .child(Text::h2(r.name.clone()).lines(1))
                .child(Text::caption(format!("{} {stamina} per corsa", r.energy)).ink(Ink::Fg3)),
        ),
        None => Card::new().level(Level::Surface).child(
            Stack::new()
                .gap(Spacing::S2)
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .child(IconTile::new(IconName::TriangleAlert).tone(Tone::Warn).size(TileSize::Sm))
                        .child(Text::caption("Da fare per primo").ink(Ink::Fg2)),
                )
                .child(Text::h2(title).lines(1))
                .child(Text::caption(why).ink(Ink::Fg3)),
        ),
    };

    let kpis = Grid::new("farm-kpis-grid")
        .cell(Col::new(next_tile).span(12).md(4))
        .cell(
            Col::new(
                MetricTile::new("Domini utili", Some(rows.len() as f64), "")
                    .caption(format!("{ready_count} con squadra pronta"))
                    .icon(IconTile::new(IconName::Map).series(0)),
            )
            .span(12)
            .md(4),
        )
        .cell(
            Col::new(
                MetricTile::new("Energia per corsa", next.map(|r| r.energy as f64), stamina.to_owned())
                    .caption("Del dominio consigliato")
                    .icon(IconTile::new(IconName::Flame).series(1)),
            )
            .span(12)
            .md(4),
        );

    let others: Vec<(usize, &FarmRow)> = rows.iter().enumerate().filter(|(_, r)| !r.next).collect();
    let mut others_grid = Grid::new("farm-others-grid");
    for (idx, row) in &others {
        others_grid = others_grid.cell(Col::new(domain_card(game, *idx, row, stamina, shell.clone())).span(12).lg(6));
    }

    let list_title = if next.is_some() { "Altri domini utili" } else { "Domini utili" };
    let list_eyebrow = if next.is_some() {
        "In ordine di utilità rispetto al primo"
    } else {
        "In ordine di utilità"
    };

    Stack::new()
        .gap(Spacing::S4)
        .child(kpis)
        .when_some(next, |s, hero| s.child(hero_domain(game, hero, stamina, shell)))
        .when(!others.is_empty(), |s| {
            s.child(SectionHeader::new(list_title).eyebrow(list_eyebrow)).child(others_grid)
        })
        .into_any_element()
}

/// Hero Card dedicata al dominio «Da fare per primo»: set, beneficiari e squadra ordinata ben separati.
fn hero_domain(game: &Game, row: &FarmRow, stamina: &str, shell: Entity<Shell>) -> impl IntoElement {
    let sets = Cluster::new().gap(Spacing::S2).children(row.sets.iter().enumerate().map(|(i, set)| {
        tagged(
            SharedString::from(format!("fm-hero-set-{i}")),
            game.icon(|ic| &ic.sets, set),
            set,
            Pill::new(set.clone()).tone(Tone::Neutral),
        )
    }));

    let beneficiaries = role_chips(game, "fm-hero-ben", &row.roles, shell.clone());
    let squad_panel = squad_block(game, "fm-hero-sq", &row.squad, Level::Raised, shell);

    let panels = Grid::new("farm-hero-panels")
        .cell(
            Col::new(
                Card::new().level(Level::Raised).child(
                    Stack::new()
                        .gap(Spacing::S2)
                        .child(SectionLabel::new(format!("Per chi conviene ({})", row.roles.len())))
                        .child(Text::caption("In ordine d'importanza; clicca un personaggio per aprire la sua scheda.").ink(Ink::Fg3))
                        .child(beneficiaries),
                ),
            )
            .span(12)
            .lg(6),
        )
        .cell(
            Col::new(
                Card::new().level(Level::Raised).child(
                    Stack::new()
                        .gap(Spacing::S2)
                        .child(SectionLabel::new("Squadra consigliata"))
                        .child(squad_panel),
                ),
            )
            .span(12)
            .lg(6),
        );

    Card::new().aura(CardAura::Accent).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(Pill::new("Da fare per primo").tone(Tone::Ok).icon(IconName::Star))
                    .child(Pill::new(format!("{} {stamina}", row.energy)).tone(Tone::Accent).icon(IconName::Flame).mono(true))
                    .child(Spacer::new())
                    .child(Text::numeric(format!("{:.0}%", (row.share * 100.0).clamp(0.0, 100.0))).tone(Tone::Ok)),
            )
            .child(Text::h2(row.name.clone()))
            .child(sets)
            .child(ProgressBar::new(Some(row.share.clamp(0.0, 1.0))).tone(Tone::Ok).id("fm-hero-bar"))
            .child(panels),
    )
}

/// Card per ogni altro dominio utile del gioco.
fn domain_card(game: &Game, idx: usize, row: &FarmRow, stamina: &str, shell: Entity<Shell>) -> impl IntoElement {
    let sets = Cluster::new().gap(Spacing::S2).children(row.sets.iter().enumerate().map(|(i, set)| {
        tagged(
            SharedString::from(format!("fm-set-{idx}-{i}")),
            game.icon(|ic| &ic.sets, set),
            set,
            Text::caption(set.clone()).ink(Ink::Fg2),
        )
    }));

    let share_pct = (row.share * 100.0).clamp(0.0, 100.0);
    let tone = if row.squad.is_ok() { Tone::Accent } else { Tone::Warn };

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(Frame::new().grow().no_min_w().child(Text::h3(row.name.clone()).lines(1)))
                    .child(Pill::new(format!("{} {stamina}", row.energy)).tone(Tone::Neutral).mono(true))
                    .child(Pill::new(format!("{share_pct:.0}%")).tone(tone).mono(true)),
            )
            .child(sets)
            .child(ProgressBar::new(Some(row.share.clamp(0.0, 1.0))).tone(tone).id(SharedString::from(format!("fm-bar-{idx}"))))
            .child(
                Stack::new()
                    .gap(Spacing::S1)
                    .child(SectionLabel::new(format!("Per chi ({})", row.roles.len())))
                    .child(role_chips(game, &format!("fm-ben-{idx}"), &row.roles, shell.clone())),
            )
            .child(
                Stack::new()
                    .gap(Spacing::S1)
                    .child(SectionLabel::new("Squadra"))
                    .child(squad_block(game, &format!("fm-sq-{idx}"), &row.squad, Level::Raised, shell)),
            ),
    )
}

fn role_chips(game: &Game, prefix: &str, roles: &[(String, String)], shell: Entity<Shell>) -> Cluster {
    Cluster::new().gap(Spacing::S2).children(roles.iter().enumerate().map(|(i, (id, name))| {
        let role_id = id.clone();
        let sh = shell.clone();
        let avatar = thumb(SharedString::from(format!("{prefix}-av-{i}-{id}")), game.icon(|ic| &ic.roles, id), name, TileSize::Xs);
        Row::new()
            .gap(Spacing::S1)
            .items(Items::Center)
            .child(avatar)
            .child(
                Pill::new(name.clone())
                    .id(SharedString::from(format!("{prefix}-pill-{i}-{id}")))
                    .tone(Tone::Neutral)
                    .on_click(move |_, _, cx| {
                        sh.update(cx, |s, cx| {
                            s.panel.select(Some(&role_id));
                            s.studio_tab = 0;
                            cx.notify();
                        });
                    }),
            )
    }))
}

fn squad_block(game: &Game, prefix: &str, squad: &Result<Vec<(String, String)>, String>, level: Level, shell: Entity<Shell>) -> AnyElement {
    match squad {
        Err(why) => Callout::warning(why.clone()).title("Squadra non disponibile").into_any_element(),
        Ok(members) => Cluster::new()
            .gap(Spacing::S2)
            .children(members.iter().enumerate().map(|(i, (id, name))| {
                let role_id = id.clone();
                let sh = shell.clone();
                Card::new()
                    .id(SharedString::from(format!("{prefix}-m-{i}-{id}")))
                    .level(level)
                    .on_click(move |_, _, cx| {
                        sh.update(cx, |s, cx| {
                            s.panel.select(Some(&role_id));
                            s.studio_tab = 0;
                            cx.notify();
                        });
                    })
                    .child(
                        Row::new()
                            .gap(Spacing::S2)
                            .items(Items::Center)
                            .child(Text::numeric(format!("{}", i + 1)).ink(Ink::Fg3))
                            .child(thumb(SharedString::from(format!("{prefix}-av-{i}-{id}")), game.icon(|ic| &ic.roles, id), name, TileSize::Sm))
                            .child(Text::body(name.clone()).weight(Weight::Medium).lines(1)),
                    )
            }))
            .into_any_element(),
    }
}
