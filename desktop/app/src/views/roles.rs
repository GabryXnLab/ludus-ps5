use kosmos::prelude::*;
use ludus_panel::Loaded;
use ludus_panel::state::{Game, PieceRow, Plan, RoleDetail, Trust};

use super::{score_pill, tagged, tagged_line, thumb};
use crate::shell::Shell;

pub fn view(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    let Some(game) = &shell.panel.game else {
        return EmptyState::new("Nessun gioco").detail("Nella cartella games/ non c'è un profilo leggibile.").into_any_element();
    };
    if let Some(detail) = &shell.panel.detail {
        return role(game, detail, cx);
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
                    .detail(worn)
                    .below(Stack::new().gap(Spacing::S0_5).child(Text::caption(scores).ink(Ink::Fg3)).children(worst))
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

fn role(game: &Game, detail: &RoleDetail, cx: &mut Context<Shell>) -> AnyElement {
    let back = IconButton::new("back", IconName::ArrowLeft, "Tutti i personaggi").on_click(cx.listener(|s, _, _, cx| {
        s.panel.select(None);
        cx.notify();
    }));
    let row = &detail.row;
    let [worn, scores] = row.lines();
    Stack::new()
        .gap(Spacing::S3)
        .child(
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .child(back)
                .child(thumb("head", game.icon(|i| &i.roles, &row.id), &row.name, TileSize::Md))
                .child(
                    Frame::new()
                        .grow()
                        .no_min_w()
                        .child(tagged_line("head-element", game.icon(|i| &i.role_elements, &row.id), "elemento", Text::h3(row.name.clone()))),
                )
                .child(score_pill(row.total)),
        )
        .child(Text::caption(scores).ink(Ink::Fg2))
        .when_some(detail.weapon.as_ref(), |s, (id, name)| {
            s.child(ListRow::new("weapon", name.clone()).leading(thumb("weapon-icon", game.icon(|i| &i.weapons, id), name, TileSize::Md)).detail("Arma").read_only())
        })
        .child(guide(game, detail))
        .child(SectionLabel::new("Pezzi, dal peggiore"))
        .child(Text::caption(worn).ink(Ink::Fg2))
        .when(detail.pieces.is_empty(), |s| s.child(Text::caption("Nessun pezzo letto").ink(Ink::Fg3)))
        .children(detail.pieces.iter().map(|p| piece(game, p)))
        .child(SectionLabel::new("Cosa manca"))
        .child(plan(game, detail.plan.as_ref()))
        .into_any_element()
}

fn guide(game: &Game, detail: &RoleDetail) -> AnyElement {
    let Some(g) = &detail.guide else {
        return Callout::info("Nessuna guida per questo personaggio: i pezzi non hanno un punteggio.").into_any_element();
    };
    let sets = g.sets.iter().enumerate().map(|(i, set)| tagged(("guide-set", i), game.icon(|i| &i.sets, set), set, Text::caption(set.clone()).ink(Ink::Fg2)));
    let mains = g.mains.iter().enumerate().map(|(n, (slot, m))| {
        Cluster::new().gap(Spacing::S2).child(Text::caption(format!("{slot}:")).ink(Ink::Fg3)).children(m.iter().enumerate().map(|(i, (id, name))| {
            tagged(SharedString::from(format!("guide-main-{n}-{i}")), game.icon(|i| &i.stats, id), name, Text::caption(name.clone()).ink(Ink::Fg3))
        }))
    });
    Stack::new()
        .gap(Spacing::S1)
        .child(Text::caption(format!("Guida ({})", g.source)).ink(Ink::Fg2))
        .child(Cluster::new().gap(Spacing::S2).children(sets))
        .children(mains)
        .into_any_element()
}

fn piece(game: &Game, p: &PieceRow) -> impl IntoElement + use<> {
    let key = |what: &str| SharedString::from(format!("{what}-{}", p.id));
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
                    .child(thumb(key("gear"), game.icon(|i| &i.gear, &p.name), &p.name, TileSize::Md))
                    .child(Frame::new().grow().no_min_w().child(Text::body(p.name.clone()).lines(1)))
                    .child(Text::caption(format!("{} · liv. {} di {level}", p.slot, p.level)).ink(Ink::Fg3))
                    .child(score_pill(p.score)),
            )
            .child(
                Cluster::new()
                    .gap(Spacing::S2)
                    .child(tagged(key("main"), game.icon(|i| &i.stats, &p.main_id), &p.main, check(&p.main, p.main_ok)))
                    .child(tagged(key("set"), game.icon(|i| &i.sets, &p.set), &p.set, check(&p.set, p.set_ok))),
            )
            .child(Text::caption(if subs.is_empty() { "secondarie —".into() } else { subs.join(" · ") }).ink(Ink::Fg2)),
    )
}

fn plan(game: &Game, plan: Option<&Plan>) -> AnyElement {
    let stamina = &game.data.profile.stamina.name;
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
        .when(!done, |s| s.child(StatRow::new().stat(Stat::new(energy, stamina.clone())).stat(Stat::new(days, "Giorni"))))
        .when(plan.trust == Trust::Rough, |s| s.child(Text::caption("Quanto possiedi non è stato letto: si conta tutto il fabbisogno.").ink(Ink::Fg3)))
        .when(!plan.unread.is_empty(), |s| s.child(Text::caption(format!("Non letti, quindi non contati: {}", plan.unread.join(", "))).tone(Tone::Warn)))
        .children(plan.needs.iter().enumerate().map(|(i, n)| {
            let energy = n.stamina.map_or("—".into(), |s| format!("{s} {stamina}"));
            ListRow::new(("need", i), n.name.clone())
                .leading(thumb(("need-icon", i), game.icon(|i| &i.resources, &n.id), &n.name, TileSize::Sm))
                .detail(format!("{} · {energy}", n.place.as_deref().unwrap_or("luogo —")))
                .value(format!("{}{}", if n.owned_known { "" } else { "fino a " }, format_number_in(n.missing as f64, 0, None, ',')))
                .read_only()
        }))
        .into_any_element()
}
