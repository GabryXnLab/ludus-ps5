//! Le stesse prove girano su due giochi con regole di crescita diverse: è ciò che tiene generico il nucleo.

mod aim;
mod conflict;
mod aims;
mod build;
mod choices;
mod farm;
mod forecast;
mod goal;
mod improve;
mod labels;
mod lead;
mod limits;
mod luck;
mod need;
mod pins;
mod queue;
mod read;
mod report;
mod several;
mod six;
mod search;
mod swaps;
mod taste;
mod teams;
mod total;
mod tries;
mod tuning;
mod weigh;
mod words;
mod yields;

use std::collections::BTreeMap;
use std::path::PathBuf;

use ludus_gear::cost::{farm, Cost, Source, Stamina};
use ludus_gear::labels::{auto_plans, review, Label, Roster, Wanted};
use ludus_gear::upgrade::{chance, ready, Limits, Next, Search};
use ludus_gear::{advice, score, store, GameProfile, Gear, Inventory, Role, RoleGuide, Sub};

fn wuwa() -> GameProfile {
    GameProfile::parse(include_str!("../fixtures/wuwa.json")).unwrap()
}

fn boost() -> GameProfile {
    GameProfile::parse(include_str!("../fixtures/boost.json")).unwrap()
}

fn guide(role: &str, set: &str, mains: &[(&str, &[&str])], weights: &[(&str, f64)]) -> RoleGuide {
    RoleGuide {
        role: role.into(),
        source: "test".into(),
        sets: vec![set.into()],
        mains: mains.iter().map(|(s, m)| (s.to_string(), m.iter().map(|x| x.to_string()).collect())).collect(),
        weights: weights.iter().map(|(s, w)| (s.to_string(), *w)).collect(),
        ..Default::default()
    }
}

fn dps() -> RoleGuide {
    guide("dps", "S", &[("cost4", &["crit_rate", "crit_dmg"])], &[("crit_rate", 1.0), ("crit_dmg", 1.0), ("atk_pct", 0.7), ("energy", 0.4), ("basic", 0.4)])
}

fn echo(id: &str, level: u32, subs: &[(&str, f64)]) -> Gear {
    Gear {
        id: id.into(),
        name: id.into(),
        set: "S".into(),
        slot: "cost4".into(),
        rarity: 5,
        level,
        main: "crit_rate".into(),
        subs: subs.iter().map(|(s, v)| Sub { stat: s.to_string(), value: *v }).collect(),
        locked: Some(false),
        discarded: Some(false),
        equipped_by: None,
        pile: None,
    }
}

fn limits(exp: u64, pieces: usize) -> Limits {
    Limits { budget: Cost::from([("echo_exp".into(), exp)]), max_pieces: pieces, min_chance: 0.02, ..Default::default() }
}

const PERFECT: &[(&str, f64)] = &[("crit_rate", 10.5), ("crit_dmg", 21.0), ("atk_pct", 11.6), ("energy", 12.4), ("basic", 11.6)];
const BAD: &[(&str, f64)] = &[("def", 40.0), ("hp", 320.0), ("def_pct", 8.1), ("heavy", 6.4), ("skill", 6.4)];

#[test]
fn a_broken_profile_reports_every_error() {
    let mut p = wuwa();
    p.slots[0].mains.push("inventata".into());
    p.rarities[0].max_subs = 4;
    p.subs[0].tiers.clear();
    assert_eq!(p.validate().len(), 3, "{:?}", p.validate());
}

#[test]
fn stat_names_split_flat_from_percent() {
    let p = wuwa();
    assert_eq!(p.stat_named("ATK", true).unwrap().id, "atk_pct");
    assert_eq!(p.stat_named("ATK", false).unwrap().id, "atk");
    assert_eq!(p.stat_named("crit rate", true).unwrap().id, "crit_rate");
    assert!(p.stat_named("Critico", true).is_none());
}

#[test]
fn a_perfect_piece_scores_100_and_wrong_main_or_set_cost() {
    let (p, g) = (wuwa(), dps());
    let mut e = echo("a", 25, PERFECT);
    let s = |e: &Gear| score::gear(&p, &g, e).unwrap();
    assert!((s(&e) - 100.0).abs() < 1e-9);
    assert_eq!(s(&echo("b", 25, BAD)), 0.0);
    e.set = "altro".into();
    let wrong_set = s(&e);
    e.main = "heal".into();
    assert!(s(&e) < wrong_set && wrong_set < 100.0);
}

