//! I limiti del potenziamento nei tre giochi veri, contro un gioco finto che perde tasti, risponde in ritardo e cade: lo speso non
//! supera mai un limite, nemmeno di un passo.

use std::cell::RefCell;
use std::rc::Rc;

use ludus_gear::catalog::Catalog;
use ludus_gear::cost::{between, Cost};
use ludus_gear::improve::{Judge, Move, Others};
use ludus_gear::limits::{convert, Bill, Day, Paid};
use ludus_gear::profile::Growth;
use ludus_gear::raise::{same, Act, Desk, End, Hands, Journal, Materials, Offer, Pending, Quote, Run};
use ludus_gear::several::{several, Care};
use ludus_gear::upgrade::Limits;
use ludus_gear::{Gear, GameProfile, Inventory, Sub};

const HOUR: u64 = 3600;

fn games() -> [GameProfile; 3] {
    [include_str!("../../../../games/wuwa/profile.json"), include_str!("../../../../games/hsr/profile.json"), include_str!("../../../../games/zzz/profile.json")]
        .map(|json| GameProfile::parse(json).unwrap())
}

/// Un personaggio vestito male e due pezzi nuovi per ogni posto, uno dei quali già a metà.
fn bag(p: &GameProfile) -> Vec<Gear> {
    let rarity = p.rarities.iter().max_by_key(|r| r.id).unwrap();
    let piece = |id: String, slot: &String, level: u32, good: bool, by: Option<&str>| {
        let main = p.slots.iter().find(|s| s.id == *slot).unwrap().mains[0].clone();
        let born = if p.growth == Growth::Reveal { rarity.steps.iter().filter(|s| s.to <= level).count() } else { rarity.max_subs.min(4) };
        let order = |d: &&ludus_gear::profile::SubDef| d.stat.starts_with("crit") != good;
        let mut defs: Vec<_> = p.subs.iter().filter(|d| d.stat != main || !p.main_excludes_sub).collect();
        defs.sort_by_key(order);
        let subs = defs.iter().take(born).map(|d| Sub { stat: d.stat.clone(), value: d.tiers[0].0 }).collect();
        Gear { slot: slot.clone(), main, rarity: rarity.id, subs, equipped_by: by.map(Into::into), ..super::echo(&id, level, &[]) }
    };
    // «A metà» in esperienza, non in livelli: ciò che gli manca deve stare anche in ciò che resta di un limite di poco più di un pezzo.
    let half = rarity.steps.iter().map(|s| s.to).find(|to| rarity.leveling(0, *to) >= 0.4).unwrap();
    assert!(half < rarity.max_level());
    let top = rarity.max_level();
    let frame = &p.builds.as_ref().unwrap().frames[0];
    frame.iter().enumerate().flat_map(|(n, s)| [piece(format!("w{n}"), s, top, false, Some("a")), piece(format!("n{n}"), s, 0, true, None), piece(format!("h{n}"), s, half, true, None)]).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    None,
    Lost(usize),
    /// Il tasto arriva ma lo schermo mostra ancora il pezzo di prima.
    Late(usize),
    Crash(usize, bool),
    /// Un costo letto dieci volte più piccolo.
    Misread(usize),
}

struct World {
    profile: GameProfile,
    gear: Vec<Gear>,
    fault: Fault,
    ready: Option<(Gear, Act, Cost)>,
    stale: Option<Gear>,
    commits: usize,
    offers: usize,
    seed: u64,
    now: u64,
    earlier: Vec<Paid>,
    /// Ciò che il gioco ha preso davvero.
    paid: Vec<Paid>,
    saved: Option<(Journal, Inventory)>,
}

#[derive(Clone)]
struct Game(Rc<RefCell<World>>);

