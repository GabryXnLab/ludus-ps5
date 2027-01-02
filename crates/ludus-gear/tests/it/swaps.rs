//! Gli scambi scelti sul totale, sul caso vero in cui il pezzo col danno critico rende di più ma toglie probabilità.

use std::collections::{BTreeMap, BTreeSet};

use ludus_gear::goal::{Bases, Crit, Stats};
use ludus_gear::lift::Lift;
use ludus_gear::swaps::{differences, Aim, Aims, Metric, Seen, Swap, Table};
use ludus_gear::total::{Bound, Tie};
use ludus_gear::{Gear, Inventory, RoleGuide};

use crate::total::{at_least, bases, dmg, shown, worn, wuwa};

fn metric() -> Metric {
    Metric { scale: "atk".into(), crit_from: Some(100.0), bonus: Stats::new(), battle: 0.0 }
}

struct Case {
    worn: Vec<Gear>,
    free: Vec<Gear>,
    bounds: Vec<Bound>,
    sets: Vec<(String, usize)>,
    leads: Vec<String>,
    guide_sets: Vec<String>,
    mains: BTreeMap<String, Vec<String>>,
    min_gain: f64,
    tie: Option<Tie>,
    exact: BTreeMap<String, BTreeSet<String>>,
    /// I livellamenti del primo, dall'ultima chiamata.
    lifts: std::cell::RefCell<Result<Vec<Lift>, String>>,
}

fn case(free: Vec<Gear>) -> Case {
    Case { worn: worn(), free, bounds: vec![at_least("crit_rate", 50.05)], sets: vec![("S".into(), 5)], leads: vec![], guide_sets: vec!["S".into()], mains: BTreeMap::new(), min_gain: 1.0, tie: None, exact: BTreeMap::new(), lifts: Ok(vec![]).into() }
}

impl Case {
    fn all(&self, roles: &[&str], stale: bool) -> Vec<(String, Result<Swap, String>)> {
        let bases = Bases { crit: Some(Crit { rate: "crit_rate".into(), dmg: "crit_dmg".into() }), ..bases() };
        let mut gear: Vec<Gear> = Vec::new();
        let (mut seen, mut aims, mut guides) = (BTreeMap::new(), BTreeMap::new(), Vec::new());
        for role in roles {
            let on: Vec<Gear> = self.worn.iter().map(|g| Gear { id: format!("{role}/{}", g.id), equipped_by: Some(role.to_string()), ..g.clone() }).collect();
            let mut read = on.clone();
            if stale {
                read[0].subs[0].value += 1.0;
            }
            seen.insert(role.to_string(), Seen { read: 1, shown: shown(), computed: Default::default(), worn: read });
            aims.insert(role.to_string(), Aim { bounds: self.bounds.clone(), wishes: vec![], sets: self.sets.clone(), metric: metric(), tie: self.tie.clone() });
            guides.push(RoleGuide { role: role.to_string(), leads: self.leads.clone(), lead_slot: "cost4".into(), sets: self.guide_sets.clone(), mains: self.mains.clone(), ..Default::default() });
            gear.extend(on);
        }
        gear.extend(self.free.iter().map(|g| Gear { equipped_by: None, discarded: Some(false), ..g.clone() }));
        let inventory = Inventory { gear, ..Default::default() };
        let profile = ludus_gear::GameProfile { lead: Some("cost4".into()), ..wuwa() };
        let aims = Aims { min_gain: self.min_gain, roles: aims };
        let table = Table { profile: &profile, bases: &bases, guides: &guides, inventory: &inventory, aims: &aims, seen: &seen, exact: &self.exact };
        let roles: Vec<String> = roles.iter().map(|r| r.to_string()).collect();
        let out = table.all(&roles);
        if let Some(Ok(swap)) = out.first().map(|o| &o.1) {
            *self.lifts.borrow_mut() = table.lifts(&roles[0], swap);
        }
        for (role, swap) in &out {
            if let Ok(swap) = swap {
                let order = table.order(role, swap);
                assert_eq!(order.is_none(), swap.moves.is_empty());
                let text = serde_json::to_string(&order).unwrap();
                let again: Option<ludus_gear::improve::Order> = serde_json::from_str(&text).unwrap();
                assert_eq!(serde_json::to_string(&again).unwrap(), text, "riletto da un file è un altro ordine");
                assert!(order.is_none_or(|o| o.limits.budget.is_empty() && o.only.is_some_and(|x| x.is_empty()) && o.wear.is_some()));
            }
        }
        out
    }

    fn one(&self) -> Result<Swap, String> {
        self.all(&["r"], false).remove(0).1
    }
}

