//! «Builda e migliora»: la pagina di un personaggio (prima, durante, dopo) e l'ultimo lavoro fatto.
//! Riusa i cursori dei tetti di `views/limits.rs` e vive sia nella colonna da 480 px sia al centro della vista grande.

mod before;
mod confirm;
mod run;

use kosmos::prelude::*;
use ludus_panel::Loaded;
use ludus_panel::improve::{Close, Story};
use ludus_panel::state::{Activity, Game, RoleDetail};

use super::{opening, tagged_line, thumb};
use crate::shell::Shell;

/// La pagina del personaggio aperto, nelle due finestre.
pub(in crate::views) fn page(shell_ent: &Entity<Shell>, shell: &Shell) -> AnyElement {
    if let Some(wait) = opening(shell) {
        return wait;
    }
    let (Some(game), Some(detail)) = (&shell.panel.game, &shell.panel.detail) else {
        return EmptyState::new("Nessun personaggio aperto")
            .icon(IconName::Users)
            .detail("Scegli un personaggio per vedere cosa conviene potenziare.")
            .into_any_element();
    };

    let role_id = detail.row.id.as_str();
    let story = game.story();
    let same_story = story.as_ref().filter(|s| s.role == role_id);
    let improving = matches!(shell.panel.activity, Activity::Improving { .. });

    // Se un lavoro è in corso o concluso su QUESTO personaggio, lo mettiamo in primo piano;
    // altrimenti mostriamo la proposta («Prima»), segnalando in alto se c'è un lavoro aperto altrove.
    let stage = match same_story {
        Some(s) if s.end.is_none() || improving => PageStage::Active(s),
        Some(s) => PageStage::After(s),
        None if improving => PageStage::Starting,
        None => PageStage::Before,
    };

    let other_banner = story.as_ref().filter(|s| s.role != role_id).and_then(|other| {
        let open_or_live = other.end.is_none() || other.end.as_ref().is_some_and(|(c, _)| *c != Close::Done);
        open_or_live.then(|| other_story_callout(other, improving, shell_ent.clone()))
    });

    let body: AnyElement = match stage {
        PageStage::Starting => run::starting_view(shell, shell_ent.clone()),
        PageStage::Active(s) => run::view(game, shell, s, true, shell_ent.clone()),
        PageStage::After(s) => run::view(game, shell, s, true, shell_ent.clone()),
        PageStage::Before => before::view(game, detail, shell, shell_ent.clone()),
    };

    Stack::new()
        .gap(Spacing::S3)
        .child(page_header(game, detail, &stage, shell, shell_ent.clone()))
        .when_some(other_banner, |s, callout| s.child(callout))
        .child(body)
        .into_any_element()
}

/// L'ultimo lavoro, o quello in corso, di qualunque personaggio (scheda «Potenziamento» della colonna).
pub(in crate::views) fn last(shell_ent: &Entity<Shell>, shell: &Shell) -> AnyElement {
    if let Some(wait) = opening(shell) {
        return wait;
    }
    let Some(game) = &shell.panel.game else {
        return EmptyState::new("Nessun gioco")
            .detail("Nella cartella games/ non c'è un profilo leggibile.")
            .into_any_element();
    };
    if let Loaded::Failed(error) = &game.data.journal {
        return ErrorState::new("Registro spese illeggibile").detail(error.clone()).into_any_element();
    }

    let improving = matches!(shell.panel.activity, Activity::Improving { .. });
    let Some(story) = game.story() else {
        if improving {
            return run::starting_view(shell, shell_ent.clone());
        }
        let go_roles = shell_ent.clone();
        return EmptyState::new("Nessun potenziamento recente")
            .icon(IconName::WandSparkles)
            .detail("Scegli un personaggio e premi «Builda e migliora» per vedere cosa conviene potenziare prima di spendere.")
            .action(
                Button::new("imp-last-go-roles", "Vai ai personaggi")
                    .primary()
                    .icon(IconName::Users)
                    .on_click(move |_, _, cx| {
                        go_roles.update(cx, |s, cx| {
                            s.tab = 0;
                            s.panel.select(None);
                            cx.notify();
                        });
                    }),
            )
            .into_any_element();
    };

    let open_role = story.role.clone();
    let open_shell = shell_ent.clone();
    let who_bar = Card::new().level(Level::Surface).child(
        Row::new()
            .gap(Spacing::S2)
            .items(Items::Center)
            .child(thumb(
                SharedString::from(format!("imp-last-av-{}", story.role)),
                game.icon(|i| &i.roles, &story.role),
                &story.role_name,
                TileSize::Md,
            ))
            .child(
                Stack::new()
                    .grow()
                    .no_min_w()
                    .gap(Spacing::S0)
                    .child(Text::h3(story.role_name.clone()).lines(1))
                    .child(Text::caption(story_subtitle(&story, shell)).ink(Ink::Fg3).lines(1)),
            )
            .child(
                Button::new(SharedString::from(format!("imp-last-open-{}", story.role)), "Apri")
                    .ghost()
                    .size(ButtonSize::Sm)
                    .icon(IconName::ArrowRight)
                    .on_click(move |_, _, cx| {
                        open_shell.update(cx, |s, cx| s.improve_role(&open_role, cx));
                    }),
            ),
    );

    Stack::new()
        .gap(Spacing::S3)
        .child(who_bar)
        .child(run::view(game, shell, &story, false, shell_ent.clone()))
        .into_any_element()
}

