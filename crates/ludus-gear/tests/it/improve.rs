//! «Migliora un personaggio» contro un gioco finto che perde tasti, risponde in ritardo e si lascia leggere male.

mod single;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use ludus_gear::catalog::Catalog;
use ludus_gear::cost::{add, between, Cost};
use ludus_gear::improve::{Judge, Move, Order, Others, Plan};
use ludus_gear::raise::{same, Act, Desk, End, Hands, Journal, Materials, Offer, Quote, Run};
use ludus_gear::upgrade::Limits;
use ludus_gear::{Gear, GameProfile, Inventory, RoleGuide, Sub};

const COINS: u64 = 5_000_000;

pub(crate) fn profile() -> GameProfile {
    let mut p = super::build::wuwa();
    for step in &mut p.rarities[0].steps {
        step.cost = [("echo_exp".to_owned(), 4400), ("tuner_5".to_owned(), 10), ("shell_credit".to_owned(), 2440)].into();
    }
    p.rarities[0].reveal = [("tuner_5".to_owned(), 10), ("shell_credit".to_owned(), 2000)].into();
    assert_eq!(p.validate(), Vec::<String>::new());
    p
}

pub(crate) fn guide(role: &str) -> RoleGuide {
    let mains: &[(&str, &[&str])] = &[("cost4", &["crit_rate"]), ("cost3", &["atk_pct"]), ("cost1", &["atk_pct"])];
    super::guide(role, "S", mains, &[("crit_rate", 1.0), ("crit_dmg", 1.0), ("atk_pct", 0.7)])
}

pub(crate) fn piece(id: &str, slot: &str, level: u32, crit: f64, by: Option<&str>) -> Gear {
    let main = if slot == "cost4" { "crit_rate" } else { "atk_pct" };
    let all = [("crit_dmg", crit), ("hp", 320.0), ("def", 40.0), ("heavy", 6.4), ("skill", 6.4)];
    Gear { slot: slot.into(), main: main.into(), equipped_by: by.map(Into::into), ..super::echo(id, level, &all[..level as usize / 5]) }
}

/// Un personaggio vestito con pezzi mediocri e sei pezzi nuovi per i suoi posti.
pub(crate) fn bag() -> Vec<Gear> {
    let worn = ["cost4", "cost3", "cost3", "cost1", "cost1"].iter().enumerate().map(|(n, s)| piece(&format!("w{n}"), s, 25, 12.6, Some("a")));
    let fresh = ["cost4", "cost4", "cost3", "cost3", "cost1", "cost1"].iter().enumerate().map(|(n, s)| piece(&format!("n{n}"), s, 0, 0.0, None));
    worn.chain(fresh).collect()
}

pub(crate) fn limits(exp: u64, pieces: usize) -> Limits {
    let budget = [("echo_exp".to_owned(), exp), ("tuner_5".to_owned(), 1000), ("shell_credit".to_owned(), 1_000_000)].into();
    Limits { budget, max_pieces: pieces, min_chance: 0.05, ..Default::default() }
}

/// Cosa va storto, contando da 1 i tasti che spendono o i preventivi.
#[derive(Clone, Default)]
struct Faults {
    lost: Vec<usize>,
    /// Il tasto arriva, ma la rilettura mostra ancora il pezzo di prima.
    late: Vec<usize>,
    /// Il programma cade dopo il tasto: arrivato o no.
    crash: Option<(usize, bool)>,
    /// Il costo in esperienza si legge male: (preventivo, per, diviso).
    misread: Option<(usize, u64, u64)>,
    materials: Option<Materials>,
    /// Il tasto per equipaggiare si perde, o il programma cade subito dopo.
    lost_equip: Vec<usize>,
    crash_equip: Option<usize>,
    /// Si chiede lo stop al preventivo n.
    stop_at: Option<usize>,
}

struct World {
    profile: GameProfile,
    gear: Vec<Gear>,
    owned: Cost,
    paid: Cost,
    ready: Option<(Gear, Act, Cost)>,
    stale: Option<Gear>,
    commits: usize,
    offers: usize,
    equips: usize,
    seed: u64,
    faults: Faults,
    stop: bool,
    saved: Option<(Journal, Inventory)>,
    saving: bool,
}

