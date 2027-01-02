//! «Da farmare», in testa al Piano di farm: quale set, l'ordine dei personaggi e i pezzi da cercare, un personaggio per scheda.

use std::collections::BTreeMap;

use kosmos::prelude::*;
use ludus_panel::Panel;
use ludus_panel::need::NeedRow;
use ludus_panel::state::Game;
use ludus_panel::wanted::{Counsel, TipRow};

use crate::shell::Shell;
use crate::views::{tagged, thumb};

pub fn section(game: &Game, panel: &Panel, shell: Entity<Shell>) -> impl IntoElement {
    let view = &game.needs;
    let (auto, yours): (Vec<&NeedRow>, Vec<&NeedRow>) = view.rows.iter().partition(|r| r.auto);
    // Lo stesso motivo vale spesso per molti: si dice una volta sola.
    let mut why: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    view.unsure.iter().for_each(|(name, reason)| why.entry(reason).or_default().push(name));

    let nothing = view.error.is_none() && view.rows.is_empty() && view.unsure.is_empty() && matches!(game.counsel, Counsel::Ready(_));
    let list = |id: &str, title: &str, rows: &[&NeedRow]| {
        (!rows.is_empty()).then(|| Stack::new().gap(Spacing::S2).child(SectionLabel::new(format!("{title} ({})", rows.len()))).child(cards(game, panel, id, rows, &shell)))
    };
    let aside: Vec<&NeedRow> = view.aside.iter().collect();
    Stack::new()
        .gap(Spacing::S3)
        .when(view.error.is_none(), |s| s.child(tips(game, panel, shell.clone())))
        .children(order(panel, shell.clone()))
        .child(SectionHeader::new("Da farmare").eyebrow("Pezzi da cercare, dal più urgente · spariscono da soli quando una lettura li trova"))
        .when_some(view.error.clone(), |s, why| s.child(Callout::warning(why).title("Non si può dire cosa manca")))
        .when(nothing, |s| {
            s.child(Card::new().child(EmptyState::new("Niente da farmare").icon(IconName::CircleCheck).detail("Per ogni personaggio i pezzi chiesti dalla guida ci sono già.")))
        })
        .children(list("auto", "Ci pensa Ludus", &auto))
        .children(list("yours", "Serve che giochi tu", &yours))
        .children(list("aside", "Messi da parte, fuori dal consiglio", &aside))
        .when(!why.is_empty(), |s| s.child(Callout::warning(why.iter().map(|(reason, names)| format!("{}: {reason}", names.join(", "))).collect::<Vec<_>>().join("\n")).title("Di questi non si può dire")))
}

/// Le righe di un personaggio nella sua scheda, e a che punto sono i suoi tentativi.
pub fn of_role(game: &Game, panel: &Panel, role: &str, shell: Entity<Shell>) -> Option<impl IntoElement + use<>> {
    let rows: Vec<&NeedRow> = game.needs.rows.iter().filter(|r| r.role == role).collect();
    let tries = if let Counsel::Ready(c) = &game.counsel { c.tries.get(role) } else { None };
    (!rows.is_empty() || tries.is_some()).then(|| {
        Card::new().level(Level::Surface).child(
            Stack::new()
                .gap(Spacing::S3)
                .child(SectionHeader::new("Da farmare"))
                .when_some(tries, |s, t| {
                    let text = format!("Coi pezzi che ha: {}.", t.text);
                    s.child(if t.stopped { Callout::warning(text) } else { Callout::info(text) })
                })
                .children(rows.iter().enumerate().map(|(n, row)| need(game, panel, &format!("sheet-need-{n}"), row, &shell))),
        )
    })
}