/// Il fixture `dmg()` ha quattro secondarie: qui ne servono cinque, come su ogni pezzo finito.
fn full(g: Gear) -> Gear {
    let have: Vec<&str> = g.subs.iter().map(|s| s.stat.as_str()).collect();
    let more = ["def", "hp", "def_pct", "hp_pct"].into_iter().filter(|s| !have.contains(s)).take(5 - g.subs.len());
    let more: Vec<_> = more.map(|s| ludus_gear::Sub { stat: s.into(), value: 1.0 }).collect();
    Gear { subs: [g.subs.clone(), more].concat(), ..g }
}

#[test]
fn the_swap_that_keeps_the_crit_rate_over_the_floor_is_proposed_with_its_total() {
    let swap = case(vec![full(dmg())]).one().unwrap();
    assert_eq!(swap.moves.len(), 1);
    assert_eq!((swap.moves[0].gear.as_str(), swap.moves[0].replaces.as_deref()), ("dmg", Some("r/rate")));
    assert!((swap.then["crit_rate"] - 51.7).abs() < 1e-6 && (swap.then["crit_dmg"] - 256.4).abs() < 1e-6, "{:?}", swap.then);
    assert!(swap.gain > 1.0 && swap.by_count[&0].abs() < 1e-9);
}

/// Il minimo del proprietario: chi attacca non scende sotto il 50 %, per quanto renda.
#[test]
fn under_half_crit_rate_nothing_is_swapped() {
    let mut low = full(dmg());
    low.subs.iter_mut().find(|s| s.stat == "crit_rate").unwrap().value = 5.0;
    low.subs.iter_mut().find(|s| s.stat == "crit_dmg").unwrap().value = 21.0;
    assert!(case(vec![low]).one().unwrap().moves.is_empty(), "49,2 %");
}

#[test]
fn a_gain_too_small_a_stale_total_or_an_unfinished_piece_change_nothing() {
    let all = case(vec![full(dmg())]);
    assert!(Case { min_gain: 50.0, ..all }.one().unwrap().moves.is_empty());
    assert!(case(vec![full(dmg())]).all(&["r"], true).remove(0).1.unwrap_err().contains("va riletto"));
    for bad in [Gear { level: 20, ..full(dmg()) }, dmg(), Gear { set: "altro".into(), ..full(dmg()) }] {
        assert!(case(vec![bad]).one().unwrap().moves.is_empty());
    }
}

#[test]
fn the_main_piece_of_the_guide_stays() {
    let named = |leads: &[&str]| Case { leads: leads.iter().map(|s| s.to_string()).collect(), ..case(vec![full(dmg())]) }.one().unwrap().moves.len();
    assert_eq!(named(&["rate"]), 0, "l'altro non è fra quelli della guida");
    assert_eq!(named(&["rate", "dmg"]), 0, "la guida mette prima quello che ha");
    assert_eq!(named(&["dmg", "rate"]), 1);
}

/// Zani, dal vivo l'1/1/2027: si proponeva un'altra specie, e pezzi di set misti, perché avevano statistiche migliori.
#[test]
fn without_the_species_of_the_guide_that_place_stays_and_it_is_told() {
    let swap = Case { leads: vec!["nessuno".into()], ..case(vec![full(dmg())]) }.one().unwrap();
    assert!(swap.moves.is_empty() && swap.missing.unwrap().contains("manca «nessuno» di S"));
}

/// L'ordine della guida non si scambia con le statistiche: la seconda specie solo se della prima non c'è niente di pronto.
#[test]
fn the_first_species_wins_even_when_it_is_worth_less() {
    let mut weak = Gear { id: "weak".into(), name: "weak".into(), ..full(dmg()) };
    weak.subs.iter_mut().find(|s| s.stat == "crit_dmg").unwrap().value = 12.6;
    let first = |leads: &[&str], free: Vec<Gear>| {
        let swap = Case { leads: leads.iter().map(|s| s.to_string()).collect(), ..case(free) }.one().unwrap();
        swap.moves.first().map(|m| m.gear.clone())
    };
    assert_eq!(first(&["weak", "dmg"], vec![weak.clone(), full(dmg())]).as_deref(), Some("weak"));
    assert_eq!(first(&["weak", "dmg"], vec![Gear { level: 0, ..weak.clone() }, full(dmg())]).as_deref(), Some("dmg"));
    assert_eq!(first(&["weak", "dmg"], vec![Gear { set: "altro".into(), ..weak }, full(dmg())]).as_deref(), Some("dmg"));
}

