//! Il posto principale: conta quale pezzo è. Su due giochi: uno dove se ne può indossare un secondo rinunciando ad altro, uno dove
//! i posti di quello slot sono sempre due.

use ludus_gear::build::Proposal;
use ludus_gear::choices::{Choices, Field, Value, BASE};
use ludus_gear::goal::GoalGuide;
use ludus_gear::labels::{review, Label, Roster, Wanted};
use ludus_gear::{advice, floors, score, GameProfile, Gear, Inventory, RoleGuide};

use super::build::{body, boost, feet, gear, guide, picked, propose, strings, wuwa};

fn boost_with_lead() -> GameProfile {
    let p = GameProfile { lead: Some("body".into()), ..boost() };
    assert_eq!(p.validate(), Vec::<String>::new());
    p
}

pub(super) fn wuwa_with_lead() -> GameProfile {
    GameProfile { lead: Some("cost4".into()), ..wuwa() }
}

fn wants(role: &str, leads: &[&str]) -> RoleGuide {
    RoleGuide { leads: strings(leads), ..guide(role, &["S"]) }
}

pub(super) fn costs(role: &str, leads: &[&str]) -> RoleGuide {
    let mains = [("cost4", "crit_rate"), ("cost3", "energy"), ("cost1", "hp_pct")].map(|(s, m)| (s.to_owned(), strings(&[m]))).into();
    RoleGuide { mains, ..wants(role, leads) }
}

fn lead_of(p: &Proposal) -> Option<(&str, bool)> {
    p.picks.iter().find_map(|p| Some((p.gear.as_deref().unwrap_or("vuoto"), p.lead?)))
}

pub(super) fn owning(roles: &[&str], gear: Vec<Gear>) -> Inventory {
    let role = |id: &&str| ludus_gear::Role { id: id.to_string(), name: id.to_string(), tracks: Default::default(), weapon: None, filled: None };
    Inventory { roles: roles.iter().map(role).collect(), roles_complete: true, gear, ..Default::default() }
}

#[test]
fn the_named_piece_beats_a_better_one_and_the_second_place_is_free() {
    let bag = || vec![body("giusto", "S", 6.3, None), body("forte", "S", 21.0, None), body("medio", "S", 14.7, None), feet("f1", "S", 12.6, None), feet("f2", "S", 12.6, None)];
    let p = &propose(&boost_with_lead(), vec![wants("a", &["assente", "giusto"])], &[("a", 80)], bag())[0];
    assert_eq!((picked(p), lead_of(p)), (vec!["f1", "f2", "forte", "giusto"], Some(("giusto", true))));
    // Senza la regola vincerebbero i due più forti.
    let free = &propose(&boost(), vec![wants("a", &["giusto"])], &[("a", 80)], bag())[0];
    assert_eq!((picked(free), lead_of(free)), (vec!["f1", "f2", "forte", "medio"], None));
}

#[test]
fn a_stopgap_is_worth_less_and_the_proposal_says_the_place_is_uncovered() {
    let set = |four: &str| vec![gear(four, "cost4", "S", "crit_rate", 21.0, None), gear("t1", "cost3", "S", "energy", 12.6, None), gear("t2", "cost3", "S", "energy", 12.6, None), gear("u1", "cost1", "S", "hp_pct", 12.6, None), gear("u2", "cost1", "S", "hp_pct", 12.6, None)];
    let one = |four: &str, leads: &[&str]| propose(&wuwa_with_lead(), vec![costs("a", leads)], &[("a", 80)], set(four)).remove(0);
    let (right, wrong, silent) = (one("giusto", &["giusto"]), one("altro", &["giusto"]), one("altro", &[]));
    assert_eq!((lead_of(&right), lead_of(&wrong), lead_of(&silent)), (Some(("giusto", true)), Some(("altro", false)), None));
    assert!(wrong.then < right.then - 10.0, "{} contro {}", wrong.then, right.then);
    assert_eq!(silent.then, right.then, "senza il dato non si toglie niente");
    assert_eq!(lead_of(&propose(&wuwa_with_lead(), vec![costs("a", &["giusto"])], &[("a", 80)], set("altro")[1..].to_vec())[0]), Some(("vuoto", false)));
}

