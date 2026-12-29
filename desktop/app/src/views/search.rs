use kosmos::prelude::*;
use ludus_panel::state::{Activity, Outcome};

use crate::shell::Shell;

pub fn view(shell: &Shell, _: &mut Context<Shell>) -> AnyElement {
    let (Some(game), Activity::Search(s)) = (&shell.panel.game, &shell.panel.activity) else {
        return EmptyState::new("Nessuna ricerca").detail("Si avvia da «Da migliorare», entro i limiti impostati.").into_any_element();
    };
    let (tone, text) = match &s.outcome {
        None => (Tone::Accent, "In corso".to_owned()),
        Some(Outcome::Found { name, score }) => (Tone::Ok, format!("Trovato: {name}, punteggio {score:.0}")),
        Some(Outcome::LimitReached) => (Tone::Warn, "Fermata: il prossimo passo supera un limite.".into()),
        Some(Outcome::NoCandidate) => (Tone::Warn, "Nessun pezzo ha una probabilità sufficiente.".into()),
        Some(Outcome::Stopped) => (Tone::Neutral, "Fermata da te.".into()),
        Some(Outcome::Failed(why)) => (Tone::Err, why.clone()),
    };
    let (piece, chance) = match &s.piece {
        Some(p) => (format!("{} → liv. {}", p.name, p.to), format!("{:.0} %", p.chance * 100.)),
        None => ("—".into(), "—".into()),
    };
    Stack::new()
        .gap(Spacing::S3)
        .child(Text::h3(format!("{} · {}", game.role_name(&s.role), game.label(&s.slot))).lines(1))
        .child(Callout::new(tone).text(text))
        .child(ListRow::new("piece", "Pezzo in lavorazione").value(piece).read_only())
        .child(ListRow::new("chance", "Probabilità di riuscita").value(chance).read_only())
        .child(ListRow::new("target", "Punteggio da raggiungere").value(format!("{:.0}", s.target)).read_only())
        .child(SectionLabel::new("Spesa contro tetto"))
        .child(BudgetBar::new("Pezzi toccati", Some(s.touched as f64), Some(s.limits.max_pieces as f64)).id("touched"))
        .children(s.limits.budget.iter().map(|(id, cap)| {
            let spent = s.spent.get(id).copied().unwrap_or(0);
            BudgetBar::new(game.resource_name(id), Some(spent as f64), Some(*cap as f64)).id(SharedString::from(id.clone()))
        }))
        .into_any_element()
}
