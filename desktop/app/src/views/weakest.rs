use kosmos::prelude::*;

use super::{score_pill, tagged, thumb};
use crate::shell::Shell;

pub fn view(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    if let Some(wait) = super::opening(shell) {
        return wait;
    }
    let Some(game) = shell.panel.game.as_ref().filter(|g| !g.weakest.is_empty()) else {
        return EmptyState::new("Nessun pezzo da confrontare").detail("Servono i pezzi letti dal gioco e le guide del catalogo.").into_any_element();
    };
    let rows = &game.weakest;
    Stack::new()
        .gap(Spacing::S1)
        .child(Text::caption("I pezzi peggiori fra tutti i personaggi: da qui conviene cominciare.").ink(Ink::Fg2))
        .children(rows.iter().enumerate().map(|(i, w)| {
            let search = shell.panel.search_for(w);
            let button = Button::new(("search", i), "Cerca").size(ButtonSize::Sm).on_click(cx.listener(move |s, _, _, cx| {
                if let Some(search) = search.clone() {
                    s.tab = 2;
                    s.send(search, cx);
                }
            }));
            let role = tagged(("weak-role", i), game.icon(|i| &i.roles, &w.role), &w.role_name, score_pill(Some(w.score)));
            ListRow::new(("weak", i), w.piece.clone())
                .leading(thumb(("weak-gear", i), game.icon(|i| &i.gear, &w.piece), &w.piece, TileSize::Md))
                .detail(format!("{} · {}", w.role_name, w.slot_name))
                .trailing(Row::new().gap(Spacing::S2).items(Items::Center).child(role).child(button))
                .read_only()
        }))
        .into_any_element()
}