enum PageStage<'a> {
    Before,
    Starting,
    Active(&'a Story),
    After(&'a Story),
}

fn page_header(game: &Game, detail: &RoleDetail, stage: &PageStage<'_>, shell: &Shell, shell_ent: Entity<Shell>) -> impl IntoElement {
    let row = &detail.row;
    let back_shell = shell_ent.clone();
    let back_btn = Button::new("imp-back-sheet-top", "Scheda")
        .ghost()
        .size(ButtonSize::Sm)
        .icon(IconName::ArrowLeft)
        .on_click(move |_, _, cx| {
            back_shell.update(cx, |s, cx| {
                s.panel.close_improve();
                cx.notify();
            });
        });

    let badge: AnyElement = match stage {
        PageStage::Before => Pill::new("Prima di partire").tone(Tone::Neutral).icon(IconName::SlidersHorizontal).into_any_element(),
        PageStage::Starting => StatusDot::new("Avvio nel gioco…", Tone::Accent).into_any_element(),
        PageStage::Active(s) => match shell.panel.activity {
            Activity::Improving { stopping: true } => StatusDot::new("Finisco il passo e mi fermo…", Tone::Warn).into_any_element(),
            _ if s.dry => StatusDot::new("Prova in corso · gratis", Tone::Highlight).into_any_element(),
            _ => StatusDot::new("Potenzio nel gioco…", Tone::Accent).into_any_element(),
        },
        PageStage::After(s) => match s.end.as_ref().map(|(c, _)| *c) {
            Some(Close::Done) if s.dry => Pill::new("Prova completata").tone(Tone::Highlight).icon(IconName::FlaskConical).into_any_element(),
            Some(Close::Done) => Pill::new("Concluso").tone(Tone::Ok).icon(IconName::CircleCheck).into_any_element(),
            Some(Close::Open) => Pill::new("Fermato a metà").tone(Tone::Warn).icon(IconName::Pause).into_any_element(),
            Some(Close::Doubt) => Pill::new("Da controllare").tone(Tone::Err).icon(IconName::TriangleAlert).into_any_element(),
            None => Pill::new("In corso").tone(Tone::Accent).into_any_element(),
        },
    };

    let subtitle = match stage {
        PageStage::Before => "Builda e migliora · controlla pezzi, probabilità e tetto prima di spendere",
        PageStage::Starting | PageStage::Active(_) => "Ludus sta lavorando nel gioco vero entro i limiti scelti",
        PageStage::After(s) if s.dry => "Resoconto della prova senza spesa",
        PageStage::After(_) => "Resoconto del lavoro svolto e delle risorse spese",
    };

    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .justify(Justify::Between)
                    .child(back_btn)
                    .child(Frame::new().fixed().child(badge)),
            )
            .child(
                Row::new()
                    .gap(Spacing::S3)
                    .items(Items::Center)
                    .child(thumb(
                        SharedString::from(format!("imp-hd-av-{}", row.id)),
                        game.icon(|i| &i.roles, &row.id),
                        &row.name,
                        TileSize::Md,
                    ))
                    .child(
                        Stack::new()
                            .grow()
                            .no_min_w()
                            .gap(Spacing::S0_5)
                            .child(tagged_line(
                                SharedString::from(format!("imp-hd-el-{}", row.id)),
                                game.icon(|i| &i.role_elements, &row.id),
                                "elemento",
                                Text::h2(row.name.clone()),
                            ))
                            .child(Text::caption(subtitle).ink(Ink::Fg2)),
                    ),
            ),
    )
}

