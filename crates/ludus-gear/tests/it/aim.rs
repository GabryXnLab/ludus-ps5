//! Il verdetto su una richiesta, sul caso vero di chi ha letto 73,7 % e 197,4 %. Senza pezzi restano 13 % e 150 %.

use std::collections::{BTreeMap, BTreeSet};

use ludus_gear::aim::{next, verdict, Answer, Blocks, Case, Conflict, Most, Next, Taste, Verdict};
use ludus_gear::forecast::DRAWS;
use ludus_gear::goal::{Bases, SetBase, SetStep, Stats};
use ludus_gear::limits::{Bill, Day, NO_LIMIT};
use ludus_gear::search::STEPS;
use ludus_gear::total::{Bound, Shown};
use ludus_gear::upgrade::Limits;
use ludus_gear::{GameProfile, Gear, Sub};

use super::total::{at_least, bases, dmg, shown, worn};

pub(crate) fn game() -> GameProfile {
    GameProfile::parse(include_str!("../../../../games/wuwa/profile.json")).unwrap()
}

fn stats(list: &[(&str, f64)]) -> Stats {
    list.iter().map(|(s, v)| (s.to_string(), *v)).collect()
}

pub(crate) fn at_most(stat: &str, max: f64) -> Bound {
    Bound { min: None, max: Some(max), ..at_least(stat, 0.0) }
}

pub(crate) fn blocked(stats: &[&str], blocks: Blocks) -> Conflict {
    Conflict { stats: stats.iter().map(|s| s.to_string()).collect(), blocks }
}

/// Un pezzo finito: le secondarie che mancano non contano per nessuna richiesta.
fn full(mut g: Gear) -> Gear {
    let more = super::BAD.iter().take(5 - g.subs.len()).map(|(s, v)| Sub { stat: s.to_string(), value: *v });
    g.subs.extend(more);
    g
}

/// Tutto ciò che serve a una domanda: le prove cambiano solo ciò di cui parlano.
#[derive(Clone)]
pub(crate) struct Desk {
    pub profile: GameProfile,
    pub bases: Bases,
    pub shown: Shown,
    pub computed: BTreeSet<String>,
    pub worn: Vec<Gear>,
    pub free: Vec<Gear>,
    pub keep: Vec<Bound>,
    pub wishes: Vec<Bound>,
    /// Una statistica da alzare nel resto.
    pub most: Option<String>,
    pub sets: Vec<Vec<(String, usize)>>,
    pub mains: BTreeMap<String, Vec<String>>,
    pub lead: Option<(String, Vec<String>)>,
    pub limits: Limits,
    pub today: Bill,
    pub steps: u64,
    pub draws: u32,
    pub farm: Option<f64>,
}

impl Desk {
    pub fn new() -> Self {
        let mut bases = bases();
        let mains = bases.mains.iter().map(|(slot, m)| (slot.clone(), m.keys().cloned().collect())).collect();
        // Le altre principali: il catalogo le ha, la guida non le vuole.
        for slot in &game().slots {
            let all = bases.mains.get_mut(&slot.id).unwrap();
            slot.mains.iter().for_each(|m| _ = all.entry(m.clone()).or_insert(20.0));
        }
        let (profile, limits) = (game(), Limits { min_chance: 0.05, ..wide(5) });
        Self { profile, bases, shown: shown(), computed: BTreeSet::new(), worn: worn(), free: vec![], keep: vec![], wishes: vec![], most: None, sets: vec![], mains, lead: None, limits, today: Bill::default(), steps: STEPS, draws: DRAWS, farm: None }
    }

    /// Cinque pezzi finiti senza un punto di critico, e cinque nuovi uguali da potenziare. Crit Rate di oggi: 13.
    pub fn poor() -> Self {
        let slots = ["cost4", "cost3", "cost3", "cost1", "cost1"];
        let main = |slot: &str| match slot { "cost4" => "crit_dmg", "cost3" => "spectro", _ => "atk_pct" }.to_owned();
        let piece = |id: String, slot: &str, level, subs| Gear { slot: slot.into(), main: main(slot), ..super::echo(&id, level, subs) };
        let old = slots.iter().enumerate().map(|(n, s)| piece(format!("old{n}"), s, 25, super::BAD)).collect();
        let new = slots.iter().enumerate().map(|(n, s)| piece(format!("new{n}"), s, 0, &[])).collect();
        let shown = Shown { total: stats(&[("atk", 1500.0), ("crit_rate", 13.0), ("crit_dmg", 194.0), ("energy", 100.0)]), ..shown() };
        Self { worn: old, free: new, shown, ..Self::new() }
    }

    fn with<T>(&self, asked: &[Bound], run: impl Fn(&Case) -> T) -> T {
        let (worn, free): (Vec<&Gear>, Vec<&Gear>) = (self.worn.iter().collect(), self.free.iter().collect());
        let stats: Vec<String> = self.most.iter().cloned().collect();
        let value = |t: &Stats| t[&stats[0]];
        let most = self.most.as_ref().map(|_| Most { stats: &stats, worth: &value, tie: None, min_gain: 0.0 });
        run(&Case {
            profile: &self.profile,
            bases: &self.bases,
            shown: &self.shown,
            computed: &self.computed,
            worn: &worn,
            free: &free,
            asked,
            keep: &self.keep,
            taste: Taste { wishes: &self.wishes, most },
            sets: &self.sets,
            mains: &self.mains,
            lead: self.lead.as_ref().map(|(slot, names)| (slot.as_str(), names.as_slice())),
            limits: &self.limits,
            today: &self.today,
            steps: self.steps,
            draws: self.draws,
            farm: self.farm,
        })
    }

    pub fn ask(&self, asked: &[Bound]) -> Answer {
        self.with(asked, verdict)
    }

    fn next(&self, asked: &[Bound], spent: &Bill, touched: &[&str]) -> Next {
        self.with(asked, |case| next(case, spent, &touched.iter().map(|s| s.to_string()).collect())).unwrap()
    }
}