#[test]
fn the_score_of_who_wears_the_wrong_one_drops_unless_the_right_one_is_there_too() {
    let (p, g) = (boost_with_lead(), wants("a", &["giusto"]));
    let role = &owning(&["a"], vec![]).roles[0];
    let total = |bodies: [&str; 2]| {
        let worn = [body(bodies[0], "S", 21.0, Some("a")), body(bodies[1], "S", 12.6, Some("a")), feet("f1", "S", 12.6, Some("a")), feet("f2", "S", 12.6, Some("a"))];
        (score::role(&p, &g, role, &Default::default(), &worn).gear.unwrap(), advice::weakest(&p, &[g.clone()], &worn)[0].gear.clone())
    };
    let (both, wrong) = (total(["altro", "giusto"]), total(["altro", "un altro"]));
    assert!(wrong.0 < both.0 - 5.0);
    assert_eq!(wrong.1, "un altro");
}

#[test]
fn a_fresh_piece_with_the_wrong_name_is_discarded_only_when_every_owned_role_names_its_own() {
    let p = wuwa_with_lead();
    let fresh = |name: &str, slot: &str, main: &str| Gear { level: 0, subs: vec![], locked: Some(false), discarded: Some(false), ..gear(name, slot, "S", main, 0.0, None) };
    let label = |guides: &[RoleGuide], g: &Gear| Wanted::new(&p, guides, &owning(&["a", "b"], vec![]), &[]).fresh(&p, g);
    let known = [costs("a", &["giusto", "ripiego"]), costs("b", &["suo"])];
    for (name, expected) in [("giusto", Label::Lock), ("ripiego", Label::Lock), ("suo", Label::Lock), ("altro", Label::Discard)] {
        assert_eq!(label(&known, &fresh(name, "cost4", "crit_rate")), expected, "{name}");
    }
    assert_eq!(label(&known, &fresh("giusto", "cost4", "heal")), Label::Discard, "il nome giusto con la principale sbagliata");
    assert_eq!(label(&known, &fresh("altro", "cost3", "energy")), Label::Lock, "negli altri posti il nome non conta");

    // Di «b» non si sa: nessuno scarto in quel posto, nemmeno di un set che non è il suo; altrove sì.
    let silent = [costs("a", &["giusto"]), RoleGuide { sets: strings(&["T"]), ..costs("b", &[]) }];
    assert_eq!(label(&silent, &fresh("altro", "cost4", "crit_rate")), Label::Leave);
    assert_eq!(label(&silent, &fresh("altro", "cost3", "crit_rate")), Label::Discard);
    let wanted = Wanted::new(&p, &silent, &owning(&["a", "b"], vec![]), &[]);
    assert_eq!(wanted.unnamed(&fresh("altro", "cost4", "crit_rate")).collect::<Vec<_>>(), ["b"]);
    assert_eq!(wanted.unnamed(&fresh("altro", "cost3", "energy")).count(), 0);

    // Chi ne indossa due vuole anche un secondo con un nome qualsiasi.
    let doubled = [RoleGuide { lead_doubled: true, ..costs("a", &["giusto"]) }, costs("b", &["suo"])];
    assert_eq!(label(&doubled, &fresh("altro", "cost4", "crit_rate")), Label::Lock);
}

