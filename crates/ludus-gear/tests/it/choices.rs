//! Le scelte dell'utente sopra il calcolo, e più modalità per personaggio, sui due giochi.

use ludus_gear::build::{proposals, Proposal};
use ludus_gear::catalog::{Catalog, CatalogRole};
use ludus_gear::choices::{Field, Scope, TeamStrength, Value, BASE};
use ludus_gear::effect::{effect, Relabel, Side};
use ludus_gear::labels::{review, Label, Roster, Wanted};
use ludus_gear::{Book, Choices, Gear, GameProfile, Inventory, Role, RoleGuide, Weapon};

use super::build::{body, boost, feet, gear, guide, picked, strings, wuwa};

fn inventory(roles: &[&str], gear: Vec<Gear>) -> Inventory {
    let role = |id: &&str| Role { id: id.to_string(), name: id.to_string(), tracks: [("level".to_owned(), 80)].into(), weapon: None, filled: None };
    Inventory { roles: roles.iter().map(role).collect(), roles_complete: true, gear, ..Default::default() }
}

fn builds(profile: &GameProfile, choices: &Choices, guides: &[RoleGuide], inventory: &Inventory) -> Vec<Proposal> {
    let track = [("level".to_owned(), vec![ludus_gear::cost::Step { to: 80, cost: Default::default() }])];
    let roles = guides.iter().map(|g| CatalogRole { id: g.role.clone(), name: g.role.clone(), tracks: track.clone().into() }).collect();
    let catalog = choices.apply(Catalog { roles, guides: guides.to_vec(), ..Default::default() });
    proposals(profile, &catalog, inventory)
}

fn of<'a>(all: &'a [Proposal], role: &str, mode: &str) -> Vec<&'a str> {
    picked(all.iter().find(|p| p.role == role && p.mode == mode).unwrap())
}

fn sets(names: &[&str]) -> Value {
    Value::Sets(strings(names))
}

/// Il set «H» con principali sue: chi cura.
fn healer(choices: &mut Choices, was: &RoleGuide, slot: &str, main: &str) -> String {
    let id = choices.add_mode(&was.role, "Curatore", BASE).unwrap();
    for value in [sets(&["H"]), Value::Mains(slot.into(), strings(&[main])), Value::Weight("crit_dmg".into(), 0.0), Value::Weight("atk_pct".into(), 1.0)] {
        choices.set(&was.role, &id, value, Some(was)).unwrap();
    }
    id
}

#[test]
fn untouched_choices_are_the_calculated_guides_and_a_reset_goes_back_there() {
    let was = guide("a", &["S", "T"]);
    let all = [was.clone(), guide("b", &["T"])];
    let mut c = Choices::default();
    assert_eq!(c.guides(&all), all);
    for value in [sets(&["T"]), Value::Weight("spd".into(), 0.5), Value::Mains("body".into(), strings(&["hp_pct"])), Value::Weapons(strings(&["w"])), Value::Floor("spd".into(), Some(120.0))] {
        c.set("a", BASE, value, Some(&was)).unwrap();
    }
    let now = &c.guides(&all)[0];
    assert_eq!((now.sets[0].as_str(), now.weight("spd"), now.weight("crit_dmg"), now.floors["spd"]), ("T", 0.5, 1.0, 120.0));
    assert_eq!(c.guides(&all)[1], all[1]);
    // Un campo solo, poi tutto il resto.
    c.reset("a", BASE, &Field::Sets);
    assert_eq!((&c.guides(&all)[0].sets, c.guides(&all)[0].weight("spd")), (&was.sets, 0.5));
    c.reset_mode("a", BASE);
    assert_eq!((c.guides(&all), &c), (all.to_vec(), &Choices::default()));
}

#[test]
fn a_value_set_back_by_hand_follows_the_next_catalog() {
    let was = guide("a", &["S"]);
    let mut c = Choices::default();
    c.set("a", BASE, sets(&["T"]), Some(&was)).unwrap();
    c.set("a", BASE, sets(&["S"]), Some(&was)).unwrap();
    assert_eq!(c.guides(&[guide("a", &["N"])])[0].sets, ["N"]);
    // Una soglia tolta resta tolta anche se la guida ne ha una.
    let floored = RoleGuide { floors: [("spd".to_owned(), 134.0)].into(), ..was };
    c.set("a", BASE, Value::Floor("spd".into(), None), Some(&floored)).unwrap();
    assert!(c.guides(&[floored])[0].floors.is_empty());
}

