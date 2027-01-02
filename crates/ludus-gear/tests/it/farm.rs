//! Dominio e squadra: conta chi ha bisogno dei set, e la squadra deve essere pronta e colpire la debolezza.

use std::collections::BTreeMap;

use ludus_gear::build::{Builds, Group, Plan as Pieces};
use ludus_gear::catalog::{Catalog, CatalogRole};
use ludus_gear::cost::Step;
use ludus_gear::farm::{plans, Domain, Duty, FarmData, Plan, Seat, SquadRules, Traits};
use ludus_gear::{Gear, GameProfile, Inventory, Role, RoleGuide, Sub};

fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|s| s.to_string()).collect()
}

pub(super) fn profile() -> GameProfile {
    let mut p = super::boost();
    let group = Group { slots: strings(&["body", "feet"]), plans: vec![Pieces { pieces: vec![2], worth: 1.0 }] };
    (p.pieces, p.builds) = (2, Some(Builds { frames: vec![strings(&["body", "feet"])], groups: vec![group] }));
    let duty = |does: &str| Duty { does: does.into(), wants: None, lacks: None };
    let seat = |duties: &[&str], hits| Seat { duties: strings(duties), hits };
    let duties = [("Blade", &["damage"][..]), ("Song", &["support"]), ("Root", &["sustain"])].map(|(k, d)| (k.to_owned(), d.iter().map(|d| duty(d)).collect::<Vec<_>>()));
    // Una classe mista: chi vuole il critico attacca, gli altri aiutano.
    let mixed = vec![Duty { wants: Some("crit_dmg".into()), ..duty("damage") }, Duty { lacks: Some("crit_dmg".into()), ..duty("support") }];
    let duties = duties.into_iter().chain([("Mixed".to_owned(), mixed)]).collect();
    let seats = vec![seat(&["damage"], Some(0.5)), seat(&["sustain"], None), seat(&["support", "damage"], None)];
    p.squad = Some(SquadRules { seats, duties, ready: [("level".to_owned(), 70)].into() });
    assert_eq!(p.validate(), Vec::<String>::new());
    p
}

/// (id, persona, classe, elemento, livello, quanti pezzi, set voluto)
pub(super) type Who<'a> = (&'a str, &'a str, &'a str, &'a str, u32, usize, &'a str);

pub(super) fn world(who: &[Who]) -> (Catalog, Inventory) {
    let track = |to| BTreeMap::from([("level".to_owned(), vec![Step { to, cost: Default::default() }])]);
    let guide = |w: &Who| {
        let mains = [("body", "crit_rate"), ("feet", "spd")].map(|(s, m)| (s.to_owned(), vec![m.to_owned()])).into();
        RoleGuide { role: w.0.into(), source: "test".into(), sets: strings(&[w.6]), mains, weights: [("crit_dmg".to_owned(), 1.0)].into(), ..Default::default() }
    };
    let domain = |id: &str, set: &str, weak: &[(&str, f64)]| {
        let weak = weak.iter().map(|(e, n)| ((*e).to_owned(), *n)).collect();
        Domain { id: id.into(), name: id.into(), energy: 40, sets: strings(&[set]), slots: strings(&["body", "feet"]), weak }
    };
    let traits = who.iter().map(|w| (w.0.to_owned(), Traits { person: w.1.into(), kind: w.2.into(), element: w.3.into() })).collect();
    let farm = FarmData { domains: vec![domain("north", "S", &[("fire", 0.75), ("ice", 0.25)]), domain("south", "T", &[("ice", 1.0)])], traits };
    let roles = who.iter().map(|w| CatalogRole { id: w.0.into(), name: w.0.into(), tracks: track(80) }).collect();
    let catalog = Catalog { roles, guides: who.iter().map(guide).collect(), farm, ..Default::default() };
    let piece = |w: &Who, slot: &str, main: &str| {
        let subs = vec![Sub { stat: "crit_dmg".into(), value: 12.0 }, Sub { stat: "hp_pct".into(), value: 4.0 }, Sub { stat: "atk".into(), value: 20.0 }, Sub { stat: "atk_pct".into(), value: 4.0 }];
        let id = format!("{}/{slot}", w.0);
        Gear { name: id.clone(), id, set: w.6.into(), slot: slot.into(), rarity: 5, level: 15, main: main.into(), subs, locked: None, discarded: None, equipped_by: Some(w.0.into()), pile: None }
    };
    let gear = who.iter().flat_map(|w| [piece(w, "body", "crit_rate"), piece(w, "feet", "spd")].into_iter().take(w.5)).collect();
    let role = |w: &Who| Role { id: w.0.into(), name: w.0.into(), tracks: [("level".to_owned(), w.4)].into(), weapon: None, filled: None };
    (catalog, Inventory { roles: who.iter().map(role).collect(), gear, ..Default::default() })
}

