//! Per quali personaggi si giudica: la scelta fra i posseduti e tutti quelli del gioco, dalla bozza all'annulla.

use ludus_gear::GameProfile;
use ludus_gear::choices::Scope;
use ludus_panel::data::{GameData, Loaded};
use ludus_panel::sheet::Preview;
use ludus_panel::{Panel, demo};

/// Il quinto personaggio non è posseduto, ed è il solo a volere «Set quattro».
fn data() -> GameData {
    let mut data = demo::data(GameProfile::parse(include_str!("../fixtures/profile.json")).unwrap());
    let (Loaded::Ready(catalog), Loaded::Ready(inventory)) = (&mut data.catalog, &mut data.inventory) else { panic!() };
    let last = catalog.roles.last().unwrap().id.clone();
    inventory.roles.retain(|r| r.id != last);
    inventory.gear.retain(|g| g.equipped_by.as_ref() != Some(&last));
    catalog.guides.iter_mut().filter(|g| g.role == last).for_each(|g| g.sets = vec!["Set quattro".into()]);
    data.book = Loaded::Missing;
    data
}

fn compute(panel: &mut Panel) {
    let outcome = panel.job().unwrap().run();
    if panel.computed(outcome) {
        panel.save(|_, _| Ok(()));
    }
}

#[test]
fn choosing_only_mine_shows_what_would_be_discarded_then_is_saved_and_undone() {
    let mut p = Panel::default();
    p.open("prova", Ok(data()));
    let seen = |p: &Panel| p.game.as_ref().map(|g| (g.scope(), g.verdicts.discard)).unwrap();
    let (start, all) = seen(&p);
    assert_eq!((start, p.game.as_ref().unwrap().cast()), (Scope::All, (4, 5)));
    let builds = p.game.as_ref().unwrap().proposals.clone();

    p.set_scope(Scope::Owned);
    compute(&mut p);
    let Preview::Ready(effect) = p.preview() else { panic!() };
    assert!(effect.discard > 0 && effect.lock == 0 && effect.builds.is_empty(), "{effect:?}");
    assert_eq!((seen(&p), p.choices().scope), ((Scope::All, all), Scope::Owned), "finché è una bozza non cambia niente");
    p.save(|_, _| Ok(()));
    assert_eq!(seen(&p), (Scope::Owned, all + effect.discard), "i conti salvati sono quelli dell'anteprima");
    assert_eq!(p.game.as_ref().unwrap().proposals, builds);

    p.undo();
    compute(&mut p);
    assert_eq!(seen(&p), (Scope::All, all));
    // Tornare alla scelta salvata non lascia una bozza vuota.
    p.set_scope(Scope::Owned);
    p.set_scope(Scope::All);
    assert_eq!(p.preview(), Preview::Nothing);
}
