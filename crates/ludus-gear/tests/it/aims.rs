//! Gli obiettivi dopo le scelte dell'utente: cosa resta della guida, cosa vince, cosa si salva.

use ludus_gear::need::Reason;
use ludus_gear::wanted::NeedKey;
use ludus_gear::aims::{stats, AimField, AimValue, Range};
use ludus_gear::choices::{Value, BASE};
use ludus_gear::goal::Stats;
use ludus_gear::labels::{Label, Wanted};
use ludus_gear::pins::{imposed, Pin};
use ludus_gear::swaps::{Aim, Aims, Metric};
use ludus_gear::total::{Bound, Origin, Tie};
use ludus_gear::{Book, Catalog, Choices, Gear, Inventory, RoleGuide};

use super::build::{gear, guide, strings, wuwa};

const PIECES: usize = 5;

fn bound(stat: &str, min: Option<f64>, max: Option<f64>, origin: Origin) -> Bound {
    Bound { stat: stat.into(), min, max, origin, source: "fonte".into(), firm: false }
}

fn metric(scale: &str) -> Metric {
    Metric { scale: scale.into(), crit_from: None, bonus: Stats::new(), battle: 0.0 }
}

/// La guida vuole energia 110 e, se possibile, 200 di danno critico; l'utente aveva chiesto il 50 % di probabilità.
fn start() -> Aims {
    let bounds = vec![bound("crit_rate", Some(50.05), None, Origin::User), bound("energy", Some(110.0), Some(150.0), Origin::Guide)];
    let wishes = vec![bound("crit_dmg", Some(200.0), None, Origin::Guide)];
    let aim = Aim { bounds, wishes, sets: vec![("S".into(), 5)], metric: metric("atk"), tie: Some(Tie { stat: "crit_rate".into(), within: 2.0 }) };
    Aims { min_gain: 1.0, roles: [("a".to_owned(), aim)].into() }
}

fn aim(c: &Choices, start: &Aims, was: &RoleGuide) -> Aim {
    c.aims(start, &c.guides(std::slice::from_ref(was)), PIECES).roles.remove("a").unwrap()
}

fn range(min: f64) -> Option<Range> {
    Some(Range { min: Some(min), max: None })
}

fn ends(list: &[Bound]) -> Vec<(&str, Option<f64>, Option<f64>, Origin)> {
    list.iter().map(|b| (b.stat.as_str(), b.min, b.max, b.origin)).collect()
}

#[test]
fn untouched_aims_are_the_starting_ones_and_the_floors_of_the_guide_join_them() {
    let was = guide("a", &["S"]);
    assert_eq!(Choices::default().aims(&start(), std::slice::from_ref(&was), PIECES), start());
    let floored = RoleGuide { floors: [("energy".to_owned(), 99.0), ("atk".to_owned(), 2000.0)].into(), source: "sito".into(), ..was };
    let now = aim(&Choices::default(), &start(), &floored);
    assert_eq!(ends(&now.bounds)[1..], [("energy", Some(110.0), Some(150.0), Origin::Guide), ("atk", Some(2000.0), None, Origin::Guide)]);
    assert_eq!((now.bounds[2].source.as_str(), now.bounds[2].firm), ("sito", false));
}

#[test]
fn each_edit_replaces_only_its_own_end_and_goes_back_alone() {
    use Origin::{Guide, User};
    let (was, from) = (guide("a", &["S"]), start());
    let mut c = Choices::default();
    c.set("a", BASE, Value::Floor("energy".into(), Some(130.0)), Some(&was)).unwrap();
    let now = aim(&c, &from, &was);
    assert_eq!(ends(&now.bounds)[1..], [("energy", None, Some(150.0), Guide), ("energy", Some(130.0), None, User)]);
    assert!(now.bounds[2].firm, "ciò che chiede l'utente va raggiunto");

    let put = |c: &mut Choices, v| c.set_aim("a", BASE, v, from.roles.get("a")).unwrap();
    put(&mut c, AimValue::Cap("energy".into(), None));
    put(&mut c, AimValue::Cap("crit_dmg".into(), Some(300.0)));
    put(&mut c, AimValue::Wish("crit_dmg".into(), range(240.0)));
    put(&mut c, AimValue::Order(strings(&["crit_dmg", "energy"])));
    put(&mut c, AimValue::Metric(metric("hp")));
    put(&mut c, AimValue::Tie(Tie { stat: "crit_rate".into(), within: 0.0 }));
    let now = aim(&c, &from, &was);
    assert_eq!(ends(&now.bounds), [("crit_dmg", None, Some(300.0), User), ("energy", Some(130.0), None, User), ("crit_rate", Some(50.05), None, User)]);
    assert_eq!((ends(&now.wishes), now.metric.scale.as_str(), now.tie.is_none()), (vec![("crit_dmg", Some(240.0), None, User)], "hp", true));

    let fields = [AimField::Cap("energy".into()), AimField::Cap("crit_dmg".into()), AimField::Wish("crit_dmg".into()), AimField::Order, AimField::Metric, AimField::Tie];
    for field in &fields {
        assert!(c.mode("a", BASE).unwrap().aim.touched(field));
        c.reset_aim("a", BASE, field);
    }
    c.set_floor("a", BASE, "energy", None, Some(&was), from.roles.get("a")).unwrap();
    assert_eq!(ends(&aim(&c, &from, &was).bounds)[1..], [("energy", None, Some(150.0), Guide)], "un minimo tolto resta tolto");
    c.set_floor("a", BASE, "energy", Some(110.0), Some(&was), from.roles.get("a")).unwrap();
    assert_eq!(c, Choices::default(), "rimesso com'era non è una scelta");
    c.set_floor("a", BASE, "energy", Some(111.0), Some(&was), from.roles.get("a")).unwrap();
    c.reset_mode("a", BASE);
    assert_eq!((aim(&c, &from, &was), c), (from.roles["a"].clone(), Choices::default()));
}