#[derive(Clone)]
struct Game(Rc<RefCell<World>>);

impl World {
    fn at(&self, g: &Gear) -> usize {
        self.gear.iter().position(|x| x.id == g.id).or_else(|| self.gear.iter().position(|x| same(x, g))).expect("il pezzo esiste")
    }

    fn reveal(&mut self, at: usize) {
        let g = &self.gear[at];
        let free: Vec<_> = self.profile.subs.iter().filter(|d| g.subs.iter().all(|s| s.stat != d.stat)).collect();
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let d = free[(self.seed >> 33) as usize % free.len()];
        let sub = Sub { stat: d.stat.clone(), value: d.tiers[(self.seed >> 50) as usize % d.tiers.len()].0 };
        self.gear[at].subs.push(sub);
    }
}

impl Hands for Game {
    fn read(&mut self, gear: &Gear) -> Result<Gear, String> {
        let mut w = self.0.borrow_mut();
        if let Some(old) = w.stale.take() {
            return Ok(old);
        }
        Ok(w.gear[w.at(gear)].clone())
    }

    fn offer(&mut self, gear: &Gear, act: Act) -> Result<Offer, String> {
        let mut w = self.0.borrow_mut();
        w.offers += 1;
        if w.faults.stop_at == Some(w.offers) {
            w.stop = true;
        }
        let g = w.gear[w.at(gear)].clone();
        assert!(g.equipped_by.as_deref().is_none_or(|by| by == "a"), "si potenzia il pezzo di un altro");
        let rarity = w.profile.rarity(g.rarity).unwrap();
        let to = rarity.next_step(g.level).map_or(g.level, |s| s.to);
        let (cost, to) = match act {
            Act::Reveal if rarity.hidden(w.profile.growth, &g) == 0 => return Err("niente da scoprire".into()),
            Act::Reveal => (rarity.reveal.clone(), g.level),
            // Il gioco riempie fino allo scaglione seguente, qualunque cosa ci si aspetti. I materiali sono interi: un po' di più.
            Act::Level(_) => (Cost::from([("echo_exp".into(), between(&rarity.steps, g.level, to)["echo_exp"] + 600), ("shell_credit".into(), 500)]), to),
        };
        if cost.iter().any(|(k, v)| w.owned.get(k).is_none_or(|o| o < v)) {
            return Ok(Offer::Short);
        }
        w.ready = Some((g, act, cost.clone()));
        let mut shown = cost;
        if let (Some((n, by, over)), Some(exp)) = (w.faults.misread, shown.get_mut("echo_exp")) {
            if n == w.offers {
                *exp = *exp * by / over;
            }
        }
        // L'esperienza posseduta a schermo non c'è.
        let owned = w.owned.iter().filter(|o| o.0 != "echo_exp").map(|(k, v)| (k.clone(), *v)).collect();
        Ok(Offer::Ready(Quote { cost: shown, owned, materials: w.faults.materials.unwrap_or(Materials::Items), to }))
    }

    fn commit(&mut self) -> Result<(), String> {
        let mut w = self.0.borrow_mut();
        assert!(w.saved.as_ref().is_some_and(|s| s.0.pending.is_some()), "si preme senza aver scritto l'intenzione");
        w.commits += 1;
        let (n, crash) = (w.commits, w.faults.crash);
        let arrives = !w.faults.lost.contains(&n) && crash.is_none_or(|(at, arrives)| at != n || arrives);
        let (g, act, cost) = w.ready.take().expect("si preme senza un preventivo");
        if arrives {
            let at = w.at(&g);
            add(&mut w.paid, &cost);
            for (k, v) in &cost {
                *w.owned.get_mut(k).unwrap() -= v;
            }
            match act {
                Act::Level(to) => w.gear[at].level = to,
                Act::Reveal => w.reveal(at),
            }
            if w.faults.late.contains(&n) {
                w.stale = Some(g);
            }
        }
        if crash.is_some_and(|c| c.0 == n) { Err("caduto".into()) } else { Ok(()) }
    }