/// Limiti larghi abbastanza per `pieces` pezzi interi.
pub(crate) fn wide(pieces: u64) -> Limits {
    let budget = game().rarities.iter().max_by_key(|r| r.id).unwrap().cost_from(0).into_iter().map(|(k, v)| (k, v * pieces)).collect();
    Limits { budget, max_pieces: pieces as usize, ..Default::default() }
}

/// Un pezzo nuovo: ha Crit Rate con probabilità 5/13, e coi tiri del profilo. In decimi.
fn one_echo() -> Vec<(i64, f64)> {
    let tiers = [(63, 70.0 / 3.0), (69, 70.0 / 3.0), (75, 70.0 / 3.0), (81, 8.0), (87, 8.0), (93, 8.0), (99, 3.0), (105, 3.0)];
    [(0, 8.0 / 13.0)].into_iter().chain(tiers.map(|(v, w)| (v, 5.0 / 13.0 * w / 100.0))).collect()
}

/// La probabilità che `pieces` pezzi nuovi diano insieme almeno `need` decimi, contando tutti i casi.
pub(crate) fn by_hand(pieces: usize, need: i64) -> f64 {
    let mut sums = BTreeMap::from([(0, 1.0)]);
    for _ in 0..pieces {
        let mut next = BTreeMap::new();
        sums.iter().for_each(|(s, p)| one_echo().iter().for_each(|(v, q)| *next.entry(s + v).or_default() += p * q));
        sums = next;
    }
    sums.range(need..).map(|(_, p)| p).sum()
}

#[test]
fn already_there() {
    let desk = Desk::new();
    assert_eq!(desk.ask(&[at_least("crit_rate", 70.0)]), Answer { verdict: Verdict::Already, unfinished: false, unsure: false, wishes: Some(vec![]) });
    assert!(desk.ask(&[at_least("crit_rate", 70.0), at_most("crit_dmg", 200.0)]).verdict == Verdict::Already);
    // «Raggiunto» non è «non peggiora»: chi è sotto non ce l'ha.
    assert_ne!(desk.ask(&[at_least("crit_rate", 74.0)]).verdict, Verdict::Already);
    assert_ne!(desk.ask(&[at_most("crit_rate", 73.0)]).verdict, Verdict::Already);
}

#[test]
fn a_value_on_the_edge_of_what_the_screen_shows_is_not_certain() {
    let mut desk = Desk::new();
    // 73,7 arrotondato può essere 73,65; tagliato è almeno 73,7.
    let edge = desk.ask(&[at_least("crit_rate", 73.7)]);
    assert_eq!((edge.verdict, edge.unsure), (Verdict::Already, true));
    desk.profile.truncated = true;
    assert!(!desk.ask(&[at_least("crit_rate", 73.7)]).unsure);
    let most = desk.ask(&[at_most("crit_rate", 73.7)]);
    assert_eq!((most.verdict, most.unsure), (Verdict::Already, true), "tagliato può essere 73,79");
    // Un totale calcolato e mai confrontato non è certo, nemmeno lontano dal confine.
    desk.computed = BTreeSet::from(["crit_rate".to_owned()]);
    assert!(desk.ask(&[at_least("crit_rate", 50.0)]).unsure);
}

#[test]
fn what_is_missing_is_said_and_never_called_impossible() {
    let mut desk = Desk::new();
    let missing = |a: Answer| match a.verdict { Verdict::Unknown { missing } => missing, v => panic!("{v:?}") };
    assert!(missing(desk.ask(&[at_least("healing", 150.0)])).contains("nel totale manca"));
    desk.shown.base.clear();
    assert!(missing(desk.ask(&[at_least("atk", 9000.0)])).contains("la base di ATK"));
    desk = Desk::new();
    desk.bases.mains.get_mut("cost4").unwrap().remove("crit_dmg");
    assert!(missing(desk.ask(&[at_least("crit_rate", 150.0)])).contains("assente dal catalogo"));
}

#[test]
fn with_the_pieces_it_has() {
    let mut desk = Desk { free: vec![full(dmg())], ..Desk::new() };
    // 197,4 − 0 + 44 + 15 = 256,4, e la probabilità scende a 73,7 − 29,5 + 7,5 = 51,7.
    let a = desk.ask(&[at_least("crit_dmg", 250.0)]);
    let Verdict::WithOwned { moves, total } = &a.verdict else { panic!("{a:?}") };
    assert_eq!(*moves, [(Some("rate".to_owned()), "dmg".to_owned())]);
    assert!((total["crit_dmg"] - 256.4).abs() < 1e-9 && !a.unsure && !a.unfinished && !a.may_spend());
    assert!(desk.ask(&[at_least("crit_dmg", 256.4)]).unsure, "256,4 può essere 256,35");
    // Un altro obbligatorio che oggi c'è non si perde; uno già fuori può restare dov'è.
    desk.keep = vec![at_least("crit_rate", 60.0)];
    assert!(!matches!(desk.ask(&[at_least("crit_dmg", 250.0)]).verdict, Verdict::WithOwned { .. }));
    desk.keep = vec![at_least("crit_rate", 50.0), at_least("energy", 130.0)];
    assert!(matches!(desk.ask(&[at_least("crit_dmg", 250.0)]).verdict, Verdict::WithOwned { .. }));
    // I pezzi di un altro e quelli a scarto non si prendono.
    for hidden in [Gear { equipped_by: Some("altro".into()), ..full(dmg()) }, Gear { discarded: Some(true), ..full(dmg()) }] {
        let desk = Desk { free: vec![hidden], ..Desk::new() };
        assert!(!matches!(desk.ask(&[at_least("crit_dmg", 250.0)]).verdict, Verdict::WithOwned { .. }));
    }
}

