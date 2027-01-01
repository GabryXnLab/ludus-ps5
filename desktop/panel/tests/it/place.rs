use std::fs;

use ludus_panel::Loaded;
use ludus_panel::data::Paths;
use ludus_panel::place::{Form, Place, Stance};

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

#[test]
fn the_column_leaves_room_for_the_studio_and_comes_back() {
    for form in [Form::Icon, Form::Compact, Form::Expanded] {
        let mut stance = Stance::new(form);
        stance.studio_opened();
        assert_eq!((stance.form(), stance.chosen()), (Form::Icon, form));
        // Chiesta di nuovo mentre è già aperta.
        stance.studio_opened();
        stance.studio_closed();
        assert_eq!((stance.form(), stance.chosen()), (form, form));
    }
}

#[test]
fn a_form_chosen_with_the_studio_open_stays() {
    let mut stance = Stance::new(Form::Expanded);
    stance.studio_opened();
    stance.choose(Form::Compact);
    assert_eq!((stance.form(), stance.chosen()), (Form::Compact, Form::Compact));
    stance.studio_closed();
    assert_eq!(stance.form(), Form::Compact);
}