#[test]
fn chance_is_certain_at_the_ends_and_grows_with_good_rolls() {
    let (p, g) = (wuwa(), dps());
    assert_eq!(chance(&p, &g, &echo("a", 25, PERFECT), 90.0), 1.0);
    assert_eq!(chance(&p, &g, &echo("a", 25, BAD), 10.0), 0.0);
    let fresh = chance(&p, &g, &echo("a", 0, &[]), 50.0);
    let good = chance(&p, &g, &echo("a", 10, &PERFECT[..2]), 50.0);
    let bad = chance(&p, &g, &echo("a", 10, &BAD[..2]), 50.0);
    assert!(bad < fresh && fresh < good, "{bad} {fresh} {good}");
}

#[test]
fn chance_matches_the_exact_value_on_a_single_reveal() {
    // Un solo passo, 9 secondarie libere su 13 equiprobabili: serve proprio crit_dmg.
    let p = wuwa();
    let g = guide("x", "S", &[("cost4", &["crit_rate"])], &[("crit_dmg", 1.0)]);
    let c = chance(&p, &g, &echo("a", 20, &BAD[..4]), 1.0);
    assert!((c - 1.0 / 9.0).abs() < 0.02, "{c}");
}

#[test]
fn search_drops_the_unlucky_piece_and_moves_on() {
    let (p, g) = (wuwa(), dps());
    let search = Search::new(&p, &g, 40.0, limits(1_000_000, 10));
    let Next::Upgrade { gear, to, .. } = search.next(&[echo("sfortunato", 15, &BAD[..3]), echo("nuovo", 0, &[])]) else { panic!() };
    assert_eq!((gear.as_str(), to), ("nuovo", 5));
    // Se lo scarto non è stato letto, non si spende sul pezzo.
    let unread = Gear { discarded: None, ..echo("ignoto", 0, &[]) };
    assert_eq!(search.next(&[unread]), Next::NoCandidate);
}

#[test]
fn search_stops_when_found_out_of_budget_or_out_of_pieces() {
    let (p, g) = (wuwa(), dps());
    let mut s = Search::new(&p, &g, 40.0, limits(5000, 1));
    assert!(matches!(s.next(&[echo("ok", 25, PERFECT)]), Next::Found { .. }));
    assert_eq!(s.next(&[echo("no", 25, BAD)]), Next::NoCandidate);
    let fresh = [echo("a", 0, &[]), echo("b", 0, &[])];
    let Next::Upgrade { gear, cost, .. } = s.next(&fresh) else { panic!() };
    s.record(&gear, &cost);
    assert_eq!(s.spent()["echo_exp"], 4400);
    // Restano 600: il passo dopo ne costa 12100 e un secondo pezzo supererebbe il massimo di uno.
    assert_eq!(s.next(&fresh), Next::LimitReached);
}

#[test]
fn a_whole_search_never_spends_over_the_limit() {
    let (p, g) = (wuwa(), dps());
    let mut s = Search::new(&p, &g, 100.0, Limits { min_chance: 0.0, ..limits(200_000, 6) });
    let mut bag: Vec<Gear> = (0..10).map(|i| echo(&format!("e{i}"), 0, &[])).collect();
    while let Next::Upgrade { gear, to, cost, .. } = s.next(&bag) {
        s.record(&gear, &cost);
        let e = bag.iter_mut().find(|e| e.id == gear).unwrap();
        let (stat, v) = BAD[e.subs.len()];
        e.subs.push(Sub { stat: stat.into(), value: v });
        e.level = to;
    }
    assert!(s.spent()["echo_exp"] <= 200_000 && s.touched().len() <= 6);
}

/// L'inventario di chi possiede `roles`, tutti letti.
fn owning(roles: &[&str], gear: Vec<Gear>) -> Inventory {
    let role = |id: &&str| Role { id: id.to_string(), name: id.to_string(), tracks: BTreeMap::new(), weapon: None, filled: None };
    Inventory { roles: roles.iter().map(role).collect(), roles_complete: true, gear, ..Default::default() }
}

fn worn(role: &str, subs: &[(&str, f64)]) -> Vec<Gear> {
    (0..5).map(|n| Gear { equipped_by: Some(role.into()), ..echo(&format!("{role}/{n}"), 25, subs) }).collect()
}

