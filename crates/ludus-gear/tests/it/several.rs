use std::collections::BTreeSet;

use ludus_gear::catalog::Catalog;
use ludus_gear::cost::{add, Cost};
use ludus_gear::improve::Others;
use ludus_gear::several::{enough, several, Care, Turn};
use ludus_gear::{Gear, Inventory};

use crate::improve::{bag, guide, limits, piece, profile};

/// Tre personaggi vestiti uguale; i pezzi nuovi stanno bene a tutti.
fn world() -> (Catalog, Inventory) {
    let fresh = bag().into_iter().filter(|g| g.equipped_by.is_none());
    let worn = |by: &str| bag().into_iter().filter(|g| g.equipped_by.is_some()).map(|g| Gear { id: format!("{by}-{}", g.id), equipped_by: Some(by.into()), ..g }).collect::<Vec<_>>();
    let gear = fresh.chain(["a", "b", "c"].into_iter().flat_map(worn)).collect();
    (Catalog { guides: ["a", "b", "c"].map(guide).into(), ..Catalog::default() }, super::owning(&["a", "b", "c"], gear))
}

fn plan(exp: u64, take: bool, change: impl FnOnce(&mut Inventory)) -> Vec<Turn> {
    let (catalog, mut inventory) = world();
    change(&mut inventory);
    several(&profile(), &catalog, &inventory, &["b".into(), "a".into()], &limits(exp, 3), &Others { take, spare: BTreeSet::new() }, &Care { luck: 0.02, per_post: 9, min_gain: 0.0 })
}

fn pieces(t: &Turn) -> BTreeSet<String> {
    t.plan.as_ref().unwrap().1.only.clone().unwrap()
}

#[test]
fn no_piece_goes_to_two_roles_and_the_total_holds() {
    let turns = plan(200_000, false, |_| {});
    assert_eq!(turns.iter().map(|t| t.role.as_str()).collect::<Vec<_>>(), ["b", "a"], "l'ordine è la priorità");
    let (first, second) = (pieces(&turns[0]), pieces(&turns[1]));
    assert!(!first.is_empty() && !second.is_empty() && first.is_disjoint(&second), "{first:?} {second:?}");
    let mut most = Cost::new();
    for t in &turns {
        let (plan, order) = t.plan.as_ref().unwrap();
        add(&mut most, &plan.most);
        assert!(plan.most.iter().all(|(k, v)| v <= &order.limits.budget[k]));
        assert!(plan.takes.is_empty());
    }
    assert!(most.iter().all(|(k, v)| *v <= limits(200_000, 3).budget[k]), "{most:?}");
}

#[test]
fn only_who_is_off_the_list_can_give_and_only_if_allowed() {
    // Uno per uno nell'elenco e uno fuori indossano un pezzo ottimo che servirebbe anche agli altri.
    let good = |i: &mut Inventory| {
        for by in ["a", "c"] {
            let at = i.gear.iter().position(|g| g.id == format!("{by}-w0")).unwrap();
            let name = i.gear[at].name.clone();
            i.gear[at] = Gear { id: format!("{by}-w0"), name, ..piece("x", "cost4", 25, 21.0, Some(by)) };
        }
    };
    assert!(plan(200_000, false, good).iter().all(|t| t.plan.as_ref().unwrap().0.takes.is_empty()));
    let turns = plan(200_000, true, good);
    let takes: Vec<&str> = turns.iter().flat_map(|t| &t.plan.as_ref().unwrap().0.takes).map(|t| t.from.as_str()).collect();
    assert_eq!(takes, ["c"], "mai da chi è nell'elenco, e una volta sola");
}

#[test]
fn a_role_that_cannot_be_planned_leaves_its_share_to_the_others() {
    let turns = plan(100_000, false, |i| i.roles[1].filled = Some(6));
    assert!(turns[0].plan.is_err());
    assert_eq!(turns[1].plan.as_ref().unwrap().1.limits.budget["echo_exp"], 100_000);
}

