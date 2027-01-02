//! Lettura delle righe OCR, sugli stessi due profili del resto delle prove.

use std::collections::{BTreeMap, BTreeSet};

use ludus_gear::catalog::CatalogRole;
use ludus_gear::cost::{Cost, Step};
use ludus_gear::read::{gear, role, Doubt, Field, GearLines, GearRead, Line};
use ludus_gear::{Catalog, GameProfile, Sub};

fn wuwa() -> GameProfile {
    GameProfile::parse(include_str!("../fixtures/wuwa.json")).unwrap()
}

fn boost() -> GameProfile {
    GameProfile::parse(include_str!("../fixtures/boost.json")).unwrap()
}

fn catalog() -> Catalog {
    let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let step = |to| Step { to, cost: Cost::new() };
    let r = |id: &str, name: &str| CatalogRole {
        id: id.into(),
        name: name.into(),
        tracks: BTreeMap::from([("level".into(), vec![step(90)]), ("skill".into(), vec![step(10)])]),
    };
    Catalog {
        roles: vec![r("ada", "Adaline"), r("m1", "Marin"), r("m2", "Maris")],
        gear_sets: BTreeMap::from([
            ("Iron Warden".into(), names(&["Frost"])),
            ("Storm Caller".into(), names(&["Frost", "Ember"])),
        ]),
        ..Default::default()
    }
}

/// Un riquadro per testo, `(riga, x, testo)`.
fn lines(items: &[(u32, u32, &str)]) -> Vec<Line> {
    items
        .iter()
        .map(|(row, x, t)| Line { text: t.to_string(), rect: [f64::from(*x), f64::from(*row) * 30.0, 80.0, 20.0] })
        .collect()
}

/// Una riga per testo.
fn column(texts: &[&str]) -> Vec<Line> {
    lines(&texts.iter().enumerate().map(|(i, t)| (i as u32, 0, *t)).collect::<Vec<_>>())
}

fn read(p: &GameProfile, head: &[&str], main: &[&str], subs: &[Line]) -> GearRead {
    let (head, main) = (column(head), column(main));
    gear(p, &catalog(), GearLines { head: &head, main: &main, subs }, Some(5))
}

fn subs(g: &GearRead) -> Vec<(&str, f64)> {
    g.subs.iter().map(|s| (s.stat.as_str(), s.value)).collect()
}

#[test]
fn a_clean_panel_has_every_field_and_no_doubt() {
    // La statistica fissa sotto la principale si ignora.
    let g = read(&wuwa(), &["Iron Warden", "+10", "COST 4"], &["Crit. Rate 8.1%", "ATK 30"], &column(&["ATK 40", "ATK 8.6%"]));
    assert_eq!(g.doubts, []);
    assert_eq!((g.name.as_deref(), g.set.as_deref(), g.slot.as_deref()), (Some("Iron Warden"), Some("Frost"), Some("cost4")));
    assert_eq!((g.rarity, g.level, g.main.as_deref()), (Some(5), Some(10), Some("crit_rate")));
    assert_eq!(subs(&g), [("atk", 40.0), ("atk_pct", 8.6)]);
}

#[test]
fn split_boxes_pair_by_position_not_by_order() {
    let shuffled = lines(&[(1, 200, "8.6"), (0, 0, "Crit.DMG"), (1, 300, "%"), (1, 0, "ATK"), (0, 200, "15.0%")]);
    let g = read(&wuwa(), &["Iron Warden", "+10"], &["Crit. Rate 22%"], &shuffled);
    assert_eq!(g.doubts, []);
    assert_eq!(subs(&g), [("crit_dmg", 15.0), ("atk_pct", 8.6)]);
}

#[test]
fn usual_ocr_mistakes_are_understood() {
    let cases = [
        ("Crit.Rate8,1%", "crit_rate", 8.1),
        ("Cr1t. DMG l5.O%", "crit_dmg", 15.0),
        ("EnergyRegen 1O.8 ％", "energy", 10.8),
        ("BasicAttackDMGBonus7. 1%", "basic", 7.1),
        ("Crit. Rate 8.1", "crit_rate", 8.1),
        ("HP +43O", "hp", 430.0),
        ("Resonance Ski11 DMG Bonus 6.4%", "skill", 6.4),
    ];
    for (text, stat, value) in cases {
        let g = read(&wuwa(), &["Iron Warden", "+5"], &["Crit. Rate 22%"], &column(&[text]));
        assert_eq!(subs(&g), [(stat, value)], "{text}");
        assert_eq!(g.doubts, [], "{text}");
    }
    assert_eq!(read(&wuwa(), &["Iron Warden", "Lv. 1O/25"], &[], &[]).level, Some(10));
}