/// «Quale set farmare»: lo stesso consiglio di `--farm`.
fn tips(game: &Game, panel: &Panel, shell: Entity<Shell>) -> impl IntoElement {
    let body: AnyElement = match &game.counsel {
        Counsel::Computing => Row::new()
            .gap(Spacing::S2)
            .items(Items::Center)
            .child(Spinner::new("tips-spin"))
            .child(Text::body("Guardo chi può ancora provare coi pezzi che ha…").ink(Ink::Fg2))
            .into_any_element(),
        Counsel::Failed(why) => Callout::warning(why.clone()).title("Non si può consigliare un set").into_any_element(),
        Counsel::Ready(c) if c.tips.is_empty() => Text::body("Nessun set da consigliare: chi è in build ha i pezzi chiesti, o può ancora provare con quelli che ha.").ink(Ink::Fg2).into_any_element(),
        Counsel::Ready(c) => Stack::new().gap(Spacing::S2).children(c.tips.iter().enumerate().map(|(n, t)| tip(game, n, t, &shell))).into_any_element(),
    };
    let stale = panel.hunt_stale() && !matches!(game.counsel, Counsel::Computing);
    Stack::new()
        .gap(Spacing::S3)
        .child(SectionHeader::new("Quale set farmare").eyebrow(if stale { "Ricalcolo dopo l'ultimo cambio…" } else { "Dal primo · conta chi è in build, l'ordine che hai scelto, i compagni di team e l'energia attesa" }))
        .child(Card::new().level(Level::Surface).child(body))
}

fn tip(game: &Game, n: usize, t: &TipRow, shell: &Entity<Shell>) -> impl IntoElement + use<> {
    let sets = t.sets.iter().enumerate().map(|(i, set)| tagged(SharedString::from(format!("tip-{n}-set-{i}")), game.icon(|ic| &ic.sets, set), set, Text::body(set.clone()).weight(Weight::Medium)));
    let (who, tone) = if t.auto { ("Ci pensa Ludus", Tone::Ok) } else { ("Serve che giochi tu", Tone::Warn) };
    Card::new().level(Level::Raised).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(Text::numeric(format!("{}", n + 1)).ink(Ink::Fg3))
                    .child(Frame::new().grow().no_min_w().child(if t.sets.is_empty() { Cluster::new().child(Text::body("Qualunque set")) } else { Cluster::new().gap(Spacing::S2).children(sets) }))
                    .child(Pill::new(who).tone(tone)),
            )
            .children(t.roles.iter().map(|(id, name, posts)| {
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(role_pill(format!("tip-{n}-{id}"), id, name, shell.clone()))
                    .child(Frame::new().grow().no_min_w().child(Text::caption(posts.clone()).ink(Ink::Fg2)))
            }))
            .when(!t.mates.is_empty(), |s| s.child(Text::caption(format!("In team con loro: {}", t.mates.join(", "))).ink(Ink::Fg3)))
            .child(Text::caption(format!("Dove: {}", t.place.as_deref().unwrap_or("luogo non noto"))).ink(Ink::Fg3)),
    )
}

/// L'ordine scelto dall'utente; vuoto non occupa posto: si comincia dalle schede qui sotto.
fn order(panel: &Panel, shell: Entity<Shell>) -> Option<impl IntoElement + use<>> {
    let all = panel.role_order();
    let last = all.len().checked_sub(1)?;
    let rows = all.into_iter().enumerate().map(move |(n, (id, name))| {
        let act = |key: &str, icon, label: &'static str, run: fn(&mut Panel, &str)| {
            let (shell, id) = (shell.clone(), id.clone());
            IconButton::new(SharedString::from(format!("order-{key}-{n}")), icon, label).on_click(move |_, _, cx| shell.update(cx, |s, cx| s.edit(|p| run(p, &id), cx)))
        };
        Row::new()
            .gap(Spacing::S2)
            .items(Items::Center)
            .child(Text::numeric(format!("{}", n + 1)).ink(Ink::Fg3))
            .child(Frame::new().grow().no_min_w().child(Text::body(name).lines(1)))
            .child(act("up", IconName::ArrowUp, "Aumenta priorità", Panel::raise_role).enabled(n > 0))
            .child(act("down", IconName::ArrowDown, "Abbassa priorità", Panel::lower_role).enabled(n < last))
            .child(act("off", IconName::Close, "Togli dall'ordine", Panel::unrank_role))
    });
    Some(
        Stack::new()
            .gap(Spacing::S3)
            .child(SectionHeader::new("Ordine dei personaggi").eyebrow("Chi viene prima per il farm e per i pezzi · gli altri vengono dopo, alla pari"))
            .child(Card::new().level(Level::Surface).child(Stack::new().gap(Spacing::S1).children(rows))),
    )
}

