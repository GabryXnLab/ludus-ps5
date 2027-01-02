//! «Da farmare» nella finestra: lo stesso consiglio di `--farm`, coi file veri di una cartella dati, e gli avvisi.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ludus_gear::catalog::CatalogRole;
use ludus_gear::cost::Step;
use ludus_gear::farm::{Domain, FarmData, Traits};
use ludus_gear::goal::{Base, Bases, Crit, GoalGuide, SetBase, Stats};
use ludus_gear::need::{Place, PlaceKind, Play, Reason};
use ludus_gear::swaps::{Aim, Aims, Metric, Seen};
use ludus_gear::total::{Bound, Origin, Shown};
use ludus_gear::{Catalog, GameProfile, Gear, Inventory, Role, RoleGuide, Sub, store};
use ludus_panel::farm::FarmView;
use ludus_panel::need::NeedRow;
use ludus_panel::wanted::{Counsel, CounselView};
use ludus_panel::{Panel, Paths};
use ludus_tour::{Files, tries_line};

const AIX: &str = "Nightmare: Mourning Aix";
const LEVEL: u32 = 80;
const NOW: f64 = 13.0;

fn stats(list: &[(&str, f64)]) -> Stats {
    list.iter().map(|(s, v)| ((*s).to_owned(), *v)).collect()
}

pub(crate) struct Home {
    _dir: tempfile::TempDir,
    pub(crate) paths: Paths,
    pub(crate) game: &'static str,
}

