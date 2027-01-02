//! Sezione «Squadre consigliate» della scheda Squadre: le squadre fra cui Ludus sceglie, e come cambiarle.
//! Ogni modifica è una bozza come le altre scelte: si salva o si scarta dalla barra in cima alla scheda.

use kosmos::prelude::*;
use ludus_panel::state::Game;
use ludus_panel::teams::{TeamOrigin, TeamRole, TeamRow};

use crate::shell::Shell;
use crate::studio::Studio;

const PAGE_SIZE: usize = 20;
/// Oltre, si affina la ricerca.
const CHOICES_SHOWN: usize = 30;

#[derive(Clone)]
struct Ctx {
    shell: Entity<Shell>,
    studio: Entity<Studio>,
}

pub fn section(studio: &Studio, game: &Game, this: Entity<Studio>, cx: &App) -> AnyElement {
    let ctx = Ctx { shell: studio.shell.clone(), studio: this };
    let ui = &studio.teams;
    let all = studio.shell.read(cx).panel.team_rows();
    let query = ui.query.trim();
    let found: Vec<&TeamRow> = all.iter().filter(|t| query.is_empty() || t.says(query)).collect();
    let pages = found.len().div_ceil(PAGE_SIZE).max(1);
    let page = ui.page.min(pages - 1);
    let choices = game.team_choices();
    let seats = game.data.profile.squad.as_ref().map_or(0, |s| s.seats.len());

    let add = ctx.studio.clone();
    let add_button = (seats > 0 && ui.adding.is_none()).then(|| {
        Button::new("team-add", "Aggiungi squadra").size(ButtonSize::Sm).icon(IconName::Plus).on_click(move |_, _, cx| {
            add.update(cx, |s, cx| {
                s.teams.adding = Some(vec![None; seats]);
                (s.teams.editing, s.teams.picking) = (None, None);
                cx.notify();
            })
        })
    });

    let pager = (pages > 1).then(|| {
        let target = ctx.studio.clone();
        Pagination::new("team-pages", page, pages).on_change(move |next, _, cx| {
            target.update(cx, |s, cx| {
                s.teams.page = next;
                cx.notify();
            });
        })
    });

    Stack::new()
        .gap(Spacing::S3)
        .child(SectionHeader::new("Squadre consigliate").eyebrow("Le squadre fra cui Ludus sceglie: cambiale, togline o aggiungi le tue"))
        .child(
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .child(Frame::new().grow().no_min_w().child(Field::new(&ui.search).icon(IconName::Search).clearable(true).full_width().label("Cerca fra le squadre")))
                .child(Frame::new().fixed().child(Text::caption(format!("{} di {}", found.len(), all.len())).ink(Ink::Fg3)))
                .when_some(add_button, |r, b| r.child(Frame::new().fixed().child(b))),
        )
        .when_some(ui.adding.as_ref(), |s, posts| s.child(new_team(studio, posts, &choices, &ctx)))
        .when(found.is_empty(), |s| s.child(Card::new().child(EmptyState::new("Nessuna squadra da mostrare").icon(IconName::Users))))
        .children(found.iter().skip(page * PAGE_SIZE).take(PAGE_SIZE).map(|team| team_card(studio, team, &choices, &ctx)))
        .when_some(pager, |s, p| s.child(Row::new().justify(Justify::End).child(p)))
        .into_any_element()
}

/// Applica un cambio alla bozza; vero se è stato accettato.
fn change(shell: &Entity<Shell>, cx: &mut App, act: impl FnOnce(&mut ludus_panel::Panel)) -> bool {
    shell.update(cx, |s, cx| {
        s.edit(act, cx);
        s.panel.notice.is_none()
    })
}

fn origin_pill(origin: TeamOrigin) -> Pill {
    let (label, tone, icon) = match origin {
        TeamOrigin::Told => ("Consigliata", Tone::Neutral, IconName::BookOpen),
        TeamOrigin::Changed => ("Cambiata da te", Tone::Accent, IconName::Pencil),
        TeamOrigin::Removed => ("Non la usi", Tone::Warn, IconName::CircleDashed),
        TeamOrigin::Mine => ("Tua", Tone::Highlight, IconName::Users),
    };
    Pill::new(label).tone(tone).icon(icon)
}

