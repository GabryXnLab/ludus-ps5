use std::collections::BTreeMap;

use ludus_gear::GameProfile;
use ludus_panel::data::{GameData, Loaded};
use ludus_panel::state::{Activity, Alert, Mood, Plan, Trust};
use ludus_panel::{Command, Daemon, Panel, Update, demo};

fn panel(change: impl FnOnce(&mut GameData)) -> Panel {
    let mut data = demo::data(GameProfile::parse(include_str!("../fixtures/profile.json")).unwrap());
    change(&mut data);
    let mut panel = Panel::default();
    panel.open("prova", Ok(data));
    panel
}

fn inventory(data: &mut GameData) -> &mut ludus_gear::Inventory {
    match &mut data.inventory {
        Loaded::Ready(i) => i,
        _ => unreachable!(),
    }
}

#[test]
fn a_role_never_read_has_no_score_and_comes_last() {
    let panel = panel(|_| {});
    let roles = &panel.game.as_ref().unwrap().roles;
    let last = roles.last().unwrap();
    assert_eq!((last.name.as_str(), last.total, last.growth, last.gear), ("Personaggio E", None, None, None));
    assert!(roles.windows(2).all(|w| w[1].total.is_none() || w[0].total <= w[1].total), "i peggiori per primi");
}

/// Vuoto, non letto e non verificato sono tre cose diverse.
#[test]
fn worn_pieces_tell_empty_from_unread() {
    let worn = |filled: Option<usize>, keep: usize| {
        let panel = panel(|d| {
            d.profile.pieces = 5;
            d.profile.weight_cap = Some(12);
            (4..).zip(&mut d.profile.slots).for_each(|(w, s)| s.weight = w);
            let i = inventory(d);
            i.roles[1].filled = filled;
            let own: Vec<String> = i.gear.iter().filter(|g| g.equipped_by.as_deref() == Some("r1")).map(|g| g.id.clone()).collect();
            i.gear.retain(|g| !own[keep..].contains(&g.id));
        });
        panel.game.unwrap().roles.into_iter().find(|r| r.id == "r1").map(|r| (r.worn, r.worn_short)).unwrap()
    };
    let both = |worn: &str, short: &str| (worn.to_owned(), short.to_owned());
    assert_eq!(worn(Some(1), 1), both("1/5 · costo 4/12 · 4", "1/5 · costo 4/12"));
    assert_eq!(worn(Some(3), 2), both("3/5 · costo 9/12 · 5 4 · 1 non letti", "3/5 · da leggere"));
    assert_eq!(worn(Some(0), 0), both("0/5", "0/5"));
    assert_eq!(worn(None, 1), both("1/5 · costo 4/12 · 4 · resto non letto", "1/5 · da leggere"));
}

/// Lo spazio della riga nella finestra da 480 pixel, misurato su una cattura: oltre, il testo finisce in «…».
#[test]
fn the_lines_of_a_role_fit_the_window() {
    let panel = panel(|d| {
        d.profile.pieces = 5;
        d.profile.weight_cap = Some(12);
        d.profile.slots.iter_mut().for_each(|s| s.weight = 1);
        inventory(d).roles[1].filled = None;
    });
    let row = panel.game.unwrap().roles.into_iter().find(|r| r.id == "r1").unwrap();
    let lines = row.lines();
    assert_eq!(lines[0], row.worn);
    assert!(lines.iter().all(|l| l.chars().count() <= 42), "{lines:?}");
}

#[test]
fn without_a_catalog_growth_and_plan_are_unknown() {
    let mut panel = panel(|d| d.catalog = Loaded::Missing);
    panel.select(Some("r1"));
    let (worn, source) = (panel.worn(), panel.sheet().unwrap().source);
    let detail = panel.detail.unwrap();
    assert_eq!((detail.row.growth, detail.plan, source.as_str()), (None, None, ""));
    assert!(!worn.is_empty() && worn.iter().all(|p| p.score.is_none() && p.main_ok.is_none()));
}

/// A schermo si leggeva «node.1, node.2, node.3…».
#[test]
fn unread_paths_are_counted_and_not_named_by_id() {
    let note = |unread: &[&str]| Plan { needs: vec![], stamina: None, days: None, trust: Trust::AtLeast, unread: unread.iter().map(|s| (*s).to_owned()).collect() }.unread_note();
    assert_eq!(note(&[]), None);
    assert!(note(&["node.1"]).unwrap().starts_with("Un percorso"));
    let two = note(&["node.1", "ability.2"]).unwrap();
    assert!(two.starts_with("2 percorsi") && !two.contains("node"), "{two}");
}

#[test]
fn the_plan_says_how_much_it_can_be_trusted() {
    let plan = |role: &str, change: fn(&mut GameData)| {
        let mut panel = panel(change);
        panel.select(Some(role));
        panel.detail.unwrap().plan.unwrap()
    };
    // Al massimo in tutto: zero giorni è la risposta vera.
    let done = plan("r0", |_| {});
    assert_eq!((done.trust, done.days, done.needs.len()), (Trust::Exact, Some(0.0), 0));
    // Del nucleo non si conosce la resa: il tempo è un minimo.
    let some = plan("r1", |_| {});
    assert_eq!(some.trust, Trust::AtLeast);
    assert!(some.days.unwrap() > 0.0 && some.needs.iter().any(|n| n.stamina.is_none() && n.place.is_some()));
    // Percorso non letto.
    assert_eq!(plan("r3", |_| {}).unread, ["skill"]);
    // Risorse mai lette: «mancano» è l'intero fabbisogno, e lo dice.
    let rough = plan("r1", |d| inventory(d).resources.clear());
    assert_eq!(rough.trust, Trust::Rough);
    assert!(rough.needs.iter().all(|n| !n.owned_known));
    // Nessun percorso letto: né zero energia né zero giorni.
    let blind = plan("r4", |_| {});
    assert_eq!((blind.stamina, blind.days), (None, None));
}

