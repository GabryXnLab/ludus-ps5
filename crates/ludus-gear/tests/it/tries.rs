//! Tentativi finiti o no, sui tre profili veri con un personaggio finto che vuole Crit Rate.

use std::collections::{BTreeMap, BTreeSet};

use ludus_gear::counsel::counsel;
use ludus_gear::farm::{Domain, FarmData};
use ludus_gear::goal::{Base, Bases, Crit, SetBase, Stats};
use ludus_gear::improve::Others;
use ludus_gear::limits::Bill;
use ludus_gear::need::{Reason, Search, Unread};
use ludus_gear::report::{Data, Means};
use ludus_gear::swaps::{Aim, Metric, Seen};
use ludus_gear::total::{Bound, Origin, Shown};
use ludus_gear::tries::Tries;
use ludus_gear::upgrade::Limits;
use ludus_gear::{Catalog, Choices, GameProfile, Gear, Inventory, Role, RoleGuide, Sub};

const NOW: f64 = 13.0;

struct World {
    profile: GameProfile,
    catalog: Catalog,
    inventory: Inventory,
    seen: BTreeMap<String, Seen>,
    limits: Limits,
    unread: Option<Vec<Unread>>,
    layouts: BTreeMap<String, Vec<String>>,
    target: f64,
}

fn profiles() -> [GameProfile; 3] {
    [include_str!("../../../../games/wuwa/profile.json"), include_str!("../../../../games/hsr/profile.json"), include_str!("../../../../games/zzz/profile.json")].map(|p| GameProfile::parse(p).unwrap())
}

fn stats(list: &[(&str, f64)]) -> Stats {
    list.iter().map(|(s, v)| (s.to_string(), *v)).collect()
}

/// Il tiro più basso e il più alto di Crit Rate.
fn rolls(p: &GameProfile) -> (f64, f64) {
    let tiers = p.subs.iter().find(|s| s.stat == "crit_rate").unwrap().tiers.iter().map(|t| t.0);
    (tiers.clone().fold(f64::INFINITY, f64::min), tiers.fold(0.0, f64::max))
}

impl World {
    /// Tutti i posti pieni di pezzi finiti senza critico, `free` posti con un pezzo nuovo da provare.
    fn new(profile: GameProfile, free: usize) -> Self {
        let slots: Vec<String> = if profile.slots.len() == profile.pieces { profile.slots.iter().map(|s| s.id.clone()).collect() } else { ["cost4", "cost3", "cost3", "cost1", "cost1"].map(String::from).into() };
        let rarity = profile.rarities.iter().max_by_key(|r| r.id).unwrap().clone();
        let main = |slot: &str| profile.slots.iter().find(|s| s.id == slot).unwrap().mains.iter().find(|m| !m.starts_with("crit")).unwrap().clone();
        let piece = |id: String, slot: &String, level: u32| {
            let junk = profile.subs.iter().filter(|s| !s.stat.starts_with("crit") && s.stat != main(slot)).take(if level > 0 { rarity.max_subs } else { rarity.initial_subs });
            let subs = junk.map(|s| Sub { stat: s.stat.clone(), value: s.tiers[0].0 }).collect();
            Gear { name: id.clone(), id, set: "S".into(), slot: slot.clone(), rarity: rarity.id, level, main: main(slot), subs, locked: Some(false), discarded: Some(false), equipped_by: (level > 0).then(|| "a".into()), pile: None }
        };
        let worn: Vec<Gear> = slots.iter().enumerate().map(|(n, s)| piece(format!("old{n}"), s, rarity.max_level())).collect();
        // Un pezzo nuovo può ancora dare Crit Rate: dove nasce già pieno, una delle sue secondarie lo è.
        let fresh = slots.iter().take(free).enumerate().map(|(n, s)| {
            let mut g = piece(format!("new{n}"), s, 0);
            if let Some(first) = g.subs.first_mut() {
                *first = Sub { stat: "crit_rate".into(), value: rolls(&profile).0 };
            }
            g
        });
        let mains = profile.slots.iter().map(|s| (s.id.clone(), s.mains.iter().map(|m| (m.clone(), 20.0)).collect())).collect();
        let bases = Bases {
            rarity: rarity.id,
            level: 80,
            scaled: [("atk".into(), "atk_pct".into())].into(),
            crit: Some(Crit { rate: "crit_rate".into(), dmg: "crit_dmg".into() }),
            roles: [("a".to_owned(), Base { base: stats(&[("atk", 1000.0), ("crit_rate", NOW), ("crit_dmg", 50.0)]), ..Default::default() })].into(),
            sets: [("S".into(), SetBase::default())].into(),
            mains,
            ..Default::default()
        };
        let guide = RoleGuide {
            role: "a".into(), source: "test".into(), sets: vec!["S".into()], pieces: [("S".to_owned(), profile.pieces)].into(),
            mains: profile.slots.iter().map(|s| (s.id.clone(), vec![main(&s.id)])).collect(),
            weights: stats(&[("crit_rate", 1.0), ("atk_pct", 0.7)]), ..Default::default()
        };
        let domain = Domain { id: "d".into(), name: "D".into(), energy: 40, sets: vec!["S".into()], slots: profile.slots.iter().map(|s| s.id.clone()).collect(), weak: BTreeMap::new() };
        let shown = Shown { total: stats(&[("atk", 2000.0), ("crit_rate", NOW), ("crit_dmg", 50.0)]), base: stats(&[("atk", 1000.0)]) };
        let role = Role { id: "a".into(), name: "A".into(), tracks: [("level".to_owned(), 80)].into(), weapon: None, filled: None };
        Self {
            target: NOW + rolls(&profile).0,
            layouts: [("a".to_owned(), slots.clone())].into(),
            limits: Limits { min_chance: 0.05, ..Limits::usual(&profile) },
            seen: [("a".to_owned(), Seen { read: 1, shown, computed: BTreeSet::new(), worn: worn.clone() })].into(),
            inventory: Inventory { roles: vec![role], gear: worn.iter().cloned().chain(fresh).collect(), resources: rarity.cost_from(0).into_keys().map(|k| (k, 10_000_000)).collect(), ..Default::default() },
            catalog: Catalog { guides: vec![guide], bases: Some(bases), farm: FarmData { domains: vec![domain], traits: BTreeMap::new() }, ..Default::default() },
            unread: Some(vec![]),
            profile,
        }
    }

