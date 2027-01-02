use ludus_settings::{catalog, parse, Edits, Setting};
use serde_json::{json, Value};

fn setting(kind: Value) -> Setting {
    let all = json!([{
        "id": "x", "name": "Prova", "help": "a che serve", "kind": kind, "level": "simple", "scope": "game",
        "place": "settings", "applies": "next_run", "source": "nostra", "covers": ["a.rs#X"]
    }]);
    parse(&all.to_string()).unwrap().remove(0)
}

fn points() -> Setting {
    setting(json!({ "type": "number", "min": 0, "max": 100, "unit": "punti" }))
}

#[test]
fn the_built_in_catalog_is_valid() {
    assert!(!catalog().is_empty());
}

#[test]
fn an_update_keeps_the_choice_and_says_the_advice_changed() {
    let (x, mut edits) = (points(), Edits::default());
    edits.set(&x, &json!(5), json!(8)).unwrap();
    let now = edits.current(&x, &json!(5));
    assert_eq!((now.value, now.mine, now.advice_was), (json!(8), true, None));
    let now = edits.current(&x, &json!(6));
    assert_eq!((now.value, now.mine, now.advice_was), (json!(8), true, Some(json!(5))));
}

#[test]
fn untouched_and_reset_values_follow_the_update() {
    let (x, mut edits) = (points(), Edits::default());
    edits.set(&x, &json!(5), json!(5.0)).unwrap();
    assert_eq!(edits, Edits::default());
    edits.set(&x, &json!(5), json!(8)).unwrap();
    edits.reset("x");
    let now = edits.current(&x, &json!(6));
    assert_eq!((now.value, now.mine), (json!(6), false));
}

#[test]
fn a_choice_outside_the_new_limits_is_not_used_nor_lost() {
    let (x, mut edits) = (points(), Edits::default());
    edits.set(&x, &json!(5), json!(80)).unwrap();
    let tight = setting(json!({ "type": "number", "min": 0, "max": 50, "unit": "punti" }));
    let now = edits.current(&tight, &json!(5));
    assert_eq!((now.value, now.mine), (json!(5), false));
    assert!(now.refused.unwrap().contains("da 0 a 50 punti"));
    assert_eq!(edits.current(&x, &json!(5)).value, json!(80));
}

#[test]
fn each_kind_refuses_what_it_is_not() {
    let empty = setting(json!({ "type": "number", "min": 1, "max": 9, "unit": "", "whole": true, "empty": "nessun limite" }));
    let choice = setting(json!({ "type": "choice", "options": [{ "value": "a", "name": "A" }] }));
    for (x, good, bad) in [
        (setting(json!({ "type": "switch" })), json!(true), json!(1)),
        (points(), json!(0.5), json!(null)),
        (empty.clone(), json!(null), json!(0)),
        (empty, json!(3), json!(3.5)),
        (choice, json!("a"), json!("b")),
        (setting(json!({ "type": "list" })), json!(["a", "b"]), json!(["a", 1])),
    ] {
        assert_eq!(x.check(&good), Ok(()), "{good}");
        assert!(x.check(&bad).is_err(), "{bad}");
        assert!(Edits::default().set(&x, &json!(null), bad).is_err());
    }
}

#[test]
fn the_file_survives_unknown_entries_and_is_never_overwritten_when_unreadable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    assert_eq!(Edits::load(&path), Ok(Edits::default()));
    std::fs::write(&path, r#"{"gone": {"value": 1, "start": 2}}"#).unwrap();
    let mut edits = Edits::load(&path).unwrap();
    edits.set(&points(), &json!(5), json!(8)).unwrap();
    edits.save(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("gone") && text.contains("\"x\""));
    assert_eq!(Edits::load(&path), Ok(edits.clone()));
    std::fs::write(&path, "{rotto").unwrap();
    assert!(Edits::load(&path).is_err());
    assert!(edits.save(&path).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{rotto");
}

#[test]
fn a_bad_catalog_is_refused() {
    let one = |id: &str, kind: Value, start: Value, covers: Value| {
        json!({ "id": id, "name": "n", "help": "h", "kind": kind, "level": "advanced", "scope": "ludus", "place": "settings",
            "applies": "restart", "source": "s", "start": start, "covers": covers })
    };
    let switch = json!({ "type": "switch" });
    let good = one("a", switch.clone(), json!(true), json!(["f"]));
    assert!(parse(&json!([good]).to_string()).is_ok());
    for bad in [
        json!([good, good]),
        json!([one("a", switch.clone(), json!(3), json!(["f"]))]),
        json!([one("a", switch, json!(true), json!([]))]),
        json!([one("a", json!({ "type": "number", "min": 2, "max": 1, "unit": "" }), json!(1), json!(["f"]))]),
    ] {
        assert!(parse(&bad.to_string()).is_err(), "{bad}");
    }
}