/// Il proprietario non vuole cercare il pezzo perfetto: chi basta non si tocca, e per gli altri le prove sono contate.
#[test]
fn a_good_enough_piece_stays_and_the_others_get_few_tries() {
    let (catalog, inventory) = world();
    let run = |care: &Care, inventory: &Inventory| several(&profile(), &catalog, inventory, &["a".into()], &limits(900_000, 20), &Others::default(), care).remove(0);
    let few = Care { luck: 0.02, per_post: 1, min_gain: 0.0 };
    let turn = run(&few, &inventory);
    let (plan, order) = turn.plan.as_ref().unwrap();
    assert!(!plan.tries.is_empty());
    for (n, _) in plan.posts.iter().enumerate() {
        assert!(plan.tries.iter().filter(|t| t.post == n).count() <= 1);
    }
    assert!(run(&Care { min_gain: 101.0, ..few.clone() }, &inventory).plan.unwrap().0.most.is_empty(), "ciò che rende poco si taglia, e non conta nel massimo");
    // Una soglia che tutti superano: niente da potenziare e niente da scambiare, anche se fra i liberi c'è di meglio.
    let (mut better, worn) = (inventory.clone(), order.posts[0].worn.clone().unwrap());
    let at = better.gear.iter().position(|g| g.id == worn).unwrap();
    better.gear[at] = Gear { id: worn.clone(), name: better.gear[at].name.clone(), ..piece("x", "cost4", 25, 15.0, Some("a")) };
    better.gear.push(piece("perfetto", "cost4", 25, 21.0, None));
    let post = |t: &Turn| t.plan.as_ref().unwrap().0.posts.iter().position(|p| p.worn.as_ref() == Some(&worn)).unwrap();
    let easy = run(&Care { luck: 1.0, ..few.clone() }, &better);
    let at = post(&easy);
    assert!(easy.plan.as_ref().unwrap().0.tries.iter().all(|t| t.post != at));
    assert_eq!(easy.plan.as_ref().unwrap().0.free, easy.plan.as_ref().unwrap().0.now);
}

#[test]
fn enough_falls_as_luck_rises() {
    let (p, g) = (profile(), guide("a"));
    let [rare, common] = [0.05, 0.5].map(|luck| enough(&p, &g, "S", luck).unwrap());
    assert!(common < rare && rare <= 100.0, "{common} {rare}");
}

/// Un set completo diverso da quello della guida si migliora com'è: un pezzo per volta di un altro lo romperebbe.
#[test]
fn a_complete_set_is_kept_even_if_the_guide_wants_another() {
    let (catalog, mut inventory) = world();
    for g in inventory.gear.iter_mut().filter(|g| g.equipped_by.as_deref() == Some("a")) {
        g.set = "T".into();
    }
    inventory.gear.push(Gear { set: "T".into(), ..piece("t", "cost4", 25, 21.0, None) });
    let care = Care { luck: 0.02, per_post: 3, min_gain: 0.0 };
    let turn = several(&profile(), &catalog, &inventory, &["a".into()], &limits(900_000, 20), &Others::default(), &care).remove(0);
    let (plan, _) = turn.plan.unwrap();
    assert!(plan.posts.iter().all(|p| p.set == "T"), "{:?}", plan.posts);
    assert!(plan.tries.is_empty(), "i pezzi nuovi sono tutti dell'altro set");
    assert_eq!(turn.moves.iter().map(|m| m.gear.as_str()).collect::<Vec<_>>(), ["t"]);
    assert!(plan.free > plan.now);
}

/// Chi non indossa niente parte dal set della guida, non dai pezzi spaiati che si trovano liberi.
#[test]
fn a_bare_role_aims_at_the_set_of_its_guide() {
    let (catalog, mut inventory) = world();
    inventory.gear.retain(|g| g.equipped_by.as_deref() != Some("a"));
    inventory.roles[0].filled = Some(0);
    inventory.gear.push(Gear { set: "altro".into(), ..piece("spaiato", "cost4", 25, 21.0, None) });
    let care = Care { luck: 0.02, per_post: 3, min_gain: 0.0 };
    let (plan, _) = several(&profile(), &catalog, &inventory, &["a".into()], &limits(900_000, 20), &Others::default(), &care).remove(0).plan.unwrap();
    assert!(plan.posts.iter().all(|p| p.set == "S" && p.worn.is_none()), "{:?}", plan.posts);
    assert!(!plan.tries.is_empty());
}
