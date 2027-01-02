//! I piani del gioco contro il verdetto pezzo per pezzo.

use ludus_gear::labels::Wanted;
use ludus_gear::{Catalog, GameProfile, Gear, Inventory, Role, RoleGuide};
use ludus_tour::{plans, Count};

fn gear(slot: &str, main: &str, name: &str, level: u32) -> Gear {
    Gear { id: format!("{slot}{main}{name}"), name: name.into(), set: "S".into(), slot: slot.into(), rarity: 5, level, main: main.into(), subs: vec![], locked: Some(true), discarded: Some(false), equipped_by: None, pile: Some(1) }
}

/// Costo 4: il nome conta, il piano tiene anche quello sbagliato. Costo 3: senza la soglia non si sa se serve l'energia, che resta senza segni.
#[test]
fn a_plan_never_discards_what_ludus_would_not() {
    let profile = GameProfile::parse(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/wuwa/profile.json")).unwrap()).unwrap();
    let mains = |slot: &str, main: &str| (slot.to_owned(), vec![main.to_owned()]);
    let guide = |floor: Option<f64>| RoleGuide {
        role: "a".into(),
        sets: vec!["S".into()],
        mains: [mains("cost4", "crit_rate"), mains("cost3", "fusion"), mains("cost1", "atk_pct")].into(),
        leads: vec!["Right".into()],
        floors: floor.map(|f| ("energy".to_owned(), f)).into_iter().collect(),
        ..Default::default()
    };
    let role = Role { id: "a".into(), name: "A".into(), tracks: Default::default(), weapon: None, filled: None };
    let pieces = vec![
        gear("cost4", "crit_rate", "Right", 0),
        gear("cost4", "crit_rate", "Wrong", 0),
        gear("cost4", "hp_pct", "Right", 0),
        gear("cost3", "energy", "x", 0),
        gear("cost3", "aero", "x", 0),
        gear("cost1", "hp_pct", "x", 0),
        gear("cost1", "hp_pct", "x", 10),
        Gear { set: "Nobody".into(), ..gear("cost1", "hp_pct", "x", 0) },
    ];
    let inventory = Inventory { roles: vec![role], roles_complete: true, gear: pieces, ..Default::default() };
    let with = |floor| plans(&profile, &Catalog::default(), &Wanted::new(&profile, &[guide(floor)], &inventory, &[]), &inventory);

    let (all, rest) = with(None);
    assert_eq!((all.len(), rest), (1, 1));
    assert!(all[0].out.is_empty() && all[0].leave["cost3"].iter().eq(["energy"]));
    assert_eq!(all[0].count, Count { agreed: 4, too_kind: 1, wrong: 0, left: 1 });
    assert_eq!(all[0].grown.len(), 1);

    // Di «S» il catalogo conosce solo costo 4: gli altri costi non ci sono. Con un nome di cui non dice lo slot, non si sa.
    let mut catalog = Catalog { gear_sets: [("Right".to_owned(), vec!["S".to_owned()])].into(), gear_slots: [("Right".to_owned(), "cost4".to_owned())].into(), ..Default::default() };
    let absent = |catalog: &Catalog| plans(&profile, catalog, &Wanted::new(&profile, &[guide(None)], &inventory, &[]), &inventory).0.remove(0);
    let only = absent(&catalog);
    assert!(only.absent.iter().eq(["cost1", "cost3"]) && only.keep.keys().eq(["cost4"]) && only.out.len() == 2);
    catalog.gear_sets.insert("x".into(), vec!["S".into()]);
    assert!(absent(&catalog).absent.is_empty());

    // Con la soglia l'energia è fra le volute, e il costo 3 si imposta.
    let (all, _) = with(Some(110.0));
    assert!(all[0].out.is_empty() && all[0].keep["cost3"].contains("energy"));
    assert_eq!(all[0].count, Count { agreed: 5, too_kind: 1, wrong: 0, left: 0 });
}
