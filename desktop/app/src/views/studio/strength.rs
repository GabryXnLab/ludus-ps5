//! Impostazione di gioco: come la forza dei membri fa quella della squadra (`TeamStrength`). Sta nella vista Squadre, dove si legge la forza.

use kosmos::prelude::*;
use ludus_gear::choices::TeamStrength;
use ludus_panel::sheet::{Origin, Preview};

use super::{origin_pill, preview_card, was_note};
use crate::shell::Shell;

const ALL: [TeamStrength; 2] = [TeamStrength::MainHalf, TeamStrength::Even];

fn label(by: TeamStrength) -> &'static str {
    match by {
        TeamStrength::MainHalf => "L'attaccante principale conta metà",
        TeamStrength::Even => "Media di tutti",
    }
}

fn detail(by: TeamStrength) -> &'static str {
    match by {
        TeamStrength::MainHalf => "Metà della forza viene dall'attaccante principale, l'altra metà dai compagni insieme: con un attaccante debole la squadra scende.",
        TeamStrength::Even => "Ogni membro pesa uguale: compagni forti possono nascondere un attaccante debole.",
    }
}

/// Il selettore e, se la bozza cambia qualcosa, l'anteprima con Salva e Scarta: questa vista non ha l'ispettore.
pub fn control(shell: &Shell, ent: Entity<Shell>) -> AnyElement {
    let Some(game) = &shell.panel.game else { return Frame::new().into_any_element() };
    let (saved, shown) = (game.team_strength(), shell.panel.choices().team_strength);
    let readable = game.book();
    let preview = shell.panel.preview();
    let chosen = ALL.iter().position(|b| *b == shown).unwrap_or_default();
    let pick = ent.clone();

    let status = Row::new()
        .gap(Spacing::S2)
        .items(Items::Center)
        .when(shown != saved, |r| r.child(was_note(label(saved).to_owned())).child(Pill::new("In bozza").tone(Tone::Accent).icon(IconName::Sparkles)))
        .when(shown == saved && saved != TeamStrength::default(), |r| r.child(origin_pill(Origin::Yours)))
        .when(shown == saved && saved == TeamStrength::default(), |r| r.child(Pill::new("Di partenza").tone(Tone::Neutral).icon(IconName::ShieldCheck)));

    let card = Card::new().child(
        Stack::new()
            .gap(Spacing::S2)
            .child(Row::new().gap(Spacing::S3).items(Items::Center).child(Frame::new().grow().no_min_w().child(SectionLabel::new("Come si conta la forza di una squadra"))).child(Frame::new().fixed().child(status)))
            .when_some(readable.as_ref().err().cloned(), |s, error| s.child(Callout::error(error).title("Impossibile cambiare la scelta")))
            .when(readable.is_ok(), |s| {
                s.child(Row::new().child(Segmented::new("team-strength", ALL.map(label), chosen).wrap(true).on_select(move |n, _, cx| {
                    pick.update(cx, |s, cx| s.edit(|p| p.set_team_strength(ALL[n]), cx));
                })))
            })
            .child(Text::caption(detail(shown)).ink(Ink::Fg2)),
    );
    Stack::new().gap(Spacing::S4).child(card).when(preview != Preview::Nothing, |s| s.child(preview_card(game, &preview, "", shell.panel.can_save(), ent))).into_any_element()
}