impl World {
    fn random(&mut self, below: u64) -> u64 {
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.seed >> 33) % below
    }

    fn grow(&mut self, at: usize) {
        let g = self.gear[at].clone();
        let max = self.profile.rarity(g.rarity).unwrap().max_subs;
        let fresh = g.subs.len() < max;
        let free: Vec<_> = self.profile.subs.iter().filter(|d| g.subs.iter().any(|s| s.stat == d.stat) != fresh && d.stat != g.main).cloned().collect();
        let d = &free[self.random(free.len() as u64) as usize];
        let value = d.tiers[self.random(d.tiers.len() as u64) as usize].0;
        match self.gear[at].subs.iter_mut().find(|s| s.stat == d.stat) {
            Some(s) => s.value += value,
            None => self.gear[at].subs.push(Sub { stat: d.stat.clone(), value }),
        }
    }

    fn at(&self, g: &Gear) -> usize {
        self.gear.iter().position(|x| x.id == g.id).unwrap()
    }
}

impl Hands for Game {
    fn read(&mut self, gear: &Gear) -> Result<Gear, String> {
        let mut w = self.0.borrow_mut();
        let stale = w.stale.take();
        Ok(stale.unwrap_or_else(|| w.gear[w.at(gear)].clone()))
    }

    fn offer(&mut self, gear: &Gear, act: Act) -> Result<Offer, String> {
        let mut w = self.0.borrow_mut();
        w.offers += 1;
        let g = w.gear[w.at(gear)].clone();
        let rarity = w.profile.rarity(g.rarity).unwrap().clone();
        let (mut cost, to) = match act {
            Act::Reveal => (rarity.reveal.clone(), g.level),
            Act::Level(_) => {
                // Un pezzo al massimo (la lettura di prima era vecchia) non ha il tasto per salire.
                let Some(to) = rarity.next_step(g.level).map(|s| s.to) else { return Err("al massimo".into()) };
                let mut cost = between(&rarity.steps, g.level, to);
                for (k, v) in &rarity.reveal {
                    *cost.get_mut(k).unwrap() -= v;
                }
                cost.retain(|_, v| *v > 0);
                (cost, to)
            }
        };
        // I materiali sono interi: il gioco prende fino a un decimo di troppo.
        if act != Act::Reveal {
            for v in cost.values_mut() {
                *v += w.random(*v / 10 + 1);
            }
        }
        w.ready = Some((g, act, cost.clone()));
        if w.fault == Fault::Misread(w.offers) {
            cost.values_mut().for_each(|v| *v /= 10);
        }
        Ok(Offer::Ready(Quote { cost, owned: Cost::from([("moneta".into(), 1_000_000 - w.paid.len() as u64), ("altro".into(), 1)]), materials: Materials::Items, to }))
    }

    fn commit(&mut self) -> Result<(), String> {
        let mut w = self.0.borrow_mut();
        w.commits += 1;
        let (n, now) = (w.commits, w.now);
        let (g, act, cost) = w.ready.take().unwrap();
        if w.fault != Fault::Lost(n) && w.fault != Fault::Crash(n, false) {
            let at = w.at(&g);
            let mut levelings = 0.0;
            if let Act::Level(to) = act {
                levelings = w.profile.rarity(g.rarity).unwrap().leveling(g.level, to);
                w.gear[at].level = to;
            }
            if act == Act::Reveal || w.profile.growth != Growth::Reveal {
                w.grow(at);
            }
            w.paid.push(Paid { at: Some(now), bill: Bill { cost, levelings } });
            if w.fault == Fault::Late(n) {
                w.stale = Some(g);
            }
        }
        w.now += HOUR;
        if matches!(w.fault, Fault::Crash(at, _) if at == n) { Err("caduto".into()) } else { Ok(()) }
    }

    /// Le scorte delle risorse spese non si leggono (di quelle del preventivo resta una ferma): vale il costo scritto alla conferma.
    fn owned(&mut self) -> Result<Cost, String> {
        Ok(Cost::from([("altro".into(), 1)]))
    }

    fn back(&mut self) -> Result<(), String> {
        self.0.borrow_mut().ready = None;
        Ok(())
    }

