use kosmos::prelude::*;
use ludus_panel::Loaded;
use ludus_panel::state::{PieceRow, Plan, RoleDetail, Trust};

use super::{points, score_pill};
use crate::shell::Shell;

pub fn view(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    let Some(game) = &shell.panel.game else {
        return EmptyState::new("Nessun gioco").detail("Nella cartella games/ non c'è un profilo leggibile.").into_any_element();
    };
    if let Some(detail) = &shell.panel.detail {
        return role(detail, &game.data.profile.stamina.name, cx);
    }
    match &game.data.inventory {
        Loaded::Failed(error) => ErrorState::new("Inventario illeggibile").detail(error.clone()).into_any_element(),
        Loaded::Missing => EmptyState::new("Personaggi non ancora letti").detail("Compaiono dopo la prima lettura dal gioco.").into_any_element(),
        Loaded::Ready(_) => Stack::new()
            .gap(Spacing::S1)
            .children(game.roles.iter().map(|r| {
                let worst = r.worst.as_ref().map_or("pezzo peggiore —".into(), |(name, s)| format!("peggiore: {name} ({s:.0})"));
                let id = r.id.clone();
                ListRow::new(SharedString::from(r.id.clone()), r.name.clone())
                    .detail(format!("crescita {} · equipaggiamento {}", points(r.growth), points(r.gear)))
                    .below(Text::caption(worst).ink(Ink::Fg3).lines(1))
                    .trailing(score_pill(r.total))
                    .chevron(true)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.panel.select(Some(&id));
                        cx.notify();
                    }))
            }))
            .into_any_element(),
    }
}

fn role(detail: &RoleDetail, stamina: &str, cx: &mut Context<Shell>) -> AnyElement {
    let back = IconButton::new("back", IconName::ArrowLeft, "Tutti i personaggi").on_click(cx.listener(|s, _, _, cx| {
        s.panel.select(None);
        cx.notify();
    }));
    let row = &detail.row;
    Stack::new()
        .gap(Spacing::S3)
        .child(
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .child(back)
                .child(Frame::new().grow().no_min_w().child(Text::h3(row.name.clone()).lines(1)))
                .child(score_pill(row.total)),
        )
        .child(Text::caption(format!("crescita {} · equipaggiamento {}", points(row.growth), points(row.gear))).ink(Ink::Fg2))
        .child(guide(detail))
        .child(SectionLabel::new("Pezzi, dal peggiore"))
        .when(detail.pieces.is_empty(), |s| s.child(Text::caption("Nessun pezzo letto").ink(Ink::Fg3)))
        .children(detail.pieces.iter().map(piece))
        .child(SectionLabel::new("Cosa manca"))
        .child(plan(detail.plan.as_ref(), stamina))
        .into_any_element()
}

fn guide(detail: &RoleDetail) -> AnyElement {
    let Some(g) = &detail.guide else {
        return Callout::info("Nessuna guida per questo personaggio: i pezzi non hanno un punteggio.").into_any_element();
    };
    let mains = g.mains.iter().map(|(slot, m)| format!("{slot}: {}", m.join(" o ")));
    Stack::new()
        .gap(Spacing::S1)
        .child(Text::caption(format!("Guida ({}): {}", g.source, g.sets.join(" o "))).ink(Ink::Fg2))
        .children(mains.map(|m| Text::caption(m).ink(Ink::Fg3)))
        .into_any_element()
}

fn piece(p: &PieceRow) -> impl IntoElement + use<> {
    let level = p.max_level.map_or("—".into(), |max| max.to_string());
    let subs: Vec<String> = p.subs.iter().map(|(name, v, percent)| format!("{name} {}", format_number_in(*v, usize::from(*percent), percent.then_some("%"), ','))).collect();
    let check = |label: &str, ok: Option<bool>| {
        let (tone, icon) = match ok {
            None => (Tone::Unknown, None),
            Some(true) => (Tone::Ok, Some(IconName::Check)),
            Some(false) => (Tone::Warn, Some(IconName::Close)),
        };
        Pill::new(label.to_owned()).tone(tone).when_some(icon, |p, i| p.icon(i))
    };
    Card::new().level(Level::Surface).child(
        Stack::new()
            .gap(Spacing::S2)
            .child(
                Row::new()
                    .gap(Spacing::S2)
                    .items(Items::Center)
                    .child(Frame::new().grow().no_min_w().child(Text::body(p.name.clone()).lines(1)))
                    .child(Text::caption(format!("{} · liv. {} di {level}", p.slot, p.level)).ink(Ink::Fg3))
                    .child(score_pill(p.score)),
            )
            .child(Cluster::new().gap(Spacing::S1).child(check(&p.main, p.main_ok)).child(check(&p.set, p.set_ok)))
            .child(Text::caption(if subs.is_empty() { "secondarie —".into() } else { subs.join(" · ") }).ink(Ink::Fg2)),
    )
}

fn plan(plan: Option<&Plan>, stamina: &str) -> AnyElement {
    let Some(plan) = plan else {
        return Text::caption("— (il catalogo non ha i costi di questo personaggio)").ink(Ink::Fg3).into_any_element();
    };
    let about = match plan.trust {
        Trust::Exact => "",
        Trust::AtLeast => "almeno ",
        Trust::Rough => "circa ",
    };
    let energy = plan.stamina.map_or("—".into(), |s| format!("{about}{}", format_number_in(s as f64, 0, None, ',')));
    let days = plan.days.map_or("—".into(), |d| format!("{about}{}", format_number_in(d, 1, None, ',')));
    let done = plan.needs.is_empty() && plan.unread.is_empty();
    Stack::new()
        .gap(Spacing::S1)
        .when(done, |s| s.child(Text::caption("Niente: tutto al massimo.").tone(Tone::Ok)))
        .when(!done, |s| s.child(StatRow::new().stat(Stat::new(energy, stamina.to_owned())).stat(Stat::new(days, "Giorni"))))
        .when(plan.trust == Trust::Rough, |s| s.child(Text::caption("Quanto possiedi non è stato letto: si conta tutto il fabbisogno.").ink(Ink::Fg3)))
        .when(!plan.unread.is_empty(), |s| s.child(Text::caption(format!("Non letti, quindi non contati: {}", plan.unread.join(", "))).tone(Tone::Warn)))
        .children(plan.needs.iter().enumerate().map(|(i, n)| {
            let energy = n.stamina.map_or("—".into(), |s| format!("{s} {stamina}"));
            ListRow::new(("need", i), n.name.clone())
                .detail(format!("{} · {energy}", n.place.as_deref().unwrap_or("luogo —")))
                .value(format!("{}{}", if n.owned_known { "" } else { "fino a " }, format_number_in(n.missing as f64, 0, None, ',')))
                .read_only()
        }))
        .into_any_element()
}