fn team_card(studio: &Studio, team: &TeamRow, choices: &[TeamRole], ctx: &Ctx) -> impl IntoElement {
    let key = team.key.clone();
    let editing = studio.teams.editing.as_deref() == Some(key.as_str());

    let id = |what: &str| SharedString::from(format!("team-{what}-{key}"));
    let edit = (team.origin != TeamOrigin::Removed).then(|| {
        let (target, key) = (ctx.studio.clone(), key.clone());
        Button::new(id("edit"), if editing { "Chiudi" } else { "Cambia" }).ghost().size(ButtonSize::Sm).on_click(move |_, _, cx| {
            target.update(cx, |s, cx| {
                s.teams.editing = (!editing).then(|| key.clone());
                (s.teams.adding, s.teams.picking) = (None, None);
                cx.notify();
            })
        })
    });
    let drop = (team.origin != TeamOrigin::Removed).then(|| {
        let (shell, key) = (ctx.shell.clone(), key.clone());
        let label = if team.origin == TeamOrigin::Mine { "Elimina" } else { "Non usarla" };
        Button::new(id("drop"), label).ghost().size(ButtonSize::Sm).on_click(move |_, _, cx| {
            change(&shell, cx, |p| p.remove_team(&key));
        })
    });
    let reset = matches!(team.origin, TeamOrigin::Changed | TeamOrigin::Removed).then(|| {
        let (shell, key) = (ctx.shell.clone(), key.clone());
        Button::new(id("reset"), "Ripristina").ghost().size(ButtonSize::Sm).icon(IconName::RotateCcw).on_click(move |_, _, cx| {
            change(&shell, cx, |p| p.reset_team(&key));
        })
    });

    let body: AnyElement = if editing { seat_editor(studio, team, choices, ctx) } else { seat_columns(team) };

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(
                        Cluster::new()
                            .gap(Spacing::S2)
                            .child(origin_pill(team.origin))
                            .when(!team.source.is_empty(), |c| c.child(Text::caption(team.source.clone()).ink(Ink::Fg3))),
                    )
                    .child(Spacer::new())
                    .when_some(edit, |r, b| r.child(b))
                    .when_some(drop, |r, b| r.child(b))
                    .when_some(reset, |r, b| r.child(b)),
            )
            .child(body),
    )
}

/// I posti affiancati, ognuno coi sostituti in ordine; chi non si possiede è attenuato.
fn seat_columns(team: &TeamRow) -> AnyElement {
    Row::new()
        .gap(Spacing::S3)
        .items(Items::Start)
        .children(team.seats.iter().enumerate().map(|(i, seat)| {
            Stack::new()
                .grow()
                .no_min_w()
                .gap(Spacing::S0_5)
                .child(Text::caption(format!("Posto {}", i + 1)).ink(Ink::Fg3))
                .children(seat.iter().enumerate().map(|(n, role)| {
                    let name = if role.owned { format!("{}. {}", n + 1, role.name) } else { format!("{}. {} (non posseduto)", n + 1, role.name) };
                    Text::body(name).ink(if role.owned { Ink::Fg } else { Ink::Fg3 })
                }))
        }))
        .into_any_element()
}

fn seat_editor(studio: &Studio, team: &TeamRow, choices: &[TeamRole], ctx: &Ctx) -> AnyElement {
    let ids = team.ids();
    let key = &team.key;
    let picking = studio.teams.picking;

    Stack::new()
        .gap(Spacing::S2)
        .children(team.seats.iter().enumerate().map(|(i, seat)| {
            let count = seat.len();
            let rows = seat.iter().enumerate().map(|(n, role)| {
                // Ogni pulsante riscrive i posti interi, col suo cambio fatto.
                let act = |what: &str, icon: IconName, label: &'static str, on: bool, turn: fn(&mut Vec<String>, usize)| {
                    let (shell, key, mut next) = (ctx.shell.clone(), key.clone(), ids.clone());
                    // Un pulsante spento non ha un cambio da fare.
                    if on {
                        turn(&mut next[i], n);
                    }
                    IconButton::new(SharedString::from(format!("team-{what}-{key}-{i}-{n}")), icon, label).enabled(on).on_click(move |_, _, cx| {
                        change(&shell, cx, |p| p.set_team(&key, next.clone()));
                    })
                };
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(Pill::new(format!("{}°", n + 1)).tone(if n == 0 { Tone::Accent } else { Tone::Neutral }).mono(true))
                    .child(Frame::new().grow().no_min_w().child(Text::body(role.name.clone()).ink(if role.owned { Ink::Fg } else { Ink::Fg3 }).lines(1)))
                    .child(act("up", IconName::ArrowUp, "Sposta su", n > 0, |s, n| s.swap(n, n - 1)))
                    .child(act("down", IconName::ArrowDown, "Sposta giù", n + 1 < count, |s, n| s.swap(n, n + 1)))
                    .child(act("remove", IconName::Close, "Togli", count > 1, |s, n| {
                        s.remove(n);
                    }))
            });

            let open = ctx.studio.clone();
            let picker = (picking == Some(i)).then(|| {
                let (shell, key, ids, target) = (ctx.shell.clone(), key.clone(), ids.clone(), ctx.studio.clone());
                picker(studio, choices, &ids[i].clone(), move |role, cx| {
                    let mut next = ids.clone();
                    next[i].push(role);
                    if change(&shell, cx, |p| p.set_team(&key, next)) {
                        target.update(cx, |s, cx| {
                            s.teams.picking = None;
                            cx.notify();
                        });
                    }
                })
            });

            Card::new().level(Level::Raised).elevation(Elevation::Flat).child(
                Stack::new()
                    .gap(Spacing::S1)
                    .child(Text::caption(format!("Posto {}", i + 1)).ink(Ink::Fg3))
                    .children(rows)
                    .child(Row::new().child(
                        Button::new(SharedString::from(format!("team-more-{key}-{i}")), "Aggiungi sostituto")
                            .ghost()
                            .size(ButtonSize::Sm)
                            .icon(IconName::Plus)
                            .on_click(move |_, window, cx| open.update(cx, |s, cx| s.teams.pick(i, window, cx))),
                    ))
                    .when_some(picker, |s, p| s.child(p)),
            )
        }))
        .into_any_element()
}