    fn equip(&mut self, m: &Move, gear: &Gear) -> Result<(), String> {
        let mut w = self.0.borrow_mut();
        let at = w.at(gear);
        for g in w.gear.iter_mut().filter(|g| Some(&g.id) == m.replaces.as_ref()) {
            g.equipped_by = None;
        }
        w.gear[at].equipped_by = Some(m.role.clone());
        Ok(())
    }

    fn wearer(&mut self, _: &Move, gear: &Gear) -> Result<Option<String>, String> {
        let w = self.0.borrow();
        Ok(w.gear[w.at(gear)].equipped_by.clone())
    }
}

impl Desk for Game {
    fn stop(&self) -> bool {
        false
    }

    fn now(&self) -> u64 {
        self.0.borrow().now
    }

    fn earlier(&self) -> Result<Vec<Paid>, String> {
        Ok(self.0.borrow().earlier.clone())
    }

    fn save(&mut self, journal: &Journal, inventory: &Inventory) -> Result<(), String> {
        self.0.borrow_mut().saved = Some((serde_json::from_str(&serde_json::to_string(journal).unwrap()).unwrap(), inventory.clone()));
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
    fn new(profile: &GameProfile, seed: u64, fault: Fault, earlier: Vec<Paid>) -> Self {
        let gear = bag(profile);
        let mains: Vec<(&str, &[&str])> = Vec::new();
        let guide = super::guide("a", "S", &mains, &[("crit_rate", 1.0), ("crit_dmg", 1.0), ("atk_pct", 0.5)]);
        let world = World {
            profile: profile.clone(), gear: gear.clone(), fault, ready: None, stale: None, commits: 0, offers: 0, seed, now: 100 * 24 * HOUR, earlier, paid: Vec::new(), saved: None,
        };
        Self { profile: profile.clone(), catalog: Catalog { guides: vec![guide], ..Default::default() }, inventory: super::owning(&["a"], gear), game: Game(Rc::new(RefCell::new(world))) }
    }

    fn judge(&self) -> Judge<'_> {
        Judge { profile: &self.profile, catalog: &self.catalog, guide: &self.catalog.guides[0] }
    }

    fn go(&self, journal: Journal, inventory: Inventory) -> (End, Journal) {
        let mut run = Run { judge: self.judge(), hands: self.game.clone(), desk: self.game.clone(), inventory, journal };
        (run.run(), run.journal)
    }

    fn start(&self, limits: &Limits) -> (End, Journal) {
        let plan = self.judge().plan(&self.inventory, limits, &Others::default()).unwrap();
        self.go(Journal::new(plan.order(&self.profile.id, self.judge().guide, limits, false), plan.now), self.inventory.clone())
    }

    /// Riparte da ciò che era sul disco, senza guasti.
    fn resume(&self) -> (End, Journal) {
        let (journal, inventory) = {
            let mut w = self.game.0.borrow_mut();
            (w.fault, w.ready, w.stale) = (Fault::None, None, None);
            w.saved.clone().unwrap()
        };
        self.go(journal, inventory)
    }

    fn paid(&self) -> Vec<Paid> {
        self.game.0.borrow().paid.clone()
    }

    fn commits(&self) -> usize {
        self.game.0.borrow().commits
    }
}

fn under(bill: &Bill, budget: &Cost, levelings: Option<f64>) -> bool {
    budget.iter().all(|(k, most)| bill.cost.get(k).copied().unwrap_or(0) <= *most) && levelings.is_none_or(|most| bill.levelings <= most + 1e-6)
}

fn total(paid: &[Paid]) -> Bill {
    Bill::sum(paid.iter().map(|p| &p.bill))
}

/// Ogni risorsa senza tetto, per provare un limite alla volta.
fn free(p: &GameProfile) -> Limits {
    Limits { unlimited: convert(p, 1.0).into_keys().collect(), max_pieces: 50, min_chance: 0.01, ..Default::default() }
}

