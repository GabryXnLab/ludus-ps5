//! Il totale calcolato, gli obiettivi ricavati dalla guida, i pezzi da provare e il rapporto intero, su un gioco finto.

use std::collections::BTreeMap;

use ludus_gear::derive::{derive, Threshold};
use ludus_gear::farm::{Domain, FarmData};
use ludus_gear::goal::{Base, Bases, Climb, Crit, Grade, Node, SetBase, SetStep, Stats};
use ludus_gear::partial::{computed, main_value};
use ludus_gear::pins::Pin;
use ludus_gear::report::{after, count, losses, report, Data, Report};
use ludus_gear::yields::{Drops, Farm, Share};
use ludus_gear::{Catalog, Choices, GameProfile, Gear, Inventory, Role, RoleGuide, Sub, Weapon};

fn stats(list: &[(&str, f64)]) -> Stats {
    list.iter().map(|(s, v)| (s.to_string(), *v)).collect()
}

/// Un pezzo per posto, in due posti.
fn profile() -> GameProfile {
    let mut p = super::boost();
    p.slots.truncate(2);
    p.slots[0].mains = vec!["crit_rate".into(), "crit_dmg".into()];
    p.slots[1].mains = vec!["atk_pct".into(), "hp_pct".into()];
    p.pieces = 2;
    (p.weight_cap, p.lead, p.squad, p.builds) = (None, None, None, None);
    p
}

fn bases(p: &GameProfile) -> Bases {
    let (a, b, rarity) = (p.slots[0].id.clone(), p.slots[1].id.clone(), p.rarities[0].id);
    Bases {
        rarity,
        level: 80,
        scaled: BTreeMap::from([("atk".into(), "atk_pct".into())]),
        crit: Some(Crit { rate: "crit_rate".into(), dmg: "crit_dmg".into() }),
        roles: BTreeMap::from([("r".into(), Base {
            base: stats(&[("atk", 500.0), ("crit_rate", 5.0), ("crit_dmg", 50.0), ("spd", 300.0)]),
            bonus: BTreeMap::from([("nodi".into(), stats(&[("atk_pct", 10.0)]))]),
            climb: vec![Climb { to: 20, first: stats(&[("atk", 100.0)]), each: stats(&[("atk", 5.0)]) }],
            ..Default::default()
        })]),
        weapons: BTreeMap::from([("w".into(), Base { base: stats(&[("atk", 500.0)]), ranks: vec![Base { base: stats(&[("atk", 500.0)]), bonus: BTreeMap::from([("p".into(), stats(&[("crit_rate", 7.0)]))]), ..Default::default() }], ..Default::default() })]),
        sets: BTreeMap::from([("S".into(), SetBase { steps: vec![SetStep { pieces: 2, bonus: stats(&[("crit_rate", 8.0)]) }], unknown: vec![] })]),
        mains: BTreeMap::from([(a.clone(), stats(&[("crit_rate", 32.0), ("crit_dmg", 64.0)])), (b.clone(), stats(&[("atk_pct", 40.0), ("hp_pct", 50.0)]))]),
        starts: BTreeMap::from([(a, stats(&[("crit_rate", 5.0), ("crit_dmg", 10.0)])), (b, stats(&[("atk_pct", 7.0), ("hp_pct", 8.0)]))]),
        ..Default::default()
    }
}

fn piece(p: &GameProfile, id: &str, slot: usize, main: &str, level: u32, subs: &[(&str, f64)], by: Option<&str>) -> Gear {
    Gear {
        id: id.into(), name: format!("S{slot}"), set: "S".into(), slot: p.slots[slot].id.clone(), rarity: p.rarities[0].id, level, main: main.into(),
        subs: subs.iter().map(|(s, v)| Sub { stat: s.to_string(), value: *v }).collect(), locked: None, discarded: None, equipped_by: by.map(Into::into), pile: None,
    }
}

fn role(level: u32) -> Role {
    Role { id: "r".into(), name: "R".into(), tracks: BTreeMap::from([("level".into(), level), ("weapon".into(), 80)]), weapon: Some("w".into()), filled: None }
}

fn held(rank: Option<u32>) -> Weapon {
    Weapon { id: "w0".into(), weapon: "w".into(), name: "W".into(), rarity: None, level: Some(80), rank, locked: None, worn: Some(true) }
}

fn top(p: &GameProfile) -> u32 {
    p.rarities[0].max_level()
}

