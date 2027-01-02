//! L'ordine di «Da farmare» e il dominio che ne esce, su un gioco finto a due posti.

use std::collections::BTreeMap;

use ludus_gear::farm::plans;
use ludus_gear::need::{Need, Place, PlaceKind, Play, Reason, Search};
use ludus_gear::queue::{next, Queue};
use ludus_gear::teams::Team;
use ludus_gear::counsel::{counsel, Tip};

use super::farm::{profile, world, Who};

const ICE: Who = ("ice", "Bob", "Blade", "ice", 80, 2, "S");
const FIRE: Who = ("fire", "Ann", "Blade", "fire", 80, 2, "S");
const ROOT: Who = ("root", "Cid", "Root", "wind", 80, 2, "S");
const SONG: Who = ("song", "Dee", "Song", "wind", 80, 2, "S");
/// «T» esce in «south», «U» e «V» non si sa dove.
const BARE: Who = ("bare", "Eve", "Song", "wind", 80, 0, "T");
const YOUNG: Who = ("young", "Fay", "Song", "wind", 10, 1, "U");
const GROWN: Who = ("zoe", "Zoe", "Song", "wind", 80, 1, "V");

fn ids(all: &[&str]) -> Vec<String> {
    all.iter().map(|s| s.to_string()).collect()
}

fn queue(who: &[Who], order: &[&str], fights: bool) -> Queue {
    let (catalog, inventory) = world(who);
    Search { profile: &profile(), catalog: &catalog, inventory: &inventory, unread: Some(&[]), layouts: &BTreeMap::new(), places: &BTreeMap::new(), fights, drops: None }.queue(&ids(order))
}

fn tips(who: &[Who], rows: &[Need], teams: &[&[&str]], order: &[&str]) -> Vec<Tip> {
    let (catalog, inventory) = world(who);
    let teams: Vec<Team> = teams.iter().map(|t| Team { source: "test".into(), seats: t.iter().map(|r| ids(&[r])).collect() }).collect();
    let search = Search { profile: &profile(), catalog: &catalog, inventory: &inventory, unread: Some(&[]), layouts: &BTreeMap::new(), places: &BTreeMap::new(), fights: true, drops: None };
    counsel(&search, rows, &teams, &ids(order))
}

/// Un pezzo di `sets` che esce nei `domains`; nessuno = luogo non noto.
fn row(rank: u32, role: &str, sets: &[&str], domains: &[&str]) -> Need {
    let place = |d: &&str| Place { kind: PlaceKind::Domain, id: d.to_string(), name: d.to_string(), energy: Some(40), play: Play::Auto, yields: None, source: "test".into(), verified: false };
    Need { role: role.into(), slot: "body".into(), count: 1, names: vec![], sets: ids(sets), mains: vec![], source: "test".into(), reason: Reason::Missing, lead: false, rank: Some(rank), because: "test".into(), chances: BTreeMap::new(), places: domains.iter().map(place).collect() }
}

fn told(q: &Queue) -> Vec<(u32, &str, &str)> {
    q.rows.iter().map(|r| (r.rank.unwrap(), r.role.as_str(), r.slot.as_str())).collect()
}

/// Prima chi vuole l'utente, poi chi con quel pezzo solo è a posto, poi chi è più cresciuto.
#[test]
fn the_rows_have_one_order_for_everybody() {
    let free = queue(&[BARE, YOUNG, GROWN, FIRE], &[], true);
    assert_eq!(told(&free), [(1, "zoe", "feet"), (2, "young", "feet"), (3, "bare", "body"), (4, "bare", "feet")]);
    assert_eq!(free, queue(&[FIRE, GROWN, YOUNG, BARE], &[], true), "l'ordine dell'inventario non conta");
    assert_eq!(told(&queue(&[BARE, YOUNG, GROWN], &["bare", "young"], true)), [(1, "bare", "body"), (2, "bare", "feet"), (3, "young", "feet"), (4, "zoe", "feet")]);
}

#[test]
fn a_domain_of_the_catalog_is_a_place_and_an_unknown_one_stays_empty() {
    let q = queue(&[BARE, GROWN], &[], true);
    let places = |q: &Queue, role: &str| q.rows.iter().find(|r| r.role == role).unwrap().places.clone();
    let [p] = &places(&q, "bare")[..] else { panic!("{q:?}") };
    assert_eq!((p.id.as_str(), p.kind, p.energy, p.play, p.verified), ("south", PlaceKind::Domain, Some(40), Play::Auto, false));
    assert!(places(&q, "zoe").is_empty());
    assert_eq!(places(&queue(&[BARE], &[], false), "bare")[0].play, Play::Owner, "dove Ludus non combatte");
}

#[test]
fn who_cannot_be_judged_is_told_apart() {
    let (mut catalog, inventory) = world(&[BARE, GROWN]);
    catalog.guides.retain(|g| g.role != "zoe");
    let q = Search { profile: &profile(), catalog: &catalog, inventory: &inventory, unread: Some(&[]), layouts: &BTreeMap::new(), places: &BTreeMap::new(), fights: true, drops: None }.queue(&[]);
    assert_eq!((q.rows.len(), q.unsure.len(), q.unsure[0].0.as_str()), (2, 1, "zoe"));
}

