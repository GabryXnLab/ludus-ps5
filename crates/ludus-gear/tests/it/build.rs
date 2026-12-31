//! La build ideale sui due giochi: uno con set a gruppi di posti, uno con slot ripetuti e un peso massimo.

use ludus_gear::build::{grown, proposals, Builds, Group, Plan, Proposal};
use ludus_gear::catalog::{Catalog, CatalogRole};
use ludus_gear::cost::Step;
use ludus_gear::{Gear, GameProfile, Inventory, Role, RoleGuide, Sub};

pub(super) fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|s| s.to_string()).collect()
}

fn plan(pieces: &[usize], worth: f64) -> Plan {
    Plan { pieces: pieces.to_vec(), worth }
}

/// Quattro posti nello stesso gruppo: `body` e `feet` ripetuti.
pub(super) fn boost() -> GameProfile {
    let mut p = super::boost();
    let group = Group { slots: strings(&["body", "feet"]), plans: vec![plan(&[4], 1.0), plan(&[2, 2], 0.85)] };
    (p.pieces, p.builds) = (4, Some(Builds { frames: vec![strings(&["body", "body", "feet", "feet"])], groups: vec![group] }));
    assert_eq!(p.validate(), Vec::<String>::new());
    p
}

pub(super) fn wuwa() -> GameProfile {
    let mut p = super::wuwa();
    let frames = vec![strings(&["cost4", "cost3", "cost3", "cost1", "cost1"]), strings(&["cost4", "cost4", "cost1", "cost1", "cost1"])];
    p.builds = Some(Builds { frames, groups: vec![Group { slots: strings(&["cost4", "cost3", "cost1"]), plans: vec![plan(&[5], 1.0), plan(&[2, 2], 0.85)] }] });
    assert_eq!(p.validate(), Vec::<String>::new());
    p
}

pub(super) fn gear(id: &str, slot: &str, set: &str, main: &str, crit: f64, by: Option<&str>) -> Gear {
    let sub = |stat: &str, value| Sub { stat: stat.into(), value };
    let subs = vec![sub("crit_dmg", crit), sub("hp_pct", 4.0), sub("atk", 20.0), sub("atk_pct", 4.0)];
    Gear { id: id.into(), name: id.into(), set: set.into(), slot: slot.into(), rarity: 5, level: 15, main: main.into(), subs, locked: None, discarded: None, equipped_by: by.map(Into::into), pile: None }
}

pub(super) fn body(id: &str, set: &str, crit: f64, by: Option<&str>) -> Gear {
    gear(id, "body", set, "crit_rate", crit, by)
}

pub(super) fn feet(id: &str, set: &str, crit: f64, by: Option<&str>) -> Gear {
    gear(id, "feet", set, "spd", crit, by)
}

pub(super) fn guide(role: &str, sets: &[&str]) -> RoleGuide {
    let mains = [("body", "crit_rate"), ("feet", "spd")].map(|(s, m)| (s.to_owned(), vec![m.to_owned()])).into();
    RoleGuide { role: role.into(), source: "test".into(), sets: strings(sets), mains, weights: [("crit_dmg".to_owned(), 1.0)].into(), ..Default::default() }
}

pub(super) fn propose(profile: &GameProfile, guides: Vec<RoleGuide>, levels: &[(&str, u32)], gear: Vec<Gear>) -> Vec<Proposal> {
    let track = |to| [("level".to_owned(), vec![Step { to, cost: Default::default() }])].into();
    let roles = guides.iter().map(|g| CatalogRole { id: g.role.clone(), name: g.role.clone(), tracks: track(80) }).collect();
    let owned = levels.iter().map(|(id, n)| Role { id: id.to_string(), name: id.to_string(), tracks: [("level".to_owned(), *n)].into(), weapon: None, filled: None }).collect();
    proposals(profile, &Catalog { roles, guides, ..Default::default() }, &Inventory { roles: owned, gear, ..Default::default() })
}

pub(super) fn picked(p: &Proposal) -> Vec<&str> {
    let mut ids: Vec<&str> = p.picks.iter().filter_map(|p| p.gear.as_deref()).collect();
    ids.sort_unstable();
    ids
}

#[test]
fn a_whole_set_beats_better_loose_pieces_but_not_much_better_ones() {
    let set = |crit| vec![body("s1", "S", crit, None), body("s2", "S", crit, None), feet("s3", "S", crit, None), feet("s4", "S", crit, None)];
    let loose = [body("x1", "X", 30.0, None), body("x2", "X", 30.0, None), feet("x3", "X", 30.0, None), feet("x4", "X", 30.0, None)];
    let best = |crit| propose(&boost(), vec![guide("a", &["S"])], &[("a", 80)], [set(crit), loose.to_vec()].concat()).remove(0);
    assert_eq!(picked(&best(24.0)), ["s1", "s2", "s3", "s4"], "24 pieno batte 30 al 70 %");
    assert_eq!(picked(&best(12.0)), ["x1", "x2", "x3", "x4"]);
}