#[test]
fn the_computed_total_adds_up_by_hand() {
    let p = profile();
    let b = bases(&p);
    let (one, two) = (piece(&p, "1", 0, "crit_rate", top(&p), &[("crit_dmg", 10.0)], Some("r")), piece(&p, "2", 1, "atk_pct", top(&p), &[("atk", 30.0)], Some("r")));
    let bag = Inventory { weapons: vec![held(Some(2))], ..Default::default() };
    let c = computed(&p, &b, &bag, &role(80), None, &[&one, &two]).unwrap();
    // (500 + 500) × (1 + 10 % nodi + 40 % principale) + 30; critico 5 + 7 arma + 32 + 8 set.
    assert!((c.shown.total["atk"] - 1530.0).abs() < 1e-9 && (c.shown.total["crit_rate"] - 52.0).abs() < 1e-9 && (c.shown.total["crit_dmg"] - 60.0).abs() < 1e-9);
    assert_eq!(c.shown.base["atk"], 1000.0);
    // A livello 11 il personaggio ha 100 + 5 × 10.
    assert_eq!(computed(&p, &b, &bag, &role(11), None, &[]).unwrap().shown.base["atk"], 650.0);
    // Fra 20 e 80 la fonte tace: è un non so.
    assert!(computed(&p, &b, &bag, &role(50), None, &[]).is_err());
    let unsure = computed(&p, &b, &Inventory::default(), &role(80), None, &[]).unwrap();
    assert!(unsure.doubts.iter().any(|d| d.contains("grado")), "{:?}", unsure.doubts);
}

#[test]
fn below_the_top_the_second_statistic_and_the_closed_nodes_are_not_the_ones_of_the_top() {
    let p = profile();
    let mut b = bases(&p);
    let own = b.roles.get_mut("r").unwrap();
    own.nodes = vec![Node { level: 1, gives: stats(&[("atk_pct", 4.0)]) }, Node { level: 60, gives: stats(&[("atk_pct", 6.0)]) }];
    own.climb = vec![Climb { to: 80, first: stats(&[("atk", 100.0)]), each: stats(&[("atk", 5.0)]) }];
    let arm = b.weapons.get_mut("w").unwrap();
    arm.ranks.clear();
    arm.bonus = [("seconda statistica".to_owned(), stats(&[("crit_rate", 20.0)]))].into();
    arm.climb = own_climb();
    arm.second = [(1, stats(&[("crit_rate", 5.0)])), (45, stats(&[("crit_rate", 12.0)])), (80, stats(&[("crit_rate", 20.0)]))].into();
    let at = |level: u32, weapon: u32| {
        let mut r = role(level);
        r.tracks.insert("weapon".into(), weapon);
        computed(&p, &b, &Inventory::default(), &r, None, &[]).unwrap()
    };
    // Personaggio 100 + 5 × 49, arma 50 + 2 × 49, e solo il nodo aperto: 4 %. Critico 5 + 12.
    let half = at(50, 50);
    assert!((half.shown.total["atk"] - 493.0 * 1.04).abs() < 1e-9 && (half.shown.total["crit_rate"] - 17.0).abs() < 1e-9, "{half:?}");
    assert!(half.doubts.iter().any(|d| d.contains("nodi dell'albero non letti") && d.contains("ATK +4 %")), "{:?}", half.doubts);
    // Al massimo ci sono tutti e due, e la seconda statistica è quella intera.
    let full = at(80, 80);
    assert!((full.shown.total["crit_rate"] - 25.0).abs() < 1e-9 && full.doubts.iter().any(|d| d.contains("ATK +10 %")), "{full:?}");
}

fn own_climb() -> Vec<Climb> {
    vec![Climb { to: 80, first: stats(&[("atk", 50.0)]), each: stats(&[("atk", 2.0)]) }]
}

#[test]
fn a_piece_on_its_way_counts_what_it_gives_today() {
    let p = profile();
    let mut b = bases(&p);
    let half = piece(&p, "1", 0, "crit_rate", 0, &[], None);
    assert_eq!(main_value(&p, &b, &half).unwrap(), 5.0);
    assert_eq!(main_value(&p, &b, &Gear { level: top(&p), ..half.clone() }).unwrap(), 32.0);
    b.starts.clear();
    assert!(main_value(&p, &b, &half).is_err());
}

