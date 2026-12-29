use std::fs;

use ludus_panel::Loaded;
use ludus_panel::data::Paths;
use ludus_panel::place::{Form, Place};

#[test]
fn form_and_position_come_back_and_an_unreadable_file_is_kept() {
    let root = tempfile::tempdir().unwrap();
    let paths = Paths { games: root.path().join("games"), data: root.path().join("ludus/games") };
    assert_eq!(paths.load_place(), Loaded::Missing);
    let place = Place { form: Form::Icon, icon: Some((12.5, 700.)) };
    paths.save_place(&place).unwrap();
    assert_eq!(paths.load_place(), Loaded::Ready(place));

    let file = root.path().join("ludus/window.json");
    fs::write(&file, "{").unwrap();
    assert!(paths.save_place(&place).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "{");
}
