use std::collections::BTreeSet;

use ludus_gear::limits::Day;
use ludus_gear::upgrade::Limits;
use ludus_gear::{GameProfile, store};
use ludus_panel::data::Loaded;
use ludus_panel::limits::{Cap, CapRow, grouped, set_cap, set_day_cap, undeclare};
use ludus_panel::{Panel, demo};

const WUWA: &str = include_str!("../../../../games/wuwa/profile.json");
const HSR: &str = include_str!("../../../../games/hsr/profile.json");
const ZZZ: &str = include_str!("../../../../games/zzz/profile.json");

/// Un gioco senza catalogo, così i nomi sono quelli del profilo.
fn panel(profile: &str) -> Panel {
    let mut data = demo::data(GameProfile::parse(profile).unwrap());
    data.catalog = Loaded::Missing;
    let mut panel = Panel::default();
    panel.open("prova", Ok(data));
    panel
}

fn limits(panel: &mut Panel) -> &mut Limits {
    &mut panel.game.as_mut().unwrap().limits
}

fn row(panel: &Panel, id: &str) -> CapRow {
    panel.game.as_ref().unwrap().caps().into_iter().find(|r| r.id == id).unwrap()
}

#[test]
fn every_resource_an_upgrade_costs_has_a_row_in_the_real_games() {
    for (profile, names) in [
        (WUWA, &["Esperienza Echo", "Shell Credit", "Sintonizzatori 3 stelle", "Sintonizzatori 4 stelle", "Sintonizzatori 5 stelle"][..]),
        (HSR, &["Crediti", "Esperienza reliquie"]),
        (ZZZ, &["Dennies", "Esperienza dischi"]),
    ] {
        let mut panel = panel(profile);
        let game = panel.game.as_ref().unwrap();
        let costs: BTreeSet<String> = game.data.profile.rarities.iter().flat_map(|r| &r.steps).flat_map(|s| s.cost.keys().cloned()).collect();
        let rows = game.caps();
        assert_eq!(rows.iter().map(|r| r.id.clone()).collect::<BTreeSet<_>>(), costs);
        assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<BTreeSet<_>>(), names.iter().copied().collect());
        assert!(rows.iter().all(|r| r.top > 0 && r.cap.max().is_none_or(|max| max <= r.top)), "{rows:?}");
        // Anche senza più nessun limite scritto le righe restano tutte, e nessuna passa per «senza limite».
        *limits(&mut panel) = Limits::default();
        let rows = panel.game.as_ref().unwrap().caps();
        assert!(rows.len() == costs.len() && rows.iter().all(|r| (r.cap, r.day) == (Cap::Undeclared, Cap::Undeclared)), "{rows:?}");
    }
}

/// Un tetto, nessun limite per scelta e mai dichiarata sono tre cose diverse, e la terza ferma la spesa.
#[test]
fn a_cap_no_limit_and_undeclared_are_three_different_states() {
    let mut panel = panel(WUWA);
    let cost = |id: &str| [(id.to_owned(), 1)].into();
    assert_eq!((row(&panel, "tuner_5").cap, row(&panel, "tuner_4").cap), (Cap::Max(150), Cap::Undeclared));
    assert!(!limits(&mut panel).names(&cost("tuner_4")));
    set_cap(limits(&mut panel), "tuner_4", None);
    assert_eq!(row(&panel, "tuner_4").cap, Cap::Unlimited);
    assert!(limits(&mut panel).names(&cost("tuner_4")));
    let texts: BTreeSet<String> = [Cap::Max(1500), Cap::Unlimited, Cap::Undeclared].map(Cap::text).into();
    assert!(texts.len() == 3 && texts.contains("1.500"), "{texts:?}");
}

#[test]
fn emptying_a_row_moves_it_to_unlimited_and_a_number_brings_it_back() {
    let mut panel = panel(WUWA);
    let before = limits(&mut panel).clone();
    set_cap(limits(&mut panel), "tuner_5", None);
    let now = limits(&mut panel).clone();
    assert!(now.unlimited.contains("tuner_5") && !now.budget.contains_key("tuner_5"), "{now:?}");
    set_cap(limits(&mut panel), "tuner_5", Some(150));
    assert_eq!(*limits(&mut panel), before);
}