/// Mai pezzi provvisori: un set della guida, intero, o si dice quanti pezzi mancano.
#[test]
fn only_whole_sets_of_the_guide_are_proposed() {
    let naked = |free: Vec<Gear>, guide_sets: &[&str]| {
        let firm = Bound { firm: true, ..at_least("crit_rate", 50.05) };
        Case { worn: vec![], sets: vec![], bounds: vec![firm], guide_sets: guide_sets.iter().map(|s| s.to_string()).collect(), ..case(free) }.one()
    };
    let mut mixed: Vec<Gear> = worn().into_iter().map(full).collect();
    assert_eq!(naked(mixed.clone(), &["T", "S"]).unwrap().moves.len(), 5, "il primo set non si può fare, il secondo sì");
    mixed[4].set = "altro".into();
    assert!(naked(mixed, &["S"]).unwrap_err().contains("ha 4 pezzi finiti di nome diverso e ne servono 5"));
    let other = Case { guide_sets: vec!["T".into()], ..case(vec![full(dmg())]) };
    assert!(other.one().unwrap_err().contains("non è fra i set della sua guida"));
}

#[test]
fn a_main_stat_the_guide_does_not_want_is_not_proposed() {
    let want = |main: &str| Case { mains: [("cost4".to_string(), vec![main.to_string()])].into(), ..case(vec![full(dmg())]) }.one().unwrap().moves.len();
    assert_eq!((want("crit_dmg"), want("crit_rate")), (1, 0));
}

#[test]
fn a_piece_goes_to_the_first_of_the_list_only() {
    let out = case(vec![full(dmg())]).all(&["a", "b"], false);
    assert_eq!(out.iter().map(|(_, s)| s.as_ref().unwrap().moves.len()).collect::<Vec<_>>(), [1, 0]);
}

#[test]
fn who_is_naked_gets_the_set_of_the_guide_heaviest_first() {
    let firm = Bound { firm: true, ..at_least("crit_rate", 50.05) };
    let free = worn().into_iter().map(full).collect();
    let naked = Case { worn: vec![], sets: vec![], bounds: vec![firm], ..case(free) };
    // Il totale letto nudo: la base e il critico di partenza.
    let swap = naked.one().unwrap();
    assert_eq!(swap.moves.iter().map(|m| m.slot.as_str()).collect::<Vec<_>>(), ["cost4", "cost3", "cost3", "cost1", "cost1"]);
    assert!(swap.moves.iter().all(|m| m.replaces.is_none()));
}

#[test]
fn a_total_read_back_wrong_or_missing_is_told() {
    let stats = |v: &[(&str, f64)]| v.iter().map(|(s, v)| (s.to_string(), *v)).collect::<Stats>();
    let want = stats(&[("atk", 2225.4), ("crit_rate", 57.0), ("spectro", 30.0)]);
    let shows = ["atk".to_string(), "crit_rate".into()];
    let wrong = |got: &[(&str, f64)]| differences(&wuwa(), &want, &stats(got), &shows).len();
    assert_eq!(wrong(&[("atk", 2224.0), ("crit_rate", 57.0)]), 0);
    assert_eq!(wrong(&[("atk", 2094.0), ("crit_rate", 63.9)]), 2, "lo scambio non c'è stato");
    assert_eq!(wrong(&[("atk", 2224.0)]), 1, "non letto non vuol dire uguale");
}

/// Quasi lo stesso danno: si tiene chi ha più probabilità di critico, sia fra due pezzi nuovi sia contro il pezzo di adesso.
#[test]
fn for_almost_the_same_damage_the_higher_crit_rate_wins() {
    let more = |id: &str, rate: f64, dmg_: f64| {
        let mut g = Gear { id: id.into(), name: id.into(), ..full(dmg()) };
        g.subs.iter_mut().find(|s| s.stat == "crit_rate").unwrap().value = rate;
        g.subs.iter_mut().find(|s| s.stat == "crit_dmg").unwrap().value = dmg_;
        g
    };
    let pick = |within: Option<f64>| {
        let tie = within.map(|within| Tie { stat: "crit_rate".into(), within });
        let swap = Case { tie, ..case(vec![more("safe", 8.7, 12.6), more("rich", 7.5, 18.6)]) }.one().unwrap();
        swap.moves.first().map(|m| m.gear.clone())
    };
    assert_eq!(pick(None).as_deref(), Some("rich"));
    assert_eq!(pick(Some(2.0)).as_deref(), Some("safe"));
    assert_eq!(pick(Some(50.0)), None, "nemmeno lo scambio vale ciò che toglie");
}