/// Un personaggio per scheda, nell'ordine delle righe.
fn cards(game: &Game, panel: &Panel, key: &str, rows: &[&NeedRow], shell: &Entity<Shell>) -> Grid {
    let mut roles: Vec<(&str, Vec<&NeedRow>)> = Vec::new();
    for row in rows {
        match roles.last_mut().filter(|(id, _)| *id == row.role) {
            Some((_, mine)) => mine.push(row),
            None => roles.push((&row.role, vec![row])),
        }
    }
    let mut grid = Grid::new(SharedString::from(format!("need-grid-{key}")));
    for (n, (id, mine)) in roles.iter().enumerate() {
        grid = grid.cell(Col::new(role_card(game, panel, &format!("need-{key}-{n}"), id, mine, shell)).span(12).lg(6));
    }
    grid
}

fn role_pill(key: String, id: &str, name: &str, shell: Entity<Shell>) -> Pill {
    let role = id.to_owned();
    Pill::new(name.to_owned()).id(SharedString::from(key)).tone(Tone::Neutral).on_click(move |_, _, cx| {
        shell.update(cx, |s, cx| {
            s.panel.select(Some(&role));
            s.studio_tab = 0;
            cx.notify();
        });
    })
}

fn role_card(game: &Game, panel: &Panel, key: &str, id: &str, rows: &[&NeedRow], shell: &Entity<Shell>) -> impl IntoElement + use<> {
    let name = &rows[0].role_name;
    let free = !panel.choices().role_order.iter().any(|r| r == id);
    let (to, role) = (shell.clone(), id.to_owned());
    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S3)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(thumb(SharedString::from(format!("{key}-av")), game.icon(|ic| &ic.roles, id), name, TileSize::Sm))
                    .child(role_pill(format!("{key}-role"), id, name, shell.clone()))
                    .child(Spacer::new())
                    .when(free, |r| {
                        r.child(
                            Button::new(SharedString::from(format!("{key}-order")), "Metti in ordine")
                                .ghost()
                                .size(ButtonSize::Sm)
                                .icon(IconName::ListOrdered)
                                .on_click(move |_, _, cx| to.update(cx, |s, cx| s.edit(|p| p.raise_role(&role), cx))),
                        )
                    }),
            )
            .children(rows.iter().enumerate().map(|(n, row)| need(game, panel, &format!("{key}-{n}"), row, shell))),
    )
}

fn need(game: &Game, panel: &Panel, key: &str, row: &NeedRow, shell: &Entity<Shell>) -> impl IntoElement + use<> {
    let sets = row.sets.iter().enumerate().map(|(i, set)| tagged(SharedString::from(format!("{key}-set-{i}")), game.icon(|ic| &ic.sets, set), set, Text::caption(set.clone()).ink(Ink::Fg2)));
    let mains = if row.mains.is_empty() { "qualsiasi".to_owned() } else { row.mains.join(" o ") };
    let (aside, to, which) = (panel.is_aside(&row.key), shell.clone(), row.key.clone());
    let park = Button::new(SharedString::from(format!("{key}-aside")), if aside { "Riprendi" } else { "Metti da parte" })
        .ghost()
        .size(ButtonSize::Sm)
        .on_click(move |_, _, cx| to.update(cx, |s, cx| s.edit(|p| p.set_aside(&which, !aside), cx)));
    Card::new().level(Level::Raised).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .when_some(row.rank, |r, n| r.child(Text::numeric(format!("{n}")).ink(Ink::Fg3)))
                    .child(Frame::new().grow().no_min_w().child(Text::h3(row.what.clone())))
                    .child(Pill::new(row.slot.clone()).tone(Tone::Accent))
                    .child(park),
            )
            .child(Cluster::new().gap(Spacing::S2).children(sets))
            .child(Text::caption(format!("Principale: {mains}")).ink(Ink::Fg2))
            .child(Text::caption(format!("Perché: {}. Lo chiede: {}", row.because, row.source)).ink(Ink::Fg3))
            .when(row.places.is_empty(), |s| s.child(Text::caption("Dove: luogo non noto").ink(Ink::Fg3)))
            .children(row.places.iter().map(|p| {
                let (icon, tone) = if p.verified { (IconName::Map, Tone::Ok) } else { (IconName::TriangleAlert, Tone::Warn) };
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(IconTile::new(icon).tone(tone).size(TileSize::Xs))
                    .child(Frame::new().grow().no_min_w().child(Text::caption(p.text.clone()).ink(Ink::Fg2)))
            })),
    )
}