#[test]
fn a_new_guide_keeps_the_edits_and_a_value_equal_to_the_guide_follows_it() {
    let (was, from) = (guide("a", &["S"]), start());
    let mut c = Choices::default();
    for value in [
        AimValue::Cap("energy".into(), Some(150.0)),
        AimValue::Cap("atk".into(), None),
        AimValue::Wish("crit_dmg".into(), range(200.0)),
        AimValue::Order(stats(&from.roles["a"])),
        AimValue::Metric(metric("atk")),
        AimValue::Tie(Tie { stat: "crit_rate".into(), within: 2.0 }),
        AimValue::Gear(Vec::new()),
    ] {
        c.set_aim("a", BASE, value, from.roles.get("a")).unwrap();
    }
    assert_eq!(c, Choices::default(), "nessuna è una scelta");
    c.set_aim("a", BASE, AimValue::Cap("energy".into(), Some(140.0)), from.roles.get("a")).unwrap();
    let mut new = from.clone();
    let role = new.roles.get_mut("a").unwrap();
    (role.bounds[1].max, role.wishes[0].min) = (Some(160.0), Some(220.0));
    let now = aim(&c, &new, &was);
    assert_eq!((now.bounds.iter().find_map(|b| b.max), now.wishes[0].min), (Some(140.0), Some(220.0)));
}

#[test]
fn aims_without_sense_are_refused_or_named() {
    let mut c = Choices::default();
    let upside_down = Some(Range { min: Some(9.0), max: Some(1.0) });
    let bad = [
        AimValue::Cap("atk".into(), Some(0.0)),
        AimValue::Cap("atk".into(), Some(f64::NAN)),
        AimValue::Wish("atk".into(), Some(Range::default())),
        AimValue::Wish("atk".into(), upside_down),
        AimValue::Metric(Metric { battle: -1.0, ..metric("atk") }),
        AimValue::Tie(Tie { stat: "atk".into(), within: f64::INFINITY }),
    ];
    for value in bad {
        assert!(c.set_aim("a", BASE, value.clone(), None).is_err(), "{value:?}");
    }
    assert!(c.set("a", BASE, Value::Pieces("S".into(), 0), None).is_err());
    assert_eq!(c, Choices::default());

    c.set("a", BASE, Value::Floor("energy".into(), Some(200.0)), None).unwrap();
    c.set("a", BASE, Value::Pieces("S".into(), 9), None).unwrap();
    c.set_aim("a", BASE, AimValue::Cap("energy".into(), Some(150.0)), None).unwrap();
    c.set_aim("a", BASE, AimValue::Wish("mai vista".into(), range(1.0)), None).unwrap();
    let all = c.problems(&wuwa(), &Catalog { guides: vec![guide("a", &["S"])], ..Default::default() });
    for part in ["mai vista", "Energy Regen non può essere almeno 200 % e al massimo 150 %", "9 pezzi"] {
        assert!(all.iter().any(|p| p.contains(part)), "{part}: {all:?}");
    }
}