impl Home {
    /// «a» ha solo pezzi finiti senza Crit Rate e ne vuole di più: ha finito i tentativi, e il suo set esce in «Uno». A «b», in build, manca
    /// un set che esce in «Due». «z» non è in build e cerca un set che non esce in nessun dominio. L'utente mette «a» per primo.
    pub(crate) fn new(game: &'static str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths { games: dir.path().join("games"), data: dir.path().join("data") };
        let (games, data) = (paths.games.join(game), paths.data.join(game));
        let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../games").join(game);
        std::fs::create_dir_all(&games).unwrap();
        std::fs::copy(real.join("profile.json"), games.join("profile.json")).unwrap();
        // Nessuna pagina da fotografare: l'inventario è tutto letto.
        let mut shelf: serde_json::Value = serde_json::from_slice(&std::fs::read(real.join("shelf.json")).unwrap()).unwrap();
        shelf["pages"] = serde_json::json!([]);
        store::write(&games.join("shelf.json"), &shelf).unwrap();
        store::write(&data.join("shelf.json"), &serde_json::json!([])).unwrap();
        store::write(&games.join("battle.json"), &serde_json::json!({})).unwrap();

        let profile = GameProfile::parse(&std::fs::read_to_string(games.join("profile.json")).unwrap()).unwrap();
        let slots: Vec<String> = if profile.slots.len() == profile.pieces { profile.slots.iter().map(|s| s.id.clone()).collect() } else { ["cost4", "cost3", "cost3", "cost1", "cost1"].map(String::from).into() };
        let rarity = profile.rarities.iter().max_by_key(|r| r.id).unwrap().clone();
        let main = |slot: &str| profile.slots.iter().find(|s| s.id == slot).unwrap().mains.iter().find(|m| !m.starts_with("crit")).unwrap().clone();
        let rate = profile.subs.iter().find(|s| s.stat == "crit_rate").unwrap().tiers.iter().map(|t| t.0).fold(f64::INFINITY, f64::min);
        // Ogni posto della squadra ha il suo: i primi due sono «a» e «b».
        let rules = profile.squad.clone().unwrap();
        let team: Vec<String> = ["a", "b", "c", "d"].iter().take(rules.seats.len()).map(|s| (*s).to_owned()).collect();
        let kind = |n: usize| rules.duties.iter().find(|(_, all)| all.iter().any(|d| d.does == rules.seats[n].duties[0] && d.wants.is_none())).map(|(k, _)| k.clone()).unwrap();
        let worn = |role: &str| -> Vec<Gear> {
            let piece = |(n, slot): (usize, &String)| {
                let junk = profile.subs.iter().filter(|s| !s.stat.starts_with("crit") && s.stat != main(slot)).take(rarity.max_subs);
                Gear {
                    id: format!("{role}{n}"), name: format!("{role}{n}"), set: "S".into(), slot: slot.clone(), rarity: rarity.id, level: rarity.max_level(), main: main(slot),
                    subs: junk.map(|s| Sub { stat: s.stat.clone(), value: s.tiers[0].0 }).collect(), locked: Some(false), discarded: Some(false), equipped_by: Some(role.into()), pile: None,
                }
            };
            slots.iter().enumerate().map(piece).collect()
        };
        let guide = |role: &str, set: &str| RoleGuide {
            role: role.into(), source: "guida".into(), sets: vec![set.into()], pieces: if profile.lead.is_some() { [(set.to_owned(), profile.pieces)].into() } else { BTreeMap::new() },
            mains: profile.slots.iter().map(|s| (s.id.clone(), vec![main(&s.id)])).collect(), weights: stats(&[("atk_pct", 0.7)]),
            leads: if role == "z" && profile.lead.is_some() { vec![AIX.into()] } else { vec![] }, ..Default::default()
        };
        let mut guides: Vec<RoleGuide> = team.iter().map(|r| guide(r, if r == "b" { "T" } else { "S" })).collect();
        guides[0].weights.insert("crit_rate".into(), 1.0);
        guides.push(guide("z", "W"));
        let all: Vec<&String> = team.iter().collect();
        let tracks = |to: u32| ["level", "weapon"].map(|t| (t.to_owned(), to)).into();
        let domain = |id: &str, name: &str, set: &str| Domain { id: id.into(), name: name.into(), energy: 40, sets: vec![set.into()], slots: profile.slots.iter().map(|s| s.id.clone()).collect(), weak: [("fuoco".to_owned(), 1.0)].into() };
        let base = Base { base: stats(&[("atk", 1000.0), ("crit_rate", NOW), ("crit_dmg", 50.0)]), ..Default::default() };
        let bases = Bases {
            rarity: rarity.id, level: LEVEL, scaled: [("atk".into(), "atk_pct".into())].into(), crit: Some(Crit { rate: "crit_rate".into(), dmg: "crit_dmg".into() }),
            roles: [("a".to_owned(), base)].into(), sets: [("S".into(), SetBase::default())].into(),
            mains: profile.slots.iter().map(|s| (s.id.clone(), s.mains.iter().map(|m| (m.clone(), 20.0)).collect())).collect(), ..Default::default()
        };
        let known = |id: &str| CatalogRole { id: id.into(), name: id.to_uppercase(), tracks: ["level", "weapon"].map(|t| (t.to_owned(), vec![Step { to: LEVEL, cost: BTreeMap::new() }])).into() };
        let wild = [(AIX, "cost4"), ("W1", "cost3"), ("W2", "cost3"), ("W3", "cost1"), ("W4", "cost1")];
        let catalog = Catalog {
            roles: all.iter().map(|r| known(r)).chain([known("z")]).collect(),
            guides,
            bases: Some(bases),
            gear_sets: if profile.lead.is_some() { wild.iter().map(|(n, _)| ((*n).to_owned(), vec!["W".to_owned()])).collect() } else { BTreeMap::new() },
            gear_slots: if profile.lead.is_some() { wild.iter().map(|(n, s)| ((*n).to_owned(), (*s).to_owned())).collect() } else { BTreeMap::new() },
            farm: FarmData { domains: vec![domain("d1", "Uno", "S"), domain("d2", "Due", "T")], traits: team.iter().enumerate().map(|(n, r)| (r.clone(), Traits { element: "fuoco".into(), kind: kind(n), person: r.clone() })).collect() },
            ..Default::default()
        };
        store::write(&data.join("catalog.json"), &catalog).unwrap();
        let goal = |role: &str| GoalGuide { role: role.into(), source: "guida".into(), slots: slots.clone(), ..Default::default() };
        store::write(&data.join("goal_guides.json"), &all.iter().map(|r| goal(r)).chain([goal("z")]).collect::<Vec<_>>()).unwrap();
        let world = Place { kind: PlaceKind::World, id: "w".into(), name: "Mondo".into(), energy: None, play: Play::Owner, yields: None, source: "sito".into(), verified: false };
        store::write(&data.join("places.json"), &BTreeMap::from([(AIX.to_owned(), vec![world])])).unwrap();
        let shown = Shown { total: stats(&[("atk", 2000.0), ("crit_rate", NOW), ("crit_dmg", 50.0)]), base: stats(&[("atk", 1000.0)]) };
        store::write(&data.join("totals.json"), &BTreeMap::from([("a".to_owned(), Seen { read: 1, shown, computed: BTreeSet::new(), worn: worn("a") })])).unwrap();
        let bound = Bound { stat: "crit_rate".into(), min: Some(NOW + rate), max: None, origin: Origin::User, source: "io".into(), firm: true };
        let metric = Metric { scale: "atk".into(), crit_from: None, bonus: Stats::new(), battle: 0.0 };
        let aim = Aim { bounds: vec![bound], wishes: vec![], sets: vec![("S".into(), profile.pieces)], metric, tie: None };
        store::write(&data.join("aims.json"), &Aims { min_gain: 1.0, roles: [("a".to_owned(), aim)].into() }).unwrap();
        let role = |id: &str, to: u32| Role { id: id.into(), name: id.to_uppercase(), tracks: tracks(to), weapon: None, filled: None };
        let gear = team.iter().flat_map(|r| worn(r)).collect();
        store::save(&data.join("inventory.json"), &Inventory { roles: all.iter().map(|r| role(r, LEVEL)).chain([role("z", 10)]).collect(), roles_complete: true, gear, ..Default::default() }).unwrap();
        let home = Self { _dir: dir, paths, game };
        let mut panel = home.open();
        home.edit(&mut panel, |p| p.raise_role("a"));
        home
    }

