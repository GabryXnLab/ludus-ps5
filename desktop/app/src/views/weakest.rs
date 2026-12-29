use kosmos::prelude::*;

use super::score_pill;
use crate::shell::Shell;

pub fn view(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    let rows = shell.panel.game.as_ref().map_or(&[][..], |g| &g.weakest);
    if rows.is_empty() {
        return EmptyState::new("Nessun pezzo da confrontare").detail("Servono i pezzi letti dal gioco e le guide del catalogo.").into_any_element();
    }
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
            ListRow::new(("weak", i), w.piece.clone())
                .detail(format!("{} · {}", w.role_name, w.slot_name))
                .trailing(Row::new().gap(Spacing::S2).items(Items::Center).child(score_pill(Some(w.score))).child(button))
                .read_only()
        }))
        .into_any_element()
}