#[test]
fn a_search_starts_from_the_weakest_piece_with_the_current_limits() {
    let mut panel = panel(|_| {});
    panel.game.as_mut().unwrap().limits.max_pieces = 2;
    let weak = panel.game.as_ref().unwrap().weakest[0].clone();
    let Some(Command::Search { role, target, limits, .. }) = panel.search_for(&weak) else { panic!() };
    assert_eq!((role, limits.max_pieces), (weak.role, 2));
    assert!(target > weak.score);
}

#[test]
fn the_headline_never_calls_an_unreachable_ludusd_idle() {
    let mut panel = panel(|_| {});
    assert_eq!(panel.headline().mood, Mood::Unknown);
    panel.apply(Update::Daemon(demo::status(false)));
    assert_eq!(panel.headline().text, "In attesa");
    panel.apply(Update::Activity(demo::search(&panel)));
    let line = panel.headline();
    assert_eq!((line.mood, line.progress), (Mood::Working, Some(50.0 / 120.0)));
    panel.apply(Update::Daemon(Daemon::Unreachable("x".into())));
    assert_eq!((panel.headline().mood, panel.headline().progress), (Mood::Bad, None));
}

#[test]
fn a_new_inventory_refreshes_the_open_role() {
    let mut panel = panel(|_| {});
    panel.select(Some("r4"));
    let mut fresh = panel.game.as_ref().unwrap().data.inventory.ready().unwrap().clone();
    fresh.roles[4].tracks = BTreeMap::from([("level".into(), 90)]);
    panel.apply(Update::Inventory { game: "prova".into(), inventory: Box::new(fresh) });
    let refresh = panel.refresh().unwrap();
    panel.refreshed(refresh.run());
    assert_eq!(panel.detail.unwrap().row.growth, Some(100.0));
    assert_eq!(panel.activity, Activity::Idle);
}

#[test]
fn the_icon_tells_an_error_from_a_missing_ludusd() {
    let mut panel = panel(|_| {});
    panel.apply(Update::Daemon(demo::status(false)));
    let calm = panel.alert();
    assert!(matches!(calm, Alert::Mood(_)), "{calm:?}");
    panel.notice = Some("Comando non riuscito".into());
    assert_eq!(panel.alert(), Alert::Failed);
    panel.apply(Update::Daemon(Daemon::Unreachable("spento".into())));
    assert_eq!(panel.alert(), Alert::Offline, "senza ludusd il resto conta meno");
}

#[test]
fn the_weapon_held_counts_in_growth_and_in_the_plan() {
    let held = |weapon: Option<&str>| {
        let mut panel = panel(|d| {
            let Loaded::Ready(catalog) = &mut d.catalog else { unreachable!() };
            let mut sword = catalog.roles[0].clone();
            (sword.id, sword.tracks) = ("spada".into(), [("weapon".to_owned(), sword.tracks["level"].clone())].into());
            catalog.weapons.push(sword);
            let role = &mut inventory(d).roles[0];
            role.tracks.insert("weapon".into(), 40);
            role.weapon = weapon.map(str::to_owned);
        });
        panel.select(Some("r0"));
        panel.detail.unwrap()
    };
    let (without, with) = (held(None), held(Some("spada")));
    assert_eq!((without.row.growth, without.plan.unwrap().needs.len()), (Some(100.0), 0));
    assert!(with.row.growth.unwrap() < 100.0);
    assert!(!with.plan.unwrap().needs.is_empty());
}

#[test]
fn icons_are_relative_to_the_game_folder_and_a_missing_one_is_none() {
    let panel = panel(|d| {
        d.dir = "/dati/prova".into();
        let Loaded::Ready(catalog) = &mut d.catalog else { unreachable!() };
        catalog.icons.gear.insert("Pezzo A1".into(), "icons/a.webp".into());
    });
    let game = panel.game.as_ref().unwrap();
    assert_eq!(game.icon(|i| &i.gear, "Pezzo A1"), Some("/dati/prova/icons/a.webp".into()));
    assert_eq!(game.icon(|i| &i.gear, "Pezzo A2"), None);
    assert_eq!(game.icon(|i| &i.roles, "Pezzo A1"), None);
}

#[test]
fn the_detail_carries_what_is_needed_to_find_the_icons() {
    let mut panel = panel(|d| {
        let Loaded::Ready(catalog) = &mut d.catalog else { unreachable!() };
        catalog.weapons.push(ludus_gear::catalog::CatalogRole { id: "w".into(), name: "Lama".into(), tracks: BTreeMap::new() });
        inventory(d).roles[1].weapon = Some("w".into());
    });
    panel.select(Some("r1"));
    let worn = panel.worn();
    let detail = panel.detail.unwrap();
    assert_eq!(detail.weapon, Some(("w".into(), "Lama".into())));
    assert!(worn.iter().all(|p| !p.main_id.is_empty()));
    assert!(detail.plan.unwrap().needs.iter().all(|n| !n.id.is_empty()));
}