    fn files(&self) -> Files {
        Files { games: self.paths.games.join(self.game), data: self.paths.data.join(self.game) }
    }

    fn open(&self) -> Panel {
        let mut panel = Panel::default();
        panel.open(self.game, self.paths.load(self.game));
        assert_eq!(panel.notice, None);
        panel
    }

    /// Come la finestra: il calcolo altrove, poi l'avviso sullo schermo.
    fn hunt(&self, panel: &mut Panel) {
        let job = panel.hunt_job().expect("niente da calcolare");
        assert!(panel.hunt_job().is_none(), "uno alla volta");
        panel.hunted(job.run());
        panel.calls_shown(|game, noticed| self.paths.save_noticed(game, noticed));
        assert!(!panel.hunt_stale() && panel.hunt_job().is_none() && panel.notice.is_none(), "{:?}", panel.notice);
    }

    fn edit(&self, panel: &mut Panel, act: impl FnOnce(&mut Panel)) {
        act(panel);
        let job = panel.job().expect("nessuna bozza");
        panel.computed(job.run());
        panel.save(|game, book| self.paths.save_choices(game, book));
        assert_eq!(panel.notice, None);
    }
}

fn counsel(panel: &Panel) -> &CounselView {
    match &panel.game.as_ref().unwrap().counsel {
        Counsel::Ready(view) => view,
        other => panic!("{other:?}"),
    }
}

fn rows(panel: &Panel) -> &[NeedRow] {
    &panel.game.as_ref().unwrap().needs.rows
}

fn next(panel: &Panel) -> Option<String> {
    let FarmView::Rows(rows) = &panel.game.as_ref().unwrap().farm else { panic!() };
    rows.iter().find(|r| r.next).map(|r| r.name.clone())
}

/// Il dominio da fare, uguale per la riga di comando e per la finestra come tutto il resto.
fn check(home: &Home, panel: &Panel) -> Option<String> {
    let wanted = home.files().wanted_pieces().unwrap().1;
    let profile = &panel.game.as_ref().unwrap().data.profile;
    let view = counsel(panel);
    assert_eq!(rows(panel).iter().map(|r| (r.rank, r.key.clone())).collect::<Vec<_>>(), wanted.queue.rows.iter().map(|r| (r.rank, r.key())).collect::<Vec<_>>());
    let tips = wanted.tips.iter().map(|t| (t.sets.clone(), t.roles.clone(), t.place.as_ref().map(ludus_tour::place_line)));
    assert_eq!(view.tips.iter().map(|t| (t.sets.clone(), t.roles.iter().map(|r| r.0.clone()).collect(), t.place.clone())).collect::<Vec<_>>(), tips.collect::<Vec<_>>());
    assert_eq!(view.tries.iter().map(|(r, t)| (r.clone(), t.text.clone())).collect::<BTreeMap<_, _>>(), wanted.tries.iter().map(|(r, t)| (r.clone(), tries_line(profile, t))).collect());
    let told = home.files().farm().unwrap();
    let chosen = told.iter().find(|l| l.ends_with("← da fare")).map(|l| l.split('\t').nth(1).unwrap().to_owned());
    assert_eq!(next(panel), chosen, "{told:?} {:?}", panel.game.as_ref().unwrap().farm);
    chosen
}

