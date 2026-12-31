use kosmos::prelude::*;
use ludus_gear::upgrade::Limits;

use super::thumb;
use crate::shell::Shell;

/// Cursori e non campi: la finestra non prende la tastiera.
pub fn view(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    if let Some(wait) = super::opening(shell) {
        return wait;
    }
    let Some(game) = &shell.panel.game else {
        return EmptyState::new("Nessun gioco").into_any_element();
    };
    let l = &game.limits;
    let caps: Vec<Stack> = game.caps().into_iter().map(|(id, name, cap, top)| {
        // Quaranta tacche: mezzo pezzo intero l'una.
        let key = id.clone();
        let key_of_icon = id.clone();
        let slider = slider(SharedString::from(id), &name, cap as f32, top as f32, (top as f32 / 40.).max(1.), cx, move |l, v| {
            l.budget.insert(key.clone(), v as u64);
        });
        let icon = game.icon(|i| &i.resources, &key_of_icon);
        let icon = thumb(SharedString::from(format!("cap-{key_of_icon}")), icon, &name, TileSize::Sm);
        line(Some(icon), name, format_number_in(cap as f64, 0, None, ','), slider)
    }).collect();
    let pieces = slider("max-pieces".into(), "Pezzi massimi", l.max_pieces as f32, 50., 1., cx, |l, v| l.max_pieces = v as usize);
    let chance = slider("min-chance".into(), "Probabilità minima", l.min_chance as f32 * 100., 100., 1., cx, |l, v| l.min_chance = f64::from(v) / 100.);
    Stack::new()
        .gap(Spacing::S4)
        .child(Text::caption("Valgono per ogni ricerca, dalla prossima: al primo limite raggiunto si ferma.").ink(Ink::Fg2))
        .child(SectionLabel::new("Tetto di spesa"))
        .children(caps)
        .child(SectionLabel::new("Prudenza"))
        .child(line(None, "Pezzi massimi".into(), l.max_pieces.to_string(), pieces))
        .child(line(None, "Probabilità minima".into(), format!("{:.0} %", l.min_chance * 100.), chance))
        .into_any_element()
}

fn line(icon: Option<AnyElement>, name: String, value: String, slider: ControlledSlider) -> Stack {
    Stack::new()
        .gap(Spacing::S1)
        .child(
            Row::new()
                .gap(Spacing::S2)
                .items(Items::Center)
                .when_some(icon, |row, icon| row.child(icon))
                .child(Frame::new().grow().no_min_w().child(Text::body(name)))
                .child(Text::numeric(value).ink(Ink::Fg2)),
        )
        .child(slider)
}

fn slider(id: SharedString, name: &str, value: f32, top: f32, step: f32, cx: &mut Context<Shell>, set: impl Fn(&mut Limits, f32) + 'static) -> ControlledSlider {
    let (moving, released) = (cx.entity(), cx.entity());
    ControlledSlider::new(id, value)
        .range(0., top)
        .step(step)
        .label(name.to_owned())
        .on_change(move |v, _, cx| moving.update(cx, |s, cx| s.change_limits(|l| set(l, v), cx)))
        .on_release(move |_, _, cx| released.update(cx, |s, cx| s.save_limits(cx)))
}
