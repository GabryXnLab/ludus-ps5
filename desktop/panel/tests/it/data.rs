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