fn faults() -> Vec<Fault> {
    let mut all = vec![Fault::None];
    for n in [1, 2, 4, 7] {
        all.extend([Fault::Lost(n), Fault::Late(n), Fault::Crash(n, true), Fault::Crash(n, false), Fault::Misread(n)]);
    }
    all
}

/// Porta avanti l'ordine come farebbe l'utente: dopo una caduta riprende.
fn carry(case: &Case, limits: &Limits, fault: Fault) -> End {
    let (end, _) = case.start(limits);
    if matches!(fault, Fault::Crash(..) | Fault::Late(_)) && matches!(end, End::Doubt(_)) { case.resume().0 } else { end }
}

/// Una prova per gioco: sono le più lunghe, e così girano insieme.
fn no_limit_is_passed(p: &GameProfile) {
    let whole = convert(p, 1.0);
    let mut tried: Vec<(String, Limits)> = Vec::new();
    for (k, v) in &whole {
        let mut one = free(p);
        one.unlimited.remove(k);
        one.budget.insert(k.clone(), v * 3 / 2);
        tried.push((k.clone(), one));
    }
    tried.push(("livellamenti".into(), Limits { levelings: Some(1.5), ..free(p) }));
    let first = whole.iter().next().unwrap();
    let both = Limits { levelings: Some(1.0), budget: [(first.0.clone(), first.1 * 30)].into(), ..tried[0].1.clone() };
    tried.push(("due insieme".into(), both));
    for (name, limits) in tried {
        let mut reached = 0;
        for fault in faults() {
            for seed in 1..4 {
                let case = Case::new(p, seed, fault, Vec::new());
                let end = carry(&case, &limits, fault);
                let spent = total(&case.paid());
                assert!(under(&spent, &limits.budget, limits.levelings), "{} {name} {fault:?} seme {seed}: {spent:?}", p.id);
                if fault == Fault::None {
                    assert!(matches!(end, End::Limit | End::Finished), "{} {name}: {end:?}", p.id);
                    assert!(spent.levelings > 0.0, "{} {name}: il limite non deve fermare tutto", p.id);
                    reached += usize::from(end == End::Limit);
                }
            }
        }
        assert!(reached > 0, "{} {name}: nessuna prova è arrivata al limite", p.id);
    }
}

#[test]
fn no_limit_is_ever_passed_by_a_single_step_in_wuthering_waves() {
    no_limit_is_passed(&games()[0]);
}

#[test]
fn no_limit_is_ever_passed_by_a_single_step_in_star_rail() {
    no_limit_is_passed(&games()[1]);
}

#[test]
fn no_limit_is_ever_passed_by_a_single_step_in_zenless() {
    no_limit_is_passed(&games()[2]);
}

/// Un tasto perso si ripreme: il primo non ha speso, e sull'ultimo passo prima del limite non deve contare due volte.
#[test]
fn a_lost_press_does_not_count_twice() {
    for p in games() {
        let limits = Limits { levelings: Some(1.0), max_pieces: 1, ..free(&p) };
        let run = |seed, fault| {
            let mut case = Case::new(&p, seed, fault, Vec::new());
            case.inventory.gear.retain(|g| !g.id.starts_with('h'));
            let (end, journal) = case.start(&limits);
            (end, journal, total(&case.paid()).levelings, case.commits())
        };
        // Basta una partita che porti un pezzo intero fino al limite: lì si perde ogni tasto, uno alla volta.
        let (seed, presses) = (1..6).map(|seed| (seed, run(seed, Fault::None))).find(|(_, r)| r.2 > 0.999).map(|(seed, r)| (seed, r.3)).expect("nessuna prova arriva al limite");
        for n in 1..=presses {
            let (end, journal, spent, _) = run(seed, Fault::Lost(n));
            assert!(matches!(end, End::Limit | End::Finished) && journal.pending.is_none(), "{} seme {seed} tasto {n}: {end:?} {:?}", p.id, journal.pending);
            assert!(spent <= 1.0 + 1e-6, "{} seme {seed} tasto {n}: {spent}", p.id);
        }
    }
}