    fn owned(&mut self) -> Result<Cost, String> {
        Ok(self.0.borrow().owned.iter().filter(|o| o.0 != "echo_exp").map(|(k, v)| (k.clone(), *v)).collect())
    }

    fn back(&mut self) -> Result<(), String> {
        self.0.borrow_mut().ready = None;
        Ok(())
    }

    fn equip(&mut self, m: &Move, gear: &Gear) -> Result<(), String> {
        let mut w = self.0.borrow_mut();
        w.equips += 1;
        let n = w.equips;
        if !w.faults.lost_equip.contains(&n) {
            let at = w.at(gear);
            let old = m.replaces.as_ref().and_then(|id| w.gear.iter().position(|g| g.id == *id));
            if let Some(old) = old.filter(|o| w.gear[*o].equipped_by.as_ref() == Some(&m.role)) {
                w.gear[old].equipped_by = None;
            }
            w.gear[at].equipped_by = Some(m.role.clone());
        }
        if w.faults.crash_equip == Some(n) { Err("caduto".into()) } else { Ok(()) }
    }

    fn wearer(&mut self, _: &Move, gear: &Gear) -> Result<Option<String>, String> {
        let w = self.0.borrow();
        Ok(w.gear[w.at(gear)].equipped_by.clone())
    }
}

impl Desk for Game {
    fn stop(&self) -> bool {
        self.0.borrow().stop
    }

    fn now(&self) -> u64 {
        0
    }

    fn earlier(&self) -> Result<Vec<ludus_gear::limits::Paid>, String> {
        Ok(Vec::new())
    }

    fn save(&mut self, journal: &Journal, inventory: &Inventory) -> Result<(), String> {
        let mut w = self.0.borrow_mut();
        if !w.saving {
            return Err("disco pieno".into());
        }
        // Passa dal testo, come sul disco.
        w.saved = Some((serde_json::from_str(&serde_json::to_string(journal).unwrap()).unwrap(), inventory.clone()));
        Ok(())
    }
}

struct Case {
    profile: GameProfile,
    catalog: Catalog,
    inventory: Inventory,
    game: Game,
}

impl Case {
    fn new(gear: Vec<Gear>, seed: u64, faults: Faults) -> Self {
        let profile = profile();
        let owned = [("echo_exp", 10_000_000), ("tuner_5", 5000), ("shell_credit", COINS)].map(|(k, v)| (k.to_owned(), v)).into();
        let world = World {
            profile: profile.clone(), gear: gear.clone(), owned, paid: Cost::new(), ready: None, stale: None, commits: 0, offers: 0, equips: 0, seed, faults, stop: false, saved: None, saving: true,
        };
        let catalog = Catalog { guides: vec![guide("a"), guide("b"), guide("c")], ..Default::default() };
        Self { profile, catalog, inventory: super::owning(&["a", "b", "c"], gear), game: Game(Rc::new(RefCell::new(world))) }
    }

    fn judge(&self) -> Judge<'_> {
        Judge { profile: &self.profile, catalog: &self.catalog, guide: &self.catalog.guides[0] }
    }

    fn plan(&self, limits: &Limits, others: &Others) -> Plan {
        self.judge().plan(&self.inventory, limits, others).unwrap()
    }

    fn start(&self, limits: Limits, others: &Others, dry: bool) -> (End, Journal, Inventory) {
        let plan = self.plan(&limits, others);
        let order = plan.order("g", self.judge().guide, &limits, dry);
        self.go(Journal::new(order, plan.now), self.inventory.clone())
    }

    fn go(&self, journal: Journal, inventory: Inventory) -> (End, Journal, Inventory) {
        let mut run = Run { judge: self.judge(), hands: self.game.clone(), desk: self.game.clone(), inventory, journal };
        let end = run.run();
        (end, run.journal, run.inventory)
    }

    /// Riparte da ciò che era sul disco, senza guasti.
    fn resume(&self) -> (End, Journal, Inventory) {
        let (journal, inventory) = {
            let mut w = self.game.0.borrow_mut();
            (w.faults, w.stop, w.ready, w.stale) = (Faults::default(), false, None, None);
            w.saved.clone().unwrap()
        };
        self.go(journal, inventory)
    }

    fn paid(&self) -> Cost {
        self.game.0.borrow().paid.clone()
    }

    fn commits(&self) -> usize {
        self.game.0.borrow().commits
    }

    fn worn(&self, role: &str) -> Vec<String> {
        let mut ids: Vec<String> = self.game.0.borrow().gear.iter().filter(|g| g.equipped_by.as_deref() == Some(role)).map(|g| g.id.clone()).collect();
        ids.sort();
        ids
    }

    /// Ciò che Ludus crede è ciò che c'è nel gioco.
    fn agrees(&self, inventory: &Inventory) {
        let key = |g: &Gear| (g.id.clone(), g.level, format!("{:?}", g.subs), g.equipped_by.clone());
        let sorted = |all: &[Gear]| { let mut v: Vec<_> = all.iter().map(key).collect(); v.sort(); v };
        assert_eq!(sorted(&inventory.gear), sorted(&self.game.0.borrow().gear));
    }
}