#[test]
fn leftovers_are_kept_for_another_role_and_the_rest_discarded() {
    let p = wuwa();
    let guides = [dps(), guide("tank", "S", &[("cost4", &["crit_rate"])], &[("def_pct", 1.0), ("hp", 0.5)])];
    let label = |owned: &Inventory, gear: &Gear| review(&p, &Roster::new(&p, &guides, owned, &[]), gear, 0.05).label;
    let left = echo("avanzo", 25, BAD);
    let both = owning(&["dps", "tank"], worn("dps", PERFECT));
    let v = review(&p, &Roster::new(&p, &guides, &both, &[]), &left, 0.05);
    assert_eq!((v.label, v.useful_for[0].0.as_str(), v.useful_for.len()), (Label::Lock, "tank", 1));
    // Chi non è sbloccato non conta.
    let mut alone = owning(&["dps"], worn("dps", PERFECT));
    assert_eq!(label(&alone, &left), Label::Discard);
    // Un doppione alla pari non è un miglioramento, ma con un posto libero serve anche lui.
    let twin = echo("doppione", 25, PERFECT);
    assert_eq!(label(&alone, &twin), Label::Discard);
    let missing_one = owning(&["dps"], worn("dps", PERFECT)[1..].to_vec());
    assert_eq!(label(&missing_one, &twin), Label::Lock);
    assert_eq!(label(&alone, &alone.gear[0]), Label::Keep);
    assert_eq!(label(&alone, &Gear { locked: None, ..left.clone() }), Label::Leave, "blocco non letto");
    alone.roles_complete = false;
    assert_eq!(label(&alone, &left), Label::Leave, "manca forse un personaggio");
    assert_eq!(label(&owning(&["dps", "senza_guida"], worn("dps", PERFECT)), &left), Label::Leave);
}

/// Set sbagliato: si tiene se così com'è batte ciò che uno indossa, non per ciò che potrebbe diventare.
#[test]
fn an_off_set_leftover_counts_for_what_it_is() {
    let (p, guides) = (wuwa(), [dps()]);
    let owned = owning(&["dps"], worn("dps", BAD));
    let roster = Roster::new(&p, &guides, &owned, &[]);
    let off = |level, subs: &[(&str, f64)]| Gear { set: "altro".into(), ..echo("fuori set", level, subs) };
    assert_eq!(review(&p, &roster, &off(25, PERFECT), 0.05).label, Label::Lock);
    assert_eq!(review(&p, &roster, &off(0, &[]), 0.05).label, Label::Discard);
}

#[test]
fn a_piece_in_use_is_never_the_answer_and_free_leftovers_are() {
    let (p, g) = (wuwa(), dps());
    let used = Gear { equipped_by: Some("altro".into()), ..echo("in uso", 25, PERFECT) };
    let half = echo("mezzo", 25, &[("crit_rate", 8.1), ("def", 40.0), ("hp", 320.0), ("heavy", 6.4), ("atk_pct", 7.9)]);
    let all = [used, echo("scarso", 25, BAD), half];
    assert_eq!(Search::new(&p, &g, 80.0, limits(1_000_000, 10)).next(&all), Next::NoCandidate);
    let found: Vec<&str> = ready(&p, &g, 10.0, &all).iter().map(|r| r.0.id.as_str()).collect();
    assert_eq!(found, ["mezzo"]);
}

#[test]
fn boost_games_use_the_same_engine_and_never_discard_destructively() {
    let p = boost();
    let g = guide("r", "S", &[("body", &["crit_rate"])], &[("crit_dmg", 1.0), ("spd", 0.8)]);
    let mut r = echo("relic", 15, &[("crit_dmg", 36.0), ("spd", 2.6), ("atk", 20.0), ("hp_pct", 4.0)]);
    r.slot = "body".into();
    let s = score::gear(&p, &g, &r).unwrap();
    assert!((s - 100.0).abs() < 1e-9, "sei tiri su crit_dmg sono il massimo: {s}");
    r.level = 0;
    r.subs.truncate(3);
    r.subs[0].value = 6.0;
    let c = chance(&p, &g, &r, 50.0);
    assert!(c > 0.0 && c < 1.0, "{c}");
    r.set = "inutile".into();
    assert_eq!(review(&p, &Roster::new(&p, &[g], &owning(&["r"], vec![]), &[]), &r, 0.05).label, Label::Leave);
}