fn guide() -> RoleGuide {
    let mut g = super::guide("r", "S", &[], &[("crit_rate", 1.0), ("crit_dmg", 0.9), ("atk_pct", 0.7)]);
    g.pieces = BTreeMap::from([("S".into(), 2)]);
    let p = profile();
    g.mains = BTreeMap::from([(p.slots[0].id.clone(), p.slots[0].mains.clone()), (p.slots[1].id.clone(), vec!["atk_pct".into()])]);
    g
}

fn catalog(p: &GameProfile) -> Catalog {
    let slots = p.slots.iter().map(|s| s.id.clone()).collect();
    let domain = Domain { id: "d".into(), name: "D".into(), energy: 40, sets: vec!["S".into()], slots, weak: BTreeMap::new() };
    Catalog { guides: vec![guide()], bases: Some(bases(p)), farm: FarmData { domains: vec![domain], traits: BTreeMap::new() }, ..Default::default() }
}

#[test]
fn aims_come_from_the_guide_and_nothing_is_made_up() {
    let p = profile();
    let c = catalog(&p);
    let d = derive(&p, &c, &Inventory::default(), &guide(), &[]).unwrap();
    assert_eq!(d.aim.metric.scale, "atk");
    assert_eq!(d.aim.metric.crit_from, Some(0.0));
    // Nessuna soglia dalle fonti: resta la sola regola di chi attacca.
    assert_eq!(d.aim.bounds.iter().map(|b| b.stat.as_str()).collect::<Vec<_>>(), ["crit_rate"]);
    let told = |battle| Threshold { role: "r".into(), stat: "spd".into(), min: Some(400.0), max: None, source: "x".into(), battle };
    assert_eq!(derive(&p, &c, &Inventory::default(), &guide(), &[told(false)]).unwrap().aim.bounds.len(), 2);
    let only = derive(&p, &c, &Inventory::default(), &guide(), &[told(true)]).unwrap();
    assert_eq!((only.aim.bounds.len(), only.battle.len()), (1, 1));
}

fn drops(p: &GameProfile) -> Drops {
    let share = |list: &[(&str, f64)]| Share { p: stats(list), ..Default::default() };
    Drops {
        rarity: p.rarities[0].id,
        farms: vec![Farm { id: "f".into(), pieces: share(&[("2", 1.0)]), slots: share(&[(&p.slots[0].id, 0.5), (&p.slots[1].id, 0.5)]), sets: Default::default() }],
        mains: BTreeMap::from([(p.slots[0].id.clone(), share(&[("crit_rate", 0.5), ("crit_dmg", 0.5)])), (p.slots[1].id.clone(), share(&[("atk_pct", 1.0)]))]),
        credits: None,
    }
}

fn told(p: &GameProfile, c: &Catalog, gear: Vec<Gear>) -> Report {
    let bag = Inventory { roles: vec![role(80)], gear, weapons: vec![held(Some(1))], ..Default::default() };
    let (seen, drops) = (BTreeMap::new(), drops(p));
    report(&Data { profile: p, catalog: c, inventory: &bag, thresholds: &[], start: &BTreeMap::new(), choices: &Choices::default(), seen: &seen, drops: Some(&drops), first: &[], min_gain: 1.0, draws: 400 }).unwrap()
}