/// Il limite basta a un pezzo intero secondo il profilo, ma il gioco chiede materiali interi e ne prende di più: decide il costo a
/// schermo, prima del tasto, e non quello del piano.
#[test]
fn the_cost_on_screen_decides_and_not_the_planned_one() {
    for p in games() {
        // 1,07 pezzi: con uno giusto ferma già il piano, e togliere il controllo a schermo non si vedrebbe.
        let limits = Limits { budget: convert(&p, 1.07), max_pieces: 50, min_chance: 0.01, ..Default::default() };
        for seed in 1..4 {
            let case = Case::new(&p, seed, Fault::None, Vec::new());
            let (end, _) = case.start(&limits);
            let spent = total(&case.paid());
            assert!(under(&spent, &limits.budget, None), "{} seme {seed}: {spent:?}", p.id);
            assert!(end == End::Limit && spent.levelings > 0.0, "{} seme {seed}: {end:?} {spent:?}", p.id);
        }
    }
}

/// Il giorno scorre: in nessuna finestra di 24 ore, con ciò che avevano speso gli altri ordini, si passa il limite.
#[test]
fn the_daily_limit_counts_the_other_orders_and_slides() {
    for p in games() {
        let whole = convert(&p, 1.0);
        let day = Day { budget: whole.iter().map(|(k, v)| (k.clone(), v * 2)).collect(), levelings: Some(1.25) };
        let limits = Limits { day: Some(day.clone()), ..free(&p) };
        let start = 100 * 24 * HOUR;
        let half = Bill { cost: convert(&p, 0.5), levelings: 0.5 };
        let old = vec![Paid { at: Some(start - 25 * HOUR), bill: Bill { cost: convert(&p, 9.0), levelings: 9.0 } }, Paid { at: Some(start - 20 * HOUR), bill: half.clone() }];
        for fault in faults() {
            for seed in 1..4 {
                let case = Case::new(&p, seed, fault, old.clone());
                carry(&case, &limits, fault);
                let paid = case.paid();
                let all: Vec<Paid> = old.iter().chain(&paid).cloned().collect();
                for now in paid.iter().filter_map(|x| x.at) {
                    let day_bill = Bill::of_the_day(all.iter().filter(|x| x.at <= Some(now)), now);
                    assert!(under(&day_bill, &day.budget, day.levelings), "{} {fault:?} seme {seed} ora {now}: {day_bill:?}", p.id);
                }
                assert!(fault != Fault::None || total(&paid).levelings > 0.0, "{}: qualcosa si fa", p.id);
            }
        }
        // Una spesa senza ora conta sempre: il limite è già finito, e non si preme.
        let unknown = vec![Paid { at: None, bill: Bill { cost: Cost::new(), levelings: 1.25 } }];
        let case = Case::new(&p, 1, Fault::None, unknown);
        assert_eq!((case.start(&limits).0, case.commits()), (End::Limit, 0), "{}", p.id);
    }
}

#[test]
fn without_any_limit_nothing_is_pressed() {
    for p in games() {
        let case = Case::new(&p, 1, Fault::None, Vec::new());
        let (end, _) = case.start(&free(&p));
        assert!(matches!(&end, End::Doubt(why) if why.contains("nessun limite")), "{end:?}");
        assert_eq!(case.commits(), 0);
        // Un limite su una risorsa che qui non si usa non è un limite.
        let case = Case::new(&p, 1, Fault::None, Vec::new());
        let other = Limits { budget: [("altro".to_owned(), 5)].into(), ..free(&p) };
        assert!(matches!(case.start(&other).0, End::Doubt(_)));
        assert_eq!(case.commits(), 0);
    }
}

#[test]
fn a_piece_counts_only_for_the_part_that_was_paid() {
    for p in games() {
        let rarity = p.rarities.iter().max_by_key(|r| r.id).unwrap();
        let (half, top) = (rarity.steps[1].to, rarity.max_level());
        let (first, rest) = (rarity.leveling(0, half), rarity.leveling(half, top));
        assert!(first > 0.0 && first < 1.0 && (first + rest - 1.0).abs() < 1e-3, "{}: {first} + {rest}", p.id);
        assert_eq!(rarity.leveling(0, top), 1.0);
    }
}

