//! La vista grande: barra globale, navigazione tra Personaggi (scheda + ispettore), Piano di farm e Squadre.

mod farm;
mod inspector;
mod kept;
mod lead;
mod need;
mod ranking;
mod roster;
mod scope;
mod sheet;
mod squads;
mod strength;
mod teams;
mod verdicts;

pub(in crate::views) use inspector::preview_card;
pub(in crate::views) use sheet::{disambiguated_stat, format_stat, mode_pills, weapon_owned_pill};

use kosmos::prelude::*;
use ludus_gear::choices::Field;
use ludus_panel::sheet::{Origin, Preview};
use ludus_panel::state::Activity;

use crate::shell::Shell;
use crate::studio::Studio;
use crate::views::tone;

/// La scheda con «Da farmare».
const FARM: usize = 1;
const STUDIO_TABS: [&str; 6] = ["Personaggi", "Piano di farm", "Squadre", "Classifica", "Impostazioni", "Limiti"];

pub fn view(studio: &Studio, window: &mut Window, cx: &mut Context<Studio>) -> AnyElement {
    let shell_ent = studio.shell.clone();
    let shell = studio.shell.read(cx);
    let tab = shell.studio_tab;
    let notice = shell.panel.notice.clone();

    let call = crate::views::calls::banner(&shell.panel, shell_ent.clone(), |s, _, _| s.studio_tab = FARM);

    let body = match tab {
        FARM => farm::view(studio, cx),
        2 => squads::view(studio, cx),
        3 => ranking::view(studio, cx),
        4 => crate::views::settings::studio_view(studio, window, cx),
        5 => crate::views::limits::studio_view(studio, cx),
        _ => workspace(studio, window, cx),
    };

    Stack::new()
        .fill()
        .gap(Spacing::S0)
        .child(topbar(studio, cx))
        .when_some(notice, |s, text| {
            let close_shell = shell_ent.clone();
            let close = IconButton::new("studio-notice-close", IconName::Close, "Chiudi avviso").on_click(move |_, _, cx| {
                close_shell.update(cx, |s, cx| {
                    s.panel.notice = None;
                    cx.notify();
                });
            });
            s.child(Inset::new().pad_x(Spacing::S4).pad_top(Spacing::S2).child(Callout::error(text).action(close)))
        })
        .when_some(call, |s, call| s.child(Inset::new().pad_x(Spacing::S4).pad_top(Spacing::S2).child(call)))
        .child(Frame::new().grow().no_min_h().child(body))
        .into_any_element()
}

