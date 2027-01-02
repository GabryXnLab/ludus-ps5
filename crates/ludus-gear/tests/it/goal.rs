//! Obiettivi sui due profili: a rivelazioni (Echo) e a potenziamenti (relic).

use std::collections::BTreeMap;

use ludus_gear::goal::{current, goal, Base, Bases, Crit, Effort, Goal, GoalGuide, SetBase, SetStep, Stats};
use ludus_gear::{Gear, Sub};

use super::{boost, wuwa};

fn stats(list: &[(&str, f64)]) -> Stats {
    list.iter().map(|(s, v)| (s.to_string(), *v)).collect()
}

fn base(base: &[(&str, f64)], bonus: &[(&str, f64)]) -> Base {
    Base { base: stats(base), bonus: BTreeMap::from([("bonus".into(), stats(bonus))]), ..Default::default() }
}

/// I numeri di un personaggio vero al livello 90 con un'arma a 5 stelle (client 4.0.0).
fn reveal_bases() -> Bases {
    let slot = |s: &str, v: &[(&str, f64)]| (s.to_owned(), stats(v));
    Bases {
        rarity: 5,
        level: 90,
        scaled: BTreeMap::from([("atk".into(), "atk_pct".into())]),
        crit: Some(Crit { rate: "crit_rate".into(), dmg: "crit_dmg".into() }),
        roles: BTreeMap::from([(
            "r".into(),
            base(&[("atk", 462.5), ("crit_rate", 5.0), ("crit_dmg", 150.0), ("energy", 100.0), ("fusion", 0.0), ("skill", 0.0)], &[("crit_rate", 8.0), ("atk_pct", 12.0)]),
        )]),
        weapons: BTreeMap::from([("w".into(), base(&[("atk", 587.5)], &[("crit_rate", 24.3), ("energy", 12.8)])), ("plain".into(), base(&[("atk", 300.0)], &[]))]),
        sets: BTreeMap::from([("S".into(), SetBase { steps: vec![SetStep { pieces: 2, bonus: stats(&[("fusion", 10.0)]) }], unknown: vec![] })]),
        mains: BTreeMap::from([
            slot("cost4", &[("crit_rate", 22.0), ("crit_dmg", 44.0)]),
            slot("cost3", &[("fusion", 30.0), ("atk_pct", 30.0)]),
            slot("cost1", &[("atk_pct", 18.0)]),
        ]),
        fixed: BTreeMap::from([slot("cost4", &[("atk", 150.0)]), slot("cost3", &[("atk", 100.0)])]),
        ..Default::default()
    }
}

fn tiers(list: &[&[&str]]) -> Vec<Vec<String>> {
    list.iter().map(|t| t.iter().map(|s| s.to_string()).collect()).collect()
}

fn reveal_guide() -> GoalGuide {
    GoalGuide {
        role: "r".into(),
        slots: ["cost4", "cost3", "cost3", "cost1", "cost1"].map(String::from).to_vec(),
        sets: vec![("S".into(), 5)],
        mains: BTreeMap::from([
            ("cost4".into(), tiers(&[&["crit_rate"], &["crit_dmg"]])),
            ("cost3".into(), tiers(&[&["fusion", "fusion"], &["fusion", "atk_pct"]])),
            ("cost1".into(), tiers(&[&["atk_pct", "atk_pct"]])),
        ]),
        priority: tiers(&[&["crit_rate", "crit_dmg"], &["skill"], &["atk_pct"]]),
        ..GoalGuide::default()
    }
}