#[test]
fn meaningless_values_are_refused_and_change_nothing() {
    let was = guide("a", &["S"]);
    let mut c = Choices::default();
    for value in [sets(&[]), Value::Mains("body".into(), vec![]), Value::Weight("spd".into(), 1.5), Value::Weight("spd".into(), f64::NAN), Value::Floor("spd".into(), Some(-1.0))] {
        assert!(c.set("a", BASE, value, Some(&was)).is_err());
    }
    assert!(c.set("a", "9", sets(&["T"]), Some(&was)).is_err());
    assert!(c.use_mode("a", "9").is_err() && c.remove_mode("a", BASE).is_err() && c.add_mode("a", " ", BASE).is_err());
    assert_eq!(c, Choices::default());
}

#[test]
fn a_weight_changes_which_piece_the_build_takes() {
    let was = guide("a", &["S"]);
    let mut other = body("hp", "S", 6.0, None);
    other.subs.iter_mut().find(|s| s.stat == "hp_pct").unwrap().value = 24.0;
    let mut crit = body("crit", "S", 30.0, None);
    // Lo stesso nome: ne entra uno solo.
    (crit.name, other.name) = ("N".into(), "N".into());
    let bag = inventory(&["a"], vec![crit, other]);
    let mut c = Choices::default();
    assert_eq!(of(&builds(&boost(), &c, &[was.clone()], &bag), "a", BASE), ["crit"]);
    c.set("a", BASE, Value::Weight("crit_dmg".into(), 0.0), Some(&was)).unwrap();
    c.set("a", BASE, Value::Weight("hp_pct".into(), 1.0), Some(&was)).unwrap();
    assert_eq!(of(&builds(&boost(), &c, &[was], &bag), "a", BASE), ["hp"]);
}

/// Due modalità, due build diverse; ciò che serve solo a quella non in uso non è da scartare.
fn two_modes(profile: &GameProfile, was: RoleGuide, slot: &str, attack: &str, heal: &str) {
    let piece = |id: &str, set: &str, main: &str| gear(id, slot, set, main, 15.0, None);
    let bag = inventory(&["a"], vec![piece("dmg", "S", attack), piece("cure", "H", heal)]);
    let mut c = Choices::default();
    let mode = healer(&mut c, &was, slot, heal);
    let all = builds(profile, &c, &[was.clone()], &bag);
    let has = |mode: &str, id: &str| of(&all, "a", mode).contains(&id);
    assert!(has(BASE, "dmg") && has(&mode, "cure"), "{all:?}");
    assert_eq!(all[0].mode, BASE, "quella in uso per prima");

    let fresh = Gear { level: 0, subs: vec![], locked: Some(false), ..piece("new", "H", heal) };
    let label = |guides: &[RoleGuide]| Wanted::new(profile, guides, &bag, &[]).fresh(profile, &fresh);
    let refused = if profile.labels.discard_is_label { Label::Discard } else { Label::Leave };
    assert_eq!(label(&[was.clone()]), refused);
    assert_eq!(label(&c.guides(&[was.clone()])), Label::Lock);
    // Il set di una modalità con la principale dell'altra non serve a nessuno.
    let mixed = Gear { main: attack.into(), ..fresh.clone() };
    assert_eq!(Wanted::new(profile, &c.guides(&[was.clone()]), &bag, &[]).fresh(profile, &mixed), refused);
    let guides = c.guides(&[was.clone()]);
    let levelled = Gear { locked: Some(false), ..piece("cure", "H", heal) };
    assert_eq!(review(profile, &Roster::new(profile, &guides, &bag, &[]), &levelled, 0.05).useful_for.len(), 1);

    c.use_mode("a", &mode).unwrap();
    assert_eq!(c.guides(&[was.clone()])[0].mode, mode);
    c.remove_mode("a", &mode).unwrap();
    assert_eq!(c.guides(&[was.clone()]), [was], "tolta quella in uso si torna alla calcolata");
}

#[test]
fn a_role_can_heal_and_attack_with_different_gear_in_both_games() {
    two_modes(&boost(), guide("a", &["S"]), "body", "crit_rate", "hp_pct");
    let mains = ["cost4", "cost3", "cost1"].map(|s| (s.to_owned(), strings(&["crit_rate"]))).into();
    two_modes(&wuwa(), RoleGuide { mains, ..guide("a", &["S"]) }, "cost4", "crit_rate", "hp_pct");
}