/// Il nucleo, la riga di comando e la finestra sugli stessi file.
fn same_as_the_command_line(game: &'static str) {
    let home = Home::new(game);
    let mut panel = home.open();
    assert_eq!((&panel.game.as_ref().unwrap().counsel, next(&panel)), (&Counsel::Computing, None), "finché non si sa dei tentativi non si consiglia");
    home.hunt(&mut panel);
    let check = |panel: &Panel| check(&home, panel);
    // Senza i tentativi il primo sarebbe «Due», per il pezzo che manca a «b».
    assert_eq!(check(&panel).as_deref(), Some("Uno"), "{:?}", counsel(&panel));
    assert!(rows(&panel).iter().any(|r| r.role == "a" && r.key.reason == Reason::Exhausted));

    // Messe da parte le righe di «a», tocca a «b» in tutti e due; riprese, si torna a prima.
    let mine: Vec<_> = rows(&panel).iter().filter(|r| r.role == "a").map(|r| r.key.clone()).collect();
    home.edit(&mut panel, |p| mine.iter().for_each(|k| p.set_aside(k, true)));
    home.hunt(&mut panel);
    assert_eq!(check(&panel).as_deref(), Some("Due"), "{:?} {:?}", counsel(&panel), panel.game.as_ref().unwrap().needs);
    assert_eq!(panel.game.as_ref().unwrap().needs.aside.iter().map(|r| r.key.clone()).collect::<Vec<_>>(), mine);
    home.edit(&mut panel, |p| mine.iter().for_each(|k| p.set_aside(k, false)));
    // «b» sale sopra «a».
    home.edit(&mut panel, |p| ["b", "b"].iter().for_each(|r| p.raise_role(r)));
    home.hunt(&mut panel);
    assert_eq!(check(&panel).as_deref(), Some("Due"));
}

#[test]
fn wuwa_gives_the_advice_of_the_command_line() {
    same_as_the_command_line("wuwa");
}

#[test]
fn hsr_gives_the_advice_of_the_command_line() {
    same_as_the_command_line("hsr");
}

#[test]
fn zzz_gives_the_advice_of_the_command_line() {
    same_as_the_command_line("zzz");
}

