use ludus_gear::build::{Builds, Group, Plan};
use ludus_gear::{GameProfile, Gear};
use ludus_panel::data::Loaded;
use ludus_panel::{Panel, demo};

/// Il dettaglio di un personaggio con un pezzo libero a livello 0, migliore di quello che indossa.
fn panel(composed: bool) -> Panel {
    let mut data = demo::data(GameProfile::parse(include_str!("../fixtures/profile.json")).unwrap());
    let slots = vec!["testa".to_owned(), "mani".to_owned()];
    let group = Group { slots: slots.clone(), plans: vec![Plan { pieces: vec![2], worth: 1.0 }] };
    data.profile.builds = composed.then(|| Builds { frames: vec![slots], groups: vec![group] });
    let Loaded::Ready(inventory) = &mut data.inventory else { unreachable!() };
    inventory.roles.retain(|r| r.id == "r1");
    inventory.gear.retain(|g| g.id == "g11");
    let fresh = Gear { id: "nuovo".into(), name: "Pezzo nuovo".into(), slot: "testa".into(), level: 0, subs: vec![], equipped_by: None, ..inventory.gear[0].clone() };
    inventory.gear.push(fresh);
    let mut panel = Panel::default();
    panel.open("prova", Ok(data));
    panel.select(Some("r1"));
    panel
}

#[test]
fn the_proposal_lists_only_what_changes_and_says_what_must_be_leveled() {
    let build = panel(true).build().unwrap();
    assert_eq!(build.changes.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Pezzo nuovo"]);
    assert!(build.then > build.now && build.changes[0].score.is_some_and(|s| s > 0.0), "{build:?}");
    assert_eq!(build.summary(), "Un pezzo da cambiare · 1 da potenziare, punteggio medio atteso");
    assert_eq!(panel(false).build(), None, "senza regole di composizione non si propone nulla");
}
