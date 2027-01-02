//! La ricerca veloce contro quella che prova tutto, su inventari finti a seme fisso.

use std::collections::BTreeMap;

use ludus_gear::goal::{Bases, SetBase, SetStep, Stats};
use ludus_gear::search::{search, Ask, Found, STEPS};
use ludus_gear::total::{together, Bound, Origin, Outfit, Rules, Shown, Tie};
use ludus_gear::{GameProfile, Gear, Sub};

use super::total::{bases, shown, wuwa};

struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

fn stats(list: &[(&str, f64)]) -> Stats {
    list.iter().map(|(s, v)| (s.to_string(), *v)).collect()
}

/// Lo stesso gioco, ma con un pezzo per posto e senza peso massimo.
fn one_each() -> GameProfile {
    let mut p = wuwa();
    p.weight_cap = None;
    p.slots = (0..5).map(|n| ludus_gear::profile::SlotDef { id: format!("slot{n}"), ..p.slots[0].clone() }).collect();
    p
}

fn world(profile: &GameProfile) -> Bases {
    let step = |pieces, bonus: &[(&str, f64)]| SetStep { pieces, bonus: stats(bonus) };
    let set = |steps| SetBase { steps, unknown: vec![] };
    let mut b = bases();
    b.sets = BTreeMap::from([
        ("A".into(), set(vec![step(2, &[("atk_pct", 12.0)]), step(4, &[("crit_rate", 9.0), ("energy", -6.0)])])),
        ("B".into(), set(vec![step(2, &[("crit_rate", 8.0)])])),
        ("C".into(), set(vec![step(5, &[("crit_dmg", 40.0)])])),
    ]);
    if profile.weight_cap.is_none() {
        b.mains = profile.slots.iter().map(|s| (s.id.clone(), stats(&[("crit_rate", 22.0), ("crit_dmg", 44.0), ("atk_pct", 33.0)]))).collect();
        b.fixed.clear();
    }
    b
}

fn gear(dice: &mut Dice, profile: &GameProfile, bases: &Bases, n: usize, slot: usize) -> Gear {
    let slot = profile.slots[slot].id.clone();
    let mains: Vec<&String> = bases.mains[&slot].keys().collect();
    let main = mains[dice.below(mains.len() as u64) as usize].clone();
    let draw = |s: &&str| (dice.below(2) == 0).then(|| Sub { stat: s.to_string(), value: (1 + dice.below(5)) as f64 * 2.1 });
    let subs: Vec<Sub> = ["crit_rate", "crit_dmg", "atk", "atk_pct", "energy"].iter().filter_map(draw).collect();
    let set = ["A", "B", "C"][dice.below(3) as usize];
    Gear { set: set.into(), slot, main, subs, name: format!("{set}{}", dice.below(4)), ..super::echo(&format!("g{n}"), 25, &[]) }
}

fn damage(t: &Stats) -> f64 {
    t["atk"] * (1.0 + t["crit_rate"].min(100.0) * (t["crit_dmg"] - 100.0) / 1e4)
}

const LEAD: fn(&Gear) -> bool = |g| g.main != "crit_dmg";

struct Case<'a> {
    profile: &'a GameProfile,
    bases: &'a Bases,
    worn: Vec<&'a Gear>,
    free: Vec<&'a Gear>,
    rules: Rules<'a>,
}

impl Case<'_> {
    fn fast(&self, steps: u64) -> Found {
        let ask = Ask {
            profile: self.profile,
            bases: self.bases,
            shown: &shown(),
            worn: &self.worn,
            free: &self.free,
            rules: &self.rules,
            stats: &["atk", "crit_rate", "crit_dmg"].map(String::from),
            worth: &damage,
            steps,
        };
        search(&ask).unwrap()
    }

    fn slow(&self) -> Vec<Outfit> {
        together(self.profile, self.bases, &shown(), &self.worn, &self.free, &self.rules, &damage).unwrap()
    }
}