fn within(paid: &Cost, limits: &Limits) -> bool {
    paid.iter().all(|(k, v)| *v <= limits.budget[k])
}

fn nobody() -> Others {
    Others::default()
}

#[test]
fn the_limit_holds_and_the_journal_matches_the_game() {
    let mut better = 0;
    for seed in 1..6 {
        for exp in [0, 26_000, 60_000] {
            let case = Case::new(bag(), seed, Faults { lost: vec![2, 5], ..Default::default() });
            let limits = limits(exp, 3);
            let (end, journal, inventory) = case.start(limits.clone(), &nobody(), false);
            assert!(matches!(end, End::Finished | End::Limit), "{end:?}");
            assert_eq!(journal.spent, case.paid(), "seme {seed}");
            assert!(within(&journal.spent, &limits), "{:?}", journal.spent);
            case.agrees(&inventory);
            assert!(journal.after.unwrap() >= journal.before);
            assert_eq!(case.worn("a").len(), 5);
            better += usize::from(!journal.moved.is_empty());
        }
    }
    assert!(better > 2, "quasi mai un pezzo migliore: {better}");
}

#[test]
fn a_cost_read_wrong_is_never_paid() {
    for (by, over) in [(1, 10), (10, 1), (0, 1)] {
        let case = Case::new(bag(), 3, Faults { misread: Some((1, by, over)), ..Default::default() });
        let (end, journal, _) = case.start(limits(60_000, 3), &nobody(), false);
        assert!(matches!(end, End::Doubt(_)), "{end:?}");
        assert_eq!((case.commits(), journal.spent), (0, Cost::new()));
    }
}

#[test]
fn a_piece_among_the_materials_stops_everything() {
    for materials in [Materials::Gear, Materials::Unknown] {
        let case = Case::new(bag(), 3, Faults { materials: Some(materials), ..Default::default() });
        assert!(matches!(case.start(limits(60_000, 3), &nobody(), false).0, End::Doubt(_)));
        assert_eq!(case.commits(), 0);
    }
}

#[test]
fn a_resource_without_a_limit_is_not_spent() {
    let case = Case::new(bag(), 3, Faults::default());
    let mut few = limits(60_000, 3);
    few.budget.remove("tuner_5");
    assert_eq!(case.start(few, &nobody(), false).0, End::Limit);
    assert_eq!(case.commits(), 0);
}

#[test]
fn a_crash_at_any_press_never_pays_twice() {
    for n in [1, 2, 3, 6] {
        for arrives in [true, false] {
            let case = Case::new(bag(), 5, Faults { crash: Some((n, arrives)), ..Default::default() });
            let limits = limits(60_000, 3);
            let (end, ..) = case.start(limits.clone(), &nobody(), false);
            if case.commits() < n {
                continue;
            }
            assert!(matches!(end, End::Doubt(_)), "{end:?}");
            let (end, journal, inventory) = case.resume();
            assert!(matches!(end, End::Finished | End::Limit), "tasto {n}, arrivato {arrives}: {end:?}");
            assert_eq!(journal.spent, case.paid());
            assert!(within(&journal.spent, &limits));
            case.agrees(&inventory);
        }
    }
}

