//! Dati finti, solo con `--demo`: costruiti dal profilo che c'è, qualunque gioco sia. Servono a catture e prove.

use std::collections::BTreeMap;

use ludus_gear::catalog::{Arms, CatalogRole};
use ludus_gear::choices::{BASE, Value};
use ludus_gear::cost::{Cost, Source, Step};
use ludus_gear::farm::{Domain, FarmData, Traits};
use ludus_gear::goal::{Base, Bases, SetBase};
use ludus_gear::teams::Team;
use ludus_gear::{Book, Catalog, Gear, GameProfile, Inventory, Role, RoleGuide, Sub, Weapon};
use ludus_proto::{ConsoleState, Status, StreamState};

use crate::command::{Command, Executor, Update};
use crate::data::{GameData, Loaded, default_limits};
use crate::ludusd::Daemon;
use crate::state::{Activity, Attempt, Outcome, Panel, Search};

const NAMES: [&str; 5] = ["Personaggio A", "Personaggio B", "Personaggio C", "Personaggio D", "Personaggio E"];
const SETS: [&str; 4] = ["Set uno", "Set due", "Set tre", "Set quattro"];
const WEAPONS: [&str; 5] = ["Lama lunga", "Lama corta", "Lama storta", "Arco", "Bastone"];

/// Cataloghi, inventario e guide finti per `profile`.
pub fn data(profile: GameProfile) -> GameData {
    let lead = profile.lead.clone();
    let rarity = profile.rarities.iter().max_by_key(|r| r.id).cloned();
    let weights: BTreeMap<String, f64> =
        profile.subs.iter().enumerate().map(|(i, s)| (s.stat.clone(), 1.0 / (1 + i % 5) as f64)).collect();
    let guide = |role: &str| RoleGuide {
        role: role.into(),
        source: "dati di prova".into(),
        sets: vec![SETS[0].into()],
        mains: profile.slots.iter().map(|s| (s.id.clone(), s.mains.iter().take(2).cloned().collect())).collect(),
        weights: weights.clone(),
        weapons: vec!["w0".into(), "w1".into()],
        // Uno ha il suo, uno ha quello di un altro, di uno non si sa.
        leads: if lead.is_some() && role != "r3" { vec!["Pezzo A1".into(), "Pezzo C1".into()] } else { Vec::new() },
        ..Default::default()
    };
    let step = |to, exp, core| Step { to, cost: Cost::from([("exp".into(), exp), ("nucleo".into(), core)]) };
    let tracks = BTreeMap::from([
        ("level".into(), vec![step(40, 9_000, 4), step(60, 21_000, 9), step(90, 64_000, 20)]),
        ("skill".into(), vec![step(5, 3_000, 6), step(10, 12_000, 14)]),
    ]);
    let (mut roles, mut gear) = (Vec::new(), Vec::new());
    for (i, name) in NAMES.iter().enumerate() {
        let id = format!("r{i}");
        let mut read = BTreeMap::from([("level".to_owned(), 90 - 15 * i as u32), ("skill".to_owned(), 10 - i as u32)]);
        // Uno letto a metà, uno di cui si sa solo il nome.
        if i == 3 {
            read.remove("skill");
        }
        if i == 4 {
            read.clear();
        }
        roles.push(Role { id: id.clone(), name: (*name).into(), tracks: read, weapon: (i < 3).then(|| format!("w{}", i + 1)), filled: None });
        for (n, slot) in profile.slots.iter().enumerate().filter(|_| i < 4) {
            let Some(rarity) = &rarity else { break };
            let subs = profile.subs.iter().cycle().skip(i * 2 + n).take(rarity.max_subs.saturating_sub(i / 2));
            gear.push(Gear {
                id: format!("g{i}{n}"),
                name: format!("Pezzo {}{}", char::from(b'A' + i as u8), n + 1),
                set: SETS[usize::from(i + n > 4)].into(),
                slot: slot.id.clone(),
                rarity: rarity.id,
                level: rarity.max_level(),
                main: slot.mains[(i * n) % slot.mains.len()].clone(),
                subs: subs.map(|s| Sub { stat: s.stat.clone(), value: s.tiers[(i + n) % s.tiers.len()].0 }).collect(),
                locked: Some(true),
                discarded: Some(false),
                equipped_by: Some(id.clone()),
                pile: None,
            });
        }
    }
    let source = |place: &str, stamina, per_run| Source { place: place.into(), stamina, per_run };
    let mut resources = BTreeMap::from([("exp".into(), "Esperienza".into()), ("nucleo".into(), "Nucleo raro".into())]);
    resources.extend(default_limits(&profile).budget.into_keys().map(|k| (k.clone(), k)));
    let catalog = Catalog {
        game: profile.id.clone(),
        version: "demo".into(),
        roles: NAMES.iter().enumerate().map(|(i, n)| CatalogRole { id: format!("r{i}"), name: (*n).into(), tracks: tracks.clone() }).collect(),
        weapons: WEAPONS.iter().enumerate().map(|(i, n)| CatalogRole { id: format!("w{i}"), name: (*n).into(), tracks: BTreeMap::new() }).collect(),
        guides: (0..NAMES.len()).map(|i| guide(&format!("r{i}"))).collect(),
        resources,
        sources: BTreeMap::from([
            ("exp".into(), source("Campo d'addestramento", Some(40), Some(8_000.0))),
            ("nucleo".into(), source("Boss settimanale", Some(60), None)),
        ]),
        gear_sets: BTreeMap::new(),
        gear_slots: BTreeMap::new(),
        aliases: Default::default(),
        icons: Default::default(),
        farm: farm(&profile),
        arms: Arms {
            roles: (0..NAMES.len()).map(|i| (format!("r{i}"), "lama".into())).collect(),
            weapons: (0..WEAPONS.len()).map(|i| (format!("w{i}"), if i < 3 { "lama" } else { "altro" }.into())).collect(),
        },
        bases: Some(bases(&profile)),
    };
    // Pezzi liberi, uno mai potenziato ogni due: è su questi che una scelta cambia l'etichetta.
    let spare = gear.iter().enumerate().map(|(n, g)| Gear {
        id: format!("l{n}"),
        name: format!("Pezzo libero {}", n + 1),
        set: SETS[n % SETS.len()].into(),
        level: if n % 2 == 0 { 0 } else { g.level },
        subs: if n % 2 == 0 { Vec::new() } else { g.subs.clone() },
        locked: Some(false),
        equipped_by: None,
        ..g.clone()
    });
    let spare: Vec<Gear> = spare.collect();
    gear.extend(spare);
    let weapons = [("a", 0), ("b", 1), ("c", 2)].map(|(id, n)| Weapon {
        id: id.into(),
        weapon: format!("w{n}"),
        name: WEAPONS[n].into(),
        rarity: None,
        level: Some(60),
        rank: Some(1),
        locked: None,
        worn: Some(n > 0),
    });
    let weapons = weapons.to_vec();
    let inventory = Inventory { roles, roles_complete: true, gear, weapons, resources: BTreeMap::from([("exp".into(), 14_000), ("nucleo".into(), 3)]) };
    // Il primo personaggio ha due modalità, e una scelta già salvata.
    let mut book = Book::default();
    let mut choices = book.now.clone();
    let made = choices.add_mode("r0", "Curatore", BASE).and_then(|mode| {
        choices.set("r0", &mode, Value::Sets(vec![SETS[2].into(), SETS[1].into()]), None)?;
        profile.subs.first().map_or(Ok(()), |s| choices.set("r0", &mode, Value::Weight(s.stat.clone(), 0.1), None))
    });
    debug_assert!(made.is_ok());
    book.commit(choices);
    GameData { profile, dir: Default::default(), catalog: Loaded::Ready(catalog), inventory: Loaded::Ready(inventory), limits: Loaded::Missing, book: Loaded::Ready(book), more: Loaded::Missing, teams: Loaded::Ready(teams()) }
}

