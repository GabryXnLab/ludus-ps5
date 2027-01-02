//! Stampa gli obiettivi: `goals <profile.json> <catalog.json> <goal_guides.json> <inventory.json|-> [--attempts N] [--parts]
//! "Personaggio=Arma"…`. Solo lettura: nessun punteggio né etichetta li usa ancora.

use std::process::ExitCode;

use ludus_gear::goal::{current, goal, wanted, Effort, GoalGuide, Target};
use ludus_gear::{store, Catalog, GameProfile, Gear, Inventory};

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

fn shown(target: &Target) -> String {
    target.value.as_ref().map_or_else(|_| "—".into(), |v| format!("{v:.1}"))
}

fn run() -> Result<(), String> {
    let (mut effort, mut parts, mut free) = (Effort::default(), false, Vec::new());
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--attempts" => effort.attempts = args.next().and_then(|n| n.parse().ok()).filter(|n| *n > 0).ok_or("--attempts vuole un numero")?,
            "--parts" => parts = true,
            _ => free.push(arg),
        }
    }
    let [profile, catalog, guides, inventory, wanted_roles @ ..] = free.as_slice() else {
        return Err("servono profilo, catalogo, guide, inventario (o -) e «Personaggio=Arma»".into());
    };
    let profile = GameProfile::parse(&read(profile)?)?;
    let catalog: Catalog = serde_json::from_str(&read(catalog)?).map_err(|e| format!("catalogo: {e}"))?;
    let guides: Vec<GoalGuide> = serde_json::from_str(&read(guides)?).map_err(|e| format!("guide: {e}"))?;
    let bases = catalog.bases.as_ref().ok_or("il catalogo non ha le basi: va rigenerato")?;
    let inventory = if inventory == "-" { None } else { store::load(inventory.as_ref())? }.unwrap_or_else(Inventory::default);
    for pair in wanted_roles {
        let (name, arm) = pair.split_once('=').ok_or_else(|| format!("«{pair}»: manca «=Arma»"))?;
        let role = catalog.roles.iter().find(|r| r.name == name).ok_or_else(|| format!("{name}: assente dal catalogo"))?;
        let weapon = catalog.weapons.iter().find(|w| w.name == arm).ok_or_else(|| format!("{arm}: assente dal catalogo"))?;
        println!("\n{name} con {arm}, entrambi al livello {}; {} pezzi provati per posto", bases.level, effort.attempts);
        let Some(guide) = guides.iter().find(|g| g.role == role.id) else {
            println!("  nessuna guida");
            continue;
        };
        println!("  {}\n  accettate: {}", guide.source, guide.priority.iter().map(|t| t.join(" = ")).collect::<Vec<_>>().join(" > "));
        println!("  set: {:?}; soglie: {:?}; assenti: {:?}", guide.sets, guide.floors, guide.missing);
        let goal = match goal(&profile, bases, guide, &weapon.id, effort) {
            Ok(goal) => goal,
            Err(why) => {
                println!("  obiettivo assente: {why}");
                continue;
            }
        };
        println!("  principali: {}", goal.mains.iter().map(|(s, m)| format!("{s} {m}")).collect::<Vec<_>>().join(", "));
        println!("  tiri attesi: {}", goal.rolls.iter().filter(|(_, n)| **n >= 0.05).map(|(s, n)| format!("{s} {n:.1}")).collect::<Vec<_>>().join(", "));
        let read = inventory.roles.iter().find(|r| r.id == role.id);
        let at_top = read.is_some_and(|r| ["level", "weapon"].iter().all(|t| r.tracks.get(*t) == Some(&bases.level)));
        let worn: Vec<&Gear> = inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&role.id)).collect();
        let now = (at_top && !worn.is_empty()).then(|| current(&profile, bases, &role.id, &weapon.id, &worn, &wanted(bases, guide)));
        for (i, t) in goal.targets.iter().enumerate() {
            println!("  {:<11} obiettivo {:>8}   ora, coi nodi tutti presi {:>8}", t.stat, shown(t), now.as_ref().map_or("—".into(), |n| shown(&n[i])));
            for why in [Some(t), now.as_ref().map(|n| &n[i])].into_iter().flatten().filter_map(|t| t.value.as_ref().err()) {
                println!("      assente: {why}");
            }
            for p in t.parts.iter().filter(|_| parts) {
                println!("      {:>8.2} {} ({})", p.value, p.stat, p.from);
            }
        }
        goal.notes.iter().for_each(|n| println!("  nota: {n}"));
    }
    Ok(())
}

fn main() -> ExitCode {
    run().map_or_else(|e| { eprintln!("{e}"); ExitCode::FAILURE }, |()| ExitCode::SUCCESS)
}