/// Barra superiore della vista grande: identità del gioco, cambio vista, storia, ripristino e tema.
fn topbar(studio: &Studio, cx: &mut Context<Studio>) -> impl IntoElement {
    let shell_ent = studio.shell.clone();
    let shell = studio.shell.read(cx);
    let dark = Kosmos::get(cx).palette().dark;
    let has_draft = shell.panel.edit.draft.is_some();
    let can_undo = shell.panel.can_undo();
    let can_redo = shell.panel.can_redo();
    let has_any_choices = shell.panel.choices() != Default::default();
    let headline = shell.panel.headline();
    let game_name = headline.game;
    let search_badge = matches!(shell.panel.activity, Activity::Improving { .. }).then_some((headline.text, tone(headline.mood)));
    let tab = shell.studio_tab.min(STUDIO_TABS.len() - 1);

    let games_bar = (shell.panel.games.len() > 1).then(|| {
        let games = &shell.panel.games;
        let now = shell.panel.opening().or(shell.panel.game.as_ref().map(|g| g.id.as_str())).and_then(|id| games.iter().position(|e| e.id == id)).unwrap_or(usize::MAX);
        let ids: Vec<String> = games.iter().map(|g| g.id.clone()).collect();
        let target = shell_ent.clone();
        Segmented::new("studio-games", games.iter().map(|g| g.name.clone()), now).on_select(move |i, _, cx| {
            let id = ids[i].clone();
            target.update(cx, |s, cx| s.change_game(&id, cx));
        })
    });

    let missing = shell.panel.game.as_ref().map_or(0, |g| g.needs.rows.len());
    let names = STUDIO_TABS.iter().enumerate().map(|(n, name)| if n == FARM && missing > 0 { format!("{name} ({missing})") } else { (*name).to_owned() });
    let tab_shell = shell_ent.clone();
    let tabs = Segmented::new("studio-tabs", names, tab).wrap(true).on_select(move |i, _, cx| {
        tab_shell.update(cx, |s, cx| {
            s.studio_tab = i;
            cx.notify();
        });
    });

    let undo_shell = shell_ent.clone();
    let undo = IconButton::new("studio-undo", IconName::Undo2, "Annulla ultimo passo")
        .enabled(can_undo)
        .on_click(move |_, _, cx| undo_shell.update(cx, |s, cx| s.edit(|p| p.undo(), cx)));

    let redo_shell = shell_ent.clone();
    let redo = IconButton::new("studio-redo", IconName::Redo2, "Ripeti passo annullato")
        .enabled(can_redo)
        .on_click(move |_, _, cx| redo_shell.update(cx, |s, cx| s.edit(|p| p.redo(), cx)));

    let reset_shell = shell_ent.clone();
    let reset_count = shell.panel.choices().roles.len();
    let reset_all = Button::new("studio-reset-all", "Ripristina tutto")
        .ghost()
        .size(ButtonSize::Sm)
        .icon(IconName::RotateCcw)
        .disabled(!has_any_choices)
        .on_click(move |_, window, cx| confirm_reset_all(reset_shell.clone(), reset_count, window, cx));

    let theme_toggle = ThemeToggle::new(dark).on_click(move |window, cx| kosmos::set_dark(!dark, window, cx));

    Inset::new().pad_x(Spacing::S4).pad_top(Spacing::S3).pad_bottom(Spacing::S2).child(
        Card::new().level(Level::Surface).child(
            Row::new()
                .gap(Spacing::S3)
                .items(Items::Center)
                .child(
                    Row::new()
                        .gap(Spacing::S2)
                        .items(Items::Center)
                        .child(IconTile::new(IconName::SlidersHorizontal).tone(Tone::Accent).size(TileSize::Sm))
                        .child(
                            Stack::new()
                                .hug()
                                .gap(Spacing::S0)
                                .child(Text::h3("Ludus").lines(1))
                                .when(games_bar.is_none(), |s| s.child(Text::caption(game_name).ink(Ink::Fg3).lines(1))),
                        ),
                )
                .when_some(games_bar, |r, bar| r.child(bar))
                .child(tabs)
                .when(has_draft, |r| {
                    r.child(Pill::new("Bozza attiva").tone(Tone::Accent).icon(IconName::Sparkles))
                })
                .when_some(search_badge, |r, (text, t)| {
                    r.child(Pill::new(text).tone(t).icon(IconName::Sparkles))
                })
                .child(Spacer::new())
                .child(Row::new().gap(Spacing::S1).items(Items::Center).child(undo).child(redo))
                .child(reset_all)
                .child(theme_toggle),
        ),
    )
}

/// Area principale della vista Personaggi: roster a sinistra, scheda editabile al centro, ispettore vivo a destra.
/// L'ispettore si apre anche senza personaggio selezionato quando c'è una bozza attiva (es. cambio scelta etichette).
fn workspace(studio: &Studio, window: &mut Window, cx: &mut Context<Studio>) -> AnyElement {
    let panel = &studio.shell.read(cx).panel;
    let show_inspector = panel.detail.is_some() || panel.preview() != Preview::Nothing;
    Row::new()
        .fill()
        .pad_x(Spacing::S4)
        .pad_bottom(Spacing::S4)
        .pad_top(Spacing::S2)
        .gap(Spacing::S4)
        .child(Frame::new().w(Extent::Units(78)).fixed().fill_h().child(roster::view(studio, cx)))
        .child(Frame::new().grow().no_min_w().fill_h().child(sheet::view(studio, window, cx)))
        .when(show_inspector, |r| {
            r.child(Frame::new().w(Extent::Units(98)).fixed().fill_h().child(inspector::view(studio, cx)))
        })
        .into_any_element()
}