/// Il gioco ha speso ma lo schermo mostra ancora il pezzo vecchio: non si preme di nuovo.
#[test]
fn a_late_screen_does_not_trigger_a_second_press() {
    for n in 1..5 {
        let case = Case::new(bag(), 5, Faults { late: vec![n], ..Default::default() });
        let (end, ..) = case.start(limits(60_000, 3), &nobody(), false);
        assert!(matches!(end, End::Doubt(_)), "{end:?}");
        assert_eq!(case.commits(), n);
        let (_, journal, inventory) = case.resume();
        assert_eq!(journal.spent, case.paid());
        case.agrees(&inventory);
    }
}

#[test]
fn a_key_lost_twice_stops() {
    let case = Case::new(bag(), 5, Faults { lost: vec![1, 2], ..Default::default() });
    assert!(matches!(case.start(limits(60_000, 3), &nobody(), false).0, End::Doubt(_)));
    assert_eq!((case.commits(), case.paid()), (2, Cost::new()));
}

#[test]
fn stop_is_obeyed_before_the_next_press_and_can_be_resumed() {
    for n in 1..6 {
        let case = Case::new(bag(), 5, Faults { stop_at: Some(n), ..Default::default() });
        let (end, journal, _) = case.start(limits(60_000, 3), &nobody(), false);
        assert_eq!((end, case.commits()), (End::Stopped, n - 1));
        assert!(journal.open() && journal.pending.is_none());
        let (_, journal, inventory) = case.resume();
        assert_eq!(journal.spent, case.paid());
        case.agrees(&inventory);
    }
}

#[test]
fn without_a_journal_nothing_is_pressed() {
    let case = Case::new(bag(), 5, Faults::default());
    case.game.0.borrow_mut().saving = false;
    assert!(matches!(case.start(limits(60_000, 3), &nobody(), false).0, End::Doubt(_)));
    assert_eq!(case.commits(), 0);
}

#[test]
fn a_dry_run_reads_every_cost_and_spends_nothing() {
    let case = Case::new(bag(), 5, Faults::default());
    let (_, journal, inventory) = case.start(limits(60_000, 3), &nobody(), true);
    assert_eq!((case.commits(), case.game.0.borrow().equips, journal.would.len()), (0, 0, 3));
    case.agrees(&inventory);
}

/// Una pila di quattro uguali: se ne consuma uno per volta, e gli altri restano.
#[test]
fn raising_one_of_a_pile_leaves_the_others() {
    let mut gear = bag();
    gear.retain(|g| g.id == "n0" || g.id.starts_with('w'));
    let case = Case::new(gear.clone(), 5, Faults::default());
    let mut inventory = case.inventory.clone();
    inventory.gear.iter_mut().find(|g| g.id == "n0").unwrap().pile = Some(4);
    case.game.0.borrow_mut().gear.extend((2..5).map(|n| Gear { id: format!("x{n}"), ..piece("n0", "cost4", 0, 0.0, None) }));
    let plan = case.plan(&limits(60_000, 1), &nobody());
    let order = Order { game: "g".into(), role: "a".into(), mode: String::new(), posts: plan.posts, limits: limits(60_000, 1), takes: vec![], only: None, dry: false, wear: None, lift: None };
    let (_, journal, inventory) = case.go(Journal::new(order, plan.now), inventory);
    assert!(!journal.steps.is_empty());
    let left: Vec<_> = inventory.gear.iter().filter(|g| g.name == "n0" && g.level == 0).map(|g| g.pile).collect();
    assert_eq!(left, [Some(3)]);
}

/// `b` ha un pezzo molto migliore nel posto da 4.
fn rich() -> Vec<Gear> {
    let mut gear = bag();
    gear.push(piece("b0", "cost4", 25, 21.0, Some("b")));
    gear.push(piece("old", "cost4", 25, 12.6, None));
    gear
}