/// Una squadra intera e una col sostituto di chi non è cresciuto.
fn teams() -> Vec<Team> {
    let team = |n: u32, seats: &[&[&str]]| Team {
        source: format!("squadra di prova {n}"),
        seats: seats.iter().map(|s| s.iter().map(|r| (*r).to_owned()).collect()).collect(),
    };
    vec![team(1, &[&["r1"], &["r0"], &["r4"]]), team(2, &[&["r2"], &["r4", "r3"], &["r0"]])]
}

/// Basi tonde: bastano a far vedere una soglia raggiunta e una no.
fn bases(profile: &GameProfile) -> Bases {
    let base = |n: f64| Base { base: profile.subs.iter().map(|s| (s.stat.clone(), n * s.max())).collect(), ..Default::default() };
    Bases {
        rarity: profile.rarities.iter().map(|r| r.id).max().unwrap_or(0),
        level: 90,
        roles: (0..NAMES.len()).map(|i| (format!("r{i}"), base(4.0))).collect(),
        weapons: (0..WEAPONS.len()).map(|i| (format!("w{i}"), base(1.0))).collect(),
        sets: SETS.iter().map(|s| ((*s).into(), SetBase::default())).collect(),
        mains: profile.slots.iter().map(|s| (s.id.clone(), s.mains.iter().map(|m| (m.clone(), 20.0)).collect())).collect(),
        ..Default::default()
    }
}

