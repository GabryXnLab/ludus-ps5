//! Un pezzo solo livellato sul totale del personaggio, contro lo stesso gioco finto.

use ludus_gear::goal::{Bases, Crit, Stats};
use ludus_gear::improve::Step;
use ludus_gear::lift::{worst, Single, Whole};
use ludus_gear::swaps::{Aim, Metric, Seen};

use super::*;
use crate::total::{at_least, bases, dmg, shown, worn};

const CHANCE: f64 = 0.15;

fn case(seed: u64, faults: Faults) -> Case {
    let mut gear: Vec<Gear> = worn().into_iter().map(|g| Gear { equipped_by: Some("a".into()), ..g }).collect();
    gear.push(Gear { level: 0, subs: vec![], ..dmg() });
    // Già finito e ottimo, ma non è quello ordinato.
    gear.push(Gear { id: "altro".into(), name: "altro".into(), ..dmg() });
    let mut case = Case::new(gear, seed, faults);
    case.catalog.bases = Some(Bases { crit: Some(Crit { rate: "crit_rate".into(), dmg: "crit_dmg".into() }), ..bases() });
    case.catalog.guides = vec![RoleGuide { role: "a".into(), sets: vec!["S".into()], ..Default::default() }];
    case
}

fn single() -> Single {
    let metric = Metric { scale: "atk".into(), crit_from: Some(100.0), bonus: Stats::new(), battle: 0.0 };
    let aim = Aim { bounds: vec![at_least("crit_rate", 50.05)], wishes: vec![], sets: vec![("S".into(), 5)], metric, tie: None };
    Single { gear: "dmg".into(), aim, min_gain: 1.0, seen: Seen { read: 1, shown: shown(), computed: Default::default(), worn: worn() } }
}

fn cap(case: &Case) -> Cost {
    let rarity = case.profile.rarity(5).unwrap();
    let left = rarity.cost_left(case.profile.growth, &Gear { level: 0, subs: vec![], ..dmg() });
    worst(rarity, &left, 0, &Whole { experience: "echo_exp".into(), unit: 5000, coin: "shell_credit".into(), per_coin: 10 })
}

fn order(budget: Cost, dry: bool) -> Order {
    let limits = Limits { budget, max_pieces: 1, min_chance: CHANCE, ..Default::default() };
    Order { game: "g".into(), role: "a".into(), mode: String::new(), posts: vec![], limits, takes: vec![], only: Some(["dmg".to_owned()].into()), dry, wear: None, lift: Some(single()) }
}

fn start(case: &Case, budget: Cost, dry: bool) -> (End, Journal, Inventory) {
    case.go(Journal::new(order(budget, dry), 0.0), case.inventory.clone())
}

fn under(paid: &Cost, budget: &Cost) -> bool {
    paid.iter().all(|(k, v)| *v <= budget[k])
}

fn goes_on(case: &Case, inventory: &Inventory, piece: &Gear) -> bool {
    let mut then = inventory.clone();
    then.gear.iter_mut().filter(|g| g.id == "dmg").for_each(|g| *g = Gear { equipped_by: None, ..piece.clone() });
    then.gear.iter_mut().filter(|g| g.name != "dmg").for_each(|g| g.equipped_by = worn().iter().any(|w| w.id == g.id).then(|| "a".into()));
    matches!(single().next(&case.judge(), &then, CHANCE).unwrap(), Step::Raise { .. })
}

#[test]
fn only_that_piece_is_raised_until_it_works_or_the_chance_is_gone() {
    let (mut won, mut lost) = (0, 0);
    for seed in 1..20 {
        let case = case(seed, Faults::default());
        let budget = cap(&case);
        let (end, journal, inventory) = start(&case, budget.clone(), false);
        assert_eq!(end, End::Finished, "seme {seed}");
        assert!(under(&case.paid(), &budget) && journal.spent == case.paid(), "seme {seed}: {:?}", case.paid());
        case.agrees(&inventory);
        assert!(journal.steps.iter().all(|s| s.before.id == "dmg" && goes_on(&case, &inventory, &s.before)), "seme {seed}: un passo sotto il minimo");
        let last = &journal.steps.last().unwrap().after;
        if case.worn("a").contains(&"dmg".to_owned()) {
            won += 1;
            assert_eq!((last.level, last.subs.len(), journal.moved.len()), (25, 5, 1));
            assert!(!case.worn("a").contains(&"rate".to_owned()) && journal.then.unwrap()["crit_rate"] >= 50.05);
        } else {
            lost += 1;
            assert!(!goes_on(&case, &inventory, last) && journal.moved.is_empty() && journal.then.is_none(), "seme {seed}");
            assert!(case.worn("a").contains(&"rate".to_owned()));
        }
    }
    assert!(won > 2 && lost > 2, "{won} riusciti, {lost} abbandonati");
}