/// Chi tiene il principale in un altro slot lì vuole quel nome, e nello slot solito prende chiunque.
#[test]
fn a_guide_can_keep_its_lead_in_another_slot() {
    let p = wuwa_with_lead();
    let other = RoleGuide { lead_slot: "cost3".into(), lead_doubled: true, ..costs("a", &["tre"]) };
    let bag = |third: &str| vec![gear("x", "cost4", "S", "crit_rate", 21.0, None), gear(third, "cost3", "S", "energy", 6.3, None), gear("t1", "cost3", "S", "energy", 21.0, None), gear("t2", "cost3", "S", "energy", 14.7, None), gear("u1", "cost1", "S", "hp_pct", 12.6, None), gear("u2", "cost1", "S", "hp_pct", 12.6, None)];
    let proposal = |third: &str| propose(&p, vec![other.clone()], &[("a", 80)], bag(third)).remove(0);
    assert_eq!((picked(&proposal("tre")), lead_of(&proposal("tre"))), (vec!["t1", "tre", "u1", "u2", "x"], Some(("tre", true))));
    assert_eq!(lead_of(&proposal("no")).map(|l| l.1), Some(false));
    let fresh = |slot: &str, main: &str| Gear { level: 0, subs: vec![], locked: Some(false), discarded: Some(false), ..gear("altro", slot, "S", main, 0.0, None) };
    let label = |guide: &RoleGuide, g: &Gear| Wanted::new(&p, &[guide.clone()], &owning(&["a"], vec![]), &[]).fresh(&p, g);
    assert_eq!(label(&other, &fresh("cost4", "crit_rate")), Label::Lock);
    assert_eq!(label(&other, &fresh("cost3", "energy")), Label::Lock, "uno dei due è libero");
    assert_eq!(label(&RoleGuide { lead_doubled: false, ..other.clone() }, &fresh("cost3", "energy")), Label::Discard);
    // Una principale che serve solo a una soglia si tiene anche nello slot del principale.
    let mains = [("cost3".to_owned(), vec!["atk_pct".to_owned()])].into();
    let floor = |floors: &[(&str, f64)]| RoleGuide { mains: std::collections::BTreeMap::clone(&mains), floors: floors.iter().map(|(s, v)| (s.to_string(), *v)).collect(), ..other.clone() };
    assert_eq!(label(&floor(&[("energy", 120.0)]), &fresh("cost3", "energy")), Label::Lock);
    assert_eq!(label(&floor(&[("hp_pct", 120.0)]), &fresh("cost3", "def_pct")), Label::Discard);
}

#[test]
fn a_levelled_piece_with_the_wrong_name_never_replaces_the_right_one() {
    let p = wuwa_with_lead();
    let free = |name: &str| Gear { locked: Some(false), discarded: Some(false), level: 25, ..gear(name, "cost4", "S", "crit_rate", 21.0, None) };
    let label = |guide: RoleGuide, worn: &str, name: &str| {
        let bag = owning(&["a"], vec![Gear { level: 25, ..gear(worn, "cost4", "S", "crit_rate", 6.3, Some("a")) }]);
        review(&p, &Roster::new(&p, &[guide], &bag, &[]), &free(name), 0.05).label
    };
    assert_eq!(label(costs("a", &["giusto"]), "giusto", "altro"), Label::Discard);
    assert_eq!(label(costs("a", &["giusto"]), "altro", "giusto"), Label::Lock);
    assert_eq!(label(costs("a", &["giusto"]), "altro", "un altro"), Label::Lock, "migliora il ripiego che indossa");
    assert_eq!(label(costs("a", &[]), "giusto", "di un altro set"), Label::Lock);
    let bag = owning(&["a"], vec![]);
    let silent = [costs("a", &[])];
    let other = Gear { set: "T".into(), ..free("altro") };
    assert_eq!(review(&p, &Roster::new(&p, &silent, &bag, &[]), &other, 0.05).label, Label::Leave, "senza il dato non si scarta");
}