#[test]
fn the_fewest_swaps_and_the_right_lead() {
    let more = |id: &str, name: &str| Gear { id: id.into(), name: name.into(), ..full(dmg()) };
    let small = full(Gear { slot: "cost1".into(), main: "atk_pct".into(), ..super::echo("small", 25, &[("crit_dmg", 21.0)]) });
    let mut desk = Desk { free: vec![small, more("x", "Drago"), more("y", "Lupo")], ..Desk::new() };
    desk.lead = Some(("cost4".into(), vec!["Lupo".into()]));
    let Verdict::WithOwned { moves, .. } = desk.ask(&[at_least("crit_dmg", 250.0)]).verdict else { panic!() };
    assert_eq!(moves, [(Some("rate".to_owned()), "y".to_owned())]);
    // Di quel nome non c'è niente: il posto principale resta com'è.
    desk.lead = Some(("cost4".into(), vec!["Orso".into()]));
    assert!(!matches!(desk.ask(&[at_least("crit_dmg", 250.0)]).verdict, Verdict::WithOwned { .. }));
}

#[test]
fn impossible_says_the_most_one_can_have() {
    let desk = Desk::new();
    // Due pezzi da 4 e tre da 1 pesano 11: 13 + 2 × 22 + 5 × 10,5.
    let a = desk.ask(&[at_least("crit_rate", 150.0)]);
    let Verdict::Impossible { best, conflicts, .. } = &a.verdict else { panic!("{a:?}") };
    assert!((best["crit_rate"] - 109.5).abs() < 1e-9, "{best:?}");
    assert_eq!((conflicts, a.unsure, a.unfinished), (&vec![blocked(&["crit_rate"], Blocks::Pieces)], false, false));
    assert!(matches!(desk.ask(&[at_least("crit_rate", 109.5)]).verdict, Verdict::AlmostImpossible { .. }));
    let edge = desk.ask(&[at_least("crit_rate", 109.53)]);
    assert!(matches!(edge.verdict, Verdict::Impossible { .. }) && edge.unsure, "13 a schermo può essere 13,05");
    // Una ricerca senza passi non cambia niente: il limite non viene da lì.
    let short = Desk { steps: 1, ..Desk::new() }.ask(&[at_least("crit_rate", 150.0)]);
    assert_eq!(short, a);
    // Chi deve scendere: il personaggio da solo ha già 150 di danno critico.
    let Verdict::Impossible { best, .. } = desk.ask(&[at_most("crit_dmg", 140.0)]).verdict else { panic!() };
    assert!((best["crit_dmg"] - 150.0).abs() < 1e-9, "{best:?}");
}

#[test]
fn impossible_says_what_blocks() {
    let mut desk = Desk::new();
    let blocks = |desk: &Desk, asked: &[Bound]| match desk.ask(asked).verdict { Verdict::Impossible { conflicts, .. } => conflicts, v => panic!("{v:?}") };
    // Da sole arrivano a 109,5 e a 150 + 2 × 44 + 5 × 21 = 343: insieme si contendono i due posti da 4.
    let both = [at_least("crit_rate", 100.0), at_least("crit_dmg", 300.0), at_least("atk", 1000.0)];
    assert_eq!(blocks(&desk, &both), [blocked(&["crit_rate", "crit_dmg"], Blocks::Together)]);
    // Chi deve stare sopra 50 non può scendere sotto 45, e non è colpa dei pezzi.
    let other = Desk { keep: vec![Bound { firm: true, ..at_least("crit_rate", 50.0) }], ..desk.clone() };
    assert_eq!(blocks(&other, &[at_most("crit_rate", 45.0)]), [blocked(&["crit_rate"], Blocks::Together)]);
    desk.bases.sets.insert("T".into(), SetBase { steps: vec![SetStep { pieces: 2, bonus: stats(&[("crit_rate", 10.0)]) }], unknown: vec![] });
    desk.sets = vec![vec![("S".into(), 5)]];
    assert_eq!(blocks(&desk, &[at_least("crit_rate", 115.0)]), [blocked(&["crit_rate"], Blocks::Sets)]);
    desk.sets = vec![vec![("S".into(), 3)]];
    assert!(!matches!(desk.ask(&[at_least("crit_rate", 115.0)]).verdict, Verdict::Impossible { .. }), "coi tre posti del set ne restano due");
}