/// Fra due personaggi alla pari decide la resa, nella finestra come in `--farm`, e una stima si chiama stima. «Due» dà un pezzo ogni cento battaglie.
#[test]
fn the_yield_picks_the_domain_in_the_window_and_on_the_command_line() {
    for game in ["wuwa", "hsr", "zzz"] {
        let home = Home::new(game);
        home.edit(&mut home.open(), |p| p.unrank_role("a"));
        let path = home.paths.data.join(game).join("catalog.json");
        let mut catalog: Catalog = store::read(&path).unwrap().unwrap();
        let slots = catalog.farm.domains[0].slots.clone();
        catalog.farm.domains[1].slots.truncate(1);
        store::write(&path, &catalog).unwrap();
        let mut panel = home.open();
        home.hunt(&mut panel);
        assert_eq!(check(&home, &panel).as_deref(), Some("Due"), "{game}: senza rese decide la riga più urgente");
        assert!(!counsel(&panel).tips[0].place.as_ref().unwrap().contains("giri"));

        let real: serde_json::Value = serde_json::from_slice(&std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../games").join(game).join("drops.json")).unwrap()).unwrap();
        let farm = |id: &str, pieces: serde_json::Value, slots: &[String]| {
            let p: BTreeMap<_, _> = slots.iter().map(|s| (s.clone(), 1.0 / slots.len() as f64)).collect();
            serde_json::json!({"id": id, "pieces": {"p": pieces, "estimate": true}, "slots": {"p": p}})
        };
        let rare = farm("rara", serde_json::json!({"0": 0.99, "1": 0.01}), &slots[..1]);
        let farms = serde_json::json!([rare, farm("ricca", serde_json::json!({"5": 1.0}), &slots)]);
        store::write(&home.paths.games.join(game).join("drops.json"), &serde_json::json!({"rarity": real["rarity"], "farms": farms, "mains": real["mains"]})).unwrap();
        let mut panel = home.open();
        home.hunt(&mut panel);
        assert_eq!(check(&home, &panel).as_deref(), Some("Uno"), "{game}: {:?}", counsel(&panel));
        let place = counsel(&panel).tips[0].place.clone().unwrap();
        assert!(place.contains("giri") && place.contains("stima"), "{place}");
        assert!(rows(&panel).iter().flat_map(|r| &r.places).any(|p| p.text.contains("giri") && p.text.contains("stima")));
    }
}

fn called(panel: &Panel) -> Vec<(String, String)> {
    panel.calls().iter().map(|r| (r.role.clone(), r.what.clone())).collect()
}

/// Zani (qui «z») non è in build: il consiglio non la conta, la riga e l'avviso sì.
#[test]
fn a_row_that_needs_the_player_calls_once_even_for_who_is_not_in_build() {
    let home = Home::new("wuwa");
    let mut panel = home.open();
    let job = panel.hunt_job().unwrap();
    panel.hunted(job.run());
    let aix = ("z".to_owned(), format!("1 × {AIX}"));
    assert!(called(&panel).contains(&aix) && called(&panel).iter().all(|c| c.0 == "z"), "ciò che Ludus fa da solo non chiama: {:?} {:?}", called(&panel), panel.game.as_ref().unwrap().needs);
    assert!(counsel(&panel).tips.iter().all(|t| t.roles.iter().all(|r| r.0 != "z")));
    // Chiusa prima di mostrarlo: al prossimo avvio si dice ancora. Mostrato, mai più.
    let mut again = home.open();
    home.hunt(&mut again);
    assert!(called(&again).contains(&aix));
    again.dismiss_calls();
    let mut last = home.open();
    home.hunt(&mut last);
    assert!(called(&last).is_empty() && rows(&last).iter().any(|r| r.what == aix.1), "la riga resta, l'avviso no");

    // Trovato il pezzo la riga sparisce; perso, è una riga nuova.
    let path = home.paths.data.join("wuwa/inventory.json");
    let (before, mut found) = (store::load(&path).unwrap().unwrap(), store::load(&path).unwrap().unwrap());
    let like = found.gear[0].clone();
    found.gear.push(Gear { id: "aix".into(), name: AIX.into(), set: "W".into(), equipped_by: None, ..like });
    store::save(&path, &found).unwrap();
    let mut panel = home.open();
    home.hunt(&mut panel);
    assert!(rows(&panel).iter().all(|r| r.what != aix.1) && called(&panel).is_empty());
    store::save(&path, &before).unwrap();
    let mut panel = home.open();
    home.hunt(&mut panel);
    assert_eq!(called(&panel), [aix]);
}

/// Un elenco degli avvisi che non si legge non è vuoto.
#[test]
fn a_broken_list_of_calls_is_told_and_never_overwritten() {
    let home = Home::new("wuwa");
    let path = home.paths.data.join("wuwa/noticed.json");
    std::fs::write(&path, "rotto").unwrap();
    let mut panel = Panel::default();
    panel.open("wuwa", home.paths.load("wuwa"));
    assert!(panel.notice.as_ref().is_some_and(|n| n.contains("noticed.json")), "{:?}", panel.notice);
    let job = panel.hunt_job().unwrap();
    panel.hunted(job.run());
    panel.calls_shown(|_, _| panic!("non si scrive"));
    assert!(panel.calls().is_empty() && !rows(&panel).is_empty());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "rotto");
}

#[test]
fn an_answer_to_an_older_question_is_thrown_away() {
    let home = Home::new("wuwa");
    let mut panel = home.open();
    let old = panel.hunt_job().unwrap();
    panel.edit_limits(|l| l.max_pieces += 1, |_| Ok(()));
    assert!(panel.hunt_job().is_none(), "uno alla volta");
    panel.hunted(old.run());
    assert_eq!(panel.game.as_ref().unwrap().counsel, Counsel::Computing);
    home.hunt(&mut panel);
}