#[test]
fn the_name_is_a_choice_like_the_others_and_comes_from_the_other_source() {
    let mut calculated = [costs("a", &[]), RoleGuide { leads_source: "sua".into(), ..costs("b", &["suo"]) }];
    floors::lend(&Default::default(), &mut calculated, &[RoleGuide { source: "wiki".into(), ..wants("a", &["giusto"]) }, wants("b", &["altro"])]);
    assert_eq!([&calculated[0], &calculated[1]].map(|g| (g.leads[0].as_str(), g.leads_source.as_str())), [("giusto", "wiki"), ("suo", "sua")]);

    let mut mine = Choices::default();
    mine.set("a", BASE, Value::Leads(strings(&["mio", "giusto"])), Some(&calculated[0])).unwrap();
    assert_eq!(mine.guides(&calculated)[0].leads, ["mio", "giusto"]);
    assert!(mine.mode("a", BASE).unwrap().touched(&Field::Leads));
    assert!(mine.set("a", BASE, Value::Leads(vec![]), Some(&calculated[0])).is_err());
    mine.set("a", BASE, Value::Leads(strings(&["giusto"])), Some(&calculated[0])).unwrap();
    assert_eq!(mine, Choices::default(), "uguale al calcolato non è una scelta");
}

#[test]
fn the_weapons_come_from_the_other_source_only_where_the_guide_is_silent() {
    let told = |role: &str, weapons: &[&str]| GoalGuide { role: role.into(), source: "wiki".into(), weapons: strings(weapons), ..Default::default() }.wants(&Default::default());
    let mut calculated = [costs("a", &[]), RoleGuide { weapons: strings(&["sua"]), ..costs("b", &[]) }, costs("c", &[])];
    let before = calculated.clone();
    floors::lend(&Default::default(), &mut calculated, &[told("a", &["prima", "seconda"]), told("b", &["altra"]), told("c", &[])]);
    assert_eq!(calculated[0].weapons, ["prima", "seconda"]);
    assert!(calculated[0].source.ends_with("; armi: wiki"), "{}", calculated[0].source);
    assert_eq!(calculated[1..], before[1..]);
}

#[test]
fn a_profile_naming_an_unknown_place_is_refused() {
    let p = GameProfile { lead: Some("testa".into()), ..wuwa() };
    assert_eq!(p.validate(), ["lead: slot ignoto «testa»"]);
}

#[test]
fn another_look_has_the_name_of_the_piece_under_it() {
    let p = GameProfile { looks: strings(&["Phantom: "]), ..wuwa() };
    assert_eq!((p.plain("Phantom: Dreamless"), p.plain("Nightmare: Crownless"), p.plain("Dreamless")), ("Dreamless", "Nightmare: Crownless", "Dreamless"));
}

/// Visto coi dati veri: a chi ha il principale a costo 3 si proponeva 4-4-1-1-1, che quel posto non ce l'ha, senza perdere niente.
#[test]
fn a_layout_that_skips_the_main_place_is_not_a_way_around_it() {
    let g = RoleGuide { lead_slot: "cost3".into(), ..costs("a", &["giusto"]) };
    let four = |id, crit| gear(id, "cost4", "S", "crit_rate", crit, None);
    let one = |id| gear(id, "cost1", "S", "hp_pct", 12.6, None);
    let three = |id, crit| gear(id, "cost3", "S", "energy", crit, None);
    let bag = vec![four("q1", 12.6), four("q2", 12.6), three("giusto", 8.4), three("t", 8.4), one("u1"), one("u2"), one("u3")];
    let p = &propose(&wuwa_with_lead(), vec![g.clone()], &[("a", 80)], bag.clone())[0];
    assert_eq!(lead_of(p), Some(("giusto", true)), "{p:?}");
    // Se la guida tace vince la disposizione più forte.
    let free = &propose(&wuwa_with_lead(), vec![RoleGuide { leads: vec![], ..g }], &[("a", 80)], bag)[0];
    assert_eq!(picked(free), ["q1", "q2", "u1", "u2", "u3"]);
}