fn value(goal: &Goal, stat: &str) -> Result<f64, String> {
    goal.targets.iter().find(|t| t.stat == stat).unwrap_or_else(|| panic!("{stat} non richiesta")).value.clone()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn the_worn_pieces_add_up_as_by_hand() {
    let piece = |name: &str, slot: &str, main: &str, subs: &[(&str, f64)]| Gear {
        id: name.into(),
        name: name.into(),
        set: "S".into(),
        slot: slot.into(),
        rarity: 5,
        level: 25,
        main: main.into(),
        subs: subs.iter().map(|(s, v)| Sub { stat: s.to_string(), value: *v }).collect(),
        locked: Some(false),
        discarded: Some(false),
        equipped_by: Some("r".into()),
        pile: None,
    };
    let mut worn = [
        piece("a", "cost4", "crit_rate", &[("crit_rate", 7.5), ("crit_dmg", 15.0)]),
        piece("b", "cost3", "fusion", &[("crit_rate", 7.5), ("crit_dmg", 15.0)]),
        piece("c", "cost3", "atk_pct", &[("skill", 8.6), ("atk", 40.0), ("atk_pct", 10.1), ("crit_dmg", 16.2)]),
        piece("d", "cost1", "atk_pct", &[("crit_rate", 8.7), ("crit_dmg", 15.0)]),
        piece("e", "cost1", "atk_pct", &[("skill", 6.4), ("crit_rate", 8.1), ("atk_pct", 7.9)]),
    ];
    let wanted = ["atk", "crit_rate", "crit_dmg", "energy", "fusion", "skill"].map(String::from);
    let read = |worn: &[Gear]| current(&wuwa(), &reveal_bases(), "r", "w", &worn.iter().collect::<Vec<_>>(), &wanted);
    // 1050 × (1 + 0,12 + 0,30 + 0,18 + 0,18 + 0,101 + 0,079) + 150 + 100 + 100 + 40; 5 + 8 + 24,3 + 22 + 31,8.
    let by_hand = [2448.0, 91.1, 211.2, 112.8, 40.0, 15.0];
    for (t, expected) in read(&worn).iter().zip(by_hand) {
        assert!(close(*t.value.as_ref().unwrap(), expected), "{t:?}");
    }
    // Un pezzo non al massimo ha una principale che il catalogo non dà: nessun numero inventato.
    worn[0].level = 20;
    assert!(read(&worn).iter().all(|t| t.value.is_err()));
}

#[test]
fn realistic_rolls_grow_with_the_pieces_tried() {
    let rolls = |attempts| goal(&wuwa(), &reveal_bases(), &reveal_guide(), "w", Effort { attempts }).unwrap().rolls;
    // Un pezzo a caso: ogni secondaria esce 5 volte su 13, per cinque pezzi.
    let random = rolls(1);
    assert!(random.values().all(|n| close(*n, 25.0 / 13.0)), "{random:?}");
    let some = rolls(20);
    assert!(close(some["crit_rate"], 5.0) && close(some["crit_dmg"], 5.0) && some["skill"] > some["atk_pct"], "{some:?}");
    assert!(rolls(2000)["atk_pct"] > 4.99);
    for n in [1, 20, 2000] {
        assert!(close(rolls(n).values().sum::<f64>(), 25.0));
    }
}

#[test]
fn a_goal_is_the_sum_of_its_parts_with_median_rolls() {
    let g = goal(&wuwa(), &reveal_bases(), &reveal_guide(), "w", Effort::default()).unwrap();
    assert_eq!(g.mains.iter().filter(|m| m.0 == "cost4").map(|m| m.1.as_str()).collect::<Vec<_>>(), ["crit_dmg"]);
    assert!(close(value(&g, "crit_rate").unwrap(), 5.0 + 8.0 + 24.3 + 5.0 * 7.5));
    assert!(close(value(&g, "crit_dmg").unwrap(), 150.0 + 44.0 + 5.0 * 15.0));
    assert!(close(value(&g, "fusion").unwrap(), 70.0));
    let atk = g.targets.iter().find(|t| t.stat == "atk").unwrap();
    assert!(atk.parts.iter().any(|p| p.from == "base arma" && close(p.value, 587.5)));
}

#[test]
fn a_floor_is_reached_first_and_not_exceeded() {
    let (p, b, mut guide) = (wuwa(), reveal_bases(), reveal_guide());
    guide.floors = stats(&[("energy", 125.0)]);
    let g = goal(&p, &b, &guide, "plain", Effort::default()).unwrap();
    assert!(close(value(&g, "energy").unwrap(), 125.0) && g.notes.is_empty(), "{g:?}");
    assert!(g.rolls["crit_rate"] < 5.0);
    guide.floors = stats(&[("energy", 250.0)]);
    let g = goal(&p, &b, &guide, "plain", Effort::default()).unwrap();
    assert!(value(&g, "energy").unwrap() < 250.0 && g.notes[0].contains("sotto la soglia"), "{g:?}");
}

#[test]
fn crit_rate_never_goes_over_100() {
    let (mut b, mut guide) = (reveal_bases(), reveal_guide());
    b.roles.get_mut("r").unwrap().bonus.insert("altro".into(), stats(&[("crit_rate", 45.0)]));
    guide.mains.insert("cost4".into(), tiers(&[&["crit_dmg"]]));
    let g = goal(&wuwa(), &b, &guide, "w", Effort::default()).unwrap();
    assert!(value(&g, "crit_rate").unwrap() <= 100.0 && g.rolls["crit_rate"] < 5.0, "{g:?}");
    assert!(close(g.rolls["crit_dmg"], 5.0) && g.notes[0].contains("tetto"));
}

#[test]
fn missing_data_leaves_that_goal_out_with_its_reason() {
    let (p, mut b, guide) = (wuwa(), reveal_bases(), reveal_guide());
    b.roles.get_mut("r").unwrap().base.remove("skill");
    b.mains.get_mut("cost3").unwrap().remove("fusion");
    let g = goal(&p, &b, &guide, "w", Effort::default()).unwrap();
    assert!(value(&g, "skill").unwrap_err().contains("Resonance Skill DMG Bonus") && value(&g, "crit_dmg").is_ok());
    assert!(goal(&p, &b, &guide, "ignota", Effort::default()).unwrap().targets.iter().all(|t| t.value.is_err()));
    let empty = GoalGuide { missing: vec!["costi".into()], ..GoalGuide::default() };
    assert!(goal(&p, &b, &empty, "w", Effort::default()).unwrap_err().contains("costi"));
}

#[test]
fn boosts_spread_over_the_lines_and_the_main_cannot_repeat() {
    let mains = [("body".to_owned(), stats(&[("crit_rate", 32.0)])), ("feet".to_owned(), stats(&[("spd", 25.0)]))];
    let b = Bases {
        rarity: 5,
        level: 80,
        crit: Some(Crit { rate: "crit_rate".into(), dmg: "crit_dmg".into() }),
        roles: BTreeMap::from([("r".into(), base(&[("spd", 100.0), ("crit_rate", 5.0), ("crit_dmg", 50.0)], &[]))]),
        weapons: BTreeMap::from([("w".into(), Base::default())]),
        sets: BTreeMap::from([("S".into(), SetBase::default())]),
        mains: mains.into(),
        ..Bases::default()
    };
    let guide = GoalGuide {
        role: "r".into(),
        slots: vec!["body".into(), "feet".into()],
        sets: vec![("S".into(), 4)],
        mains: BTreeMap::from([("body".into(), tiers(&[&["crit_rate"]])), ("feet".into(), tiers(&[&["spd"]]))]),
        priority: tiers(&[&["crit_rate", "crit_dmg"], &["spd"]]),
        ..GoalGuide::default()
    };
    let g = goal(&boost(), &b, &guide, "w", Effort { attempts: 1000 }).unwrap();
    // 4 righe e 5 potenziamenti: 2,25 tiri per riga. Il critico manca sul corpo, che lo ha come principale.
    assert!(close(g.rolls["crit_rate"], 2.25) && close(g.rolls["crit_dmg"], 4.5) && close(g.rolls["spd"], 2.25), "{g:?}");
    assert!(close(value(&g, "crit_rate").unwrap(), 5.0 + 32.0 + 2.25 * 3.0));
}