#[test]
fn three_levelings_of_wuthering_waves_are_translated() {
    let [wuwa, ..] = games();
    let cost = convert(&wuwa, 3.0);
    assert_eq!((cost["echo_exp"], cost["shell_credit"], cost["tuner_5"]), (427_800, 72_780, 150));
}

/// Un `limits.json` scritto prima di questi limiti si legge e si riscrive uguale, e una voce nuova fa il giro.
#[test]
fn an_old_file_reads_and_writes_the_same() {
    let old = r#"{"budget":{"echo_exp":428100},"max_pieces":10,"min_chance":0.05}"#;
    let limits: Limits = serde_json::from_str(old).unwrap();
    assert_eq!(serde_json::to_string(&limits).unwrap(), old);
    let new = Limits { unlimited: ["tuner_5".to_owned()].into(), levelings: Some(3.0), day: Some(Day { levelings: Some(1.0), ..Default::default() }), ..limits };
    assert_eq!(serde_json::from_str::<Limits>(&serde_json::to_string(&new).unwrap()).unwrap(), new);
}

/// Un tasto rimasto senza esito in un ordine chiuso a mano conta come speso.
#[test]
fn a_press_never_settled_counts_as_spent() {
    let [p, ..] = games();
    let case = Case::new(&p, 1, Fault::None, Vec::new());
    let limits = Limits { levelings: Some(1.0), ..free(&p) };
    let plan = case.judge().plan(&case.inventory, &limits, &Others::default()).unwrap();
    let mut journal = Journal::new(plan.order(&p.id, case.judge().guide, &limits, false), plan.now);
    let before = case.inventory.gear.iter().find(|g| g.level == 0).unwrap().clone();
    journal.pending = Some(Pending { at: Some(5), act: Act::Level(5), cost: [("echo_exp".to_owned(), 4400)].into(), owned: Cost::new(), before: before.clone() });
    let paid = journal.paid(&p);
    assert_eq!((paid.len(), paid[0].at, paid[0].bill.cost["echo_exp"]), (1, Some(5), 4400));
    assert!(paid[0].bill.levelings > 0.0 && same(&before, &before));
}

/// Tre livellamenti fra cinque personaggi: in tutto restano tre, e i primi in lista ne hanno uno intero.
#[test]
fn levelings_are_shared_without_passing_the_total() {
    let [p, ..] = games();
    let roles = ["a", "b", "c", "d", "e"];
    let mut gear = Vec::new();
    for role in roles {
        gear.extend(bag(&p).into_iter().map(|g| Gear { id: format!("{role}-{}", g.id), name: format!("{role}-{}", g.name), equipped_by: g.equipped_by.map(|_| role.into()), ..g }));
    }
    let guides = roles.iter().map(|r| super::guide(r, "S", &[], &[("crit_rate", 1.0), ("crit_dmg", 1.0)])).collect();
    let catalog = Catalog { guides, ..Default::default() };
    let limits = Limits { levelings: Some(3.0), ..free(&p) };
    let names: Vec<String> = roles.iter().map(|r| r.to_string()).collect();
    let turns = several(&p, &catalog, &super::owning(&roles, gear), &names, &limits, &Others::default(), &Care::default());
    let given: Vec<f64> = turns.iter().map(|t| t.plan.as_ref().unwrap().1.limits.levelings.unwrap()).collect();
    assert_eq!(given[0], 1.0, "{given:?}");
    let used: f64 = turns.iter().map(|t| { let (plan, order) = t.plan.as_ref().unwrap(); plan.tries.iter().map(|x| x.levelings).sum::<f64>().min(order.limits.levelings.unwrap()) }).sum();
    assert!(used > 1.0 && used <= 3.0 + 1e-6, "{used}");
}
