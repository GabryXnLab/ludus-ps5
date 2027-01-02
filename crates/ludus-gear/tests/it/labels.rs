//! Le regole delle etichette che stanno nei dati del gioco: rarità sempre a scarto, principali che servono a una soglia, e i piani
//! automatici che ne discendono.

use ludus_gear::labels::{auto_plans, review, Doubt, Hint, Label, Roster, Use, Wanted};
use ludus_gear::{GameProfile, Gear, RoleGuide};

use super::build::{gear, strings};
use super::lead::{costs, owning, wuwa_with_lead};

fn game() -> GameProfile {
    let mut p = wuwa_with_lead();
    (p.labels.discard_below, p.labels.thresholds) = (Some(5), strings(&["energy"]));
    assert_eq!(p.validate(), Vec::<String>::new());
    p
}

fn fresh(slot: &str, main: &str) -> Gear {
    Gear { level: 0, subs: vec![], locked: Some(false), discarded: Some(false), ..gear("x", slot, "S", main, 0.0, None) }
}

/// Vuole solo l'elemento a costo 3, con la soglia di energia che si dice.
fn attacker(role: &str, energy: Option<f64>) -> RoleGuide {
    let mut g = costs(role, &["x"]);
    g.mains.insert("cost3".into(), strings(&["fusion"]));
    g.floors = energy.map(|e| ("energy".to_owned(), e)).into_iter().collect();
    g
}

#[test]
fn below_the_least_rarity_everything_is_discarded_except_what_is_worn() {
    let p = game();
    let bag = owning(&["a"], vec![]);
    let guides = [attacker("a", Some(110.0))];
    let judge = |p: &GameProfile, g: &Gear| (Wanted::new(p, &guides, &bag, &[]).fresh(p, g), review(p, &Roster::new(p, &guides, &bag, &[]), g, 0.05).label);
    for rarity in [2, 3, 4] {
        let low = Gear { rarity, ..fresh("cost4", "crit_rate") };
        for g in [low.clone(), Gear { locked: Some(true), ..low.clone() }, Gear { level: 10, ..low.clone() }] {
            assert_eq!(judge(&p, &g), (Label::Discard, Label::Discard), "{g:?}");
        }
        assert_eq!(judge(&p, &Gear { equipped_by: Some("a".into()), ..low.clone() }), (Label::Keep, Label::Keep));
        assert!(p.is_junk(&low));
        assert_eq!(judge(&p, &Gear { locked: None, ..low }), (Label::Leave, Label::Leave), "blocco non letto");
    }
    assert_eq!(judge(&p, &fresh("cost4", "crit_rate")).0, Label::Lock);
    let mut destroys = p.clone();
    destroys.labels.discard_is_label = false;
    let low = Gear { rarity: 4, ..fresh("cost1", "atk_pct") };
    assert!(judge(&destroys, &low).0 != Label::Discard && judge(&destroys, &low).1 != Label::Discard, "dove lo scarto distrugge non vale mai");
}

#[test]
fn a_main_for_a_threshold_is_wanted_and_without_the_threshold_it_is_never_discarded() {
    let p = game();
    let bag = owning(&["a"], vec![]);
    let label = |energy, g: &Gear| Wanted::new(&p, &[attacker("a", energy)], &bag, &[]).fresh(&p, g);
    assert_eq!(label(Some(110.0), &fresh("cost3", "energy")), Label::Lock);
    assert_eq!(label(None, &fresh("cost3", "energy")), Label::Leave);
    assert_eq!(label(Some(110.0), &Gear { set: "T".into(), ..fresh("cost3", "energy") }), Label::Discard, "solo nei suoi set");
    assert_eq!(label(None, &fresh("cost3", "def_pct")), Label::Discard, "le altre principali non c'entrano");
    assert_eq!(Wanted::new(&p, &[attacker("a", None)], &bag, &[]).doubt(&fresh("cost3", "energy")), Some(Doubt::Floor));
    // La soglia può venire dall'altra fonte.
    let other = RoleGuide { floors: [("energy".to_owned(), 110.0)].into(), role: "a".into(), ..Default::default() };
    assert_eq!(Wanted::new(&p, &[attacker("a", None), other], &bag, &[]).fresh(&p, &fresh("cost3", "energy")), Label::Lock);

    let levelled = Gear { level: 25, ..gear("y", "cost3", "S", "energy", 21.0, None) };
    let judge = |energy| review(&p, &Roster::new(&p, &[attacker("a", energy)], &bag, &[]), &Gear { locked: Some(false), ..levelled.clone() }, 0.05).label;
    assert_eq!((judge(Some(110.0)), judge(None)), (Label::Lock, Label::Leave));
}

