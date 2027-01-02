//! Dati finti, solo con `--demo`: costruiti dal profilo che c'è, qualunque gioco sia. Servono a catture e prove.

use std::collections::BTreeMap;

use ludus_gear::catalog::{Arms, CatalogRole};
use ludus_gear::choices::{BASE, Value};
use ludus_gear::cost::{Cost, Source, Step, add};
use ludus_gear::farm::{Domain, FarmData, Traits};
use ludus_gear::need::{Place, PlaceKind, Play};
use ludus_tour::Hunt;
use ludus_gear::goal::{Base, Bases, SetBase};
use ludus_gear::teams::Team;
use ludus_gear::improve::Move;
use ludus_gear::raise::{Act, End, Journal, Moved, Spent};
use ludus_gear::{Book, Catalog, Gear, GameProfile, Inventory, Role, RoleGuide, Sub, Weapon};
use ludus_proto::settings::{Held, Safeguard, SettingRow, Settings};
use ludus_proto::{ConsoleState, Status, StreamState};
use ludus_tour::Start;

use crate::command::{Command, Executor, Update};
use crate::data::{GameData, Loaded, default_limits};
use crate::ludusd::Daemon;
use crate::state::{Activity, Panel};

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
    GameData { base: profile.clone(), told: Vec::new(), kept: Loaded::Missing, noticed: Loaded::Missing, profile, dir: Default::default(), catalog: Loaded::Ready(catalog), inventory: Loaded::Ready(inventory), limits: Loaded::Missing, settings: Loaded::Missing, journal: Loaded::Missing, missing: Default::default(), whole: None, hunt: Ok(hunt()), ground: Ok(Default::default()), book: Loaded::Ready(book), more: Loaded::Missing, teams: Loaded::Ready(teams()) }
}

/// Inventario letto per intero, e per un solo nome si sa dove andare.
fn hunt() -> Hunt {
    let place = |id: &str, name: &str, kind, energy, play, verified| Place { kind, id: id.into(), name: name.into(), energy, play, yields: None, source: "guida di prova".into(), verified };
    let places = vec![place("arena", "Arena di prova", PlaceKind::World, None, Play::Owner, false), place("d0", "Caverna di prova", PlaceKind::Domain, Some(40), Play::Auto, true)];
    Hunt { layouts: BTreeMap::new(), places: [("Capo di prova".to_owned(), places)].into(), unread: Some(Vec::new()), fights: true, drops: None }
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

/// I tre stati delle risorse insieme, per le catture: la prima col suo tetto, la seconda senza, le altre non dichiarate. Dove un posto si
/// ripete (wuwa) i pezzi indossati si completano con copie: senza, «Migliora» non propone niente.
pub fn caps(panel: &mut Panel) {
    let role = panel.detail.as_ref().map(|d| d.row.id.clone());
    if let Some(game) = &mut panel.game
        && let Loaded::Ready(inventory) = &mut game.data.inventory
    {
        let worn: Vec<Gear> = inventory.gear.iter().filter(|g| role.is_some() && g.equipped_by == role).cloned().collect();
        let missing = game.data.profile.pieces.saturating_sub(worn.len());
        let copies = worn.iter().rev().cycle().take(missing).enumerate();
        inventory.gear.extend(copies.map(|(n, g)| Gear { id: format!("{}-copia{n}", g.id), ..g.clone() }));
    }
    let ids: Vec<String> = panel.game.iter().flat_map(|g| g.caps()).map(|r| r.id).collect();
    panel.edit_limits(
        |l| {
            ids.iter().skip(1).take(1).for_each(|id| crate::limits::set_cap(l, id, None));
            ids.iter().skip(2).for_each(|id| crate::limits::undeclare(l, id));
        },
        |_| Ok(()),
    );
}

/// Una bozza sul personaggio aperto, per le catture: un altro set e la prima secondaria che non conta più.
pub fn draft(panel: &mut Panel) {
    let Some(sheet) = panel.sheet() else { return };
    let set = sheet.sets.options.iter().find(|c| !c.on).map(|c| c.id.clone());
    let stat = sheet.weights.first().map(|w| w.stat.clone());
    set.into_iter().for_each(|s| panel.set(Value::Sets(vec![s])));
    stat.into_iter().for_each(|s| panel.set(Value::Weight(s, 0.0)));
}

/// Come sarebbe l'ordine proposto sul personaggio aperto, a metà o finito: i primi due pezzi salgono coi costi del profilo.
pub fn journal(panel: &Panel, done: bool) -> Option<Journal> {
    let (Some(Command::Improve { start: Start::New(order), .. }), Some((Ok(offer), _))) = (panel.improve(false), panel.offer()) else { return None };
    let game = panel.game.as_ref()?;
    let (profile, gear) = (&game.data.profile, &game.data.inventory.ready()?.gear);
    let mut journal = Journal::new(order, offer.now);
    for (n, t) in offer.tries.iter().take(offer.fit.min(2)).enumerate() {
        let mut now = gear.iter().find(|g| g.id == t.id)?.clone();
        let steps = &profile.rarity(now.rarity)?.steps;
        let most = if n == 0 || done { steps.len() } else { 2 };
        for step in steps.iter().take(most).filter(|s| s.to > t.level) {
            let before = now.clone();
            now.level = step.to;
            let new = profile.subs.iter().find(|s| now.subs.iter().all(|o| o.stat != s.stat) && s.stat != now.main);
            now.subs.extend(new.filter(|_| now.subs.len() < 5).map(|s| Sub { stat: s.stat.clone(), value: s.tiers[s.tiers.len() / 2].0 }));
            add(&mut journal.spent, &step.cost);
            journal.steps.push(Spent { at: None, act: Act::Level(step.to), cost: step.cost.clone(), before, after: now.clone() });
        }
        if let Some(post) = journal.order.posts.iter().find(|p| done && n == 0 && p.slot == now.slot && p.worn.as_ref() != Some(&now.id)) {
            let instead_of = gear.iter().find(|g| Some(&g.id) == post.worn.as_ref()).cloned();
            let to = Move { role: journal.order.role.clone(), gear: now.id.clone(), slot: now.slot.clone(), replaces: post.worn.clone(), from: None };
            journal.moved.push(Moved { to, gear: now, instead_of });
        }
    }
    if done {
        (journal.after, journal.end) = (Some(offer.now + offer.tries.iter().take(1).map(|t| t.gain).sum::<f64>()), Some(End::Limit));
    }
    Some(journal)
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
        assist: Vec::new(),
    }))
}