fn other_story_callout(other: &Story, improving: bool, shell_ent: Entity<Shell>) -> Callout {
    let target = other.role.clone();
    let btn = Button::new(SharedString::from(format!("imp-jump-other-{}", other.role)), format!("Apri {}", other.role_name))
        .ghost()
        .size(ButtonSize::Sm)
        .icon(IconName::ArrowRight)
        .on_click(move |_, _, cx| {
            shell_ent.update(cx, |s, cx| s.improve_role(&target, cx));
        });
    if improving || other.end.is_none() {
        Callout::info(format!("Ludus sta già lavorando su {}. Aspetta la fine o fermalo prima di avviarne un altro.", other.role_name))
            .title("Lavoro in corso su un altro personaggio")
            .action(btn)
    } else {
        Callout::warning(format!(
            "Su {} c'è un lavoro rimasto a metà o con un dubbio: va ripreso o chiuso prima di poterne avviare uno nuovo.",
            other.role_name
        ))
        .title("Lavoro aperto su un altro personaggio")
        .action(btn)
    }
}

fn story_subtitle(story: &Story, shell: &Shell) -> &'static str {
    if story.end.is_none() {
        return match shell.panel.activity {
            Activity::Improving { stopping: true } => "In corso · si ferma dopo questo passo",
            _ if story.dry => "Prova in corso · nessuna spesa",
            _ => "Potenziamento in corso nel gioco",
        };
    }
    match story.end.as_ref().map(|(c, _)| *c) {
        Some(Close::Done) if story.dry => "Prova conclusa · nessuna risorsa spesa",
        Some(Close::Done) => "Ultimo lavoro concluso",
        Some(Close::Open) => "Fermato a metà · si può riprendere",
        Some(Close::Doubt) => "Fermato con un dubbio · da controllare",
        None => "In corso",
    }
}

/// Numero intero formattato in modo leggibile (separatore italiano).
pub(super) fn fmt_int(value: u64) -> String {
    ludus_panel::limits::grouped(value)
}

/// Numero decimale compatto con virgola italiana.
pub(super) fn fmt_dec(value: f64) -> String {
    format!("{value:.1}").replace('.', ",")
}

/// Sommario inline dei costi («142.600 Esperienza · 50 Tuner»).
pub(super) fn fmt_cost_inline(costs: &[(String, u64)]) -> String {
    let parts: Vec<String> = costs.iter().filter(|(_, v)| *v > 0).map(|(name, v)| format!("{} {name}", fmt_int(*v))).collect();
    if parts.is_empty() {
        "Nessuna risorsa".to_owned()
    } else {
        parts.join(" · ")
    }
}

/// Secondaria scoperta o cresciuta («Tasso CRIT +6,3%» o «ATT +30»).
pub(super) fn fmt_sub(name: &str, value: f64, percent: bool) -> String {
    if percent {
        format!("{name} +{}%", fmt_dec(value))
    } else {
        format!("{name} +{}", fmt_int(value.round() as u64))
    }
}

/// Pillola con la variazione di punteggio (`+4,2 pt` in verde, invariato in neutro, negativo in rosso).
pub(super) fn delta_pill(delta: f64) -> Pill {
    if delta > 0.05 {
        Pill::new(format!("+{} pt", fmt_dec(delta))).tone(Tone::Ok).mono(true)
    } else if delta < -0.05 {
        Pill::new(format!("{} pt", fmt_dec(delta))).tone(Tone::Err).mono(true)
    } else {
        Pill::new("Invariato").tone(Tone::Neutral)
    }
}