/// Di quelle che provano tutto, solo chi fa meglio di chi cambia meno pezzi: le altre non si scelgono mai.
fn useful(all: Vec<Outfit>) -> Vec<Outfit> {
    let mut top = f64::NEG_INFINITY;
    all.into_iter().filter(|o| o.worth > top + 1e-9 && { top = o.worth; true }).collect()
}

#[test]
fn it_finds_what_trying_everything_finds() {
    let (mut dice, mut full, mut none) = (Dice(7), 0, 0);
    for case in 0..200 {
        let profile = if case % 2 == 0 { wuwa() } else { one_each() };
        let bases = world(&profile);
        let kinds = profile.slots.len() as u64;
        let pick = |dice: &mut Dice, n: usize| if kinds == 5 { n % 5 } else { [0, 1, 1, 2, 2].get(n).copied().unwrap_or_else(|| dice.below(kinds) as usize) };
        let all: Vec<Gear> = (0..14).map(|n| { let slot = pick(&mut dice, n); gear(&mut dice, &profile, &bases, n, slot) }).collect();
        let bound = |stat: &str, min, max, firm| Bound { stat: stat.into(), min, max, origin: Origin::User, source: "prova".into(), firm };
        let bounds = match case % 5 {
            0 => vec![],
            1 => vec![bound("crit_rate", Some(70.0), None, true)],
            2 => vec![bound("energy", Some(112.0), None, false), bound("crit_rate", None, Some(85.0), true)],
            3 => vec![bound("energy", None, Some(108.0), true)],
            _ => vec![bound("crit_rate", Some(100.0), None, true), bound("crit_dmg", Some(230.0), None, true)],
        };
        let sets: Vec<(String, usize)> = [vec![], vec![("A".to_owned(), 2)], vec![("A".to_owned(), 2), ("B".to_owned(), 2)], vec![("C".to_owned(), 4)]][case % 4].clone();
        let (worn, free) = (all[..5].iter().collect(), all[5..].iter().collect());
        let rules = Rules { sets: &sets, bounds: &bounds, lead: (case % 3 == 0).then_some(&LEAD), same_slots: case % 7 == 0, tie: None };
        let case_ = Case { profile: &profile, bases: &bases, worn, free, rules };
        let (fast, slow) = (case_.fast(STEPS), useful(case_.slow()));
        assert!(fast.finished);
        let brief = |all: &[Outfit]| all.iter().map(|o| (o.swaps, (o.worth * 1e3).round())).collect::<Vec<_>>();
        assert_eq!(brief(&fast.best), brief(&slow), "caso {case}");
        for o in &fast.best {
            assert!((damage(&o.total) - o.worth).abs() < 1e-6, "caso {case}: il totale non è quello giudicato");
        }
        *(if slow.is_empty() { &mut none } else { &mut full }) += 1;
    }
    assert!(full > 50 && none > 20, "{full} trovate, {none} no: le prove non coprono i due esiti");
}

/// Chi preferisce una statistica a parità di valore sceglie allo stesso modo.
#[test]
fn a_near_tie_goes_to_the_preferred_stat() {
    let (mut dice, tie) = (Dice(3), Tie { stat: "crit_rate".into(), within: 3.0 });
    for case in 0..40 {
        let profile = one_each();
        let bases = world(&profile);
        let all: Vec<Gear> = (0..15).map(|n| gear(&mut dice, &profile, &bases, n, n % 5)).collect();
        let rules = Rules { sets: &[], bounds: &[], lead: None, same_slots: false, tie: Some(&tie) };
        let case_ = Case { profile: &profile, bases: &bases, worn: all[..5].iter().collect(), free: all[5..].iter().collect(), rules };
        let (fast, slow) = (case_.fast(STEPS).best, case_.slow());
        let last = |all: &[Outfit]| {
            let top = all.iter().map(|o| o.worth).fold(0.0, f64::max);
            let near = all.iter().filter(|o| o.worth >= top / 1.03).max_by(|a, b| a.total["crit_rate"].total_cmp(&b.total["crit_rate"])).unwrap();
            (near.total["crit_rate"] * 1e3).round()
        };
        assert_eq!(last(&fast), last(&slow), "caso {case}");
    }
}

