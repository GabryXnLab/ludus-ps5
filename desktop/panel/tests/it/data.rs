use std::fs;

use ludus_panel::data::{Loaded, Paths, default_limits};

const PROFILE: &str = include_str!("../fixtures/profile.json");

fn paths(root: &std::path::Path) -> Paths {
    let paths = Paths { games: root.join("games"), data: root.join("data") };
    fs::create_dir_all(paths.games.join("prova")).unwrap();
    fs::write(paths.games.join("prova/profile.json"), PROFILE).unwrap();
    paths
}

#[test]
fn games_come_from_the_folder_and_a_broken_profile_stays_with_its_error() {
    let root = tempfile::tempdir().unwrap();
    let paths = paths(root.path());
    fs::create_dir_all(paths.games.join("rotto")).unwrap();
    fs::write(paths.games.join("rotto/profile.json"), "{").unwrap();
    fs::write(paths.games.join("importatore.py"), "").unwrap();
    let games = paths.list().unwrap();
    assert_eq!(games.iter().map(|g| (g.name.as_str(), g.error.is_some())).collect::<Vec<_>>(), [("Gioco di prova", false), ("rotto", true)]);
}

#[test]
fn a_missing_file_and_an_unreadable_one_are_different() {
    let root = tempfile::tempdir().unwrap();
    let paths = paths(root.path());
    let data = paths.load("prova").unwrap();
    assert_eq!((data.catalog, data.inventory), (Loaded::Missing, Loaded::Missing));
    fs::create_dir_all(paths.data.join("prova")).unwrap();
    fs::write(paths.data.join("prova/inventory.json"), "{").unwrap();
    assert!(paths.load("prova").unwrap().inventory.error().is_some());
}

#[test]
fn limits_are_kept_but_never_written_over_an_unreadable_file() {
    let root = tempfile::tempdir().unwrap();
    let paths = paths(root.path());
    let mut limits = default_limits(&paths.load("prova").unwrap().profile);
    assert_eq!(limits.budget["polvere"], 120, "senza una scelta il tetto c'è");
    limits.max_pieces = 3;
    paths.save_limits("prova", &limits).unwrap();
    assert_eq!(paths.load("prova").unwrap().limits, Loaded::Ready(limits.clone()));
    let file = paths.data.join("prova/limits.json");
    fs::write(&file, "{").unwrap();
    assert!(paths.save_limits("prova", &limits).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "{");
}

/// Un file di scelte che non si legge non diventa «nessuna scelta»: si direbbe da scartare ciò che l'utente voleva tenere.
#[test]
fn choices_change_what_is_shown_and_an_unreadable_file_gives_no_judgement() {
    use ludus_gear::choices::Value;
    use ludus_gear::{Book, Catalog, Gear, Inventory, Role, RoleGuide, store};
    use ludus_panel::Panel;

    let root = tempfile::tempdir().unwrap();
    let paths = paths(root.path());
    let dir = paths.data.join("prova");
    let profile = paths.load("prova").unwrap().profile;
    let (slot, sub, rarity) = (&profile.slots[0], &profile.subs[0], &profile.rarities[0]);
    let guide = RoleGuide {
        role: "a".into(),
        sets: vec!["S".into()],
        mains: [(slot.id.clone(), vec![slot.mains[0].clone()])].into(),
        weights: [(sub.stat.clone(), 1.0)].into(),
        ..Default::default()
    };
    let piece = Gear {
        id: "1".into(),
        name: "N".into(),
        set: "S".into(),
        slot: slot.id.clone(),
        rarity: rarity.id,
        level: 0,
        main: slot.mains[0].clone(),
        subs: vec![ludus_gear::Sub { stat: sub.stat.clone(), value: sub.max() }],
        locked: Some(false),
        discarded: Some(false),
        equipped_by: Some("a".into()),
        pile: None,
    };
    let role = Role { id: "a".into(), name: "A".into(), tracks: Default::default(), weapon: None, filled: None };
    store::write(&dir.join("catalog.json"), &Catalog { guides: vec![guide.clone()], ..Default::default() }).unwrap();
    store::save(&dir.join("inventory.json"), &Inventory { roles: vec![role], gear: vec![piece], ..Default::default() }).unwrap();
    let open = || {
        let mut panel = Panel::default();
        panel.open("prova", paths.load("prova"));
        (panel.game.unwrap().roles[0].gear, panel.notice)
    };
    let calculated = open().0.unwrap();

    let mut book = Book::default();
    let mut next = book.now.clone();
    next.set("a", "", Value::Sets(vec!["Altro".into()]), Some(&guide)).unwrap();
    book.commit(next);
    paths.save_choices("prova", &book).unwrap();
    assert!(open().0.unwrap() < calculated, "il set non è più quello voluto");

    let file = dir.join("choices.json");
    fs::write(&file, "{").unwrap();
    let (score, notice) = open();
    assert_eq!(score, None);
    assert!(notice.unwrap().contains("choices.json"));
    assert!(paths.save_choices("prova", &book).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "{");
}