#[test]
fn auto_plans_merge_roles_and_respect_the_game_limit() {
    let mut p = wuwa();
    let mut b = dps();
    b.role = "b".into();
    b.mains.insert("cost4".into(), vec!["heal".into()]);
    let mut c = dps();
    c.sets = vec!["raro".into()];
    p.labels.auto_plans = 1;
    let plans = auto_plans(&p, &Wanted::new(&p, &[c, dps(), b], &owning(&["dps", "b"], vec![]), &[]));
    assert_eq!(plans.len(), 1);
    assert_eq!((plans[0].set.as_str(), plans[0].keep["cost4"].len()), ("S", 3));
}

#[test]
fn farm_time_is_unknown_not_zero_without_a_measured_yield() {
    let source = |per_run| Source { place: "luogo".into(), stamina: Some(60), per_run };
    let sources = BTreeMap::from([("a".to_string(), source(Some(4.0))), ("b".to_string(), source(None))]);
    let need = Cost::from([("a".into(), 10), ("b".into(), 5), ("c".into(), 3)]);
    let plan = farm(&need, &Cost::from([("a".into(), 1), ("c".into(), 9)]), &sources, &Stamina { name: "e".into(), per_day: 240 });
    assert_eq!((plan.stamina, plan.days), (180, 0.75));
    assert_eq!(plan.unknown, ["b"]);
}

#[test]
fn role_score_counts_empty_slots_and_ranks_the_worst_first() {
    let (p, g) = (wuwa(), dps());
    let mut a = echo("a", 25, PERFECT);
    let mut b = echo("b", 25, BAD);
    a.equipped_by = Some("dps".into());
    b.equipped_by = Some("dps".into());
    let role = Role { id: "dps".into(), name: "D".into(), tracks: BTreeMap::from([("level".into(), 45)]), weapon: None, filled: None };
    let max = BTreeMap::from([("level".to_string(), 90)]);
    let s = score::role(&p, &g, &role, &max, &[a.clone(), b.clone()]);
    assert_eq!((s.growth, s.gear), (Some(50.0), Some(20.0)));
    assert_eq!(s.pieces[0].0, "b");
    assert_eq!(score::role(&p, &g, &role, &max, &[]).gear, None, "nessun pezzo letto non è zero");
    let bare = Role { filled: Some(0), ..role.clone() };
    let empty = score::role(&p, &g, &bare, &max, &[]);
    assert_eq!((empty.gear, empty.total), (Some(0.0), 25.0), "visti tutti vuoti è zero: sta peggio di chi ha qualcosa");
    let plain = Gear { equipped_by: Some("dps".into()), ..echo("nudo", 0, &[]) };
    let plain = score::role(&p, &g, &role, &max, &[plain]).gear.unwrap();
    assert_eq!(format!("{plain:.0}"), "0", "senza secondarie il punteggio è 0, non -0");
    let mut silent = echo("muto", 25, PERFECT);
    silent.slot = "cost1".into();
    silent.equipped_by = Some("dps".into());
    assert_eq!(score::role(&p, &g, &role, &max, &[a.clone(), b.clone(), silent]).gear, Some(25.0));
    assert_eq!((p.label("cost4"), p.label("ignoto")), ("Costo 4", "ignoto"));
    assert_eq!(advice::weakest(&p, &[g], &[a, b])[0].gear, "b");
}

