//! Le squadre dai consigli, sui due giochi: solo posseduti, debolezze diverse, modalità secondo la squadra.

use std::collections::BTreeMap;

use ludus_gear::build::{Pick, Proposal};
use ludus_gear::catalog::{Catalog, CatalogRole};
use ludus_gear::choices::TeamStrength;
use ludus_gear::cost::Step;
use ludus_gear::farm::{Duty, FarmData, Seat, SquadRules, Traits};
use ludus_gear::teams::{settle, squads, Squad, Team};
use ludus_gear::{Choices, GameProfile, Inventory, Role, RoleGuide};

use super::build::{body, boost, feet, strings, wuwa};

fn duty(does: &str, wants: Option<&str>) -> Duty {
    Duty { does: does.into(), wants: wants.map(Into::into), lacks: None }
}

fn with_squad(mut profile: GameProfile) -> GameProfile {
    let seat = |duties: &[&str], hits| Seat { duties: strings(duties), hits };
    profile.squad = Some(SquadRules {
        seats: vec![seat(&["damage"], Some(0.5)), seat(&["sustain"], None)],
        duties: [("fighter".to_owned(), vec![duty("damage", None)]), ("medic".to_owned(), vec![duty("sustain", Some("heal")), duty("damage", Some("crit_dmg"))])].into(),
        ready: [("level".to_owned(), 80)].into(),
    });
    profile
}

/// (id, elemento, classe, persona); la forza la decide la proposta.
const PEOPLE: [(&str, &str, &str, &str); 5] =
    [("a", "fire", "fighter", "a"), ("b", "ice", "fighter", "b"), ("m", "fire", "medic", "m"), ("a2", "ice", "fighter", "a"), ("n", "ice", "medic", "n")];

fn guide(role: &str, mode: &str, weight: &str, main: &str) -> RoleGuide {
    let mains = [("body".to_owned(), strings(&[main]))].into();
    RoleGuide { role: role.into(), mode: mode.into(), mains, weights: [(weight.to_owned(), 1.0)].into(), ..Default::default() }
}

fn catalog(guides: Vec<RoleGuide>) -> Catalog {
    let tracks: BTreeMap<String, Vec<Step>> = [("level".to_owned(), vec![Step { to: 80, cost: Default::default() }])].into();
    let traits = PEOPLE.map(|(id, element, kind, person)| (id.to_owned(), Traits { element: element.into(), kind: kind.into(), person: person.into() }));
    let roles = PEOPLE.map(|p| CatalogRole { id: p.0.into(), name: p.0.into(), tracks: tracks.clone() }).into();
    Catalog { roles, guides, farm: FarmData { domains: vec![], traits: traits.into() }, ..Default::default() }
}

fn owning(ids: &[&str]) -> Inventory {
    let role = |id: &&str| Role { id: id.to_string(), name: id.to_string(), tracks: [("level".to_owned(), 80)].into(), weapon: None, filled: None };
    Inventory { roles: ids.iter().map(role).collect(), roles_complete: true, ..Default::default() }
}

fn proposal(role: &str, mode: &str, then: f64) -> Proposal {
    Proposal { role: role.into(), mode: mode.into(), now: 0.0, then, picks: Vec::<Pick>::new(), arm: None, floors: vec![], unread: Default::default() }
}

fn team(seats: &[&[&str]]) -> Team {
    Team { source: "prova".into(), seats: seats.iter().map(|s| strings(s)).collect() }
}

fn who(s: &Squad) -> Vec<(&str, &str)> {
    s.members.iter().map(|m| (m.role.as_str(), m.mode.as_str())).collect()
}

fn plain() -> Vec<RoleGuide> {
    vec![guide("a", "", "crit_dmg", "crit_rate"), guide("b", "", "crit_dmg", "crit_rate"), guide("m", "", "hp_pct", "heal"), guide("a2", "", "crit_dmg", "crit_rate"), guide("n", "", "hp_pct", "heal")]
}

#[test]
fn only_owned_people_fill_the_seats_and_each_team_adds_a_weakness() {
    for profile in [boost(), wuwa()].map(with_squad) {
        let c = catalog(plain());
        let all = [proposal("a", "", 80.0), proposal("b", "", 60.0), proposal("m", "", 70.0), proposal("a2", "", 90.0), proposal("n", "", 90.0)];
        let teams = [team(&[&["a"], &["n", "m"]]), team(&[&["b"], &["m"]]), team(&[&["b"], &["n", "m"]]), team(&[&["n"], &["m"]])];
        let found = |ids: &[&str]| squads(&profile, &c, &owning(ids), &teams, &all, &Choices::default());
        let some = found(&["a", "b", "m"]);
        assert_eq!(some.iter().map(who).collect::<Vec<_>>(), [vec![("a", ""), ("m", "")], vec![("b", ""), ("m", "")]], "una per il fuoco, una per il ghiaccio");
        assert_eq!((some[0].hits.clone(), some[1].hits.clone()), (strings(&["fire"]), strings(&["ice"])));
        assert_eq!((some[0].members[1].instead_of.as_deref(), some[0].source.as_str()), (Some("n"), "prova"));
        assert_eq!(some[0].strength, 75.0);
        assert!(found(&["m"]).is_empty(), "un posto vuoto non è una squadra");
        assert!(squads(&profile, &c, &owning(&[]), &teams, &all, &Choices::default()).is_empty());
    }
}