/// Un sì vale per i pezzi mostrati: se c'è di meglio non si cambia scelta, e se uno manca non si fa niente.
#[test]
fn approved_pieces_are_used_exactly_or_not_at_all() {
    let other = Gear { id: "other".into(), name: "other".into(), ..full(dmg()) };
    let mut better = Gear { id: "better".into(), name: "better".into(), ..full(dmg()) };
    better.subs.iter_mut().find(|s| s.stat == "crit_dmg").unwrap().value = 21.0;
    let ask = |ids: &[&str]| Case { exact: [("r".to_string(), ids.iter().map(|s| s.to_string()).collect())].into(), ..case(vec![other.clone(), better.clone()]) }.one();
    assert_eq!(case(vec![other.clone(), better.clone()]).one().unwrap().moves[0].gear, "better");
    assert_eq!(ask(&["other"]).unwrap().moves.iter().map(|m| m.gear.as_str()).collect::<Vec<_>>(), ["other"]);
    assert!(ask(&["other", "gone"]).is_err());
}

/// Il pezzo finito nell'inventario fa già parte della combinazione di partenza: livellarne un altro deve battere quella.
fn lifts(case: Case) -> Vec<Lift> {
    case.one().unwrap();
    case.lifts.into_inner().unwrap()
}

fn fresh(g: Gear) -> Gear {
    Gear { level: 0, subs: vec![], ..g }
}

#[test]
fn a_piece_to_raise_is_judged_on_the_total() {
    let all = lifts(case(vec![fresh(dmg())]));
    let [one] = all.as_slice() else { panic!("{all:?}") };
    assert_eq!((one.gear.as_str(), one.replaces.as_str()), ("dmg", "r/rate"));
    assert!(one.chance > 0.0 && one.chance < 1.0 && one.gain >= 1.0 && !one.cost.is_empty(), "{one:?}");
    // Con un obiettivo che nessuna estrazione raggiunge non c'è niente da livellare.
    let firm = Bound { firm: true, ..at_least("crit_rate", 500.0) };
    assert!(Case { bounds: vec![firm], ..case(vec![fresh(dmg())]) }.one().is_err());
    assert!(lifts(Case { min_gain: 500.0, ..case(vec![fresh(dmg())]) }).is_empty());
}

/// A ogni secondaria si rifà il conto: le buone alzano la probabilità, le inutili la abbassano.
#[test]
fn each_revealed_stat_changes_the_chance() {
    let sub = |stat: &str, value: f64| ludus_gear::Sub { stat: stat.into(), value };
    let chance = |subs: Vec<ludus_gear::Sub>| lifts(case(vec![Gear { level: 10, subs, ..fresh(dmg()) }])).first().map_or(0.0, |l| l.chance);
    let start = chance(vec![]);
    let good = chance(vec![sub("crit_rate", 10.5), sub("crit_dmg", 21.0)]);
    let bad = chance(vec![sub("def", 40.0), sub("hp", 320.0), sub("def_pct", 8.1), sub("hp_pct", 6.4)]);
    assert!(good > start && start > bad, "{good} {start} {bad}");
}

/// Un guadagno di statistiche non vale una specie che la guida non vuole, né un set rotto.
#[test]
fn raising_never_breaks_the_set_or_the_species() {
    let leads = |names: &[&str]| lifts(Case { leads: names.iter().map(|s| s.to_string()).collect(), ..case(vec![fresh(dmg())]) }).len();
    assert_eq!((leads(&["rate"]), leads(&["rate", "dmg"]), leads(&["dmg", "rate"])), (0, 0, 1));
    assert!(lifts(case(vec![Gear { set: "altro".into(), ..fresh(dmg()) }])).is_empty());
}

/// Un pezzo imposto resta a chi l'ha: agli altri non si propone, e quando è già addosso non è un errore.
#[test]
fn an_imposed_piece_is_kept_for_its_role() {
    let imposed = |ids: &[&str]| BTreeMap::from([("r".to_owned(), ids.iter().map(|i| i.to_string()).collect())]);
    let other = Case { exact: BTreeMap::from([("z".to_owned(), BTreeSet::from(["dmg".to_owned()]))]), ..case(vec![full(dmg())]) };
    assert!(other.one().unwrap().moves.is_empty());
    let on = Case { exact: imposed(&["r/rate"]), ..case(vec![full(dmg())]) };
    assert!(on.one().unwrap().moves.is_empty());
    let both = Case { exact: imposed(&["r/rate", "dmg"]), ..case(vec![full(dmg())]) };
    assert!(both.one().is_err_and(|e| !e.contains("non c'è più")), "i due pezzi vogliono lo stesso posto");
}