    fn with<T>(&self, run: impl Fn(&Search, &Data, &Means) -> T) -> T {
        let bound = Bound { stat: "crit_rate".into(), min: Some(self.target), max: None, origin: Origin::User, source: "io".into(), firm: true };
        let metric = Metric { scale: "atk".into(), crit_from: None, bonus: Stats::new(), battle: 0.0 };
        let start = [("a".to_owned(), Aim { bounds: vec![bound], wishes: vec![], sets: vec![("S".into(), self.profile.pieces)], metric, tie: None })].into();
        let (choices, places) = (Choices::default(), BTreeMap::new());
        let data = Data { profile: &self.profile, catalog: &self.catalog, inventory: &self.inventory, thresholds: &[], start: &start, choices: &choices, seen: &self.seen, drops: None, first: &[], min_gain: 1.0, draws: 400 };
        let search = Search { profile: &self.profile, catalog: &self.catalog, inventory: &self.inventory, unread: self.unread.as_deref(), layouts: &self.layouts, places: &places, fights: true, drops: None };
        run(&search, &data, &Means { limits: &self.limits, today: &Bill::default(), others: &Others::default() })
    }

    fn tries(&self) -> Option<Tries> {
        self.with(|search, data, means| search.tries(data, "a", means))
    }

    /// I consigli che nascono dai tentativi.
    fn tips(&self) -> usize {
        let rows = match self.tries() { Some(Tries::Nothing { rows, .. }) => rows, _ => vec![] };
        self.with(|search, _, _| counsel(search, &search.queue_with(&[], rows.clone()).rows, &[], &[]).len())
    }

    fn unknown(&self) -> String {
        match self.tries() { Some(Tries::Unknown(why)) => why, t => panic!("{}: {t:?}", self.profile.id) }
    }
}

/// Finché c'è da provare non si consiglia; finiti i pezzi sì, col posto e le principali.
#[test]
fn advice_comes_only_when_nothing_is_left_to_try() {
    for p in profiles() {
        let id = p.id.clone();
        let open = World::new(p.clone(), 2);
        assert!(matches!(open.tries(), Some(Tries::Open { ref unread, .. }) if unread.is_empty()), "{id}: {:?}", open.tries());
        assert_eq!(open.tips(), 0, "{id}");
        let done = World::new(p, 0);
        let Some(Tries::Nothing { chance, rows }) = done.tries() else { panic!("{id}: {:?}", done.tries()) };
        assert!(chance == 0.0 && !rows.is_empty(), "{id}: {rows:?}");
        for r in &rows {
            assert!(r.reason == Reason::Exhausted && r.sets == ["S"] && !r.mains.is_empty() && r.because.contains("riesce") && r.places[0].id == "d", "{id}: {r:?}");
        }
        assert_eq!(done.tips(), 1, "{id}");
    }
}