#[test]
fn others_keep_their_pieces_unless_the_player_says_so() {
    let case = Case::new(rich(), 5, Faults::default());
    assert!(case.plan(&limits(0, 0), &nobody()).takes.is_empty());
    let spared = Others { take: true, spare: ["b".to_owned()].into() };
    assert!(case.plan(&limits(0, 0), &spared).takes.is_empty());
    let (_, journal, _) = case.start(limits(60_000, 3), &nobody(), false);
    assert!(journal.moved.iter().all(|m| m.to.from.is_none()));
    assert_eq!(case.worn("b"), ["b0"]);
}

/// Un pezzo scelto a mano non si toglie a chi è destinato, e chi lo indossa lo tiene.
#[test]
fn a_piece_chosen_by_hand_is_not_taken_replaced_or_spent_on() {
    let take = Others { take: true, ..Default::default() };
    let pin = |case: &mut Case, role: &str, id: &str| {
        let piece = ludus_gear::pins::Pin::of(case.inventory.gear.iter().find(|g| g.id == id).unwrap());
        case.catalog.guides.iter_mut().filter(|g| g.role == role).for_each(|g| g.gear = vec![piece.clone()]);
    };
    let mut case = Case::new(rich(), 5, Faults::default());
    assert_eq!(case.plan(&limits(0, 0), &take).takes.len(), 1);
    pin(&mut case, "b", "b0");
    assert!(case.plan(&limits(0, 0), &take).takes.is_empty());
    // Il suo: né un pezzo di un altro né materiali per sostituirlo.
    let mut case = Case::new(rich(), 5, Faults::default());
    let free = case.plan(&limits(1_000_000, 9), &nobody());
    let post = free.posts.iter().position(|p| p.worn.as_deref() == Some("w0")).unwrap();
    assert!(free.tries.iter().any(|t| t.post == post));
    pin(&mut case, "a", "w0");
    let kept = case.plan(&limits(1_000_000, 9), &take);
    assert!(kept.takes.iter().all(|t| t.post != post) && kept.tries.iter().all(|t| t.post != post), "{kept:?}");
}

#[test]
fn who_gives_a_piece_gets_another_even_after_a_crash() {
    let take = Others { take: true, ..Default::default() };
    for faults in [Faults::default(), Faults { lost_equip: vec![1, 3], ..Default::default() }, Faults { crash_equip: Some(1), ..Default::default() }, Faults { crash_equip: Some(2), ..Default::default() }] {
        let crashes = faults.crash_equip.is_some();
        let case = Case::new(rich(), 5, faults);
        let plan = case.plan(&limits(0, 0), &take);
        let [t] = plan.takes.as_slice() else { panic!("{:?}", plan.takes) };
        assert_eq!((t.gear.as_str(), t.from.as_str()), ("b0", "b"));
        assert!(t.gains > 0.0 && t.loses.unwrap() > 0.0 && t.instead.is_some() && plan.free > plan.now);
        let (end, ..) = case.start(limits(0, 0), &take, false);
        assert_eq!(matches!(end, End::Doubt(_)), crashes, "{end:?}");
        let (_, journal, inventory) = if crashes { case.resume() } else { let w = case.game.0.borrow().saved.clone().unwrap(); (end, w.0, w.1) };
        assert!(journal.moves.is_empty());
        assert!(case.worn("a").contains(&"b0".to_owned()));
        assert_eq!((case.worn("a").len(), case.worn("b").len()), (5, 1), "nessuno resta col posto vuoto");
        assert_eq!(case.commits(), 0);
        case.agrees(&inventory);
    }
}

/// Un pezzo già pagato col livello ma non ancora scoperto vale per ciò che può uscire, e prima si scopre.
#[test]
fn a_hidden_sub_is_revealed_before_going_on() {
    let mut gear = bag();
    gear.iter_mut().filter(|g| g.id == "n0").for_each(|g| g.level = 5);
    let case = Case::new(gear, 5, Faults::default());
    let (_, journal, _) = case.start(limits(60_000, 1), &nobody(), false);
    let first = journal.steps.iter().find(|s| s.before.id == "n0").map(|s| s.act);
    assert_eq!(first, Some(Act::Reveal));
    let count: BTreeMap<_, _> = journal.spent;
    assert!(!count.is_empty());
}
