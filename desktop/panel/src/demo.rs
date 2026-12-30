//! Dati finti, solo con `--demo`: costruiti dal profilo che c'è, qualunque gioco sia. Servono a catture e prove.

use std::collections::BTreeMap;

use ludus_gear::catalog::CatalogRole;
use ludus_gear::cost::{Cost, Source, Step};
use ludus_gear::{Catalog, Gear, GameProfile, Inventory, Role, RoleGuide, Sub};
use ludus_proto::{ConsoleState, Status, StreamState};

use crate::command::{Command, Executor, Update};
use crate::data::{GameData, Loaded, default_limits};
use crate::ludusd::Daemon;
use crate::state::{Activity, Attempt, Outcome, Panel, Search};

const NAMES: [&str; 5] = ["Personaggio A", "Personaggio B", "Personaggio C", "Personaggio D", "Personaggio E"];
const SETS: [&str; 2] = ["Set uno", "Set due"];

/// Cataloghi, inventario e guide finti per `profile`.
pub fn data(profile: GameProfile) -> GameData {
    let rarity = profile.rarities.iter().max_by_key(|r| r.id).cloned();
    let weights: BTreeMap<String, f64> =
        profile.subs.iter().enumerate().map(|(i, s)| (s.stat.clone(), 1.0 / (1 + i % 5) as f64)).collect();
    let guide = |role: &str| RoleGuide {
        role: role.into(),
        source: "dati di prova".into(),
        sets: vec![SETS[0].into()],
        mains: profile.slots.iter().map(|s| (s.id.clone(), s.mains.iter().take(2).cloned().collect())).collect(),
        weights: weights.clone(),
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
        roles.push(Role { id: id.clone(), name: (*name).into(), tracks: read, weapon: None, filled: None });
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
        weapons: Vec::new(),
        guides: (0..NAMES.len()).map(|i| guide(&format!("r{i}"))).collect(),
        resources,
        sources: BTreeMap::from([
            ("exp".into(), source("Campo d'addestramento", Some(40), Some(8_000.0))),
            ("nucleo".into(), source("Boss settimanale", Some(60), None)),
        ]),
        gear_sets: BTreeMap::new(),
        icons: Default::default(),
        bases: None,
    };
    let inventory = Inventory { roles, roles_complete: true, gear, resources: BTreeMap::from([("exp".into(), 14_000), ("nucleo".into(), 3)]) };
    GameData { profile, dir: Default::default(), catalog: Loaded::Ready(catalog), inventory: Loaded::Ready(inventory), limits: Loaded::Missing }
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