#[test]
fn two_forms_of_one_person_never_play_together() {
    let (profile, c) = (with_squad(boost()), catalog(plain()));
    let all = [proposal("a", "", 80.0), proposal("a2", "", 90.0), proposal("b", "", 10.0)];
    let found = squads(&profile, &c, &owning(&["a", "a2", "b"]), &[team(&[&["a"], &["a2", "b"]])], &all, &Choices::default());
    assert_eq!(who(&found[0]), [("a", ""), ("b", "")]);
}

/// «m» è più forte come attaccante, ma in squadra con «a» manca la cura; in squadra con «n» la cura c'è già.
#[test]
fn the_team_picks_the_mode_and_a_choice_by_hand_wins() {
    let profile = with_squad(boost());
    let mut guides = plain();
    guides.insert(2, guide("m", "1", "crit_dmg", "crit_rate"));
    let c = catalog(guides);
    let all = [proposal("a", "", 80.0), proposal("m", "1", 90.0), proposal("m", "", 50.0), proposal("n", "", 40.0)];
    let mode = |mate: &str, by_hand: &Choices| {
        let found = squads(&profile, &c, &owning(&["a", "m", "n"]), &[team(&[&[mate], &["m"]])], &all, by_hand);
        found[0].members[1].mode.clone()
    };
    assert_eq!((mode("a", &Choices::default()).as_str(), mode("n", &Choices::default()).as_str()), ("", "1"));
    let mut by_hand = Choices::default();
    by_hand.add_mode("m", "Attacco", "").unwrap();
    by_hand.use_mode("m", "1").unwrap();
    assert_eq!(mode("a", &by_hand), "1", "quella in uso, scelta a mano");
}

#[test]
fn the_mode_a_team_needs_goes_first_and_gets_the_pieces() {
    let profile = with_squad(boost());
    let full = |role: &str, mode: &str, main: &str| RoleGuide {
        sets: strings(&["S"]),
        mains: [("body".to_owned(), strings(&[main])), ("feet".to_owned(), strings(&["spd"]))].into(),
        ..guide(role, mode, "crit_dmg", main)
    };
    let mut c = catalog(vec![full("a", "", "crit_rate"), full("m", "", "crit_rate"), full("m", "1", "heal")]);
    let mut i = owning(&["a", "m"]);
    i.gear = vec![body("b1", "S", 30.0, None), body("b2", "S", 30.0, None), feet("f1", "S", 30.0, None), feet("f2", "S", 30.0, None)];
    let teams = [team(&[&["a"], &["m"]])];
    let (all, found) = settle(&profile, &mut c, &i, &teams, &Choices::default());
    assert_eq!(who(&found[0]), [("a", ""), ("m", "1")]);
    assert_eq!(c.guides.iter().map(|g| (g.role.as_str(), g.mode.as_str())).collect::<Vec<_>>(), [("a", ""), ("m", "1"), ("m", "")]);
    assert_eq!(all.len(), 3);
    // Senza squadre resta tutto com'era.
    let before = c.guides.clone();
    assert!(settle(&profile, &mut c, &i, &[], &Choices::default()).1.is_empty() && c.guides == before);
}

#[test]
fn choosing_the_calculated_mode_by_hand_is_remembered_until_freed() {
    let mut c = Choices::default();
    let id = c.add_mode("m", "Curatore", "").unwrap();
    assert!(c.by_hand().is_empty(), "una modalità nuova non è una scelta");
    c.use_mode("m", "").unwrap();
    assert_eq!((c.by_hand().len(), c.modes("m")[0].0.as_str()), (1, ""));
    c.use_mode("m", &id).unwrap();
    assert_eq!((c.by_hand().len(), c.modes("m")[0].0.clone()), (1, id));
    c.free_mode("m");
    assert!(c.by_hand().is_empty());
}

/// Un attaccante debole fra compagni forti fa una squadra debole, anche se il primo posto è di un supporto.
#[test]
fn the_main_attacker_counts_for_half_unless_told_otherwise() {
    let (profile, c) = (with_squad(boost()), catalog(plain()));
    let all = [proposal("a", "", 6.0), proposal("m", "", 90.0), proposal("b", "", 40.0), proposal("n", "", 50.0)];
    let teams = [team(&[&["m"], &["n"], &["a"]]), team(&[&["n"], &["b"]])];
    let order = |by| {
        let choices = Choices { team_strength: by, ..Default::default() };
        let found = squads(&profile, &c, &owning(&["a", "m", "b", "n"]), &teams, &all, &choices);
        found.iter().map(|s| (s.members[s.main.unwrap()].role.clone(), s.strength.round())).collect::<Vec<_>>()
    };
    assert_eq!(order(TeamStrength::default()), [("b".to_owned(), 45.0), ("a".to_owned(), 38.0)]);
    assert_eq!(order(TeamStrength::Even), [("a".to_owned(), 49.0), ("b".to_owned(), 45.0)]);
    assert_eq!((TeamStrength::MainHalf.of(&[40.0], Some(0)), TeamStrength::MainHalf.of(&[40.0, 60.0], None)), (40.0, 50.0));
}
