//! Il totale coi pezzi nuovi, sul caso vero di chi ha letto 73,7 % e 197,4 % a schermo (1/1/2027).

use std::collections::BTreeMap;

use ludus_gear::goal::{Bases, SetBase, SetStep, Stats};
use ludus_gear::total::{after, together, Bound, Origin, Outfit, Rules, Shown};
use ludus_gear::{GameProfile, Gear, Sub};

/// Il profilo del gioco col suo costo massimo, che la fixture comune non dichiara.
pub(crate) fn wuwa() -> GameProfile {
    let mut p = super::wuwa();
    p.weight_cap = Some(12);
    for s in &mut p.slots {
        s.weight = s.id.trim_start_matches("cost").parse().unwrap();
    }
    p
}

fn stats(list: &[(&str, f64)]) -> Stats {
    list.iter().map(|(s, v)| (s.to_string(), *v)).collect()
}

pub(crate) fn bases() -> Bases {
    let slot = |s: &str, v: &[(&str, f64)]| (s.to_owned(), stats(v));
    Bases {
        rarity: 5,
        level: 90,
        scaled: BTreeMap::from([("atk".into(), "atk_pct".into())]),
        sets: BTreeMap::from([("S".into(), SetBase { steps: vec![SetStep { pieces: 2, bonus: stats(&[("spectro", 10.0)]) }], unknown: vec![] })]),
        mains: BTreeMap::from([
            slot("cost4", &[("crit_rate", 22.0), ("crit_dmg", 44.0)]),
            slot("cost3", &[("spectro", 30.0)]),
            slot("cost1", &[("atk_pct", 18.0)]),
        ]),
        fixed: BTreeMap::from([slot("cost4", &[("atk", 150.0)]), slot("cost3", &[("atk", 100.0)])]),
        ..Default::default()
    }
}

fn piece(id: &str, slot: &str, main: &str, subs: &[(&str, f64)]) -> Gear {
    let subs = subs.iter().map(|(s, v)| Sub { stat: s.to_string(), value: *v }).collect();
    Gear { slot: slot.into(), main: main.into(), subs, ..super::echo(id, 25, &[]) }
}

pub(crate) fn worn() -> Vec<Gear> {
    vec![
        piece("rate", "cost4", "crit_rate", &[("crit_rate", 7.5), ("skill", 7.9)]),
        piece("a", "cost3", "spectro", &[("crit_rate", 8.1), ("atk_pct", 10.1), ("crit_dmg", 17.4)]),
        piece("b", "cost3", "spectro", &[("crit_rate", 8.7), ("energy", 10.8)]),
        piece("c", "cost1", "atk_pct", &[("crit_rate", 6.9), ("crit_dmg", 12.6), ("atk", 40.0)]),
        piece("d", "cost1", "atk_pct", &[("atk", 40.0), ("crit_dmg", 17.4), ("crit_rate", 7.5)]),
    ]
}

/// L'altro pezzo da 4, che dà danno critico invece di probabilità.
pub(crate) fn dmg() -> Gear {
    piece("dmg", "cost4", "crit_dmg", &[("crit_dmg", 15.0), ("energy", 10.8), ("crit_rate", 7.5)])
}

pub(crate) fn shown() -> Shown {
    Shown { total: stats(&[("atk", 1802.0), ("crit_rate", 73.7), ("crit_dmg", 197.4), ("energy", 110.8)]), base: stats(&[("atk", 774.0)]) }
}

pub(crate) fn at_least(stat: &str, min: f64) -> Bound {
    Bound { stat: stat.into(), min: Some(min), max: None, origin: Origin::User, source: "prova".into(), firm: false }
}

fn search(free: &[Gear], bounds: &[Bound], sets: &[(String, usize)]) -> Vec<Outfit> {
    let crit = |t: &Stats| t["atk"] * (1.0 + t["crit_rate"].min(100.0) * (t["crit_dmg"] - 100.0) / 1e4);
    let (worn, free) = (worn(), free.iter().collect::<Vec<_>>());
    together(&wuwa(), &bases(), &shown(), &worn.iter().collect::<Vec<_>>(), &free, &Rules { sets, bounds, lead: None, same_slots: false, tie: None }, &crit).unwrap()
}