/// Il campo di ricerca e i personaggi che si possono mettere, senza quelli già presi.
fn picker(studio: &Studio, choices: &[TeamRole], taken: &[String], on_pick: impl Fn(String, &mut App) + 'static) -> AnyElement {
    let query = studio.teams.find_query.trim().to_lowercase();
    let found: Vec<&TeamRole> = choices.iter().filter(|r| !taken.contains(&r.id) && r.name.to_lowercase().contains(&query)).collect();
    let rest = found.len().saturating_sub(CHOICES_SHOWN);
    let on_pick = std::rc::Rc::new(on_pick);

    Stack::new()
        .gap(Spacing::S1_5)
        .child(Field::new(&studio.teams.find).icon(IconName::Search).clearable(true).full_width().label("Filtra personaggi"))
        .child(Cluster::new().gap(Spacing::S1).children(found.into_iter().take(CHOICES_SHOWN).map(|role| {
            let (id, pick) = (role.id.clone(), on_pick.clone());
            let label = if role.owned { role.name.clone() } else { format!("{} (non posseduto)", role.name) };
            Button::new(SharedString::from(format!("team-pick-{id}")), label)
                .ghost()
                .size(ButtonSize::Sm)
                .on_click(move |_, _, cx| pick(id.clone(), cx))
        })))
        .when(rest > 0, |s| s.child(Text::caption(format!("Altri {rest}: scrivi parte del nome per trovarli.")).ink(Ink::Fg3)))
        .into_any_element()
}

fn new_team(studio: &Studio, posts: &[Option<String>], choices: &[TeamRole], ctx: &Ctx) -> impl IntoElement {
    let picking = studio.teams.picking;
    let chosen: Vec<String> = posts.iter().flatten().cloned().collect();
    let ready = chosen.len() == posts.len();

    let seats = posts.iter().enumerate().map(|(i, post)| {
        let name = post.as_ref().and_then(|id| choices.iter().find(|r| &r.id == id)).map_or_else(|| "Scegli…".to_owned(), |r| r.name.clone());
        let open = ctx.studio.clone();
        Row::new()
            .gap(Spacing::S2)
            .items(Items::Center)
            .child(Text::caption(format!("Posto {}", i + 1)).ink(Ink::Fg3))
            .child(
                Button::new(SharedString::from(format!("team-new-{i}")), name)
                    .size(ButtonSize::Sm)
                    .on_click(move |_, window, cx| open.update(cx, |s, cx| s.teams.pick(i, window, cx))),
            )
    });

    let list = picking.filter(|i| *i < posts.len()).map(|i| {
        let target = ctx.studio.clone();
        picker(studio, choices, &chosen, move |role, cx| {
            target.update(cx, |s, cx| {
                if let Some(post) = s.teams.adding.as_mut().and_then(|p| p.get_mut(i)) {
                    *post = Some(role);
                }
                s.teams.picking = None;
                cx.notify();
            });
        })
    });

    let (shell, done, cancel) = (ctx.shell.clone(), ctx.studio.clone(), ctx.studio.clone());
    let actions = Row::new()
        .gap(Spacing::S2)
        .child(Button::new("team-new-ok", "Aggiungi").primary().size(ButtonSize::Sm).disabled(!ready).on_click(move |_, _, cx| {
            if change(&shell, cx, |p| p.add_team(chosen.clone())) {
                done.update(cx, |s, cx| {
                    // Le squadre dell'utente stanno in cima alla prima pagina.
                    (s.teams.adding, s.teams.picking, s.teams.page) = (None, None, 0);
                    cx.notify();
                });
            }
        }))
        .child(Button::new("team-new-no", "Annulla").ghost().size(ButtonSize::Sm).on_click(move |_, _, cx| {
            cancel.update(cx, |s, cx| {
                (s.teams.adding, s.teams.picking) = (None, None);
                cx.notify();
            })
        }));

    Card::new().aura(CardAura::Accent).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(SectionLabel::new("Nuova squadra: un personaggio per posto"))
            .child(Cluster::new().gap(Spacing::S3).children(seats))
            .when_some(list, |s, l| s.child(l))
            .child(actions),
    )
}