#[test]
fn two_and_two_is_used_when_no_set_has_four_good_pieces() {
    let gear = vec![body("s1", "S", 30.0, None), body("s2", "S", 30.0, None), feet("t1", "T", 30.0, None), feet("t2", "T", 30.0, None), feet("s3", "S", 6.0, None), feet("s4", "S", 6.0, None), feet("x", "X", 30.0, None)];
    let best = propose(&boost(), vec![guide("a", &["S", "T"])], &[("a", 80)], gear).remove(0);
    assert_eq!(picked(&best), ["s1", "s2", "t1", "t2"]);
    let raw = grown(&boost(), &guide("a", &["S"]), &body("s1", "S", 30.0, None)).unwrap();
    assert!((best.then - 0.85 * raw).abs() < 1e-9, "{} {raw}", best.then);
}

#[test]
fn a_piece_goes_to_one_role_and_worn_ones_stay() {
    let gear = vec![body("one", "S", 30.0, None), body("b's", "S", 20.0, Some("b")), body("?", "S", 40.0, Some("?")), feet("own", "S", 30.0, Some("a"))];
    let all = propose(&boost(), vec![guide("a", &["S"]), guide("b", &["S"]), guide("low", &["S"])], &[("low", 1), ("a", 80), ("b", 80)], gear);
    let of = |id: &str| picked(all.iter().find(|p| p.role == id).unwrap());
    assert_eq!((of("a"), of("b"), of("low")), (vec!["one", "own"], vec!["b's"], vec![]), "il pezzo libero va a chi è cresciuto, non a chi è a livello 1");
    assert!(all.iter().all(|p| p.then >= p.now), "{all:?}");
    assert!(all.iter().all(|p| p.now.is_sign_positive()), "«-0» a schermo");
    assert!(all.iter().flat_map(|p| &p.picks).filter(|p| p.kept).count() == 2);
}

#[test]
fn an_unleveled_piece_is_worth_what_it_becomes_on_average() {
    let (p, g) = (boost(), guide("a", &["S"]));
    // Cinque aumenti, uno su quattro cade sul critico: 6 + 5/4 di tiro da 6; il massimo è 6 tiri.
    let fresh = Gear { level: 0, ..body("n", "S", 6.0, None) };
    assert!((grown(&p, &g, &fresh).unwrap() - 100.0 * 2.25 / 6.0).abs() < 1e-9);
    assert!((grown(&p, &g, &body("m", "S", 6.0, None)).unwrap() - 100.0 / 6.0).abs() < 1e-9);
    // Tre secondarie: la quarta esce fra le due rimaste, e il critico è una; poi quattro aumenti.
    let mut three = fresh.clone();
    three.subs.remove(0);
    assert!((grown(&p, &g, &three).unwrap() - 100.0 * (0.5 + 4.0 * 0.5 / 4.0) / 6.0).abs() < 1e-9);
}

#[test]
fn repeated_slots_take_different_names_and_an_odd_frame_is_never_worsened() {
    let echo = |id: &str, name: &str, slot: &str, by| Gear { name: name.into(), level: 25, main: "atk_pct".into(), slot: slot.into(), ..body(id, "S", 15.0, by) };
    let mains = ["cost4", "cost3", "cost1"].map(|s| (s.to_owned(), strings(&["atk_pct"]))).into();
    let wants = RoleGuide { mains, ..guide("a", &["S"]) };
    let gear = vec![echo("1", "N", "cost4", None), echo("2", "O", "cost3", None), echo("3", "O", "cost3", None), echo("4", "P", "cost3", None), echo("5", "Q", "cost1", None), echo("6", "R", "cost1", None)];
    let best = propose(&wuwa(), vec![wants.clone()], &[("a", 80)], gear).remove(0);
    assert_eq!(picked(&best).len(), 5);
    assert!(!(picked(&best).contains(&"2") && picked(&best).contains(&"3")), "lo stesso nome due volte non conta per il set");
    // Tre da 3 e due da 1: `frames` non lo prevede.
    let worn = [("1", "A", "cost3"), ("2", "B", "cost3"), ("3", "C", "cost3"), ("4", "D", "cost1"), ("5", "E", "cost1")].map(|(id, name, slot)| echo(id, name, slot, Some("a")));
    let same = propose(&wuwa(), vec![wants], &[("a", 80)], worn.to_vec()).remove(0);
    assert_eq!((picked(&same), same.then), (vec!["1", "2", "3", "4", "5"], same.now));
}

#[test]
fn a_wrong_composition_is_refused() {
    let mut p = boost();
    let b = p.builds.as_mut().unwrap();
    b.frames.push(strings(&["body", "nose"]));
    b.groups[0].plans.push(plan(&[0], 2.0));
    assert_eq!(p.validate().len(), 4, "{:?}", p.validate());
}