/// Un massimo e un «se possibile» non cambiano nessuna etichetta; lo stesso numero come minimo sì.
#[test]
fn only_a_floor_touches_the_labels() {
    let was = RoleGuide { mains: [("cost3".to_owned(), strings(&["fusion"]))].into(), ..guide("a", &["S"]) };
    let role = ludus_gear::Role { id: "a".into(), name: "a".into(), tracks: Default::default(), weapon: None, filled: None };
    let bag = Inventory { roles: vec![role], roles_complete: true, ..Default::default() };
    let fresh = |main: &str| Gear { level: 0, subs: vec![], locked: Some(false), ..gear("n", "cost3", "S", main, 0.0, None) };
    let labels = |c: &Choices| ["fusion", "energy", "hp_pct"].map(|m| Wanted::new(&wuwa(), &c.guides(std::slice::from_ref(&was)), &bag, &[]).fresh(&wuwa(), &fresh(m)));
    let mut c = Choices::default();
    let before = labels(&c);
    for value in [AimValue::Cap("fusion".into(), Some(1.0)), AimValue::Cap("energy".into(), Some(1.0)), AimValue::Wish("energy".into(), range(200.0)), AimValue::Order(strings(&["energy"]))] {
        c.set_aim("a", BASE, value, None).unwrap();
    }
    assert_eq!((labels(&c), c.guides(std::slice::from_ref(&was))), (before, vec![was.clone()]));
    c.set("a", BASE, Value::Floor("energy".into(), Some(200.0)), Some(&was)).unwrap();
    assert_eq!((labels(&c)[1], before[1] == Label::Lock), (Label::Lock, false));
}

#[test]
fn the_aims_of_the_user_move_into_the_choices_and_survive_a_new_file() {
    let (was, from) = (guide("a", &["S"]), start());
    let mut c = Choices::default();
    assert_eq!((c.adopt(&from), c.adopt(&from)), (vec!["a".to_owned()], vec![]), "la seconda volta non c'è niente da portare");
    let mut rewritten = from.clone();
    rewritten.roles.get_mut("a").unwrap().bounds.remove(0);
    let now = aim(&c, &rewritten, &was);
    let crit = now.bounds.iter().find(|b| b.stat == "crit_rate").unwrap();
    assert_eq!((crit.min, crit.origin, crit.firm), (Some(50.05), Origin::User, true));
    assert!(!c.mode("a", BASE).unwrap().floors.contains_key("energy"), "quelli della guida restano della guida");
    // Ciò che l'utente ha già cambiato qui vince.
    let mut c = Choices::default();
    c.set("a", BASE, Value::Floor("crit_rate".into(), Some(70.0)), Some(&was)).unwrap();
    assert!(c.adopt(&from).is_empty());
    assert_eq!(c.guides(&[was])[0].floors["crit_rate"], 70.0);
}

#[test]
fn the_sets_follow_the_guide_once_the_user_touches_them() {
    let was = guide("a", &["S", "T"]);
    let mut c = Choices::default();
    c.set("a", BASE, Value::Sets(strings(&["T", "S"])), Some(&was)).unwrap();
    assert!(aim(&c, &start(), &was).sets.is_empty(), "set interi: uno per volta, nell'ordine dell'utente");
    c.set("a", BASE, Value::Pieces("T".into(), 3), Some(&was)).unwrap();
    c.set("a", BASE, Value::Pieces("S".into(), 2), Some(&was)).unwrap();
    assert_eq!(aim(&c, &start(), &was).sets, [("T".to_owned(), 3), ("S".to_owned(), 2)]);
    // Obiettivi ricavati senza set: i mezzi set li dice la guida.
    let halves = RoleGuide { pieces: [("S".to_owned(), 2), ("T".to_owned(), 3)].into(), ..was };
    let mut open = start();
    open.roles.get_mut("a").unwrap().sets.clear();
    assert_eq!(aim(&Choices::default(), &open, &halves).sets, [("S".to_owned(), 2), ("T".to_owned(), 3)]);
}

/// Un file di oggi si legge e si riscrive uguale; le scelte di tutto il gioco si annullano come le altre.
#[test]
fn an_old_file_stays_the_same_and_every_new_choice_can_be_undone() {
    let old = r#"{"now":{"roles":{"a":{"modes":{"":{"floors":{"atk":null,"spd":120.0}}}}}},"past":[{"a":null},{"scope":"all"}],"future":[]}"#;
    let mut book: Book = serde_json::from_str(old).unwrap();
    assert_eq!(serde_json::to_string(&book).unwrap(), old);
    let was = book.now.clone();
    let mut next = was.clone();
    let x = gear("x", "cost4", "S", "crit_rate", 6.0, None);
    (next.energy_limit, next.min_gain, next.role_order) = (Some(240), Some(2.5), strings(&["a"]));
    next.set_aside = vec![NeedKey { role: "a".into(), slot: "cost4".into(), sets: strings(&["S"]), lead: true, reason: Reason::Missing }];
    next.set_aim("a", BASE, AimValue::Gear(vec![Pin::of(&x)]), None).unwrap();
    assert!(book.commit(next.clone()));
    let mut book: Book = serde_json::from_str(&serde_json::to_string(&book).unwrap()).unwrap();
    assert!(book.undo() && book.now == was && book.redo() && book.now == next);
    assert_eq!(next.aims(&start(), &[], PIECES).min_gain, 2.5);
    assert_eq!(imposed(&next.guides(&[]), &[x])["a"], ["x".to_owned()].into());
}
