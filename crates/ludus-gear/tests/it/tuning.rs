//! Le scelte di calcolo: senza modifiche tutto è come nei dati del gioco; ogni voce cambiata arriva dove dice.

use ludus_gear::choices::Choices;
use ludus_gear::labels::{Label, Wanted};
use ludus_gear::teams::{chosen, key, Team, BY_HAND};
use ludus_gear::tuning::{entries, start, tuned, Tuning, Undo};
use ludus_gear::{score, weigh, GameProfile, Gear, Inventory, Role};
use ludus_settings::{catalog, Edits, Kind, Place, Scope, Setting};
use serde_json::{json, Value};

const GAMES: [&str; 3] = [include_str!("../../../../games/hsr/profile.json"), include_str!("../../../../games/wuwa/profile.json"), include_str!("../../../../games/zzz/profile.json")];

fn games() -> Vec<GameProfile> {
    GAMES.iter().map(|text| GameProfile::parse(text).unwrap()).collect()
}

fn mine(profile: &GameProfile) -> Vec<Setting> {
    entries(profile, &catalog()).into_iter().filter(|s| s.scope == Scope::Game && s.place == Place::Settings).collect()
}

/// Tutto ciò che una scelta può cambiare.
fn all(profile: &GameProfile) -> (Value, Tuning) {
    (json!(profile), profile.tuning.clone())
}

fn with(profile: &GameProfile, changes: &[(&str, Value)]) -> Result<GameProfile, String> {
    let (entries, mut edits) = (mine(profile), Edits::default());
    for (id, value) in changes {
        let setting = entries.iter().find(|s| s.id == *id).unwrap_or_else(|| panic!("{id}: in questo gioco non c'è"));
        edits.set(setting, &start(profile, setting).unwrap(), value.clone())?;
    }
    tuned(profile, &edits)
}

fn other(setting: &Setting, now: &Value) -> Value {
    match &setting.kind {
        Kind::Switch => json!(now != &json!(true)),
        // Il minimo: un livello o una parte più bassi non mettono mai in contrasto due scelte.
        Kind::Number { min, max, .. } => json!(if now.as_f64() == Some(*min) { *max } else { *min }),
        Kind::Choice { options } => json!(options.iter().find(|o| now != o.value.as_str()).unwrap().value),
        // Una voce in più, o una in meno se ci sono già tutte.
        Kind::List { options } => {
            let has: Vec<&str> = now.as_array().unwrap().iter().filter_map(Value::as_str).collect();
            match options.iter().find(|o| !has.contains(&o.value.as_str())) {
                Some(more) => json!(has.iter().copied().chain([more.value.as_str()]).collect::<Vec<_>>()),
                None => json!(has[1..]),
            }
        }
        Kind::Text | Kind::Screen { .. } => unreachable!(),
    }
}

#[test]
fn without_edits_every_game_is_as_written_and_starts_agree_with_the_catalog() {
    for base in games() {
        assert_eq!(all(&tuned(&base, &Edits::default()).unwrap()), all(&base));
        for setting in mine(&base) {
            let start = start(&base, &setting).unwrap_or_else(|| panic!("{} {}: senza valore iniziale non va mostrata", base.id, setting.id));
            setting.check(&start).unwrap_or_else(|e| panic!("{}: {e}", base.id));
        }
    }
}

/// Rimettere il valore di partenza dopo averne scelto un altro deve ridare il gioco di prima: se il catalogo e [`Tuning`] partissero da
/// numeri diversi, qui si vedrebbe.
#[test]
fn every_entry_reaches_the_program_and_its_start_gives_the_game_back() {
    for base in games() {
        for setting in mine(&base) {
            let first = start(&base, &setting).unwrap();
            let changed = with(&base, &[(&setting.id, other(&setting, &first))]).unwrap();
            assert_ne!(all(&changed), all(&base), "{} {}: cambiata, non cambia niente", base.id, setting.id);
            // Dal gioco cambiato si chiede il valore di prima: `set` non lo scarta come «uguale all'inizio».
            let mut edits = Edits::default();
            edits.set(&setting, &other(&setting, &first), first.clone()).unwrap();
            assert_eq!(all(&tuned(&base, &edits).unwrap()), all(&base), "{} {}: catalogo e programma partono da valori diversi", base.id, setting.id);
        }
    }
}

#[test]
fn only_what_the_game_has_is_offered() {
    let [hsr, wuwa, zzz] = games().try_into().unwrap();
    let ids = |p: &GameProfile| mine(p).into_iter().map(|s| s.id).collect::<Vec<_>>();
    assert!(ids(&wuwa).contains(&"labels.auto_plans".to_owned()) && !ids(&zzz).contains(&"labels.auto_plans".to_owned()));
    assert!(!ids(&hsr).contains(&"labels.discard_below".to_owned()), "dove lo scarto distrugge non si scarta per rarità");
    assert_eq!(ids(&hsr).iter().filter(|i| i.starts_with("squad.seats.")).count(), 4);
    let bare = GameProfile { squad: None, builds: None, ..zzz };
    assert!(!ids(&bare).iter().any(|i| i.starts_with("squad.") || i == "builds.split"));
}