#[test]
fn a_swap_moves_the_total_the_game_shows() {
    let (old, new) = (worn(), dmg());
    let mut next: Vec<&Gear> = old.iter().skip(1).collect();
    next.push(&new);
    let all: Vec<&Gear> = old.iter().collect();
    let t = after(&wuwa(), &bases(), &shown(), &all, &next).unwrap();
    for (stat, want) in [("crit_rate", 51.7), ("crit_dmg", 256.4), ("energy", 121.6), ("atk", 1802.0)] {
        assert!((t[stat] - want).abs() < 1e-6, "{stat}: {} invece di {want}", t[stat]);
    }
    // Una percentuale agisce sulla sola base: senza il 18 % di un pezzo da 1, e i suoi 40 piatti.
    let t = after(&wuwa(), &bases(), &shown(), &all, &all[..4]).unwrap();
    assert!((t["atk"] - (1802.0 - 40.0 - 774.0 * 0.18)).abs() < 1e-6, "{}", t["atk"]);
    let blind = Shown { base: Stats::new(), ..shown() };
    assert!(after(&wuwa(), &bases(), &blind, &all, &next).is_err(), "base non letta: non si inventa");
}

#[test]
fn the_bounds_hold_on_the_whole_outfit() {
    let counts = |v: &[Outfit]| v.iter().map(|o| o.swaps).collect::<Vec<_>>();
    let found = search(&[dmg()], &[at_least("crit_rate", 50.0)], &[("S".into(), 5)]);
    assert_eq!(counts(&found), [0, 1]);
    assert!(found[1].worth > found[0].worth && found[1].gear.contains(&"dmg".to_string()));
    assert_eq!(counts(&search(&[dmg()], &[at_least("crit_rate", 60.0)], &[])), [0], "sotto il minimo dell'utente");
    assert_eq!(counts(&search(&[dmg()], &[at_least("crit_rate", 80.0)], &[])), [0], "chi è già sotto non scende");
    let firm = Bound { firm: true, ..at_least("crit_rate", 80.0) };
    assert!(search(&[dmg()], &[firm], &[]).is_empty(), "un minimo fermo va raggiunto anche da chi è sotto");
    let cap = Bound { min: None, max: Some(240.0), ..at_least("crit_dmg", 0.0) };
    assert_eq!(counts(&search(&[dmg()], &[cap], &[])), [0], "sopra il massimo");
    assert!(search(&[dmg()], &[at_least("healing", 1.0)], &[]).is_empty(), "un totale non letto non passa");
}

#[test]
fn two_swaps_fine_alone_can_break_the_floor_together() {
    let poor = |id: &str| piece(id, "cost1", "atk_pct", &[("crit_dmg", 21.0), ("atk_pct", 11.6), ("atk", 60.0)]);
    let found = search(&[poor("x"), poor("y")], &[at_least("crit_rate", 62.0)], &[]);
    assert_eq!(found.iter().map(|o| o.swaps).collect::<Vec<_>>(), [0, 1], "due insieme scendono a 59,3");
}

#[test]
fn the_set_and_the_weight_stay_whole() {
    let other = Gear { set: "altro".into(), ..dmg() };
    assert_eq!(search(&[other], &[], &[("S".into(), 5)]).len(), 1, "il set si romperebbe");
    // Lo stesso nome due volte conta uno: il set da cinque non è più completo.
    let twin = Gear { name: "a".into(), ..piece("z", "cost3", "spectro", &[("crit_dmg", 21.0)]) };
    let found = search(&[twin], &[], &[("S".into(), 5)]);
    assert!(found.iter().all(|o| !(o.gear.contains(&"a".into()) && o.gear.contains(&"z".into()))));
    // Un secondo pezzo da 4 supera il costo massimo.
    assert!(search(&[dmg()], &[], &[]).iter().all(|o| !(o.gear.contains(&"rate".into()) && o.gear.contains(&"dmg".into()))));
}