/// Pillola semantica per la provenienza di un valore (`Origin`).
pub(in crate::views) fn origin_pill(origin: Origin) -> Pill {
    let (tone, icon) = match origin {
        Origin::Guide => (Tone::Neutral, IconName::BookOpen),
        Origin::Calculated => (Tone::Highlight, IconName::Cpu),
        Origin::Yours => (Tone::Accent, IconName::Pencil),
        Origin::Silent => (Tone::Unknown, IconName::CircleDashed),
    };
    Pill::new(origin.label()).tone(tone).icon(icon)
}

/// Nota compatta con il valore precedente, mostrata solo quando un campo è stato modificato.
pub(in crate::views) fn was_note(label: String) -> Text {
    Text::caption(format!("prima: {label}")).ink(Ink::Fg3)
}

/// Pulsante compatto per riportare un singolo campo al valore calcolato.
pub(super) fn reset_field_button(id: impl Into<ElementId>, field: Field, shell: Entity<Shell>) -> IconButton {
    IconButton::new(id, IconName::RotateCcw, "Riporta questo valore al principio").on_click(move |_, _, cx| {
        let f = field.clone();
        shell.update(cx, |s, cx| s.edit(|p| p.reset(&f), cx));
    })
}

/// Conferma obbligatoria per riportare un intero personaggio al principio (elimina anche le altre modalità).
pub(super) fn confirm_reset_role(shell: Entity<Shell>, role_name: String, extra_modes: usize, window: &mut Window, cx: &mut App) {
    let mut consequences = vec!["Tutti i set, principali, pesi, armi e soglie tornano ai valori calcolati.".to_owned()];
    if extra_modes > 0 {
        let label = if extra_modes == 1 {
            "1 modalità aggiuntiva verrà rimossa.".to_owned()
        } else {
            format!("{extra_modes} modalità aggiuntive verranno rimosse.")
        };
        consequences.push(label);
    }
    consequences.push("L'azione crea una bozza da salvare o scartare.".to_owned());
    let spec = overlays::Confirm::new(format!("Ripristinare {role_name}?"))
        .detail("Il personaggio torna com'era al principio, con una sola modalità.")
        .consequences(consequences)
        .confirm_label("Ripristina personaggio")
        .cancel_label("Annulla")
        .danger();
    overlays::open_confirm(window, cx, spec, move |_, cx| {
        shell.update(cx, |s, cx| s.edit(|p| p.reset_role(), cx));
    });
}

/// Conferma obbligatoria per azzerare tutte le scelte del gioco aperto.
pub(super) fn confirm_reset_all(shell: Entity<Shell>, touched_roles: usize, window: &mut Window, cx: &mut App) {
    let roles_text = match touched_roles {
        0 => "Le etichette tornano a contare tutti i personaggi del gioco.".to_owned(),
        1 => "1 personaggio personalizzato tornerà al calcolo.".to_owned(),
        n => format!("{n} personaggi personalizzati torneranno al calcolo."),
    };
    let spec = overlays::Confirm::new("Ripristinare tutte le scelte del gioco?")
        .detail("Ogni modifica personalizzata e ogni modalità aggiunta in questo gioco verrà rimossa.")
        .consequences([roles_text, "L'azione crea una bozza: potrai vederne l'effetto prima di salvare.".to_owned()])
        .confirm_label("Ripristina tutto")
        .cancel_label("Annulla")
        .danger();
    overlays::open_confirm(window, cx, spec, move |_, cx| {
        shell.update(cx, |s, cx| s.edit(|p| p.reset_all(), cx));
    });
}