#[test]
fn a_corrupt_memory_is_an_error_not_an_empty_inventory() {
    let dir: PathBuf = std::env::temp_dir().join(format!("ludus-gear-{}", std::process::id()));
    let path = dir.join("wuwa.json");
    assert_eq!(store::load(&path), Ok(None));
    let inv = Inventory { gear: vec![echo("a", 5, &PERFECT[..1])], ..Default::default() };
    store::save(&path, &inv).unwrap();
    assert_eq!(store::load(&path), Ok(Some(inv)));
    std::fs::write(&path, "{rotto").unwrap();
    assert!(store::load(&path).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn missing_materials_skip_done_steps_and_name_unread_tracks() {
    let step = |to, n| ludus_gear::cost::Step { to, cost: Cost::from([("coin".into(), n)]) };
    let role = ludus_gear::catalog::CatalogRole {
        id: "r".into(),
        name: "R".into(),
        tracks: BTreeMap::from([("level".into(), vec![step(20, 1), step(40, 10), step(90, 100)]), ("skill".into(), vec![step(2, 5)])]),
    };
    let owned = Role { id: "r".into(), name: "R".into(), tracks: BTreeMap::from([("level".into(), 20)]), weapon: None, filled: None };
    let (cost, unread) = role.missing(&owned, &BTreeMap::from([("level".into(), 40)]));
    assert_eq!((cost["coin"], unread), (10, vec!["skill".to_string()]));
    assert_eq!(role.missing(&owned, &BTreeMap::new()).0["coin"], 110);
}

#[test]
fn a_guide_silent_on_the_slot_never_discards() {
    let p = wuwa();
    let mut g = dps();
    g.mains.remove("cost4");
    let e = echo("a", 25, BAD);
    assert_eq!(score::gear(&p, &g, &e), None);
    assert_eq!(review(&p, &Roster::new(&p, &[g.clone()], &owning(&[&g.role], vec![]), &[]), &e, 0.05).label, Label::Leave);
    assert!(auto_plans(&p, &Wanted::new(&p, &[g.clone()], &owning(&[&g.role], vec![]), &[]))[0].unknown.contains("cost4"));
}

/// Un pezzo appena trovato si giudica su tutti i posseduti: la stessa principale può servire a un guaritore e non a chi attacca.
#[test]
fn a_fresh_piece_is_judged_on_every_owned_role() {
    let p = wuwa();
    let healer = guide("healer", "S", &[("cost4", &["heal"]), ("cost3", &["energy"]), ("cost1", &["hp_pct"])], &[("hp_pct", 1.0)]);
    // La seconda fonte aggiunge una principale per lo stesso personaggio.
    let other = guide("dps", "S", &[("cost3", &["fusion"]), ("cost1", &["atk_pct"])], &[]);
    let guides = [dps(), healer, other];
    let fresh = |slot: &str, main: &str| Gear { slot: slot.into(), main: main.into(), ..echo("nuovo", 0, &[]) };
    let label = |owned: &Inventory, g: &Gear| Wanted::new(&p, &guides, owned, &[]).fresh(&p, g);
    let (both, alone) = (owning(&["dps", "healer"], vec![]), owning(&["dps"], vec![]));
    for (slot, main) in [("cost4", "crit_rate"), ("cost4", "heal"), ("cost3", "fusion"), ("cost3", "energy"), ("cost1", "hp_pct")] {
        assert_eq!(label(&both, &fresh(slot, main)), Label::Lock, "{slot} {main}");
    }
    assert_eq!(label(&both, &fresh("cost3", "def_pct")), Label::Discard);
    assert_eq!(label(&alone, &fresh("cost4", "heal")), Label::Discard, "il guaritore non è sbloccato");
    assert_eq!(label(&both, &Gear { set: "di nessuno".into(), ..fresh("cost4", "crit_rate") }), Label::Discard);
    assert_eq!(label(&both, &Gear { locked: Some(true), ..fresh("cost3", "def_pct") }), Label::Discard, "un blocco messo a mano si rivede");
    assert_eq!(label(&both, &Gear { locked: Some(true), ..fresh("cost4", "heal") }), Label::Keep);
    assert_eq!(label(&both, &Gear { discarded: Some(true), ..fresh("cost4", "heal") }), Label::Lock, "uno scarto che serve");
    assert_eq!(label(&both, &Gear { locked: Some(true), equipped_by: Some("dps".into()), ..fresh("cost3", "def_pct") }), Label::Keep, "in uso");
    assert_eq!(label(&Inventory { roles_complete: false, ..both.clone() }, &Gear { locked: Some(true), ..fresh("cost3", "def_pct") }), Label::Leave);
    assert_eq!(label(&both, &Gear { locked: None, ..fresh("cost3", "def_pct") }), Label::Leave);
    assert_eq!(label(&both, &Gear { level: 5, ..fresh("cost3", "def_pct") }), Label::Leave, "già potenziato: lo giudica review");
    assert_eq!(label(&Inventory { roles_complete: false, ..both.clone() }, &fresh("cost3", "def_pct")), Label::Leave);
    assert_eq!(label(&owning(&["dps", "senza_guida"], vec![]), &fresh("cost3", "def_pct")), Label::Leave);
}