#[test]
fn the_report_swaps_for_free_and_says_what_to_try() {
    let p = profile();
    let c = catalog(&p);
    let full = top(&p);
    let gear = vec![
        piece(&p, "1", 0, "crit_rate", full, &[("crit_rate", 3.0)], Some("r")),
        piece(&p, "2", 1, "atk_pct", full, &[("atk", 10.0)], Some("r")),
        piece(&p, "3", 1, "atk_pct", full, &[("crit_dmg", 20.0), ("crit_rate", 9.0)], None),
        piece(&p, "4", 0, "crit_rate", 0, &[("crit_dmg", 6.0), ("crit_rate", 3.0)], None),
        // La guida non vuole questa principale.
        piece(&p, "5", 1, "hp_pct", full, &[("crit_dmg", 60.0)], None),
    ];
    let bag = Inventory { roles: vec![role(80)], gear, weapons: vec![held(Some(1))], ..Default::default() };
    let drops = drops(&p);
    let seen = BTreeMap::new();
    let data = Data { profile: &p, catalog: &c, inventory: &bag, thresholds: &[], start: &BTreeMap::new(), choices: &Choices::default(), seen: &seen, drops: Some(&drops), first: &[], min_gain: 1.0, draws: 400 };
    let r = report(&data).unwrap();
    let row = &r.rows[0];
    assert_eq!(row.moves, [(Some("2".to_owned()), "3".to_owned())]);
    assert!(!row.read && row.whole && row.finished && row.gain.unwrap() > 0.0, "{row:?}");
    assert!(row.short.len() == 1 && row.still.is_empty(), "{:?} {:?}", row.short, row.still);
    assert!(row.trials.iter().all(|t| t.gear == "4") && !row.trials.is_empty(), "{:?}", row.trials);
    let trial = &row.trials[0];
    assert!(trial.then.as_ref().unwrap()["crit_dmg"] > row.then["crit_dmg"]);
    // Il conto mostrato è lo stesso da cui esce il guadagno.
    let b = c.bases.as_ref().unwrap();
    let worth = |t| count(&row.aim.metric, b, t).unwrap().worth();
    assert!(((worth(&row.then) / worth(&row.now) - 1.0) * 100.0 - row.gain.unwrap()).abs() < 1e-9);
    assert!(row.attacks && (row.hit(b, &row.now, &row.then).unwrap() - row.gain.unwrap()).abs() < 1e-9, "senza bonus pesati il danno è tutto il punteggio");
    assert_eq!(ludus_gear::report::Row { attacks: false, ..row.clone() }.hit(b, &row.now, &row.then), None);
    assert!(r.places.as_ref().unwrap()[0].value > 0.0);
    assert_eq!(report(&data).unwrap(), r, "stessi dati, rapporto diverso");
}

#[test]
fn what_loses_a_guide_minimum_is_weighed_and_not_advised() {
    let p = profile();
    let c = catalog(&p);
    let full = top(&p);
    let worn = || vec![piece(&p, "1", 0, "crit_rate", full, &[("crit_dmg", 6.0)], Some("r")), piece(&p, "2", 1, "atk_pct", full, &[("crit_rate", 9.0), ("spd", 5.0)], Some("r"))];
    // Rende di più, ma toglie velocità; «slow» rende meno e la tiene.
    let fast = piece(&p, "3", 1, "atk_pct", full, &[("crit_rate", 9.0), ("crit_dmg", 60.0)], None);
    let slow = piece(&p, "4", 1, "atk_pct", full, &[("crit_rate", 9.0), ("crit_dmg", 20.0), ("spd", 5.0)], None);
    let with = |min: f64, free: Vec<Gear>| {
        let bag = Inventory { roles: vec![role(80)], gear: [worn(), free].concat(), weapons: vec![held(Some(1))], ..Default::default() };
        let told = [Threshold { role: "r".into(), stat: "spd".into(), min: Some(min), max: None, source: "x".into(), battle: true }];
        report(&Data { profile: &p, catalog: &c, inventory: &bag, thresholds: &told, start: &BTreeMap::new(), choices: &Choices::default(), seen: &BTreeMap::new(), drops: None, first: &[], min_gain: 1.0, draws: 400 }).unwrap().rows.remove(0)
    };
    let to = |id: &str| vec![(Some("2".to_owned()), id.to_owned())];
    // Già sotto il minimo (305 su 400): non si scende ancora.
    let both = with(400.0, vec![fast.clone(), slow.clone()]);
    let risky = both.risky.as_ref().unwrap();
    assert_eq!((&both.moves, &risky.moves), (&to("4"), &to("3")));
    assert!(risky.gain > both.gain && both.crossed(&both.now, &both.then).is_empty() && both.crossed(&both.now, &risky.then).len() == 1, "{both:?}");
    // Senza alternativa resta com'è, e lo scambio si valuta soltanto.
    let alone = with(400.0, vec![fast.clone()]);
    assert_eq!((alone.moves.len(), &alone.risky.unwrap().moves), (0, &to("3")));
    // Un minimo che resta raggiunto non ferma niente.
    let fine = with(300.0, vec![fast, slow]);
    assert_eq!((fine.moves, fine.risky), (to("3"), None));
}