fn farm(profile: &GameProfile) -> FarmData {
    let kinds: Vec<&String> = profile.squad.iter().flat_map(|s| s.duties.keys()).collect();
    let slots: Vec<String> = profile.slots.iter().map(|s| s.id.clone()).collect();
    let domain = |n: usize, name: &str, sets: &[&str]| Domain {
        id: format!("d{n}"),
        name: name.into(),
        energy: 40,
        sets: sets.iter().map(|s| (*s).to_owned()).collect(),
        slots: slots.clone(),
        weak: [("fuoco".into(), 0.6)].into(),
    };
    let traits = |i: usize| Traits { element: ["fuoco", "gelo", "fuoco", "tuono", "gelo"][i % 5].into(), kind: kinds.get(i % kinds.len().max(1)).map(|k| (*k).clone()).unwrap_or_default(), person: format!("p{i}") };
    FarmData {
        domains: vec![domain(0, "Caverna di prova", &SETS[..2]), domain(1, "Rovine di prova", &SETS[2..])],
        traits: (0..NAMES.len()).map(|i| (format!("r{i}"), traits(i))).collect(),
    }
}

/// Una bozza sul personaggio aperto, per le catture: un altro set e la prima secondaria che non conta più.
pub fn draft(panel: &mut Panel) {
    let Some(sheet) = panel.sheet() else { return };
    let set = sheet.sets.options.iter().find(|c| !c.on).map(|c| c.id.clone());
    let stat = sheet.weights.first().map(|w| w.stat.clone());
    set.into_iter().for_each(|s| panel.set(Value::Sets(vec![s])));
    stat.into_iter().for_each(|s| panel.set(Value::Weight(s, 0.0)));
}

/// La ricerca finta in corso sul pezzo più debole.
pub fn search(panel: &Panel) -> Activity {
    let Some((game, weak)) = panel.game.as_ref().and_then(|g| Some((g, g.weakest.first()?))) else { return Activity::Idle };
    let limits = game.limits.clone();
    let quota = [0.42, 0.86, 0.2];
    let spent = limits.budget.iter().zip(quota.iter().cycle()).map(|((k, max), q)| (k.clone(), (*max as f64 * q) as u64)).collect();
    Activity::Search(Box::new(Search {
        role: weak.role.clone(),
        slot: weak.slot.clone(),
        target: weak.score + 5.0,
        piece: Some(Attempt { name: "Pezzo nuovo".into(), to: 15, chance: 0.31 }),
        spent,
        touched: 4,
        limits,
        outcome: None,
    }))
}

pub fn status(paused: bool) -> Daemon {
    Daemon::Up(Box::new(Status {
        version: "demo".into(),
        uptime_s: 5_400.0,
        console: ConsoleState::Ready,
        stream: StreamState::Up,
        screen: None,
        frames: Some(1),
        rec: None,
        paused,
        goal: None,
        stream_error: None,
        mode: None,
        owner: None,
    }))
}

/// Risponde senza toccare nulla.
#[derive(Default)]
pub struct DemoExecutor {
    paused: std::sync::atomic::AtomicBool,
}

impl Executor for DemoExecutor {
    fn run(&self, command: Command, emit: &dyn Fn(Update)) {
        use std::sync::atomic::Ordering::Relaxed;
        match command {
            Command::Pause => self.paused.store(true, Relaxed),
            Command::Resume => self.paused.store(false, Relaxed),
            Command::Stop => {
                self.paused.store(true, Relaxed);
                emit(Update::Activity(Activity::Idle));
            }
            Command::Search { role, slot, target, limits, .. } => emit(Update::Activity(Activity::Search(Box::new(Search {
                role,
                slot,
                target,
                piece: None,
                spent: Cost::new(),
                touched: 0,
                limits,
                outcome: Some(Outcome::NoCandidate),
            })))),
            Command::ReadAll { .. } => emit(Update::Activity(Activity::Reading { done: 2, total: Some(5) })),
            Command::Status => {}
        }
        emit(Update::Daemon(status(self.paused.load(Relaxed))));
    }
}