/// Una riga decide il dominio anche se un altro migliorerebbe di più; senza righe, o senza squadra, resta il primo che si può fare.
#[test]
fn a_needed_piece_decides_the_domain() {
    let fresh = ("young", "Fay", "Song", "wind", 1, 1, "T");
    let pick = |who: &[Who], fights| {
        let (catalog, inventory) = world(who);
        let plans = plans(&profile(), &catalog, &inventory);
        assert_eq!(plans[0].domain, "north");
        next(&plans, &tips(who, &queue(who, &[], fights).rows, &[], &[])).map(|n| plans[n].domain.clone()).unwrap()
    };
    let ready = [FIRE, ICE, ROOT, SONG, fresh];
    assert_eq!(pick(&ready, true), "south");
    assert_eq!(pick(&ready, false), "north");
    assert_eq!(pick(&[FIRE, ICE, ROOT, SONG], true), "north");
    let idle = ("young", "Fay", "Song", "wind", 1, 0, "T");
    assert_eq!(pick(&[FIRE, ICE, ROOT, SONG, idle], true), "north", "chi non è in build non decide");
    assert_eq!(pick(&[FIRE, ROOT, SONG, fresh], true), "north", "contro «south» nessuno è pronto");
}

/// Chi serve, per ordine del consiglio.
fn first(tips: &[Tip]) -> Vec<&str> {
    tips.iter().map(|t| t.place.as_ref().map_or(t.sets[0].as_str(), |p| p.id.as_str())).collect()
}

const FOUR: [Who; 4] = [FIRE, ICE, ROOT, SONG];

/// Un luogo conta insieme tutti quelli che serve, ma l'ordine dell'utente vince.
#[test]
fn the_place_that_serves_more_comes_first_unless_the_user_says_otherwise() {
    let rows = [row(1, "fire", &["S"], &["north"]), row(2, "ice", &["T"], &["south"]), row(3, "root", &["T"], &["south"])];
    assert_eq!(first(&tips(&FOUR, &rows, &[], &[])), ["south", "north"]);
    assert_eq!(first(&tips(&FOUR, &rows, &[], &["fire"])), ["north", "south"]);
    let back: Vec<Need> = rows.iter().rev().cloned().collect();
    assert_eq!(tips(&FOUR, &rows, &[], &[]), tips(&FOUR, &back, &[], &[]), "stesso ingresso, stesso ordine");
    let twice = [row(1, "ice", &["T"], &["south"]), row(2, "ice", &["T"], &["south"]), row(3, "fire", &["S"], &["north"])];
    assert_eq!(first(&tips(&FOUR, &twice, &[], &[])), ["south", "north"], "due righe della stessa persona contano una persona: decide la più urgente");
}

/// I due set di un luogo contano insieme: nessuno dei due da solo batterebbe «east».
#[test]
fn a_place_with_two_sets_counts_both() {
    let (mut catalog, inventory) = world(&FOUR);
    catalog.farm.domains[1].sets = ids(&["T", "U"]);
    let search = Search { profile: &profile(), catalog: &catalog, inventory: &inventory, unread: Some(&[]), layouts: &BTreeMap::new(), places: &BTreeMap::new(), fights: true, drops: None };
    let all = [row(1, "fire", &["S"], &["north"]), row(2, "ice", &["T"], &["south"]), row(3, "root", &["U"], &["south"])];
    let tips = counsel(&search, &all, &[], &[]);
    assert_eq!((first(&tips), &tips[0].sets, &tips[0].roles), (vec!["south", "north"], &ids(&["T", "U"]), &ids(&["ice", "root"])));
}

/// A parità di personaggi serviti decide il team; senza team il criterio non conta.
#[test]
fn teammates_break_a_tie_and_no_team_means_no_criterion() {
    let rows = [row(1, "fire", &["S"], &["north"]), row(2, "ice", &["T"], &["south"])];
    assert_eq!(first(&tips(&FOUR, &rows, &[], &[])), ["north", "south"]);
    let found = tips(&FOUR, &rows, &[&["ice", "root", "song"]], &[]);
    assert_eq!((first(&found), &found[0].mates), (vec!["south", "north"], &ids(&["root", "song"])));
    assert_eq!(first(&tips(&FOUR, &rows, &[&["ice", "root", "song"]], &["fire"])), ["north", "south"], "l'ordine dell'utente vince comunque");
    let idle = ("young", "Fay", "Song", "wind", 1, 0, "T");
    let with = [FIRE, ICE, ROOT, SONG, idle];
    assert_eq!(first(&tips(&with, &rows, &[&["ice", "young"]], &[])), ["north", "south"], "un compagno non in build non pesa");
    assert!(tips(&with, &[row(1, "young", &["T"], &["south"])], &[], &["young"]).is_empty(), "e non ha un consiglio suo");
}

#[test]
fn a_set_without_a_known_place_is_still_advised() {
    let found = tips(&FOUR, &[row(1, "fire", &["V"], &[]), row(2, "ice", &["V"], &[])], &[], &[]);
    assert_eq!((found.len(), &found[0].place, &found[0].sets, found[0].roles.len()), (1, &None, &ids(&["V"]), 2));
}

/// Chi ha finito i tentativi viene dopo i pezzi che mancano, e un posto non compare due volte.
#[test]
fn an_exhausted_row_follows_the_missing_ones() {
    let who = [BARE, FIRE];
    let (catalog, inventory) = world(&who);
    let search = Search { profile: &profile(), catalog: &catalog, inventory: &inventory, unread: Some(&[]), layouts: &BTreeMap::new(), places: &BTreeMap::new(), fights: true, drops: None };
    let tired = |role: &str| Need { reason: Reason::Exhausted, rank: None, ..row(9, role, &["S"], &["north"]) };
    let all = search.queue_with(&[], vec![tired("fire"), tired("bare")]);
    assert_eq!(told(&all), [(1, "bare", "body"), (2, "bare", "feet"), (3, "fire", "body")]);
    assert_eq!(all.rows[2].reason, Reason::Exhausted);
    assert_eq!(told(&search.queue_with(&ids(&["fire"]), vec![tired("fire")]))[0], (1, "fire", "body"), "l'ordine dell'utente viene prima");
}