#[test]
fn the_game_plan_follows_the_same_rules_and_says_what_it_cannot_tell() {
    let mut p = game();
    p.labels.auto_plans = 5;
    let plans = |guides: &[RoleGuide], roles: &[&str]| auto_plans(&p, &Wanted::new(&p, guides, &owning(roles, vec![]), &[]));
    let known = plans(&[attacker("a", Some(110.0))], &["a"]);
    assert_eq!(known[0].keep["cost3"].iter().collect::<Vec<_>>(), ["energy", "fusion"]);
    assert!(known[0].by_name.iter().eq(["cost4"]) && known[0].unknown.is_empty() && known[0].unsure.is_empty());

    let unsure = plans(&[attacker("a", None)], &["a"]);
    assert_eq!(unsure[0].unsure["cost3"].iter().collect::<Vec<_>>(), ["energy"]);

    // Un personaggio di un altro set senza il nome: il posto principale non si scarta in nessun piano.
    let nameless = RoleGuide { sets: strings(&["T"]), leads: vec![], ..attacker("b", Some(110.0)) };
    let both = plans(&[attacker("a", Some(110.0)), nameless], &["a", "b"]);
    assert!(both.len() == 2 && both.iter().all(|p| p.unknown.contains("cost4")));
    assert_eq!(plans(&[attacker("a", None)], &["a", "manca"]), [], "manca la guida di un posseduto");
}

#[test]
fn a_piece_born_with_subs_is_judged_and_a_grown_one_is_only_locked() {
    let mut p = super::boost();
    p.labels.discard_is_label = true;
    let (slot, main, other) = (p.slots[0].id.clone(), p.slots[0].mains[0].clone(), "altra".to_owned());
    let guide = super::guide("a", "S", &[(&slot, &[main.as_str()])], &[("atk_pct", 1.0)]);
    let bag = owning(&["a"], vec![]);
    let w = Wanted::new(&p, &[guide], &bag, &[]);
    let born = |main: &String, level| Gear { slot: slot.clone(), main: main.clone(), level, ..super::echo("x", 0, &[("atk_pct", 4.0), ("crit_dmg", 5.0), ("def", 20.0)]) };
    assert_eq!((w.fresh(&p, &born(&main, 0)), w.fresh(&p, &born(&other, 0))), (Label::Lock, Label::Discard));
    assert_eq!((w.fresh(&p, &born(&main, 3)), w.fresh(&p, &born(&other, 3))), (Label::Leave, Label::Leave));
    p.labels.lock_grown = true;
    assert_eq!((w.fresh(&p, &born(&main, 3)), w.fresh(&p, &born(&other, 3))), (Label::Lock, Label::Leave));
}

#[test]
fn a_main_the_guide_prizes_as_a_sub_or_another_source_suggests_is_not_discarded() {
    let mut p = game();
    let bag = owning(&["a"], vec![]);
    let mut a = attacker("a", Some(110.0));
    a.weights.insert("atk_pct".into(), 0.7);
    let judge = |p: &GameProfile, hints: &[Hint], main: &str| {
        let mut w = Wanted::new(p, &[a.clone()], &bag, &[]);
        w.hold(&[a.clone()], &bag, &[], hints);
        w.judge(&fresh("cost3", main))
    };
    let held = Use::Unsure(Doubt::Main(strings(&["a"])));
    assert_eq!(judge(&p, &[], "atk_pct"), Use::Useless);
    let hint = |role: &str| Hint { role: role.into(), source: "altra".into(), mains: [("cost3".to_owned(), strings(&["def_pct"]))].into() };
    assert_eq!((judge(&p, &[hint("a")], "def_pct"), judge(&p, &[hint("non conta")], "def_pct")), (held.clone(), Use::Useless));
    p.labels.prized = Some(0.7);
    assert_eq!((judge(&p, &[], "atk_pct"), judge(&p, &[], "def_pct"), judge(&p, &[], "fusion")), (held, Use::Useless, Use::Wanted));
}