/// Un tetto raggiunto e i materiali finiti si dicono a parte, con quanti pezzi restano e cosa costano: mai un consiglio.
#[test]
fn what_only_lacks_the_means_is_told_apart() {
    for p in profiles() {
        let id = p.id.clone();
        let mut w = World::new(p, 2);
        let stopped = |w: &World| match w.tries() {
            Some(Tries::Stopped { pieces, needs, limits, stock }) => { assert!(pieces > 0 && !needs.cost.is_empty() && w.tips() == 0); (limits, stock) }
            t => panic!("{id}: {t:?}"),
        };
        let wide = w.limits.clone();
        w.limits.max_pieces = 0;
        assert_eq!(stopped(&w), (true, false), "{id}");
        w.limits = wide.clone();
        w.limits.budget.values_mut().for_each(|v| *v = 0);
        assert_eq!(stopped(&w), (true, false), "{id}");
        w.inventory.resources.values_mut().for_each(|v| *v = 0);
        assert_eq!(stopped(&w), (true, true), "{id}");
        w.limits = wide;
        assert_eq!(stopped(&w), (false, true), "{id}");
        // Senza averli letti non si dice né che bastano né che mancano.
        w.inventory.resources.clear();
        assert!(matches!(w.tries(), Some(Tries::Open { ref unread, .. }) if !unread.is_empty()), "{id}");
    }
}

/// Un pezzo solo dà al massimo un tiro: il secondo serve per forza.
#[test]
fn two_pieces_that_are_enough_only_together_are_still_to_try() {
    let [wuwa, ..] = profiles();
    let (_, most) = rolls(&wuwa);
    let with = |free| World { target: NOW + most + 1.0, ..World::new(wuwa.clone(), free) };
    let one = World { limits: Limits { min_chance: 0.01, ..with(1).limits }, ..with(1) };
    assert!(matches!(one.tries(), Some(Tries::Nothing { .. })), "{:?}", one.tries());
    let two = World { limits: Limits { min_chance: 0.01, ..with(2).limits }, ..with(2) };
    assert!(matches!(two.tries(), Some(Tries::Open { .. })), "{:?}", two.tries());
}

#[test]
fn the_threshold_of_the_user_moves_the_state_and_a_chance_across_it_is_unknown() {
    let [wuwa, ..] = profiles();
    // Un pezzo nuovo ha Crit Rate 5 volte su 13.
    let mut w = World::new(wuwa, 1);
    assert!(matches!(w.tries(), Some(Tries::Open { .. })));
    w.limits.min_chance = 0.6;
    assert!(matches!(w.tries(), Some(Tries::Nothing { .. })), "{:?}", w.tries());
    assert!(matches!(w.tries(), Some(Tries::Nothing { chance, .. }) if (chance - 5.0 / 13.0).abs() < 0.06), "si dice quella vera, non zero");
    w.limits.min_chance = 5.0 / 13.0;
    assert!(w.unknown().contains("la soglia"), "{}", w.unknown());
    assert_eq!(w.tips(), 0);
}

#[test]
fn what_was_not_read_is_unknown_and_what_cannot_be_is_not_farmed() {
    for p in profiles() {
        let id = p.id.clone();
        let mut w = World::new(p.clone(), 2);
        w.inventory.gear.iter_mut().for_each(|g| g.discarded = None);
        assert!(w.unknown().contains("a scarto"), "{id}");
        let bare = || World::new(p.clone(), 0);
        assert!(World { unread: None, ..bare() }.unknown().contains("fino in fondo"), "{id}");
        assert!(World { unread: Some(vec![Unread { sets: vec!["S".into()] }]), ..bare() }.unknown().contains("per intero"), "{id}");
        assert!(matches!(World { unread: Some(vec![Unread { sets: vec!["Z".into()] }]), ..bare() }.tries(), Some(Tries::Nothing { .. })), "{id}: un altro set non c'entra");
        let perfect = World { target: 500.0, ..bare() };
        assert!(matches!(perfect.tries(), Some(Tries::Impossible(_))) && perfect.tips() == 0, "{id}: {:?}", perfect.tries());
        assert_eq!(World { target: NOW - 1.0, ..bare() }.tries(), None, "{id}: ce l'ha già");
    }
}

#[test]
fn a_total_never_read_and_who_is_not_in_build_give_no_advice() {
    let [_, hsr, _] = profiles();
    let computed = World { seen: BTreeMap::new(), ..World::new(hsr.clone(), 0) };
    assert!(computed.unknown().contains("mai letto"), "{}", computed.unknown());
    let mut idle = World::new(hsr, 0);
    idle.inventory.gear.clear();
    idle.inventory.roles[0].tracks = [("level".to_owned(), 1)].into();
    assert_eq!(idle.tries(), None);
}