/// Le impostazioni di un ludusd di prova, coi valori del catalogo e `mine` sopra.
pub fn settings(mine: &std::collections::BTreeMap<String, serde_json::Value>) -> Settings {
    let rows = ludus_settings::catalog().into_iter().filter(|s| s.place == ludus_settings::Place::Daemon).map(|s| {
        let start = s.start.unwrap_or_else(|| if s.id == "ps5.host" { "192.0.2.10" } else { "PS5-Salotto" }.into());
        let chosen = mine.get(&s.id).filter(|v| **v != start);
        let held = (s.id == "agent.walks").then(|| Held { setting: s.id.clone(), var: "LUDUS_WALK".into(), value: true.into() });
        SettingRow { setting: s.id, value: chosen.unwrap_or(&start).clone(), mine: chosen.is_some(), start: chosen.map(|_| start), advice_was: None, refused: None, held }
    });
    let guard = |name: &str, value: &str, why: &str| Safeguard { name: name.into(), value: value.into(), why: why.into() };
    Settings {
        rows: rows.collect(),
        safeguards: vec![
            guard("Acquisti", "mai senza la tua approvazione", "Sulle schermate di pagamento il tasto X resta bloccato finché non approvi."),
            guard("Riposi della PS5", "almeno 30 minuti fra uno e l'altro, al più 6 in 24 ore", "Accenderla e spegnerla di continuo la consuma."),
        ],
    }
}

/// Risponde senza toccare nulla.
#[derive(Default)]
pub struct DemoExecutor {
    paused: std::sync::atomic::AtomicBool,
    order: std::sync::Mutex<Option<(String, Journal)>>,
    settings: std::sync::Mutex<std::collections::BTreeMap<String, serde_json::Value>>,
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
            // Nessun gioco dietro: l'ordine comincia, e allo stop risulta fermato.
            Command::Improve { game, start: Start::New(order), .. } => {
                let journal = Journal::new(order, 50.0);
                *self.order.lock().unwrap_or_else(|e| e.into_inner()) = Some((game.clone(), journal.clone()));
                emit(Update::Activity(Activity::Improving { stopping: false }));
                emit(Update::Journal { game, journal: Some(Box::new(journal)) });
            }
            Command::Improve { .. } => emit(Update::Refused("Dati di prova: non c'è niente da riprendere".into())),
            Command::CloseOrder { game } => emit(Update::Journal { game, journal: None }),
            Command::Halt => {
                emit(Update::Activity(Activity::Idle));
                if let Some((game, mut journal)) = self.order.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    journal.end = Some(End::Stopped);
                    emit(Update::Journal { game, journal: Some(Box::new(journal)) });
                }
            }
            Command::ReadAll { .. } => emit(Update::Activity(Activity::Reading { done: 2, total: Some(5) })),
            Command::Status => {}
            Command::Setting { setting, value } => {
                let mut mine = self.settings.lock().unwrap_or_else(|e| e.into_inner());
                match value {
                    Some(value) => drop(mine.insert(setting, value)),
                    None => drop(mine.remove(&setting)),
                }
                return emit(Update::Settings(Ok(Box::new(settings(&mine)))));
            }
        }
        emit(Update::Daemon(status(self.paused.load(Relaxed))));
    }
}