#[test]
fn the_day_has_the_same_three_states() {
    let mut panel = panel(WUWA);
    assert_eq!((row(&panel, "tuner_5").day, row(&panel, "tuner_4").day), (Cap::Unlimited, Cap::Undeclared));
    set_day_cap(limits(&mut panel), "tuner_5", Some(50));
    set_day_cap(limits(&mut panel), "tuner_4", Some(20));
    assert_eq!((row(&panel, "tuner_5").day, row(&panel, "tuner_4").day), (Cap::Max(50), Cap::Max(20)));
    assert_eq!(row(&panel, "tuner_4").cap, Cap::Undeclared, "un tetto al giorno non dichiara la risorsa");
    limits(&mut panel).day.as_mut().unwrap().levelings = Some(2.0);
    for id in ["tuner_5", "tuner_4"] {
        set_day_cap(limits(&mut panel), id, None);
    }
    assert_eq!(limits(&mut panel).day, Some(Day { levelings: Some(2.0), ..Default::default() }), "il resto del giorno resta");
    assert_eq!((row(&panel, "tuner_5").day, row(&panel, "tuner_4").day), (Cap::Unlimited, Cap::Undeclared));
}

/// Una risorsa scritta a mano nei limiti si vede, anche se nessun costo la nomina.
#[test]
fn what_the_file_says_is_never_hidden() {
    let mut panel = panel(ZZZ);
    set_cap(limits(&mut panel), "altro", Some(7));
    assert_eq!((row(&panel, "altro").cap, row(&panel, "altro").top), (Cap::Max(7), 7));
}

#[test]
fn levelings_are_translated_with_the_names_of_the_game() {
    let note = |profile: &str, n: f64| panel(profile).game.unwrap().levelings_note(n);
    assert_eq!(note(WUWA, 3.0), "3 livellamenti = circa 427.800 Esperienza Echo, 72.780 Shell Credit, 150 Sintonizzatori 5 stelle");
    assert!(note(WUWA, 1.0).starts_with("1 livellamento = circa 142.600 Esperienza Echo"));
    assert!(note(HSR, 0.5).starts_with("0,5 livellamenti = circa ") && note(HSR, 0.5).contains(" Crediti, "));
    let zzz = note(ZZZ, 3.0);
    assert!(zzz.contains(" Dennies, ") && zzz.ends_with(" Esperienza dischi"), "{zzz}");
    assert_eq!([0, 999, 1000, 1_234_567].map(grouped), ["0", "999", "1.000", "1.234.567"]);
}

/// Ciò che l'utente ha già sul disco si rilegge e si riscrive uguale.
#[test]
fn a_limits_file_of_today_reads_the_same() {
    let old = r#"{"budget":{"echo_exp":428100,"shell_credit":72780,"tuner_5":150},"max_pieces":10,"min_chance":0.05}"#;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("limits.json");
    std::fs::write(&path, old).unwrap();
    let limits: Limits = store::read(&path).unwrap().unwrap();
    assert_eq!(serde_json::to_string(&limits).unwrap(), old);
    let mut data = demo::data(GameProfile::parse(WUWA).unwrap());
    data.limits = Loaded::Ready(limits.clone());
    let mut panel = Panel::default();
    panel.open("prova", Ok(data));
    assert_eq!(panel.game.unwrap().limits, limits);
}

/// Passando da «nessun limite» a un tetto si parte da almeno un pezzo intero, mai da 0; e si torna a «non dichiarata» senza diventare «nessun limite».
#[test]
fn a_new_cap_starts_from_whole_pieces_and_undeclaring_is_not_unlimited() {
    for profile in [WUWA, HSR, ZZZ] {
        let mut panel = panel(profile);
        let costs: Vec<_> = panel.game.as_ref().unwrap().data.profile.rarities.iter().map(|r| r.cost_from(0)).collect();
        for row in panel.game.as_ref().unwrap().caps() {
            let one = costs.iter().filter_map(|c| c.get(&row.id)).min().unwrap();
            assert!((*one..=row.top).contains(&row.first()) && (*one..=row.top).contains(&row.first_day()), "{row:?}");
            assert!(CapRow { cap: Cap::Max(0), ..row.clone() }.first_day() > 0);
            set_cap(limits(&mut panel), &row.id, None);
            set_day_cap(limits(&mut panel), &row.id, Some(5));
            undeclare(limits(&mut panel), &row.id);
            let now = self::row(&panel, &row.id);
            assert_eq!((now.cap, now.day), (Cap::Undeclared, Cap::Max(5)));
            assert!(!limits(&mut panel).names(&[(row.id.clone(), 1)].into()), "un tetto al giorno non la sblocca");
        }
    }
}