#[test]
fn modes_of_one_role_share_a_piece_but_two_roles_do_not() {
    let (a, b) = (guide("a", &["S"]), guide("b", &["S"]));
    let bag = inventory(&["a", "b"], vec![body("only", "S", 30.0, None), feet("f", "S", 30.0, Some("a"))]);
    let mut c = Choices::default();
    let second = c.add_mode("a", "Altra", BASE).unwrap();
    let all = builds(&boost(), &c, &[a, b], &bag);
    assert_eq!((of(&all, "a", BASE), of(&all, "a", &second)), (of(&all, "a", &second), of(&all, "a", BASE)));
    let takers = [("a", BASE), ("b", BASE)].iter().filter(|(r, m)| of(&all, r, m).contains(&"only")).count();
    assert_eq!(takers, 1);
    // Una modalità non in uso non toglie il pezzo a chi gioca adesso.
    let bag = inventory(&["a", "b"], vec![body("only", "H", 30.0, None), feet("f", "H", 30.0, Some("b"))]);
    let (a, b) = (guide("a", &["S"]), guide("b", &["H"]));
    let mut c = Choices::default();
    let heal = c.add_mode("a", "Curatore", BASE).unwrap();
    c.set("a", &heal, sets(&["H"]), Some(&a)).unwrap();
    // «a» in uso lo prenderebbe come avanzo: meno di quanto ci guadagna «b».
    let all = builds(&boost(), &c, &[a, b], &bag);
    assert_eq!((of(&all, "b", BASE), of(&all, "a", &heal)), (vec!["f", "only"], vec![]));
}