#[test]
fn doubtful_values_stay_as_read_and_are_flagged() {
    let g = read(&wuwa(), &["Iron Warden", "+15"], &["Crit. Rate 22%"], &column(&["ATK 8.6", "Crit. DMG 99%", "Crit. DMG 15%"]));
    assert_eq!(subs(&g), [("atk", 8.6), ("crit_dmg", 99.0), ("crit_dmg", 15.0)]);
    assert!(g.doubts.contains(&Doubt::Percent { stat: "atk".into(), value: 8.6 }));
    assert!(g.doubts.contains(&Doubt::NotARoll { stat: "atk".into(), value: 8.6 }));
    assert!(g.doubts.contains(&Doubt::NotARoll { stat: "crit_dmg".into(), value: 99.0 }));
    assert!(g.doubts.contains(&Doubt::Repeated { stat: "crit_dmg".into() }));
}

#[test]
fn a_lost_or_garbled_line_is_never_silent() {
    let g = read(&wuwa(), &["Iron Warden", "+10"], &["Crit. Rate 22%"], &column(&["ATK", "Crit. DMG 15%"]));
    assert_eq!(g.doubts, [Doubt::Unreadable { text: "ATK".into() }, Doubt::SubCount { read: 1, expected: 2 }]);
    // Persa la principale resta la fissa, che nessuno slot ammette: non diventa la principale.
    let g = read(&wuwa(), &["Iron Warden", "+0"], &["ATK 30"], &[]);
    assert_eq!(g.main, None);
    assert!(g.doubts.contains(&Doubt::Missing { field: Field::Main }));
}

#[test]
fn nothing_read_is_all_missing_not_zero() {
    let g = gear(&wuwa(), &catalog(), GearLines { head: &[], main: &[], subs: &[] }, None);
    let missing = [Field::Rarity, Field::Level, Field::Name, Field::Main, Field::Set, Field::Slot];
    assert_eq!(g.doubts, missing.map(|field| Doubt::Missing { field }));
    assert_eq!(g, GearRead { doubts: g.doubts.clone(), ..Default::default() });
}

/// Il valore sta sulla prima delle due righe di un nome lungo; «HP» senza valore non è la fine del nome sopra.
#[test]
fn a_stat_name_on_two_lines_keeps_its_value() {
    let g = read(&wuwa(), &["+25"], &[], &lines(&[(0, 0, "Resonance Skill DMG"), (0, 200, "10.1%"), (1, 0, "Bonus"), (2, 0, "DEF 50"), (3, 0, "Resonance Liberation"), (3, 200, "8.6%"), (4, 0, "DMG Bonus")]));
    let subs: Vec<_> = g.subs.iter().map(|s| (s.stat.as_str(), s.value)).collect();
    assert_eq!(subs, [("skill", 10.1), ("def", 50.0), ("liberation", 8.6)]);
    let g = read(&wuwa(), &["+25"], &[], &lines(&[(0, 0, "DEF 50"), (1, 0, "HP")]));
    assert!(g.doubts.iter().any(|d| matches!(d, Doubt::Unreadable { .. })), "{g:?}");
}

#[test]
fn gear_names_tolerate_typos_and_sets_need_evidence() {
    let g = read(&wuwa(), &["Storn Cal1er  +25"], &["Glacio DMG Bonus 30%"], &[]);
    assert_eq!((g.name.as_deref(), g.level, g.slot.as_deref()), (Some("Storm Caller"), Some(25), Some("cost3")));
    let sets = vec!["Frost".to_string(), "Ember".to_string()];
    assert!(g.doubts.contains(&Doubt::Ambiguous { field: Field::Set, candidates: sets }));
    assert_eq!(read(&wuwa(), &["Storm Caller", "Ember"], &[], &[]).set.as_deref(), Some("Ember"));
    assert_eq!(read(&wuwa(), &["Iron Warden", "Ember"], &[], &[]).set, None);
    // Una principale comune a più slot non dice lo slot.
    assert_eq!(read(&wuwa(), &[], &["ATK 18%"], &[]).slot, None);
}