#[test]
fn choices_that_do_not_stand_together_are_refused() {
    let hsr = games().remove(0);
    let none: Vec<(String, Value)> = hsr.squad.as_ref().unwrap().duties.iter().filter(|(_, d)| d.iter().any(|d| d.does == "sustain")).map(|(k, _)| (format!("squad.duties.{k}"), json!(["support"]))).collect();
    let none: Vec<(&str, Value)> = none.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    assert!(with(&hsr, &none).unwrap_err().contains("sustain"), "un posto chiede una cura che nessuno sa più fare");
}

/// «2+2» vale 0,85 e un set sbagliato 0,7: alzando il secondo, il primo non gli resta sotto.
#[test]
fn a_split_set_is_never_worth_less_than_a_wrong_one() {
    let hsr = with(&games()[0], &[("score.wrong_set", json!(0.95))]).unwrap();
    let worths: Vec<f64> = hsr.builds.iter().flat_map(|b| &b.groups).flat_map(|g| &g.plans).map(|p| p.worth).collect();
    assert_eq!(worths, [1.0, 0.95, 1.0]);
}

#[test]
fn a_kept_duty_keeps_its_condition_and_a_new_one_has_none() {
    let hsr = with(&games()[0], &[("squad.duties.Nihility", json!(["support", "sustain"]))]).unwrap();
    let duties = &hsr.squad.unwrap().duties["Nihility"];
    assert_eq!(duties.iter().map(|d| (d.does.as_str(), d.lacks.as_deref())).collect::<Vec<_>>(), [("support", Some("crit_rate")), ("sustain", None)]);
}

#[test]
fn penalties_change_the_score() {
    let (base, guide) = (super::wuwa(), super::dps());
    let wrong = Gear { main: "atk_pct".into(), set: "altro".into(), ..super::echo("x", 25, super::PERFECT) };
    let of = |p: &GameProfile| score::gear(p, &guide, &wrong).unwrap();
    let full = with(&base, &[("score.wrong_main", json!(1)), ("score.wrong_set", json!(1))]).unwrap();
    let (main, set) = (with(&base, &[("score.wrong_main", json!(0.8))]).unwrap(), with(&base, &[("score.wrong_set", json!(0.35))]).unwrap());
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(near(of(&base), of(&full) * 0.4 * 0.7) && near(of(&main), of(&base) * 2.0) && near(of(&set), of(&base) / 2.0));
}

#[test]
fn a_guide_order_weighs_as_chosen() {
    let order: Vec<Vec<String>> = ["a", "b", "c", "d", "e", "f"].map(|s| vec![s.to_owned()]).into();
    let chosen = with(&super::wuwa(), &[("weights.second", json!(0.9)), ("weights.rest", json!(0.1))]).unwrap();
    assert_eq!(weigh::ranked(&chosen.tuning, &order).into_values().collect::<Vec<_>>(), [1.0, 0.9, 0.5, 0.35, 0.1, 0.1]);
}

#[test]
fn without_the_lock_no_piece_is_proposed_for_it() {
    let base = super::wuwa();
    let role = Role { id: "dps".into(), name: "dps".into(), tracks: Default::default(), weapon: None, filled: None };
    let bag = Inventory { roles: vec![role], roles_complete: true, ..Default::default() };
    let judge = |p: &GameProfile| Wanted::new(p, &[super::dps()], &bag, &[]).fresh(p, &super::echo("x", 0, &[]));
    assert_eq!(judge(&base), Label::Lock);
    assert_eq!(judge(&with(&base, &[("labels.lock", json!(false))]).unwrap()), Label::Leave);
}

#[test]
fn tagging_is_a_trial_until_chosen() {
    let base = super::wuwa();
    assert!(!base.tuning.tagging.apply && base.tuning.tagging.most.is_none());
    let t = with(&base, &[("labels.apply", json!("apply")), ("labels.most", json!(30)), ("labels.undo", json!("kept_only"))]).unwrap().tuning.tagging;
    assert_eq!((t.apply, t.most, t.undo), (true, Some(30), Undo::KeptOnly));
}

#[test]
fn a_recommended_team_can_be_changed_removed_or_joined_by_another() {
    let seats = |all: &[&[&str]]| all.iter().map(|s| s.iter().map(|x| x.to_string()).collect()).collect::<Vec<Vec<String>>>();
    let told = [Team { source: "sito".into(), seats: seats(&[&["a", "b"], &["m"]]) }, Team { source: "sito".into(), seats: seats(&[&["c"], &["m"]]) }];
    assert_eq!(chosen(&told, &Choices::default()), told);
    let teams = [(key(&told[0].seats), seats(&[&["a", "z"], &["m"]])), (key(&told[1].seats), vec![]), ("x+y".into(), seats(&[&["x"], &["y"]])), ("sparita".into(), vec![])].into();
    let choices = Choices { teams, ..Default::default() };
    let now = chosen(&told, &choices);
    assert_eq!(now.iter().map(|t| (t.source.as_str(), t.seats.clone())).collect::<Vec<_>>(), [(BY_HAND, seats(&[&["a", "z"], &["m"]])), (BY_HAND, seats(&[&["x"], &["y"]]))]);
    // Un aggiornamento che cambia solo i sostituti trova ancora la modifica.
    let fresh = [Team { source: "sito".into(), seats: seats(&[&["a", "nuovo"], &["m"]]) }];
    assert_eq!(chosen(&fresh, &choices)[0].seats, seats(&[&["a", "z"], &["m"]]));
}