#[test]
fn an_interruption_at_any_press_is_resumed_within_the_same_limit() {
    for seed in [1, 2] {
        for n in 1..=10 {
            for faults in [Faults { crash: Some((n, true)), ..Default::default() }, Faults { crash: Some((n, false)), ..Default::default() }, Faults { stop_at: Some(n), ..Default::default() }, Faults { lost: vec![n], ..Default::default() }] {
                let case = case(seed, faults);
                let budget = cap(&case);
                let (mut end, mut journal, mut inventory) = start(&case, budget.clone(), false);
                if end != End::Finished {
                    assert!(journal.open() && journal.moved.is_empty(), "{end:?}");
                    (end, journal, inventory) = case.resume();
                }
                assert_eq!(end, End::Finished, "seme {seed}, tasto {n}");
                assert!(journal.spent == case.paid() && under(&case.paid(), &budget), "seme {seed}, tasto {n}");
                case.agrees(&inventory);
                assert_eq!(case.worn("a").len(), 5);
            }
        }
    }
}

#[test]
fn a_dry_run_or_a_changed_character_spends_nothing() {
    let dry = case(1, Faults::default());
    let (end, journal, _) = start(&dry, cap(&dry), true);
    assert_eq!((end, journal.would.len(), dry.commits()), (End::Finished, 1, 0));
    let mut other = case(1, Faults::default());
    other.inventory.gear[1].subs[0].value += 0.6;
    let (end, ..) = start(&other, cap(&other), false);
    assert!(matches!(&end, End::Doubt(why) if why.contains("va riletto")), "{end:?}");
    let mut junk = case(1, Faults::default());
    junk.inventory.gear[5].discarded = Some(true);
    assert!(matches!(start(&junk, cap(&junk), false).0, End::Doubt(_)));
    assert_eq!((other.commits(), junk.commits()), (0, 0));
}

/// Il tetto vale anche quando non basta a finire: il pezzo resta a metà, e per questo il piano lo rifiuta prima.
#[test]
fn a_cap_too_low_stops_halfway_and_wears_nothing() {
    let case = case(1, Faults::default());
    let mut low = cap(&case);
    assert_eq!((low["echo_exp"], low["shell_credit"]), (25_000, 12_200 + 300));
    low.insert("echo_exp".into(), 6000);
    let (end, journal, _) = start(&case, low.clone(), false);
    assert_eq!((end, journal.moved.len()), (End::Limit, 0));
    assert!(under(&case.paid(), &low) && case.worn("a").contains(&"rate".to_owned()));
}

/// Il pezzo che prenderebbe il posto di uno scelto a mano, o che è stato scelto per un altro, non costa niente a nessuno.
#[test]
fn nothing_is_spent_against_a_piece_chosen_by_hand() {
    let pin = |case: &Case, id: &str| vec![ludus_gear::pins::Pin::of(case.inventory.gear.iter().find(|g| g.id == id).unwrap())];
    let free = case(1, Faults::default());
    start(&free, cap(&free), false);
    assert!(free.commits() > 0, "senza la scelta si livella");
    // «rate» è quello che «dmg» sostituirebbe.
    let mut own = case(1, Faults::default());
    own.catalog.guides[0].gear = pin(&own, "rate");
    let (end, journal, _) = start(&own, cap(&own), false);
    assert_eq!((end, own.commits(), journal.spent), (End::Finished, 0, Cost::new()));
    assert!(own.worn("a").contains(&"rate".to_owned()));
    let mut other = case(1, Faults::default());
    let theirs = RoleGuide { role: "b".into(), gear: pin(&other, "dmg"), ..Default::default() };
    other.catalog.guides.push(theirs);
    let (end, journal, _) = start(&other, cap(&other), false);
    assert!(matches!(&end, End::Doubt(why) if why.contains("per un altro")), "{end:?}");
    assert_eq!((other.commits(), journal.spent), (0, Cost::new()));
}