#[test]
fn a_boost_game_accepts_sums_of_rolls_up_to_its_level() {
    let p = boost();
    let at = |level: &str| read(&p, &[level], &["CRIT Rate 10%"], &column(&["CRIT DMG 18%", "Velocità 4,6"]));
    let odd = |g: &GearRead| {
        g.doubts.iter().filter_map(|d| if let Doubt::NotARoll { stat, .. } = d { Some(stat.clone()) } else { None }).collect::<BTreeSet<_>>()
    };
    assert_eq!(subs(&at("+6")), [("crit_dmg", 18.0), ("spd", 4.6)]);
    assert_eq!(odd(&at("+6")), BTreeSet::new());
    assert_eq!(at("+6").slot.as_deref(), Some("body"));
    assert_eq!(odd(&at("+0")), BTreeSet::from(["crit_dmg".to_string(), "spd".to_string()]));
    assert!(!at("+6").doubts.iter().any(|d| matches!(d, Doubt::SubCount { .. })));
}

#[test]
fn role_levels_and_names() {
    let c = catalog();
    let (level, skill, bad) = (lines(&[(0, 0, "Lv."), (0, 90, "9O/90")]), column(&["6/10"]), column(&["12/10"]));
    let r = role(&c, &column(&["Adalne  Lv.90"]), &[("level", &level), ("skill", &skill)]);
    assert_eq!(r.doubts, []);
    assert_eq!((r.id.as_deref(), r.name.as_deref()), (Some("ada"), Some("Adaline")));
    assert_eq!(r.tracks, BTreeMap::from([("level".into(), 90), ("skill".into(), 6)]));
    // Due nomi quasi alla pari: nessuno dei due. Un livello oltre il massimo non entra.
    let r = role(&c, &column(&["Mari"]), &[("skill", &bad), ("level", &[])]);
    assert_eq!((r.id, r.tracks.len()), (None, 0));
    assert_eq!(
        r.doubts,
        [
            Doubt::Ambiguous { field: Field::Name, candidates: vec!["m1".into(), "m2".into()] },
            Doubt::Missing { field: Field::Track("skill".into()) },
            Doubt::Missing { field: Field::Track("level".into()) },
        ]
    );
}

/// «Make Farewells More / Beautiful», 2026-12-30: un'arma dal nome lungo usciva come mancante.
#[test]
fn a_role_name_on_two_lines_is_one_name() {
    let mut c = catalog();
    c.roles.push(ludus_gear::catalog::CatalogRole { id: "long".into(), name: "Make Farewells More Beautiful".into(), ..Default::default() });
    let r = role(&c, &column(&["Make Farewells More", "Beautiful", "Remembrance"]), &[]);
    assert_eq!((r.id.as_deref(), r.doubts), (Some("long"), vec![]));
}