#[test]
fn a_change_says_everything_it_takes_away() {
    let p = profile();
    let mut b = bases(&p);
    let step = |pieces: usize, bonus: &[(&str, f64)]| SetStep { pieces, bonus: stats(bonus) };
    b.sets.insert("T".into(), SetBase { steps: vec![step(2, &[("crit_rate", 8.0)]), step(4, &[])], unknown: vec![] });
    b.sets.insert("F".into(), SetBase { steps: vec![step(1, &[("crit_rate", 8.0)]), step(2, &[("spd", 6.0)])], unknown: vec![] });
    b.sets.insert("B".into(), SetBase { steps: vec![SetStep { pieces: 2, bonus: Stats::new() }], unknown: vec![] });
    b.sets.insert("X".into(), SetBase { steps: vec![], unknown: vec!["effetto da 2 pezzi".into()] });
    let of = |set: &str, id: &str, slot: usize, subs: &[(&str, f64)]| Gear { set: set.into(), ..piece(&p, id, slot, ["crit_rate", "atk_pct"][slot], top(&p), subs, None) };
    let total = |spd: f64| stats(&[("atk", 1500.0), ("crit_rate", 40.0), ("crit_dmg", 50.0), ("spd", spd)]);
    let lost = |old: [&Gear; 2], new: [&Gear; 2], spd: f64| losses(&p, &b, (&total(100.0), &old), (&total(spd), &new)).unwrap();
    let (s, t, other) = (of("S", "1", 0, &[]), of("S", "2", 1, &[]), of("S", "3", 1, &[("crit_dmg", 5.0)]));
    assert!(lost([&s, &t], [&s, &other], 100.0).none());
    // La velocità non conta per la guida, e un calo più piccolo di ciò che la scheda mostra è comunque un calo.
    let slower = lost([&s, &t], [&s, &other], 99.99);
    assert!(!slower.none() && slower.stats == [("spd".to_owned(), 100.0, 99.99)], "{slower:?}");
    // Ciò che il totale non ha non è «fermo»: non si sa.
    let strange = lost([&s, &t], [&s, &of("S", "4", 1, &[("break", 5.0)])], 100.0);
    assert!(!strange.none() && strange.unknown == ["break"], "{strange:?}");
    // Il primo gradino di un set a più gradini dà solo statistiche, già nel totale.
    let bonus = lost([&of("T", "5", 0, &[]), &of("T", "6", 1, &[])], [&s, &t], 100.0);
    assert!(bonus.none() && bonus.sets.len() == 1 && bonus.sets[0].gave == stats(&[("crit_rate", 8.0)]), "{bonus:?}");
    // Un effetto di battaglia: da solo, accanto a un bonus (ultimo gradino, set a gradino unico), o mai letto.
    for set in ["B", "F", "S", "X"] {
        let fight = lost([&of(set, "7", 0, &[]), &of(set, "8", 1, &[])], [&of("T", "9", 0, &[]), &of(set, "8", 1, &[])], 100.0);
        assert!(!fight.none() && fight.sets.len() == 1 && (fight.sets[0].set.as_str(), fight.sets[0].pieces) == (set, 2), "{fight:?}");
    }
    let bag = Inventory { gear: vec![s.clone(), t.clone(), other.clone()], ..Default::default() };
    let ids: Vec<&str> = after(&bag, &[&bag.gear[0], &bag.gear[1]], &[(Some("2".into()), "3".into())]).iter().map(|g| g.id.as_str()).collect();
    assert_eq!(ids, ["1", "3"]);
}

#[test]
fn a_change_says_which_minimum_it_loses() {
    let p = profile();
    let gear = vec![piece(&p, "1", 0, "crit_rate", top(&p), &[("crit_rate", 9.0)], Some("r")), piece(&p, "2", 1, "atk_pct", top(&p), &[], Some("r"))];
    let mut row = told(&p, &catalog(&p), gear).rows.remove(0);
    row.battle = vec![Threshold { role: "r".into(), stat: "atk".into(), min: Some(2000.0), max: None, source: "x".into(), battle: true }];
    let now = stats(&[("crit_rate", 54.0), ("atk", 1500.0)]);
    let lost = |rate: f64, atk: f64| row.crossed(&now, &stats(&[("crit_rate", rate), ("atk", atk)])).into_iter().map(|c| (c.stat, c.aim, c.held)).collect::<Vec<_>>();
    assert_eq!(lost(49.0, 1400.0), [("crit_rate".to_owned(), true, true), ("atk".to_owned(), false, false)]);
    assert_eq!(lost(51.0, 1600.0), [], "sopra il minimo, o in salita, non si segnala niente");
}