#[test]
fn undo_and_redo_survive_the_file_and_a_new_change_drops_the_redo() {
    let dir = std::env::temp_dir().join(format!("ludus-choices-{}", std::process::id()));
    let path = dir.join("choices.json");
    let was = guide("a", &["S"]);
    let mut book = Book::default();
    assert_eq!(Book::load(&path), Ok(None));
    let step = |book: &mut Book, set: &str| {
        let mut next = book.now.clone();
        next.set("a", BASE, sets(&[set]), Some(&was)).unwrap();
        book.commit(next)
    };
    assert!(step(&mut book, "T") && step(&mut book, "U") && !step(&mut book, "U"));
    book.save(&path).unwrap();
    let mut book = Book::load(&path).unwrap().unwrap();
    let set = |book: &Book| book.now.guides(&[guide("a", &["S"])])[0].sets[0].clone();
    assert_eq!((book.undo(), set(&book)), (true, "T".into()));
    book.save(&path).unwrap();
    let mut book = Book::load(&path).unwrap().unwrap();
    book.redo();
    assert_eq!(set(&book), "U");
    (book.undo(), book.undo());
    assert_eq!((set(&book), book.can_undo(), book.undo()), ("S".into(), false, false));
    assert!(step(&mut book, "V") && !book.can_redo());
    // Anche «tutto al principio» si annulla.
    book.commit(Choices::default());
    assert_eq!(set(&book), "S");
    book.undo();
    assert_eq!(set(&book), "V");

    std::fs::write(&path, "{ rotto").unwrap();
    assert!(Book::load(&path).is_err() && book.save(&path).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ rotto");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_role_without_a_guide_can_have_one_written_by_hand() {
    let mut c = Choices::default();
    c.set("x", BASE, Value::Weight("spd".into(), 1.0), None).unwrap();
    let bag = inventory(&["x"], vec![]);
    let fresh = Gear { level: 0, subs: vec![], locked: Some(false), ..gear("n", "cost4", "S", "crit_rate", 0.0, None) };
    let label = |c: &Choices| Wanted::new(&wuwa(), &c.guides(&[]), &bag, &[]).fresh(&wuwa(), &fresh);
    assert_eq!(label(&c), Label::Leave, "senza set la guida è incompleta: non si scarta");
    c.set("x", BASE, sets(&["S"]), None).unwrap();
    c.set("x", BASE, Value::Mains("cost4".into(), strings(&["crit_rate"])), None).unwrap();
    assert_eq!(label(&c), Label::Lock);
}

#[test]
fn choices_the_catalog_no_longer_knows_are_named() {
    let was = guide("a", &["S"]);
    let mut c = Choices::default();
    c.set("a", BASE, sets(&["Gone"]), Some(&was)).unwrap();
    c.set("a", BASE, Value::Weapons(strings(&["w"])), Some(&was)).unwrap();
    let catalog = Catalog { guides: vec![was], ..Default::default() };
    assert_eq!(c.problems(&boost(), &catalog).len(), 2);
}

#[test]
fn the_effect_names_the_labels_and_the_builds_that_change_before_saving() {
    let profile = wuwa();
    let guide = |role: &str, set: &str| RoleGuide { mains: [("cost4".to_owned(), strings(&["crit_rate"]))].into(), ..guide(role, &[set]) };
    let fresh = |id: &str, set: &str| Gear { level: 0, subs: vec![], locked: Some(false), ..gear(id, "cost4", set, "crit_rate", 0.0, None) };
    let done = |id: &str, set: &str| Gear { level: 25, locked: Some(false), ..gear(id, "cost4", set, "crit_rate", 15.0, None) };
    let bag = inventory(&["a", "b"], vec![fresh("s0", "S"), fresh("t0", "T"), done("s1", "S"), done("s2", "S"), done("t1", "T"), done("t2", "T"), fresh("u0", "U")]);
    let before = Catalog { guides: vec![guide("a", "S"), guide("b", "U")], ..Default::default() };
    let see = |c: &Choices, more: &[RoleGuide]| {
        let after = c.apply(before.clone());
        effect(&profile, &bag, Side { catalog: &before, more, others: &[] }, Side { catalog: &after, more: &c.guides(more), others: &[] }, 0.05)
    };
    assert!(see(&Choices::default(), &[]).is_empty());
    let mut c = Choices::default();
    c.set("a", BASE, sets(&["T"]), Some(&before.guides[0])).unwrap();
    let e = see(&c, &[]);
    let was = |id: &str, before, after| Relabel { gear: id.into(), before, after };
    use Label::{Discard, Lock};
    for change in [was("s0", Lock, Discard), was("t0", Discard, Lock), was("s1", Lock, Discard), was("t1", Discard, Lock)] {
        assert!(e.labels.contains(&change), "{change:?} manca in {:?}", e.labels);
    }
    assert_eq!((e.labels.len(), e.becoming(Discard)), (6, 3), "«U» non c'entra");
    assert!(e.builds.iter().any(|b| b.role == "a" && b.pieces == 2));
    // Un'altra modalità aggiunge e non toglie.
    let mut c = Choices::default();
    let id = c.add_mode("a", "Altra", BASE).unwrap();
    c.set("a", &id, sets(&["T"]), Some(&before.guides[0])).unwrap();
    let e = see(&c, &[]);
    assert_eq!((e.becoming(Discard), e.becoming(Lock)), (0, 3));
    assert!(e.builds.iter().any(|b| b.mode == id && b.before.is_none()));
    // Una seconda fonte che vuole ancora «S» tiene il pezzo nuovo.
    let other = RoleGuide { role: "b".into(), ..guide("b", "S") };
    let mut c = Choices::default();
    c.set("a", BASE, sets(&["T"]), Some(&before.guides[0])).unwrap();
    assert!(!see(&c, &[other]).labels.contains(&was("s0", Lock, Discard)));
}

/// Una copia va a uno solo, quella che si impugna non si toglie, e una non letta non è libera.
#[test]
fn the_wanted_weapon_goes_to_one_role_and_a_worn_one_stays() {
    let copy = |id: &str, weapon: &str, worn| Weapon { id: id.into(), weapon: weapon.into(), name: weapon.into(), rarity: None, level: Some(1), rank: None, locked: None, worn };
    let want = |role: &str, all: &[&str]| RoleGuide { weapons: strings(all), ..guide(role, &["S"]) };
    // «one» è anche l'id di un pezzo: gli elenchi sono due.
    let mut i = inventory(&["a", "b", "c"], vec![body("one", "S", 30.0, None)]);
    i.weapons = vec![copy("one", "best", Some(false)), copy("two", "best", Some(true)), copy("three", "good", None)];
    i.roles[2].weapon = Some("good".into());
    let guides = [want("a", &["best", "good"]), want("b", &["best", "good"]), want("c", &["best", "good"])];
    let all = builds(&boost(), &Choices::default(), &guides, &i);
    let arm = |role: &str| all.iter().find(|p| p.role == role).unwrap().arm.as_ref().map(|a| (a.weapon.as_str(), a.kept));
    assert_eq!((arm("a"), arm("b"), arm("c")), (Some(("best", false)), None, Some(("good", true))));
    // Scelta dall'utente, l'arma cambia e l'effetto lo dice.
    let mut c = Choices::default();
    c.set("c", BASE, Value::Weapons(strings(&["none"])), Some(&guides[2])).unwrap();
    let (before, after) = (Catalog { guides: guides.to_vec(), ..Default::default() }, Catalog { guides: c.guides(&guides), ..Default::default() });
    let found = effect(&boost(), &i, Side { catalog: &before, more: &[], others: &[] }, Side { catalog: &after, more: &[], others: &[] }, 0.1);
    assert_eq!(found.builds.iter().map(|b| (b.role.as_str(), b.pieces, b.arm)).collect::<Vec<_>>(), [("c", 0, true)]);
}

/// Con le basi la soglia sposta la build quanto basta; fuori portata o senza basi la build resta la migliore, e lo si dice.
#[test]
fn a_floor_moves_the_build_only_as_far_as_needed() {
    use ludus_gear::goal::{Base, Bases};
    let was = guide("a", &["S"]);
    let zero = |stat: &str, n: f64| Base { base: [(stat.to_owned(), n)].into(), ..Default::default() };
    let bases = Bases {
        rarity: 5,
        level: 80,
        scaled: [("hp".to_owned(), "hp_pct".to_owned())].into(),
        roles: [("a".to_owned(), zero("hp", 1000.0))].into(),
        weapons: [("w".to_owned(), Base::default())].into(),
        sets: [("S".to_owned(), Default::default())].into(),
        mains: [("body", "crit_rate"), ("feet", "spd")].map(|(s, m)| (s.to_owned(), [(m.to_owned(), 1.0)].into())).into(),
        ..Default::default()
    };
    // Meno critico e più vita: 4 → 24 punti percentuali.
    let tough = |id: &str, make: fn(&str, &str, f64, Option<&str>) -> Gear| {
        let mut g = make(id, "S", 18.0, None);
        g.subs[1].value = 24.0;
        g
    };
    let gear = vec![body("b1", "S", 30.0, None), body("b2", "S", 30.0, None), feet("f1", "S", 30.0, None), feet("f2", "S", 30.0, None), tough("b9", body), tough("f9", feet)];
    let mut i = inventory(&["a"], gear);
    i.roles[0].weapon = Some("w".into());
    let propose = |floor: Option<f64>, bases: Option<Bases>| {
        let mut c = Choices::default();
        c.set("a", BASE, Value::Floor("hp".into(), floor), Some(&was)).unwrap();
        proposals(&boost(), &c.apply(Catalog { guides: vec![was.clone()], bases, ..Default::default() }), &i).remove(0)
    };
    let free = propose(None, Some(bases.clone()));
    assert_eq!((picked(&free), free.floors.len()), (vec!["b1", "b2", "f1", "f2"], 0));
    let one = propose(Some(1350.0), Some(bases.clone()));
    assert_eq!(picked(&one).iter().filter(|p| p.ends_with('9')).count(), 1, "un pezzo basta: {:?}", picked(&one));
    assert!(!one.floors[0].short() && one.then < free.then);
    let far = propose(Some(9000.0), Some(bases));
    assert_eq!((picked(&far), far.floors[0].short(), far.then), (picked(&free), true, free.then));
    let blind = propose(Some(1350.0), None);
    assert!(picked(&blind) == picked(&free) && blind.floors[0].value.is_err());
}

/// Un cono che dà vita: al grado 5 la soglia è già raggiunta, al grado 1 serve un pezzo in più. Di più copie impugnate non si sa
/// quale sia la sua: conta la meno cresciuta.
#[test]
fn a_floor_counts_the_rank_of_the_owned_weapon() {
    use ludus_gear::goal::{Base, Bases};
    let was = guide("a", &["S"]);
    let of = |n: f64| Base { base: [("hp".to_owned(), n)].into(), ..Default::default() };
    let bases = Bases {
        rarity: 5,
        level: 80,
        roles: [("a".to_owned(), of(1000.0))].into(),
        weapons: [("w".to_owned(), Base { ranks: [200.0, 300.0, 400.0, 500.0].map(of).into(), ..of(100.0) })].into(),
        sets: [("S".to_owned(), Default::default())].into(),
        mains: [("body", "crit_rate"), ("feet", "spd")].map(|(s, m)| (s.to_owned(), [(m.to_owned(), 1.0)].into())).into(),
        ..Default::default()
    };
    let copy = |id: &str, rank, worn| Weapon { id: id.into(), weapon: "w".into(), name: "W".into(), rarity: Some(5), level: Some(80), rank, locked: None, worn: Some(worn) };
    let reached = |weapons: Vec<Weapon>, wants: bool| {
        let mut i = inventory(&["a"], vec![body("b1", "S", 30.0, None), body("b2", "S", 30.0, None), feet("f1", "S", 30.0, None), feet("f2", "S", 30.0, None)]);
        (i.roles[0].weapon, i.weapons) = ((!wants).then(|| "w".into()), weapons);
        let mut c = Choices::default();
        c.set("a", BASE, Value::Floor("hp".into(), Some(1.0)), Some(&was)).unwrap();
        let guides = vec![RoleGuide { weapons: if wants { strings(&["w"]) } else { vec![] }, ..was.clone() }];
        proposals(&boost(), &c.apply(Catalog { guides, bases: Some(bases.clone()), ..Default::default() }), &i).remove(0).floors[0].value.clone().unwrap()
    };
    let one = reached(vec![], false);
    let more = |weapons, wants| (reached(weapons, wants) - one).round();
    assert_eq!(more(vec![copy("1", Some(5), true)], false), 400.0);
    assert_eq!(more(vec![copy("1", Some(5), true), copy("2", Some(3), true), copy("3", Some(1), false)], false), 200.0, "la libera non è la sua");
    assert_eq!(more(vec![copy("1", None, true)], false), 0.0, "grado non letto: il più basso");
    assert_eq!(more(vec![copy("1", Some(4), false), copy("2", Some(2), true)], true), 300.0, "la copia proposta, non quella di un altro");
}

/// Velocità 100 di partenza e 120 chieste: entrano gli stivali di velocità, anche se quelli di attacco hanno secondarie migliori.
#[test]
fn a_speed_floor_changes_the_boots() {
    use ludus_gear::goal::{Base, Bases};
    let mut was = guide("a", &["S"]);
    was.mains.insert("feet".into(), strings(&["atk_pct", "spd"]));
    let base = |stat: &str, n: f64| Base { base: [(stat.to_owned(), n)].into(), ..Default::default() };
    let bases = Bases {
        rarity: 5,
        level: 80,
        scaled: [("spd".to_owned(), "spd_pct".to_owned())].into(),
        roles: [("a".to_owned(), base("spd", 100.0))].into(),
        weapons: [("w".to_owned(), Base::default())].into(),
        sets: [("S".to_owned(), Default::default())].into(),
        mains: [
            ("body".to_owned(), [("crit_rate".to_owned(), 32.4)].into()),
            ("feet".to_owned(), [("spd".to_owned(), 25.032), ("atk_pct".to_owned(), 43.2)].into()),
        ]
        .into(),
        ..Default::default()
    };
    let attack = |id: &str| gear(id, "feet", "S", "atk_pct", 30.0, None);
    let all = vec![body("b1", "S", 30.0, None), body("b2", "S", 30.0, None), attack("atk1"), attack("atk2"), feet("spd1", "S", 24.0, None)];
    let mut i = inventory(&["a"], all);
    i.roles[0].weapon = Some("w".into());
    let propose = |floor| {
        let mut c = Choices::default();
        c.set("a", BASE, Value::Floor("spd".into(), floor), Some(&was)).unwrap();
        proposals(&boost(), &c.apply(Catalog { guides: vec![was.clone()], bases: Some(bases.clone()), ..Default::default() }), &i).remove(0)
    };
    assert!(!picked(&propose(None)).contains(&"spd1"));
    let fast = propose(Some(120.0));
    assert!(picked(&fast).contains(&"spd1"), "{:?}", picked(&fast));
    assert_eq!(fast.floors[0].value.as_ref().map(|v| v.round()), Ok(125.0));
}

/// La scelta di partenza non si scrive, un cambio sì, e si annulla insieme ai personaggi senza cambiare la forma dei passi vecchi.
#[test]
fn the_scope_is_saved_only_when_changed_and_undone_like_the_rest() {
    let old = r#"{"now":{"roles":{}},"past":[{"a":null}],"future":[]}"#;
    let mut book: Book = serde_json::from_str(old).unwrap();
    assert_eq!((book.now.scope, serde_json::to_string(&book).unwrap().as_str()), (Scope::All, old));
    assert!(book.commit(Choices { scope: Scope::Owned, ..book.now.clone() }));
    let text = serde_json::to_string(&book).unwrap();
    assert!(text.contains(r#""scope":"owned""#), "{text}");
    let mut book: Book = serde_json::from_str(&text).unwrap();
    assert_eq!((book.undo(), book.now.scope), (true, Scope::All));
    assert_eq!((book.redo(), book.now.scope), (true, Scope::Owned));

    assert!(book.commit(Choices { team_strength: TeamStrength::Even, ..book.now.clone() }));
    let text = serde_json::to_string(&book).unwrap();
    assert!(text.contains(r#""team_strength":"even""#), "{text}");
    let mut book: Book = serde_json::from_str(&text).unwrap();
    assert_eq!((book.undo(), book.now.team_strength, book.now.scope), (true, TeamStrength::MainHalf, Scope::Owned));
    assert_eq!((book.redo(), book.now.team_strength), (true, TeamStrength::Even));

    let roles = ["a", "b"].map(|id| CatalogRole { id: id.into(), ..Default::default() }).to_vec();
    let (catalog, bag) = (Catalog { roles, ..Default::default() }, inventory(&["a"], vec![]));
    assert_eq!((book.now.others(&catalog, &bag), Choices::default().others(&catalog, &bag)), (vec![], strings(&["b"])));
}

/// Un pezzo che vuole solo chi non si possiede si tiene o si scarta secondo la scelta, e una guida che gli manca ferma gli scarti.
#[test]
fn a_piece_only_a_missing_role_wants_follows_the_scope() {
    let profile = GameProfile { lead: Some("cost4".into()), ..wuwa() };
    let mains: std::collections::BTreeMap<_, _> = profile.slots.iter().map(|s| (s.id.clone(), strings(&["crit_rate"]))).collect();
    let floors: std::collections::BTreeMap<_, _> = profile.labels.thresholds.iter().map(|t| (t.clone(), 1.0)).collect();
    let guide = |role: &str, set: &str| RoleGuide { mains: mains.clone(), floors: floors.clone(), leads: strings(&["n"]), ..guide(role, &[set]) };
    let guides = [guide("a", "S"), guide("b", "T")];
    let bag = inventory(&["a"], vec![]);
    let fresh = |set: &str| Gear { level: 0, subs: vec![], locked: Some(false), ..gear("n", "cost4", set, "crit_rate", 0.0, None) };
    let done = |set: &str| Gear { level: 25, ..gear("n", "cost4", set, "crit_rate", 15.0, None) };
    let both = |guides: &[RoleGuide], others: &[String], set: &str| {
        let grown = Gear { locked: Some(false), ..done(set) };
        (Wanted::new(&profile, guides, &bag, others).fresh(&profile, &fresh(set)), review(&profile, &Roster::new(&profile, guides, &bag, others), &grown, 0.05).label)
    };
    let other = strings(&["b"]);
    use Label::{Discard, Leave, Lock};
    assert_eq!((both(&guides, &[], "T"), both(&guides, &other, "T")), ((Discard, Discard), (Lock, Lock)));
    assert_eq!((both(&guides, &other, "U"), both(&guides[..1], &other, "U")), ((Discard, Discard), (Leave, Leave)));
    // Senza il nome del suo pezzo principale si fermano solo i suoi set; di un posseduto, tutti.
    let nameless = |who: usize| {
        let mut g = guides.clone();
        g[who].leads.clear();
        g[who].mains.insert("cost4".into(), strings(&["crit_dmg"]));
        g
    };
    assert_eq!((both(&nameless(1), &other, "T"), both(&nameless(1), &other, "U")), ((Leave, Leave), (Discard, Discard)));
    assert_eq!(both(&nameless(0), &other, "U"), (Leave, Leave));
}

/// Il tetto dell'energia non c'è di partenza, e un file di prima resta leggibile dai programmi di prima.
#[test]
fn the_energy_limit_is_written_only_when_chosen() {
    let none = serde_json::to_string(&Choices::default()).unwrap();
    assert!(!none.contains("energy_limit"), "{none}");
    let some = Choices { energy_limit: Some(240), ..Default::default() };
    assert_eq!(serde_json::from_str::<Choices>(&serde_json::to_string(&some).unwrap()).unwrap(), some);
}