#[test]
fn two_reads_of_a_settled_panel_are_equal() {
    let one = column(&["Crit. DMG 15%"]);
    let two = lines(&[(0, 2, "Crit.DMG"), (0, 180, "15.0%")]);
    let p = wuwa();
    let at = |s: &[Line]| read(&p, &["Iron Warden", "+5"], &["Crit. Rate 22%"], s);
    assert_eq!(at(&one), at(&two));
    assert_ne!(at(&one), at(&column(&["Crit. DMG 13.8%"])));
    assert_eq!(at(&one).subs, [Sub { stat: "crit_dmg".into(), value: 15.0 }]);
    let parsed: Line = serde_json::from_str(r#"{"text":"a","box":[1,2,3,4]}"#).unwrap();
    assert_eq!(parsed.rect, [1.0, 2.0, 3.0, 4.0]);
}

#[test]
fn a_catalog_without_icons_still_loads() {
    let old = r#"{"game":"g","version":"1","roles":[],"weapons":[],"guides":[],"resources":{},"sources":{},"gear_sets":{}}"#;
    assert_eq!(serde_json::from_str::<Catalog>(old).unwrap().icons, Default::default());
    let some = old.replace(r#""gear_sets":{}"#, r#""gear_sets":{},"icons":{"gear":{"Eco":"icons/a.webp"}}"#);
    assert_eq!(serde_json::from_str::<Catalog>(&some).unwrap().icons.gear["Eco"], "icons/a.webp");
}

/// Reliquie vere lette dai fotogrammi del 2026-12-30, col profilo del gioco: ogni valore è una somma di tiri tagliata.
#[test]
fn a_truncating_game_reads_real_pieces_without_doubts() {
    let p = GameProfile::parse(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/hsr/profile.json")).unwrap()).unwrap();
    let mut catalog = catalog();
    let set = vec!["Iron Cavalry Against the Scourge".to_string()];
    catalog.gear_sets.insert("Iron Cavalry's Homing Helm".into(), set.clone());
    catalog.gear_sets.insert("Iron Cavalry's Crushing Wristguard".into(), set);
    let at = |head: &[&str], main: &str, subs: &[&str]| {
        gear(&p, &catalog, GearLines { head: &column(head), main: &column(&[main]), subs: &column(subs) }, Some(5))
    };
    // Nome e set vanno a capo.
    let set = ["Iron Cavalry Against the", "Scourge"];
    let helm = at(&[&["Iron Cavalry's Homing", "Helm", "Head", "+15"][..], &set].concat(), "HP 705", &["ATK 10.3%", "DEF 9.7%", "CRIT Rate 3.2%", "Break Effect 10.3%"]);
    assert_eq!((helm.name.as_deref(), helm.slot.as_deref(), helm.level, helm.doubts), (Some("Iron Cavalry's Homing Helm"), Some("head"), Some(15), vec![]));
    let hands = |subs: &[&str]| at(&["Iron Cavalry's Crushing", "Wristguard", "Hands", "+15"], "ATK 352", subs).doubts;
    assert_eq!(hands(&["DEF 19", "ATK 3.4%", "CRIT Rate 11.9%", "Break Effect 17.4%"]), []);
    // 3,4 % arrotondato sarebbe 3,5: un valore che nessuna somma dà resta un dubbio, e così una secondaria persa.
    assert_eq!(hands(&["DEF 19", "ATK 3.7%", "CRIT Rate 11.9%", "Break Effect 17.4%"]), [Doubt::NotARoll { stat: "atk_pct".into(), value: 3.7 }]);
    assert_eq!(hands(&["DEF 19", "ATK 3.4%", "CRIT Rate 11.9%"]), [Doubt::SubCount { read: 3, expected: 4 }]);
}

/// Zenless (31/12): «Starlight Engine Replica» va a capo, e la prima riga è un'altra arma.
#[test]
fn a_name_on_two_lines_wins_over_the_shorter_one_it_begins_with() {
    let mut c = catalog();
    c.roles = [("one", "Starlight Engine"), ("two", "Starlight Engine Replica")].map(|(id, name)| CatalogRole { id: id.into(), name: name.into(), tracks: BTreeMap::new() }).into();
    let id = |texts: &[&str]| role(&c, &column(texts), &[]).id;
    assert_eq!(id(&["Starlight Engine", "Replica"]).as_deref(), Some("two"));
    assert_eq!(id(&["Starlight Engine"]).as_deref(), Some("one"));
    assert_eq!(id(&["Starlight Engine", "Lv. 50/50"]).as_deref(), Some("one"));
}

/// Le righe della schermata vera; una letta due volte o senza il suo «%» manca, non si indovina.
#[test]
fn the_totals_of_the_overview_are_read_by_name() {
    let read = |rows: &[&str]| ludus_gear::read::totals(&wuwa(), &column(rows));
    let all = read(&["HP 17706", "ATK 2357", "Energy Regen 112.8%", "Crit. Rate 91.1%", "Crit. DMG 211.2%"]);
    assert_eq!((all["hp"], all["atk"], all["energy"], all["crit_rate"], all["crit_dmg"]), (17706.0, 2357.0, 112.8, 91.1, 211.2));
    let poor = read(&["ATK 2357", "ATK 2351", "ATK 211.2", "Crit. Rate 91.1%"]);
    assert_eq!(poor.keys().collect::<Vec<_>>(), ["crit_rate"]);
}