/// Senza passi non si risponde «non esiste».
#[test]
fn running_out_of_steps_is_not_a_no() {
    let profile = one_each();
    let bases = world(&profile);
    let mut dice = Dice(11);
    let all: Vec<Gear> = (0..15).map(|n| gear(&mut dice, &profile, &bases, n, n % 5)).collect();
    let rules = Rules { sets: &[], bounds: &[], lead: None, same_slots: false, tie: None };
    let case = Case { profile: &profile, bases: &bases, worn: all[..5].iter().collect(), free: all[5..].iter().collect(), rules };
    assert_eq!(case.fast(2), Found { best: vec![], finished: false });
}

#[test]
fn the_shown_total_is_only_the_start() {
    // Un totale a cui manca una statistica chiesta è un errore, non uno zero.
    let profile = one_each();
    let bases = world(&profile);
    let half = Shown { total: stats(&[("atk", 1.0)]), base: stats(&[("atk", 1.0)]) };
    let rules = Rules { sets: &[], bounds: &[], lead: None, same_slots: false, tie: None };
    let ask = Ask { profile: &profile, bases: &bases, shown: &half, worn: &[], free: &[], rules: &rules, stats: &["crit_rate".into()], worth: &|_| 0.0, steps: 1 };
    assert!(search(&ask).unwrap_err().contains("nel totale manca Crit. Rate"));
}

fn plain(id: &str, slot: usize, set: &str, main: &str) -> Gear {
    Gear { name: format!("{set}{slot}"), set: set.into(), slot: one_each().slots[slot].id.clone(), main: main.into(), ..super::echo(id, 25, &[]) }
}

/// Di due pezzi uguali in tutto tranne la principale nessuno batte l'altro: quale serve dipende dagli altri pezzi.
#[test]
fn two_pieces_alike_but_for_the_main_both_stay() {
    let profile = one_each();
    let bases = world(&profile);
    let worn: Vec<Gear> = (0..5).map(|n| plain(&format!("w{n}"), n, "B", "atk_pct")).collect();
    let free = [plain("rate", 0, "B", "crit_rate"), plain("dmg", 0, "B", "crit_dmg")];
    for (stat, min, want) in [("crit_rate", shown().total["crit_rate"] + 20.0, "rate"), ("crit_dmg", shown().total["crit_dmg"] + 40.0, "dmg")] {
        let bounds = [Bound { stat: stat.into(), min: Some(min), max: None, origin: Origin::User, source: "prova".into(), firm: true }];
        let rules = Rules { sets: &[], bounds: &bounds, lead: None, same_slots: false, tie: None };
        let found = Case { profile: &profile, bases: &bases, worn: worn.iter().collect(), free: free.iter().collect(), rules }.fast(STEPS);
        assert!(found.best.iter().any(|o| o.gear.iter().any(|g| g == want)), "{stat}: {found:?}");
    }
}

/// Il bonus arriva solo col quinto pezzo, e ognuno dei cinque da solo peggiora: la ricerca non si ferma a metà strada.
#[test]
fn a_set_that_pays_only_when_whole_is_found() {
    let profile = one_each();
    let mut bases = world(&profile);
    bases.sets.insert("B".into(), SetBase { steps: vec![], unknown: vec![] });
    let sub = |v| vec![Sub { stat: "crit_dmg".into(), value: v }];
    let worn: Vec<Gear> = (0..5).map(|n| Gear { subs: sub(4.2), ..plain(&format!("w{n}"), n, "B", "atk_pct") }).collect();
    let free: Vec<Gear> = (0..5).map(|n| Gear { subs: sub(2.1), ..plain(&format!("c{n}"), n, "C", "atk_pct") }).collect();
    let rules = Rules { sets: &[], bounds: &[], lead: None, same_slots: false, tie: None };
    let found = Case { profile: &profile, bases: &bases, worn: worn.iter().collect(), free: free.iter().collect(), rules }.fast(STEPS);
    assert!(found.finished);
    assert_eq!(found.best.iter().map(|o| o.swaps).collect::<Vec<_>>(), [0, 5]);
}