/// Un gioco da tre posti dove ogni pezzo possibile si può scrivere.
pub(crate) fn tiny(growth: &str, cap: Option<u32>) -> Desk {
    let sub = |stat: &str, tiers: &str| format!(r#"{{"stat":"{stat}","weight":1,"tiers":{tiers}}}"#);
    let stat = |id: &str| format!(r#"{{"id":"{id}","names":["{id}"],"percent":true}}"#);
    let (max, steps) = if growth == "reveal" { (2, r#"[{"to":1,"cost":{"exp":1}},{"to":2,"cost":{"exp":1}}]"#) } else { (2, r#"[{"to":1,"cost":{"exp":1}},{"to":2,"cost":{"exp":1}},{"to":3,"cost":{"exp":1}}]"#) };
    let json = format!(
        r#"{{"id":"t","name":"t","stats":[{}],"slots":[{{"id":"p","mains":["a","b"],"weight":3}},{{"id":"q","mains":["b","c"],"weight":1}},{{"id":"r","mains":["a","c"],"weight":2}}],
        "pieces":3,"weight_cap":{},"growth":"{growth}","main_excludes_sub":true,"subs":[{}],
        "rarities":[{{"id":5,"initial_subs":0,"max_subs":{max},"steps":{steps}}}],
        "labels":{{"lock":false,"discard_is_label":false}},"stamina":{{"name":"e","per_day":1}}}}"#,
        ["a", "b", "c"].map(stat).join(","),
        cap.map_or("null".into(), |c| c.to_string()),
        [sub("a", "[[2,1],[3,1]]"), sub("b", "[[4,1]]"), sub("c", "[[1,1]]")].join(",")
    );
    let step = |pieces, bonus: &[(&str, f64)]| SetStep { pieces, bonus: stats(bonus) };
    let set = |steps| SetBase { steps, unknown: vec![] };
    let bases = Bases {
        rarity: 5,
        mains: BTreeMap::from([("p".into(), stats(&[("a", 10.0), ("b", 12.0)])), ("q".into(), stats(&[("b", 7.0), ("c", 5.0)])), ("r".into(), stats(&[("a", 6.0), ("c", 9.0)]))]),
        fixed: BTreeMap::from([("q".into(), stats(&[("a", 1.0)]))]),
        sets: BTreeMap::from([("X".into(), set(vec![step(2, &[("a", 5.0)]), step(3, &[("b", 8.0), ("a", -2.0)])])), ("Y".into(), set(vec![step(2, &[("b", 3.0)])])), ("Z".into(), set(vec![]))]),
        ..Default::default()
    };
    let shown = Shown { total: stats(&[("a", 20.0), ("b", 30.0), ("c", 0.0)]), base: Stats::new() };
    Desk { profile: GameProfile::parse(&json).unwrap(), bases, shown, worn: vec![], mains: BTreeMap::new(), limits: Limits::default(), draws: 1, ..Desk::new() }
}

/// Ogni totale (a, b, c) che esiste, provando tutto.
pub(crate) fn everything(desk: &Desk, sets: &[(String, usize)]) -> BTreeSet<(i64, i64, i64)> {
    let boosts = desk.profile.rarities[0].steps.len() - 2;
    let pieces = |slot: usize| {
        let slot = &desk.profile.slots[slot];
        let mut out = BTreeSet::new();
        for main in &slot.mains {
            let fixed = desk.bases.fixed.get(&slot.id);
            let value = |s: &str| fixed.and_then(|f| f.get(s)).unwrap_or(&0.0) + if s == main { desk.bases.mains[&slot.id][main] } else { 0.0 };
            // Le due secondarie sono le due che non sono la principale; ogni tiro può valere ognuno dei suoi valori.
            let rolls = |s: &str| match s { _ if s == main => vec![0], "a" => vec![2, 3], "b" => vec![4], _ => vec![1] };
            let two: Vec<&str> = ["a", "b", "c"].into_iter().filter(|s| s != main).collect();
            for lucky in 0..2usize.pow(boosts as u32) {
                let times = |s: &str| if s == main { 1 } else { 1 + (0..boosts).filter(|n| two[lucky >> n & 1] == s).count() };
                let sums = |s: &str| (0..times(s)).fold(vec![0i64], |all, _| all.iter().flat_map(|v| rolls(s).into_iter().map(move |r| v + r)).collect());
                for a in sums("a") {
                    for b in sums("b") {
                        sums("c").into_iter().for_each(|c| _ = out.insert((value("a") as i64 + a, value("b") as i64 + b, value("c") as i64 + c)));
                    }
                }
            }
        }
        out
    };
    let slots: Vec<_> = (0..3).map(pieces).collect();
    let weight = [3, 1, 2];
    let count = |worn: usize, set: usize| [worn / 9, worn / 3 % 3, worn % 3].iter().filter(|s| **s == set).count();
    let whole = |worn: &usize| sets.iter().all(|(s, n)| count(*worn, ["X", "Y", "Z"].iter().position(|x| x == s).unwrap()) >= *n);
    let bonuses: BTreeSet<(i64, i64)> = (0..27).filter(whole).map(|worn| {
        let x = count(worn, 0);
        (if x >= 3 { 3 } else if x == 2 { 5 } else { 0 }, if x >= 3 { 8 } else { 0 } + if count(worn, 1) >= 2 { 3 } else { 0 })
    }).collect();
    let mut out = BTreeSet::new();
    for pick in 0..27usize {
        let at = [pick / 9, pick / 3 % 3, pick % 3];
        let fits = match desk.profile.weight_cap { None => at == [0, 1, 2], Some(cap) => at.windows(2).all(|w| w[0] <= w[1]) && at.iter().map(|n| weight[*n]).sum::<u32>() <= cap };
        if !fits {
            continue;
        }
        let two: BTreeSet<_> = slots[at[0]].iter().flat_map(|p| slots[at[1]].iter().map(move |q| (p.0 + q.0, p.1 + q.1, p.2 + q.2))).collect();
        let three: BTreeSet<_> = two.iter().flat_map(|p| slots[at[2]].iter().map(move |r| (p.0 + r.0, p.1 + r.1, p.2 + r.2))).collect();
        for p in three {
            out.extend(bonuses.iter().map(|bonus| (20 + bonus.0 + p.0, 30 + bonus.1 + p.1, p.2)));
        }
    }
    out
}

/// Il segno di scarto mai letto ferma la spesa, e la colpa non è dei limiti.
#[test]
fn a_piece_whose_discard_mark_was_never_read_is_said() {
    let why = |desk: &Desk| match desk.ask(&[at_least("crit_rate", 40.0)]).verdict { Verdict::AlmostImpossible { why, .. } => why.unwrap(), v => panic!("{v:?}") };
    let mut desk = Desk::poor();
    desk.free.iter_mut().for_each(|g| g.discarded = None);
    assert!(why(&desk).contains("di 5 pezzi da potenziare non si è letto se sono a scarto"), "{}", why(&desk));
    desk.free.clear();
    assert!(why(&desk).contains("nessun pezzo libero"), "{}", why(&desk));
}

#[test]
fn the_theoretical_limit_is_what_trying_everything_finds() {
    let (mut yes, mut no) = (0, 0);
    for (growth, cap) in [("reveal", None), ("reveal", Some(6)), ("reveal_then_boost", None), ("reveal_then_boost", Some(7))] {
        for sets in [vec![], vec![("Y".to_owned(), 2)], vec![("X".to_owned(), 3)]] {
            let mut desk = tiny(growth, cap);
            let all = everything(&desk, &sets);
            desk.sets = vec![sets];
            let most = |pick: fn(&(i64, i64, i64)) -> i64| all.iter().map(pick).max().unwrap();
            let mut check = |asked: &[Bound], exists: bool| {
                let a = desk.ask(asked).verdict;
                assert_eq!(!matches!(a, Verdict::Impossible { .. }), exists, "{growth} {cap:?} {:?} {asked:?}: {a:?}", desk.sets);
                *(if exists { &mut yes } else { &mut no }) += 1;
                a
            };
            let Verdict::Impossible { best, .. } = check(&[at_least("a", 999.0), at_least("b", 999.0)], false) else { panic!() };
            assert_eq!((best["a"], best["b"]), (most(|v| v.0) as f64, most(|v| v.1) as f64));
            for a in (most(|v| v.0) - 14..=most(|v| v.0) + 1).step_by(3) {
                for b in most(|v| v.1) - 14..=most(|v| v.1) + 1 {
                    check(&[at_least("a", a as f64), at_least("b", b as f64)], all.iter().any(|v| v.0 >= a && v.1 >= b));
                }
            }
            let (top, mid) = ((most(|v| v.0), most(|v| v.1), most(|v| v.2)), |x: i64, by: i64| x - 7 + by);
            for n in 0..64 {
                let (a, b, c) = (mid(top.0, n % 4 * 2), mid(top.1, n / 4 % 4 * 2), mid(top.2, n / 16 * 2));
                check(&[at_least("a", a as f64), at_least("b", b as f64), at_least("c", c as f64)], all.iter().any(|v| v.0 >= a && v.1 >= b && v.2 >= c));
            }
        }
    }
    assert!(yes > 200 && no > 200, "{yes} {no}");
}

#[test]
fn a_maximum_is_impossible_only_when_it_is() {
    // Con un massimo il limite può solo ammettere di più: mai «impossibile» per qualcosa che esiste.
    for cap in [None, Some(6)] {
        let desk = tiny("reveal_then_boost", cap);
        let all = everything(&desk, &[]);
        let mut wrong = 0;
        for a in 24..52 {
            for b in (30..80).step_by(4) {
                let exists = all.iter().any(|v| v.0 <= a && v.1 >= b);
                let said = !matches!(desk.ask(&[at_most("a", a as f64), at_least("b", b as f64)]).verdict, Verdict::Impossible { .. });
                assert!(said || !exists, "a ≤ {a}, b ≥ {b}");
                wrong += i32::from(said != exists);
            }
        }
        assert!(wrong < 40, "troppo largo: {wrong}");
    }
}

#[test]
fn a_main_the_guide_does_not_want_can_be_what_blocks() {
    let mut desk = tiny("reveal", None);
    // Con «a» in «p» il totale di «a» è almeno 20 + 10 + 1, e oggi sta sotto 28: con «b» resterebbe a 21.
    desk.mains = BTreeMap::from([("p".into(), vec!["a".into()])]);
    desk.keep = vec![at_most("a", 28.0)];
    let asked = [at_least("c", 1.0)];
    let a = desk.ask(&asked);
    assert!(matches!(&a.verdict, Verdict::Impossible { conflicts, .. } if *conflicts == [blocked(&["a"], Blocks::Mains)]), "{a:?}");
}

#[test]
fn twenty_eight_percent_is_by_upgrading() {
    let desk = Desk::poor();
    let a = desk.ask(&[at_least("crit_rate", 33.0)]);
    let Verdict::ByUpgrading(f) = &a.verdict else { panic!("{a:?}") };
    let whole = f.whole.unwrap();
    // 0,2812 è il numero di riferimento, calcolato a parte.
    assert!((by_hand(5, 200) - 0.2812).abs() < 1e-4);
    assert!((whole.chance - by_hand(5, 200)).abs() < 1e-6 && whole.margin < 1e-9 && !whole.simulated, "{whole:?}");
    // Chi si ferma quando è quasi perduta riesce un po' meno.
    assert!(f.chance > 0.2 && f.chance <= whole.chance + f.margin && a.may_spend(), "{f:?}");
    assert_eq!(f.pieces.len(), 5);
    assert!(f.sources.iter().all(|s| s.contains("Kuro")) && !f.sources.is_empty());
}

#[test]
fn a_gap_no_single_piece_can_fill_does_not_stop_the_rule() {
    // 25 punti: un pezzo solo ne dà al più 10,5, quindi nessuno da solo alza la probabilità da zero.
    let desk = Desk::poor();
    let asked = [at_least("crit_rate", 38.0)];
    let Next::Raise { to: 5, chance, .. } = desk.next(&asked, &Bill::default(), &[]) else { panic!("si è fermata") };
    assert!((chance - by_hand(5, 250)).abs() < 0.05, "{chance} invece di {}", by_hand(5, 250));
    // Poi sì: dopo un primo pezzo senza critico la speranza scende sotto la soglia, e chi la segue riesce meno di chi non si ferma.
    let Verdict::AlmostImpossible { forecast: f, .. } = desk.ask(&asked).verdict else { panic!() };
    assert!(f.mean.cost["echo_exp"] > 0 && f.chance > 0.0 && f.chance < f.whole.unwrap().chance, "{f:?}");
}

#[test]
fn under_the_threshold_is_almost_impossible() {
    let mut desk = Desk::poor();
    let asked = [at_least("crit_rate", 43.0)];
    let a = desk.ask(&asked);
    let Verdict::AlmostImpossible { forecast, why: None } = &a.verdict else { panic!("{a:?}") };
    assert!((forecast.whole.unwrap().chance - by_hand(5, 300)).abs() < 1e-6 && by_hand(5, 300) < 0.05);
    assert!(!a.may_spend());
    // La soglia è un parametro.
    desk.limits.min_chance = 0.002;
    assert!(matches!(desk.ask(&asked).verdict, Verdict::ByUpgrading(_)));
}

#[test]
fn a_chance_by_farming_only_wins_when_it_helps() {
    let ask = |need: f64, farm: f64| Desk { farm: Some(farm), ..Desk::poor() }.ask(&[at_least("crit_rate", 13.0 + need)]).verdict;
    assert!(matches!(ask(30.0, 0.01), Verdict::AlmostImpossible { .. }), "nemmeno cercando");
    assert!(matches!(ask(30.0, 0.3), Verdict::ByFarming { chance, .. } if chance == 0.3));
    assert!(matches!(ask(20.0, 0.1), Verdict::ByUpgrading(_)), "cercare non la alza");
    assert!(matches!(ask(20.0, 0.6), Verdict::ByFarming { ref without, .. } if without.chance > 0.2));
    assert!(matches!(ask(6.3, 0.99), Verdict::ByUpgrading(ref f) if f.chance >= 0.5), "con più della metà si potenzia");
}

#[test]
fn a_doubt_blocks_the_spending() {
    let asked = [at_least("crit_rate", 33.0)];
    let fine = Desk::poor();
    assert!(fine.ask(&asked).may_spend());
    let short = Desk { steps: 3, ..Desk::poor() }.ask(&asked);
    assert!(short.unfinished && !short.may_spend());
    // I pezzi finiti sono pochi e si provano tutti; quelli da potenziare no, e una disposizione migliore può esistere.
    let far = [at_least("crit_rate", 58.0)];
    let (all, some) = (Desk::poor().ask(&far), Desk { steps: 20, ..Desk::poor() }.ask(&far));
    assert!(matches!((&all.verdict, &some.verdict), (Verdict::AlmostImpossible { .. }, Verdict::AlmostImpossible { .. })));
    assert_eq!((all.unfinished, some.unfinished), (false, true));
    let guessed = Desk { computed: BTreeSet::from(["crit_rate".into()]), ..Desk::poor() }.ask(&asked);
    assert!(matches!(guessed.verdict, Verdict::ByUpgrading(_)) && guessed.unsure && !guessed.may_spend());
    // 32,97 a schermo è 33,0: forse non c'è niente da spendere.
    let near = Desk::poor().ask(&[at_least("crit_rate", 13.04)]);
    assert!(matches!(near.verdict, Verdict::ByUpgrading(_)) && near.unsure);
    let mut dark = Desk::poor();
    dark.profile.rarities.iter_mut().for_each(|r| r.odds = None);
    assert!(dark.ask(&asked).unsure, "probabilità che nessuno ha misurato");
}

#[test]
fn it_never_spends_on_what_it_must_not() {
    let asked = [at_least("crit_rate", 33.0)];
    let hide = |change: fn(&mut Gear)| {
        let mut desk = Desk::poor();
        desk.free.iter_mut().for_each(change);
        desk.ask(&asked).verdict
    };
    for (n, v) in [hide(|g| g.equipped_by = Some("altro".into())), hide(|g| g.discarded = Some(true)), hide(|g| g.discarded = None), hide(|g| g.main = "heal".into())].iter().enumerate() {
        assert!(matches!(v, Verdict::AlmostImpossible { forecast, why: Some(_) } if forecast.pieces.is_empty() && forecast.mean.cost.is_empty()), "{n}: {v:?}");
    }
    let free = Desk { limits: Limits { min_chance: 0.05, max_pieces: 10, ..Default::default() }, ..Desk::poor() };
    assert!(matches!(free.ask(&asked).verdict, Verdict::AlmostImpossible { why: Some(w), .. } if w == NO_LIMIT));
}

#[test]
fn the_unlucky_piece_loses_its_turn() {
    // Serve una Crit Rate qualsiasi. «x» è a +10 con due secondarie sbagliate: 3/11 per 126.100 esperienza. «y» è nuovo: 5/13 per 142.600.
    let fresh = |id: &str, level, subs| Gear { main: "crit_dmg".into(), ..super::echo(id, level, subs) };
    let mut desk = Desk { free: vec![fresh("x", 0, &[]), fresh("y", 0, &[])], ..Desk::poor() };
    desk.limits.budget.retain(|k, _| k == "echo_exp");
    desk.limits.unlimited = ["tuner_5", "shell_credit"].map(String::from).into();
    let asked = [at_least("crit_rate", 19.3)];
    let Next::Raise { gear: first, to: 5, chance } = desk.next(&asked, &Bill::default(), &[]) else { panic!() };
    assert!((chance - (1.0 - (8.0f64 / 13.0).powi(2))).abs() < 0.07, "{chance}");
    let other = if first == "x" { "y" } else { "x" };
    let set = |desk: &mut Desk, level: u32, subs: &[(&str, f64)]| {
        let g = desk.free.iter_mut().find(|g| g.id == first).unwrap();
        g.level = level;
        g.subs = subs.iter().map(|(s, v)| Sub { stat: s.to_string(), value: *v }).collect();
    };
    let spent = Bill { cost: [("echo_exp".to_owned(), 16_500)].into(), levelings: 16_500.0 / 142_600.0 };
    let who = |desk: &Desk| match desk.next(&asked, &spent, &[&first]) { Next::Raise { gear, .. } => gear, n => panic!("{n:?}") };
    set(&mut desk, 10, &super::BAD[..2]);
    assert_eq!(who(&desk), other);
    set(&mut desk, 10, &[("crit_rate", 6.3), ("def", 40.0)]);
    assert_eq!(who(&desk), first, "gli manca solo di essere finito");
    set(&mut desk, 25, &[("crit_rate", 6.3), ("def", 40.0), ("hp", 320.0), ("skill", 6.4), ("heavy", 6.4)]);
    assert_eq!(desk.next(&asked, &spent, &[&first]), Next::Done);
}

/// Servono due pezzi nuovi: dai pezzi devono venire 15 punti, e coi 4 che ci sono uno solo arriva a 14,5. Per un posto ci sono due pezzi, per l'altro uno solo,
/// che da solo avvicina meno perché ne toglie uno con 2 punti. Insieme agli altri è però quello senza cui non si arriva.
#[test]
fn the_piece_nothing_can_replace_goes_first() {
    let mut desk = Desk::poor();
    desk.worn[1..3].iter_mut().for_each(|g| g.subs[0] = Sub { stat: "crit_rate".into(), value: 2.0 });
    desk.shown.total.insert("crit_rate".into(), 17.0);
    desk.free.truncate(2);
    let twin = Gear { id: "twin".into(), ..desk.free[0].clone() };
    desk.free.push(twin);
    let Next::Raise { gear, .. } = desk.next(&[at_least("crit_rate", 28.0)], &Bill::default(), &[]) else { panic!() };
    assert_eq!(gear, "new1");
}

#[test]
fn a_cheaper_piece_goes_first_when_the_chance_is_close() {
    // Uno a +20 con una sola secondaria da uscire: 1/9 per 63.500. Uno nuovo a 5/13 per 142.600 rende di più per esperienza;
    // ma se al primo ne mancano due, già pagate e solo da scoprire, sono 2/10 senza esperienza.
    let piece = |id: &str, level, subs| Gear { main: "crit_dmg".into(), ..super::echo(id, level, subs) };
    let mut desk = Desk { free: vec![piece("old", 20, &super::BAD[..4]), piece("new", 0, &[])], ..Desk::poor() };
    desk.limits.budget.retain(|k, _| k == "echo_exp");
    desk.limits.unlimited = ["tuner_5", "shell_credit"].map(String::from).into();
    let asked = [at_least("crit_rate", 19.3)];
    let who = |desk: &Desk| match desk.next(&asked, &Bill::default(), &[]) { Next::Raise { gear, .. } => gear, n => panic!("{n:?}") };
    assert_eq!(who(&desk), "new");
    desk.free[0] = piece("old", 25, &super::BAD[..3]);
    desk.limits.budget.insert("tuner_5".into(), 1_000);
    assert_eq!(who(&desk), "old");
}

#[test]
fn the_rule_stays_within_every_limit() {
    let asked = [at_least("crit_rate", 19.3)];
    let mut desk = Desk::poor();
    desk.limits = Limits { min_chance: 0.0, ..wide(2) };
    let spent = |desk: &Desk| match desk.ask(&asked).verdict { Verdict::ByUpgrading(f) | Verdict::AlmostImpossible { forecast: f, .. } => f, v => panic!("{v:?}") };
    let f = spent(&desk);
    assert_eq!(f.pieces.len(), 2);
    assert!(f.unlucky.cost.iter().all(|(k, v)| *v <= desk.limits.budget[k]) && f.unlucky.levelings <= 2.0 + 1e-9, "{f:?}");
    assert!((f.chance - (1.0 - (8.0f64 / 13.0).powi(2))).abs() < f.margin + 0.01, "{f:?}");
    let gone = Bill { cost: desk.limits.budget.clone(), levelings: 2.0 };
    assert_eq!(desk.next(&asked, &gone, &[]), Next::Stop { chance: 0.0 });
    // Ciò che si è speso oggi conta nel limite del giorno.
    desk.limits = Limits { min_chance: 0.0, day: Some(Day { levelings: Some(3.0), ..Default::default() }), ..wide(5) };
    desk.today = Bill { levelings: 2.0, ..Default::default() };
    assert_eq!(spent(&desk).pieces.len(), 1);
    desk.limits = Limits { min_chance: 0.0, max_pieces: 1, ..wide(5) };
    desk.today = Bill::default();
    assert_eq!(spent(&desk).pieces.len(), 1);
    assert_eq!(desk.next(&asked, &Bill::default(), &["altro"]), Next::Stop { chance: 0.0 }, "il pezzo che si poteva toccare è già stato scelto");
    // Una risorsa di cui non si è detto niente non si spende.
    desk.limits = wide(5);
    desk.limits.budget.remove("tuner_5");
    assert!(spent(&desk).pieces.is_empty());
}

#[test]
fn a_piece_only_enters_where_the_set_stays_whole() {
    let mut desk = Desk::poor();
    desk.bases.sets.insert("T".into(), SetBase::default());
    desk.sets = vec![vec![("S".into(), 5)]];
    desk.free.iter_mut().skip(1).for_each(|g| g.set = "T".into());
    let Verdict::ByUpgrading(f) = desk.ask(&[at_least("crit_rate", 19.3)]).verdict else { panic!() };
    assert_eq!(f.pieces, ["new0"]);
    assert!((f.whole.unwrap().chance - 5.0 / 13.0).abs() < 1e-9);
    // Due nuovi con lo stesso nome contano uno: al più uno dei due posti.
    let mut twins = Desk::poor();
    twins.sets = vec![vec![("S".into(), 5)]];
    twins.free.iter_mut().for_each(|g| if g.slot == "cost1" { g.name = "gemello".into() });
    let need = [at_least("crit_rate", 13.0 + 4.0 * 10.5 + 0.1)];
    assert!(matches!(twins.ask(&need).verdict, Verdict::AlmostImpossible { forecast, .. } if forecast.chance == 0.0));
}

#[test]
fn two_equal_posts_take_the_two_names_that_serve() {
    // Tre pezzi da 1 a cui manca l'ultima secondaria: «a» e «c» portano la probabilità che serve, «b» il danno che c'è già.
    let piece = |id: &str, sub: (&str, f64)| Gear { slot: "cost1".into(), main: "atk_pct".into(), ..super::echo(id, 20, &[&[sub], &super::BAD[..3]].concat()) };
    let mut desk = Desk { free: vec![piece("a", ("crit_rate", 10.5)), piece("b", ("crit_dmg", 21.0)), piece("c", ("crit_rate", 9.9))], ..Desk::poor() };
    desk.sets = vec![vec![("S".into(), 5)]];
    let a = desk.ask(&[at_least("crit_rate", 13.0 + 20.4), at_least("crit_dmg", 190.0)]);
    let Verdict::ByUpgrading(f) = &a.verdict else { panic!("{a:?}") };
    assert_eq!((f.chance, f.pieces.iter().map(String::as_str).collect::<BTreeSet<_>>()), (1.0, BTreeSet::from(["a", "c"])));
    assert_eq!(f.mean.cost["echo_exp"], 2 * 63_500);
    // Nemmeno quando i posti da 1 restano due, perché l'elemento chiede tutti e due quelli da 3: 2 × 30, e 10 del set.
    desk.shown.total.insert("spectro".into(), 70.0);
    let a = desk.ask(&[at_least("crit_rate", 13.0 + 20.4), at_least("crit_dmg", 190.0), at_least("spectro", 70.0)]);
    assert!(matches!(&a.verdict, Verdict::ByUpgrading(f) if f.chance == 1.0), "{a:?}");
}

/// Un inventario finto grande come uno vero: metà finiti, metà nuovi, qualcuno a metà strada.
pub(crate) fn crowd(profile: GameProfile, pieces: usize) -> Desk {
    let mut seed = 9u64;
    let mut below = move |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % n
    };
    let rarity = profile.rarities.iter().max_by_key(|r| r.id).unwrap().clone();
    let value = |m: &str| match m { "crit_rate" => 32.4, "crit_dmg" => 64.8, "hp" => 705.0, "atk" => 352.0, "spd" => 25.0, _ => 43.2 };
    let mains: BTreeMap<String, Stats> = profile.slots.iter().map(|s| (s.id.clone(), s.mains.iter().map(|m| (m.clone(), value(m))).collect())).collect();
    let step = |pieces, stat: &str, v| SetStep { pieces, bonus: stats(&[(stat, v)]) };
    let sets = (0..10).map(|n| (format!("s{n}"), SetBase { steps: vec![step(2, ["crit_rate", "atk_pct", "crit_dmg"][n % 3], 8.0), step(4, "crit_rate", 4.0)], unknown: vec![] })).collect();
    let mut gear = Vec::new();
    for n in 0..pieces {
        let slot = if n < profile.pieces { [0, 1, 1, 2, 2, 5][n] } else { below(profile.slots.len()) };
        let slot = &profile.slots[if profile.weight_cap.is_some() { slot } else if n < profile.pieces { n } else { slot }];
        let main = slot.mains[below(slot.mains.len())].clone();
        let risen = if n < profile.pieces { 5 } else { [5, 5, 0, 0, 0, 2][below(6)] };
        let born = rarity.initial_subs;
        let mut subs: Vec<Sub> = Vec::new();
        for _ in 0..born + risen {
            let old = (subs.len() >= rarity.max_subs).then(|| below(subs.len()));
            let free: Vec<_> = profile.subs.iter().filter(|d| !(profile.main_excludes_sub && d.stat == main) && subs.iter().all(|s| s.stat != d.stat)).collect();
            let stat = old.map_or_else(|| free[below(free.len())].stat.clone(), |n| subs[n].stat.clone());
            let tiers = rarity.tiers.get(&stat).unwrap_or(&profile.sub(&stat).unwrap().tiers);
            let v = tiers[below(tiers.len())].0;
            match old { Some(n) => subs[n].value += v, None => subs.push(Sub { stat, value: v }) }
        }
        let level = rarity.steps[..risen].last().map_or(0, |s| s.to);
        let set = if n < profile.pieces { 0 } else { below(10) };
        let name = format!("{set}-{}-{}", slot.id, below(4));
        gear.push(Gear { rarity: rarity.id, slot: slot.id.clone(), main, subs, set: format!("s{set}"), name, ..super::echo(&format!("g{n}"), level, &[]) });
    }
    let free = gear.split_off(profile.pieces);
    let limits = Limits::usual(&profile);
    let base = stats(&[("atk", 1100.0), ("hp", 9000.0), ("def", 800.0)]);
    let bases = Bases { rarity: rarity.id, scaled: ["atk", "hp", "def"].map(|s| (s.to_string(), format!("{s}_pct"))).into(), mains, sets, ..Default::default() };
    let shown = Shown { total: stats(&[("atk", 2300.0), ("crit_rate", 45.0), ("crit_dmg", 140.0), ("hp", 14_000.0), ("def", 1100.0)]), base };
    let sets = (0..4).map(|n| if profile.weight_cap.is_some() { vec![(format!("s{n}"), 5)] } else { vec![(format!("s{n}"), 4), (format!("s{}", n + 4), 2)] }).collect();
    Desk { profile, bases, shown, worn: gear, free, sets, mains: BTreeMap::new(), limits, ..Desk::new() }
}

/// Per `docs/MISURE.md`: `cargo test --release -p ludus-gear --test it misura_verdetto -- --ignored --nocapture`.
fn measure(profile: GameProfile, pieces: usize) {
    // Tempo di processore di questo filo, in millisecondi.
    let busy = || {
        let stat = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap(); // ermetico: solo nella misura ignorata
        stat.split(' ').next().unwrap().parse::<f64>().unwrap() / 1e6
    };
    // Memoria in KB: quella di adesso, o la più alta da quando la si è azzerata.
    let memory = |what: &str| {
        let status = std::fs::read_to_string("/proc/self/status").unwrap(); // ermetico: solo nella misura ignorata
        status.lines().find(|l| l.starts_with(what)).unwrap().split_whitespace().nth(1).unwrap().parse::<i64>().unwrap()
    };
    let desk = crowd(profile, pieces);
    for rate in [70.0, 90.0, 110.0, 130.0] {
        let asked = [at_least("crit_rate", rate), at_least("crit_dmg", 200.0), at_least("atk", 2600.0), at_least("hp", 15_000.0), at_least("def", 1200.0)];
        for n in 1..=5 {
            std::fs::write("/proc/self/clear_refs", "5").unwrap(); // ermetico: solo nella misura ignorata
            let (start, before) = (busy(), memory("VmRSS"));
            Desk { draws: 1, ..desk.clone() }.ask(&asked[..n]);
            let quick = busy() - start;
            let a = desk.ask(&asked[..n]);
            let text = match &a.verdict { Verdict::ByUpgrading(f) | Verdict::AlmostImpossible { forecast: f, .. } => format!("P {:.3} ± {:.3}, {:?}", f.chance, f.margin, f.whole), _ => String::new() };
            let kind = format!("{:?}", a.verdict).split([' ', '(']).next().unwrap().to_owned();
            println!("{} ≥ {rate}, {n} totali: {quick:.0} ms, con la simulazione {:.0} ms, {} KB; {kind} {text} finita {} certa {}", desk.profile.id, busy() - start - quick, memory("VmHWM") - before, !a.unfinished, !a.unsure);
        }
    }
}

#[test]
#[ignore = "misura, non prova"]
fn misura_verdetto_wuwa() {
    measure(game(), 500);
}

#[test]
#[ignore = "misura, non prova"]
fn misura_verdetto_hsr() {
    measure(GameProfile::parse(include_str!("../../../../games/hsr/profile.json")).unwrap(), 2_550);
}

#[test]
#[ignore = "misura, non prova"]
fn misura_verdetto_zzz() {
    measure(GameProfile::parse(include_str!("../../../../games/zzz/profile.json")).unwrap(), 2_200);
}