#[test]
fn a_main_the_guide_puts_later_does_not_take_the_place_of_an_earlier_one() {
    let p = profile();
    let full = top(&p);
    let gear = [
        piece(&p, "1", 0, "crit_rate", full, &[("crit_dmg", 6.0)], Some("r")),
        piece(&p, "2", 1, "atk_pct", full, &[("crit_rate", 9.0)], Some("r")),
        piece(&p, "3", 1, "hp_pct", full, &[("crit_dmg", 90.0), ("crit_rate", 12.0)], None),
    ];
    let with = |mains: [&str; 2]| {
        let mut c = catalog(&p);
        c.guides[0].mains.insert(p.slots[1].id.clone(), mains.map(Into::into).into());
        told(&p, &c, gear.to_vec()).rows.remove(0).moves
    };
    // Gli stessi pezzi: cambia solo l'ordine della guida.
    assert_eq!(with(["atk_pct", "hp_pct"]), []);
    assert_eq!(with(["hp_pct", "atk_pct"]), [(Some("2".to_owned()), "3".to_owned())]);
}

#[test]
fn a_set_is_not_completed_at_a_loss() {
    let p = profile();
    let mut c = catalog(&p);
    c.bases.as_mut().unwrap().sets.insert("T".into(), SetBase::default());
    let full = top(&p);
    let other = |g: Gear| Gear { set: "T".into(), name: format!("T{}", g.id), ..g };
    let worn = [
        other(piece(&p, "1", 0, "crit_rate", full, &[("crit_rate", 9.0), ("crit_dmg", 40.0)], Some("r"))),
        other(piece(&p, "2", 1, "atk_pct", full, &[("crit_dmg", 40.0), ("crit_rate", 9.0)], Some("r"))),
    ];
    let with = |level: u32, dmg: f64| {
        let free = [piece(&p, "3", 0, "crit_rate", level, &[("crit_dmg", dmg)], None), piece(&p, "4", 1, "atk_pct", level, &[("crit_dmg", dmg), ("crit_rate", 9.0)], None)];
        told(&p, &c, worn.iter().cloned().chain(free).collect()).rows.remove(0)
    };
    let weak = with(0, 5.0);
    assert!(weak.moves.is_empty() && weak.doubts.iter().any(|d| d.contains("nessun set intero")), "{weak:?}");
    let strong = with(full, 90.0);
    assert!(strong.moves.len() == 2 && strong.gain.unwrap() > 0.0, "{strong:?}");
}

#[test]
fn a_piece_of_another_rarity_counts_its_own_values() {
    let mut p = profile();
    let mut four = p.rarities[0].clone();
    four.id = 4;
    four.steps.pop();
    p.rarities.push(four);
    let mut b = bases(&p);
    let rarity = p.rarities[1].id;
    let low = Gear { rarity, level: p.rarities[1].max_level(), ..piece(&p, "1", 0, "crit_rate", 0, &[], None) };
    assert!(main_value(&p, &b, &low).unwrap_err().contains("rarità"), "senza dati è un non so, non il valore della rarità più alta");
    let slot = p.slots[0].id.clone();
    let grade = |v: f64| BTreeMap::from([(slot.clone(), stats(&[("crit_rate", v)]))]);
    b.lesser.insert(rarity, Grade { mains: grade(20.0), starts: grade(4.0) });
    assert_eq!(main_value(&p, &b, &low).unwrap(), 20.0);
    assert_eq!(main_value(&p, &b, &Gear { level: 0, ..low }).unwrap(), 4.0);
}

#[test]
fn a_game_without_known_domains_says_it_does_not_know() {
    let p = profile();
    let mut c = catalog(&p);
    let worn = || vec![piece(&p, "1", 0, "crit_rate", top(&p), &[], Some("r")), piece(&p, "2", 1, "atk_pct", top(&p), &[("crit_rate", 9.0)], Some("r"))];
    assert!(told(&p, &c, worn()).places.is_some());
    c.farm.domains.clear();
    assert_eq!(told(&p, &c, worn()).places, None, "un elenco vuoto si legge come «non c'è niente da cercare»");
}

