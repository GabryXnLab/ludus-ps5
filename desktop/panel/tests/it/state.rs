use std::collections::BTreeMap;

use ludus_gear::GameProfile;
use ludus_panel::data::{GameData, Loaded};
use ludus_panel::state::{Activity, Alert, Mood, Trust};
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

#[test]
fn without_a_catalog_growth_and_plan_are_unknown() {
    let mut panel = panel(|d| d.catalog = Loaded::Missing);
    panel.select(Some("r1"));
    let detail = panel.detail.unwrap();
    assert_eq!((detail.row.growth, detail.plan, detail.guide), (None, None, None));
    assert!(detail.pieces.iter().all(|p| p.score.is_none() && p.main_ok.is_none()));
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
    panel.apply(Update::Inventory(Box::new(fresh)));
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
