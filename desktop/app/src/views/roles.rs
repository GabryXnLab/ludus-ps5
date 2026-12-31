use kosmos::prelude::*;
use ludus_panel::Loaded;

use super::{score_pill, tagged, tagged_line, thumb};
use crate::shell::Shell;

pub fn view(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    if let Some(wait) = super::opening(shell) {
        return wait;
    }
    let Some(game) = &shell.panel.game else {
        return EmptyState::new("Nessun gioco").detail("Nella cartella games/ non c'è un profilo leggibile.").into_any_element();
    };
    if let Some(detail) = &shell.panel.detail {
        return super::role::view(shell, game, detail, cx);
    }
    match &game.data.inventory {
        Loaded::Failed(error) => ErrorState::new("Inventario illeggibile").detail(error.clone()).into_any_element(),
        Loaded::Missing => EmptyState::new("Personaggi non ancora letti").detail("Compaiono dopo la prima lettura dal gioco.").into_any_element(),
        Loaded::Ready(_) => Stack::new()
            .gap(Spacing::S1)
            .children(game.roles.iter().map(|r| {
                let [worn, scores] = r.lines();
                let worst = r.worst.as_ref().map(|(name, s)| {
                    let text = Text::caption(format!("peggiore: {name} ({s:.0})")).ink(Ink::Fg3);
                    tagged_line(SharedString::from(format!("worst-{}", r.id)), game.icon(|i| &i.gear, name), "pezzo", text)
                });
                let element = game.icon(|i| &i.role_elements, &r.id);
                let id = r.id.clone();
                ListRow::new(SharedString::from(r.id.clone()), r.name.clone())
                    .leading(thumb(SharedString::from(format!("role-{}", r.id)), game.icon(|i| &i.roles, &r.id), &r.name, TileSize::Md))
                    .below(Stack::new().gap(Spacing::S0_5).child(Text::caption(worn).ink(Ink::Fg3)).child(Text::caption(scores).ink(Ink::Fg3)).children(worst))
                    .trailing(tagged(SharedString::from(format!("element-{}", r.id)), element, "elemento", score_pill(r.total)))
                    .chevron(true)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.panel.select(Some(&id));
                        cx.notify();
                    }))
            }))
            .into_any_element(),
    }
}