#[test]
fn a_domain_counts_the_piece_to_finish_only_when_it_keeps_the_aims() {
    let p = profile();
    let c = catalog(&p);
    let full = top(&p);
    let value = |rate: f64, spare: Option<Gear>| {
        let worn = [piece(&p, "1", 0, "crit_rate", full, &[("spd", 2.0)], Some("r")), piece(&p, "2", 1, "atk_pct", full, &[("crit_rate", rate)], Some("r"))];
        let r = told(&p, &c, worn.into_iter().chain(spare.clone()).collect());
        assert_eq!(r.rows[0].trials.iter().any(|t| t.gear == "4"), spare.is_some(), "{:?}", r.rows[0].trials);
        r.places.unwrap()[0].value
    };
    let good = piece(&p, "4", 0, "crit_rate", 0, &[("crit_dmg", 6.0), ("atk_pct", 4.0)], None);
    assert!(value(9.0, Some(good)) < value(9.0, None));
    // Con fortuna media la probabilità di critico finisce sotto il 50 %: ci riesce solo con tiri buoni, quindi non è già in casa.
    let risky = piece(&p, "4", 0, "crit_dmg", 0, &[("crit_rate", 3.0), ("atk_pct", 4.0), ("spd", 2.0), ("hp_pct", 4.0)], None);
    assert_eq!(value(28.0, Some(risky)), value(28.0, None));
}

/// Un pezzo scelto a mano resta a chi è destinato: negli scambi, fra i pezzi da provare e negli scambi fra due personaggi.
#[test]
fn a_piece_chosen_by_hand_is_not_advised_away() {
    let p = profile();
    let full = top(&p);
    let gear = vec![
        piece(&p, "1", 0, "crit_rate", full, &[("crit_rate", 3.0)], Some("r")),
        piece(&p, "2", 1, "atk_pct", full, &[("atk", 10.0)], Some("r")),
        piece(&p, "3", 1, "atk_pct", full, &[("crit_dmg", 20.0), ("crit_rate", 9.0)], None),
        piece(&p, "4", 0, "crit_rate", 0, &[("crit_dmg", 6.0), ("crit_rate", 3.0)], None),
    ];
    let with = |role: &str, id: &str| {
        let mut c = catalog(&p);
        let pin = vec![Pin::of(gear.iter().find(|g| g.id == id).unwrap())];
        if role == "r" { c.guides[0].gear = pin } else { c.guides.push(RoleGuide { role: role.into(), gear: pin, ..guide() }) }
        told(&p, &c, gear.clone()).rows.remove(0)
    };
    let plain = told(&p, &catalog(&p), gear.clone()).rows.remove(0);
    assert!(plain.moves == [(Some("2".to_owned()), "3".to_owned())] && plain.trials.iter().any(|t| t.gear == "4"));
    assert!(with("r", "2").moves.is_empty(), "il suo resta addosso");
    assert!(with("z", "3").moves.is_empty(), "libero, ma di un altro");
    assert!(with("z", "4").trials.iter().all(|t| t.gear != "4"), "e non ci si spende");
}

#[test]
fn a_piece_chosen_by_hand_is_not_traded() {
    let p = profile();
    let full = top(&p);
    let mut c = catalog(&p);
    c.guides.push(RoleGuide { role: "s".into(), ..guide() });
    let roles = &mut c.bases.as_mut().unwrap().roles;
    let same = roles["r"].clone();
    roles.insert("s".into(), same);
    let gear = vec![
        piece(&p, "1", 0, "crit_rate", full, &[], Some("r")),
        piece(&p, "2", 1, "atk_pct", full, &[("crit_dmg", 6.0)], Some("r")),
        piece(&p, "3", 0, "crit_rate", full, &[("crit_dmg", 90.0)], Some("s")),
        piece(&p, "4", 1, "atk_pct", full, &[("crit_dmg", 40.0)], Some("s")),
    ];
    let trades = |c: &Catalog| {
        let bag = Inventory { roles: vec![role(80), Role { id: "s".into(), ..role(80) }], gear: gear.clone(), weapons: vec![held(Some(1))], ..Default::default() };
        report(&Data { profile: &p, catalog: c, inventory: &bag, thresholds: &[], start: &BTreeMap::new(), choices: &Choices::default(), seen: &BTreeMap::new(), drops: None, first: &["r".to_owned()], min_gain: 1.0, draws: 400 }).unwrap().trades
    };
    let about = |all: &[ludus_gear::report::Trade], id: &str| all.iter().any(|t| t.gear == id || t.gives == id);
    assert!(about(&trades(&c), "4") && about(&trades(&c), "2"));
    for (at, n) in [(0, 1), (1, 3)] {
        let mut c = c.clone();
        c.guides[at].gear = vec![Pin::of(&gear[n])];
        assert!(!about(&trades(&c), &gear[n].id), "{}", gear[n].id);
    }
}