fn north(who: &[Who]) -> Plan {
    let (catalog, inventory) = world(who);
    plans(&profile(), &catalog, &inventory).into_iter().find(|p| p.domain == "north").unwrap()
}

const FIRE: Who = ("fire", "Ann", "Blade", "fire", 80, 2, "S");
const ICE: Who = ("ice", "Bob", "Blade", "ice", 80, 2, "S");
const ROOT: Who = ("root", "Cid", "Root", "wind", 80, 2, "S");
const SONG: Who = ("song", "Dee", "Song", "wind", 80, 2, "S");

#[test]
fn the_squad_hits_the_weakness_and_fills_every_seat() {
    assert_eq!(north(&[ICE, FIRE, ROOT, SONG]).squad, Ok(strings(&["fire", "root", "song"])));
    // Senza supporto il posto va a un altro che sa attaccare, anche fuori debolezza.
    assert_eq!(north(&[ICE, FIRE, ROOT]).squad, Ok(strings(&["fire", "root", "ice"])));
}

#[test]
fn in_a_mixed_class_the_guide_tells_who_helps() {
    let mix = ("mix", "Fay", "Mixed", "wind", 80, 2, "S");
    let (catalog, inventory) = world(&[FIRE, ROOT, SONG, mix]);
    let squad = |c: &Catalog| plans(&profile(), c, &inventory)[0].squad.clone().unwrap()[2].clone();
    // Un supporto viene prima di un secondo attaccante, anche più debole di lui.
    let mut weak = inventory.clone();
    weak.gear.iter_mut().filter(|g| g.equipped_by.as_deref() == Some("song")).for_each(|g| g.subs.clear());
    assert_eq!(plans(&profile(), &catalog, &weak)[0].squad.clone().unwrap()[2], "song");
    assert_eq!(squad(&catalog), "song");
    let mut helper = catalog.clone();
    helper.farm.traits.remove("song");
    assert_eq!(squad(&helper), "mix", "attacca, ma non c'è altro");
    helper.guides[3].weights = [("spd".to_owned(), 1.0)].into();
    assert_eq!(squad(&helper), "mix");
}

#[test]
fn nobody_ready_means_no_squad_and_not_a_weaker_one() {
    let missing = |who: &[Who]| north(who).squad.unwrap_err();
    // Il solo che colpisce la debolezza di abbastanza nemici manca, è basso di livello, o ha un posto vuoto.
    assert!(missing(&[ICE, ROOT, SONG]).contains("damage"));
    assert!(missing(&[(FIRE.0, FIRE.1, FIRE.2, FIRE.3, 60, 2, "S"), ROOT, SONG]).contains("damage"));
    assert!(missing(&[(FIRE.0, FIRE.1, FIRE.2, FIRE.3, 80, 1, "S"), ROOT, SONG]).contains("damage"));
    assert!(missing(&[FIRE, SONG, ICE]).contains("sustain"));
    // Il motivo si legge a schermo: solo le debolezze che contano, non la tabella intera.
    assert!(missing(&[ICE, ROOT, SONG]).ends_with("contro nemici deboli a fire"), "{}", missing(&[ICE, ROOT, SONG]));
    // Un livello non letto non è un livello alto.
    let (catalog, mut inventory) = world(&[FIRE, ROOT, SONG]);
    inventory.roles[1].tracks.clear();
    assert!(plans(&profile(), &catalog, &inventory)[0].squad.is_err());
}

#[test]
fn two_forms_of_one_person_never_fight_together() {
    let other = ("fire2", "Ann", "Song", "wind", 80, 2, "S");
    assert!(north(&[FIRE, ROOT, other]).squad.unwrap_err().contains("support"));
}

#[test]
fn the_domain_is_the_one_grown_roles_miss_most() {
    // «T» serve solo a chi è appena cominciato; «S» a chi è cresciuto e ha un posto vuoto.
    let young = ("young", "Eve", "Song", "wind", 1, 0, "T");
    let grown = ("song", "Dee", "Song", "wind", 80, 1, "S");
    let (catalog, inventory) = world(&[FIRE, ROOT, young, grown]);
    let all = plans(&profile(), &catalog, &inventory);
    assert_eq!(all.iter().map(|p| p.domain.as_str()).collect::<Vec<_>>(), ["north", "south"]);
    assert_eq!(all[0].roles[0], "song");
    assert!(all[0].value > 10.0 * all[1].value);
    let mut quiet = profile();
    quiet.squad = None;
    assert!(plans(&quiet, &catalog, &inventory).is_empty());
}
