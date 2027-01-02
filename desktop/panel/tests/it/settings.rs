use std::fs;

use ludus_gear::upgrade::Limits;
use ludus_gear::{Book, Choices, GameProfile, store};
use ludus_panel::data::{GameData, Loaded, Paths};
use ludus_panel::settings::{Row, Saving, Screen, number_step, snap_number};
use ludus_panel::command::{Command, Executor, Live};
use ludus_panel::{Ludusd, Panel, demo};
use ludus_settings::{Kind, Place, Scope, Setting, catalog, parse};
use ludus_tour::Files;
use ludus_gear::tuning;
use serde_json::{Value, json};

const PROFILE: &str = include_str!("../fixtures/profile.json");

struct Home {
    _root: tempfile::TempDir,
    paths: Paths,
}

impl Home {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let paths = Paths { games: root.path().join("games"), data: root.path().join("data/games") };
        fs::create_dir_all(paths.games.join("prova")).unwrap();
        fs::create_dir_all(paths.data.join("prova")).unwrap();
        fs::write(paths.games.join("prova/profile.json"), PROFILE).unwrap();
        Self { _root: root, paths }
    }

    fn file(&self, name: &str) -> std::path::PathBuf {
        self.paths.data.join("prova").join(name)
    }

    /// La finestra appena aperta: tutto ciò che mostra viene dai file.
    fn open(&self) -> Panel {
        let mut panel = Panel::default();
        panel.settings = Some(self.paths.load_settings(None));
        panel.open("prova", self.paths.load("prova"));
        panel
    }

    fn save(&self) -> impl FnOnce(Saving) -> Result<(), String> + '_ {
        |what| self.paths.save_settings(what)
    }

    /// Cambia o ripristina una riga fino al disco, e la rilegge in una finestra nuova.
    fn put(&self, setting: &Setting, value: Option<Value>) -> Row {
        let mut panel = self.open();
        let done = match value {
            Some(value) => panel.set_setting(setting, value, self.save()),
            None => panel.reset_setting(setting, self.save()),
        };
        assert!(done, "{}: {:?}", setting.id, panel.notice);
        self.keep(&mut panel);
        self.open().setting_row(setting).unwrap()
    }

    /// Salva la bozza delle scelte, se c'è.
    fn keep(&self, panel: &mut Panel) {
        if let Some(job) = panel.job() {
            panel.computed(job.run());
            panel.save(|game, book| self.paths.save_choices(game, book));
            assert_eq!(panel.notice, None);
        }
    }

    /// Il campo che `covers` dichiara, letto dal file con il tipo che usa il programma e non con la pagina.
    fn read(&self, setting: &Setting) -> Value {
        let field = setting.covers[0].rsplit('.').next().unwrap();
        let all = match setting.place {
            Place::Choices => json!(Book::load(&self.file("choices.json")).unwrap().unwrap_or_default().now),
            Place::Limits => {
                let profile = GameProfile::parse(PROFILE).unwrap();
                json!(store::read::<Limits>(&self.file("limits.json")).unwrap().unwrap_or_else(|| Limits::usual(&profile)))
            }
            // Ciò che usa la console: il gioco con le modifiche, letto dal suo stesso codice.
            Place::Settings => {
                let files = ludus_tour::Files { games: self.paths.games.join("prova"), data: self.paths.data.join("prova") };
                let profile = files.profile().unwrap();
                return json!([format!("{:?}", profile.tuning), profile]);
            }
            Place::Daemon => unreachable!("la tiene ludusd"),
        };
        all[field].clone()
    }
}

fn entry(id: &str, kind: Value, start: Value, scope: &str) -> Value {
    json!({ "id": id, "name": format!("Voce {id}"), "help": "finta", "kind": kind, "level": "advanced", "scope": scope, "place": "settings",
        "applies": "restart", "source": "prova", "start": start, "covers": ["x#y"] })
}

fn fake() -> Vec<(Setting, Value)> {
    let number = json!({ "type": "number", "min": 1, "max": 9, "unit": "giri" });
    let free = json!({ "type": "number", "min": 1, "max": 9, "unit": "giri", "whole": true, "empty": "nessun limite" });
    let choice = json!({ "type": "choice", "options": [{ "value": "a", "name": "Prima" }, { "value": "b", "name": "Seconda" }] });
    let all = [
        (entry("interruttore", json!({ "type": "switch" }), json!(true), "ludus"), json!(false)),
        (entry("numero", number, json!(2), "game"), json!(2.5)),
        (entry("vuoto", free.clone(), json!(3), "game"), Value::Null),
        (entry("parte_vuoto", free, Value::Null, "ludus"), json!(4)),
        (entry("scelta", choice, json!("a"), "game"), json!("b")),
        (entry("elenco", json!({ "type": "list" }), json!(["x", "y"]), "game"), json!(["y"])),
    ];
    let (entries, values): (Vec<_>, Vec<_>) = all.into_iter().unzip();
    parse(&json!(entries).to_string()).unwrap().into_iter().zip(values).collect()
}

/// Un valore ammesso e diverso da quello di adesso, per ogni tipo.
fn other(setting: &Setting, now: &Value) -> Value {
    match &setting.kind {
        Kind::Switch => json!(now != &json!(true)),
        Kind::Number { min, max, .. } => json!(if now.as_f64() == Some(*max) { *min } else { *max }),
        Kind::Choice { options } => json!(options.iter().find(|o| now != o.value.as_str()).unwrap().value),
        Kind::List { options } if options.is_empty() => json!(["altro"]),
        Kind::List { options } => {
            let has = |o: &&ludus_settings::Choice| now.as_array().unwrap().contains(&json!(o.value));
            json!(options.iter().filter(|o| !has(o)).chain(options.iter().filter(has)).map(|o| &o.value).collect::<Vec<_>>())
        }
        Kind::Text => json!("altro"),
        Kind::Screen { .. } => unreachable!(),
    }
}

/// Il punto 2 di «Il controllo in verify»: se una voce nuova del catalogo non arriva al programma, è rosso qui.
#[test]
fn every_setting_changes_what_the_program_reads_and_comes_back() {
    for setting in tuning::entries(&GameProfile::parse(PROFILE).unwrap(), &catalog()) {
        if setting.place == Place::Daemon {
            continue; // Il giro intero, con un ludusd vero, è in `every_setting_of_ludusd…`.
        }
        let home = Home::new();
        let row = home.open().setting_row(&setting).expect("compare nella pagina");
        assert_eq!(row.broken, None, "{}", setting.id);
        if row.opens().is_some() {
            continue;
        }
        if let Some(declared) = &setting.start {
            assert_eq!(declared, &row.start, "{}: il catalogo e il programma partono da valori diversi", setting.id);
        }
        let (start, value) = (home.read(&setting), other(&setting, &row.start));
        let changed = home.put(&setting, Some(value.clone()));
        assert!(changed.now.mine && changed.now.value.as_f64() == value.as_f64() && changed.text(&value) == changed.text(&changed.now.value), "{changed:?}");
        assert_ne!(home.read(&setting), start, "{}: cambiata, il programma legge lo stesso valore", setting.id);
        let back = home.put(&setting, None);
        assert_eq!((back.now.mine, &back.now.value), (false, &row.start), "{}", setting.id);
        assert_eq!(home.read(&setting), start, "{}: ripristinata, il programma legge altro", setting.id);
    }
}

#[test]
fn a_new_entry_of_any_kind_shows_up_and_works_without_more_code() {
    let home = Home::new();
    let all: Vec<Setting> = catalog().into_iter().chain(fake().into_iter().map(|f| f.0)).collect();
    let page = home.open().settings_page(&all);
    assert_eq!(page.simple.len() + page.advanced.len(), tuning::entries(&GameProfile::parse(PROFILE).unwrap(), &all).len());
    for (setting, value) in fake() {
        assert!(page.advanced.iter().any(|r| r.setting == setting));
        let changed = home.put(&setting, Some(value.clone()));
        assert_eq!((changed.now.value, changed.now.mine, changed.start), (value, true, setting.start.clone().unwrap_or_default()), "{}", setting.id);
    }
    // Ognuna per conto suo: ripristinarne una lascia le altre.
    let (first, rest) = (fake().remove(1).0, fake().split_off(2));
    assert!(!home.put(&first, None).now.mine);
    assert!(rest.iter().all(|(s, v)| home.open().setting_row(s).unwrap().now.value == *v));
    assert!(home.paths.data.with_file_name("settings.json").exists() && home.file("settings.json").exists());
}

#[test]
fn values_are_read_in_words() {
    let home = Home::new();
    let said: Vec<[String; 2]> = fake().iter().map(|(s, v)| home.open().setting_row(s).map(|r| [r.text(&r.start), r.text(v)]).unwrap()).collect();
    let want = [["acceso", "spento"], ["2 giri", "2,5 giri"], ["3 giri", "nessun limite"], ["nessun limite", "4 giri"], ["Prima", "Seconda"], ["x, y", "y"]];
    assert_eq!(said, want.map(|w| w.map(str::to_owned)));
    assert_eq!(home.open().setting_row(&fake()[0].0).unwrap().when(), "vale al riavvio di Ludus");
}

#[test]
fn search_ignores_case_and_accents_and_finds_the_advanced_ones() {
    let mut hidden = fake().remove(0).0;
    (hidden.name, hidden.help) = ("Velocità".into(), "Quanto è rapida la PERCEZIONE.".into());
    let all: Vec<Setting> = catalog().into_iter().chain([hidden]).collect();
    let page = Home::new().open().settings_page(&all);
    let found = |words: &str| page.search(words).iter().map(|r| r.setting.id.clone()).collect::<Vec<_>>();
    for words in ["velocita", "VELOCITÀ", "velocita\u{300}", "percezione", "percezione velocita"] {
        assert_eq!(found(words), ["interruttore"], "{words}");
    }
    assert_eq!(found("energia"), ["battle.energy"]);
    assert_eq!((found("").len(), found("zzz").len()), (tuning::entries(&GameProfile::parse(PROFILE).unwrap(), &all).len(), 0));
}

#[test]
fn a_value_outside_its_limits_is_said_in_words_and_not_written() {
    let home = Home::new();
    let find = |id: &str| catalog().into_iter().chain(fake().into_iter().map(|f| f.0)).find(|s| s.id == id).unwrap();
    for (id, value, file) in [("limits.max_pieces", json!(0), "limits.json"), ("battle.energy", json!(1.5), "choices.json"), ("numero", json!(99), "settings.json")] {
        let (mut panel, setting) = (home.open(), find(id));
        assert!(!panel.set_setting(&setting, value, home.save()));
        assert!(panel.notice.as_ref().unwrap().contains(&setting.name), "{:?}", panel.notice);
        assert!(panel.job().is_none() && !home.file(file).exists() && !panel.setting_row(&setting).unwrap().now.mine, "{id}");
    }
    // Una schermata dice dove andare, anche a chi vuole ripristinarla.
    let (mut panel, budget) = (home.open(), find("limits.budget"));
    assert_eq!(panel.setting_row(&budget).unwrap().opens(), Some("limiti"));
    assert!(!panel.reset_setting(&budget, home.save()) && panel.notice.unwrap().contains("limiti"));
}

#[test]
fn an_unreadable_file_says_so_in_its_row_and_stays_as_it_is() {
    let home = Home::new();
    let all: Vec<Setting> = tuning::entries(&GameProfile::parse(PROFILE).unwrap(), &catalog()).into_iter().chain(fake().into_iter().map(|f| f.0)).filter(|s| s.scope == Scope::Game).collect();
    for name in ["limits.json", "choices.json", "settings.json"] {
        fs::write(home.file(name), "{rotto").unwrap();
    }
    let mut panel = home.open();
    for setting in all.iter().filter(|s| !matches!(s.kind, Kind::Screen { .. })) {
        let row = panel.setting_row(setting).unwrap();
        assert!(row.broken.as_ref().unwrap().contains(".json") && !row.now.mine && row.now.value == row.start, "{row:?}");
        let writes = |_: Saving<'_>| -> Result<(), String> { panic!("non si scrive") };
        assert!(!panel.set_setting(setting, other(setting, &row.start), writes) && !panel.reset_setting(setting, writes));
        assert!(panel.job().is_none());
    }
    for name in ["limits.json", "choices.json", "settings.json"] {
        assert_eq!(fs::read_to_string(home.file(name)).unwrap(), "{rotto");
    }
}

/// Non ancora lette non è «nessuna modifica»: salvare cancellerebbe quelle che ci sono.
#[test]
fn settings_never_read_are_not_written() {
    let mut panel = Panel::default();
    let setting = fake().remove(0).0;
    assert!(panel.setting_row(&setting).unwrap().broken.is_some());
    assert!(!panel.set_setting(&setting, json!(false), |_| panic!("non si scrive")));
    assert!(panel.setting_row(&fake().remove(1).0).is_none(), "senza gioco le sue voci non ci sono");
}

/// Se non si riesce a scrivere, la finestra non finge di averlo fatto.
#[test]
fn a_failed_write_changes_nothing() {
    let home = Home::new();
    let mut panel = home.open();
    for (setting, value) in [(catalog().into_iter().find(|s| s.id == "limits.max_pieces").unwrap(), json!(3)), (fake().remove(1).0, json!(5))] {
        assert!(!panel.set_setting(&setting, value, |_| Err("disco pieno".into())));
        assert_eq!(panel.notice.as_deref(), Some("disco pieno"));
        assert!(!panel.setting_row(&setting).unwrap().now.mine);
    }
}

/// `ludus-tour` legge il tetto con `Files::choices`, che è questo file letto così; da lì in poi lo prova
/// `a_chosen_limit_counts_the_last_day`.
#[test]
fn energy_chosen_in_the_window_is_what_the_battles_read_and_is_one_step_back() {
    let home = Home::new();
    let energy = catalog().into_iter().find(|s| s.id == "battle.energy").unwrap();
    let files = Files { games: home.paths.games.join("prova"), data: home.paths.data.join("prova") };
    let book = || Book::load(&files.data.join("choices.json")).unwrap().unwrap_or_default();
    assert_eq!(home.open().setting_row(&energy).map(|r| r.text(&r.now.value)).as_deref(), Some("nessun limite"));
    home.put(&energy, Some(json!(240)));
    assert_eq!(book().now.energy_limit, Some(240));
    home.put(&energy, Some(json!(120)));
    let mut panel = home.open();
    panel.undo();
    home.keep(&mut panel);
    assert_eq!(book().now.energy_limit, Some(240), "un passo solo");
    home.put(&energy, Some(Value::Null));
    assert_eq!(book().now, Choices::default());
}

#[test]
fn a_choices_file_of_today_reads_the_same() {
    let home = Home::new();
    let old = r#"{"now":{"roles":{"r1":{"modes":{"":{"weights":{"crit":0.5}}}}},"scope":"owned"},"past":[{"scope":"all"}],"future":[]}"#;
    fs::write(home.file("choices.json"), old).unwrap();
    let book = Book::load(&home.file("choices.json")).unwrap().unwrap();
    assert_eq!(serde_json::to_value(&book).unwrap(), serde_json::from_str::<Value>(old).unwrap());
    let energy = catalog().into_iter().find(|s| s.id == "battle.energy").unwrap();
    home.put(&energy, Some(json!(240)));
    let now = Book::load(&home.file("choices.json")).unwrap().unwrap().now;
    assert_eq!(Choices { energy_limit: None, ..now }, book.now, "il resto delle scelte resta");
}

/// I livellamenti hanno accanto ciò che costano.
#[test]
fn levelings_carry_their_translation() {
    let mut panel = Panel::default();
    let data = GameData { catalog: Loaded::Missing, ..demo::data(GameProfile::parse(include_str!("../../../../games/wuwa/profile.json")).unwrap()) };
    panel.open("prova", Ok(data));
    for id in ["limits.levelings", "limits.day_levelings"] {
        let setting = catalog().into_iter().find(|s| s.id == id).unwrap();
        assert_eq!(panel.setting_row(&setting).unwrap().note, None);
        assert!(panel.set_setting(&setting, json!(3), |_| Ok(())));
        assert!(panel.setting_row(&setting).unwrap().note.unwrap().contains("427.800 Esperienza Echo"));
    }
}

/// I conti su pezzi nuovi e il salvataggio di una bozza rifanno il gioco da una copia: le modifiche fatte intanto restano.
#[test]
fn a_change_made_while_computing_is_kept() {
    let (setting, value) = fake().remove(1);
    let mine = |p: &Panel| p.setting_row(&setting).unwrap().now.mine;
    let mut panel = Panel::default();
    panel.open("prova", Ok(demo::data(GameProfile::parse(PROFILE).unwrap())));
    let inventory = Box::new(panel.game.as_ref().unwrap().data.inventory.ready().unwrap().clone());
    panel.apply(ludus_panel::Update::Inventory { game: "prova".into(), inventory });
    let refresh = panel.refresh().unwrap();
    assert!(panel.set_setting(&setting, value, |_| Ok(())));
    panel.refreshed(refresh.run());
    assert!(mine(&panel));
    assert!(panel.reset_setting(&setting, |_| Ok(())));
    panel.set_scope(ludus_gear::choices::Scope::Owned);
    let job = panel.job().unwrap();
    assert!(panel.set_setting(&setting, json!(7), |_| Ok(())));
    panel.computed(job.run());
    panel.save(|_, _| Ok(()));
    assert!(mine(&panel));
}

fn find(id: &str) -> Setting {
    catalog().into_iter().chain(fake().into_iter().map(|f| f.0)).find(|s| s.id == id).unwrap()
}

/// Ogni schermata che il catalogo nomina esiste: altrimenti il suo pulsante non porterebbe da nessuna parte.
#[test]
fn every_screen_of_the_catalog_exists() {
    let views: Vec<String> = catalog().into_iter().filter_map(|s| if let Kind::Screen { view } = s.kind { Some(view) } else { None }).collect();
    assert!(!views.is_empty() && views.iter().all(|v| Screen::of(v).is_some()), "{views:?}");
    assert_eq!(Screen::of("mai vista"), None);
}

/// Si scrive solo al rilascio; se non si può, tornano i limiti di prima e si legge il perché.
#[test]
fn a_dragged_limit_is_written_on_release_or_goes_back() {
    let home = Home::new();
    let mut panel = home.open();
    let pieces = |p: &Panel| p.game.as_ref().unwrap().limits.max_pieces;
    let before = pieces(&panel);
    panel.drag_limits(|l| l.max_pieces = 2);
    panel.drag_limits(|l| l.max_pieces = 3);
    assert!(pieces(&panel) == 3 && !home.file("limits.json").exists());
    assert!(!panel.release_limits(|_| Err("disco pieno".into())));
    assert_eq!(pieces(&panel), before);
    assert!(panel.notice.as_ref().unwrap().contains("disco pieno"));
    panel.drag_limits(|l| l.max_pieces = 4);
    assert!(panel.release_limits(home.save()));
    assert_eq!((pieces(&panel), pieces(&home.open())), (4, 4));
    // Un cursore mai lasciato non entra nella modifica di un'altra riga.
    panel.drag_limits(|l| l.max_pieces = 9);
    assert!(panel.edit_limits(|l| l.min_chance = 0.5, home.save()));
    assert_eq!(pieces(&home.open()), 4);
}

/// Limiti illeggibili: il cursore non li muove nemmeno a schermo.
#[test]
fn unreadable_limits_do_not_follow_the_slider() {
    let home = Home::new();
    fs::write(home.file("limits.json"), "{rotto").unwrap();
    let mut panel = home.open();
    let before = panel.game.as_ref().unwrap().limits.clone();
    panel.drag_limits(|l| l.max_pieces = 2);
    assert!(!panel.release_limits(|_| panic!("non si scrive")));
    assert_eq!(panel.game.as_ref().unwrap().limits, before);
}

#[test]
fn another_game_opened_while_dragging_is_not_touched() {
    let home = Home::new();
    let mut panel = home.open();
    let setting = find("numero");
    panel.drag_limits(|l| l.max_pieces = 2);
    panel.drag_setting(&setting.id, 7.0);
    assert_eq!((panel.dragged("numero"), panel.dragged("altra")), (Some(7.0), None));
    panel.open("altro", home.paths.load("prova"));
    assert_eq!(panel.dragged("numero"), None, "il valore in mano era dell'altro gioco");
    assert!(!panel.release_limits(|_| panic!("non si scrive")));
    assert!(!panel.release_setting(&setting, json!(7), |_| panic!("non si scrive")));
    assert!(!panel.setting_row(&setting).unwrap().now.mine);
}

#[test]
fn a_dragged_setting_is_written_on_release_or_goes_back() {
    let home = Home::new();
    let (mut panel, setting) = (home.open(), find("numero"));
    let now = |p: &Panel| p.setting_row(&setting).unwrap().now.value;
    panel.drag_setting(&setting.id, 7.0);
    assert!(!panel.release_setting(&setting, json!(7), |_| Err("disco pieno".into())));
    assert_eq!((now(&panel), panel.dragged(&setting.id)), (json!(2), None));
    panel.drag_setting(&setting.id, 7.0);
    assert!(panel.release_setting(&setting, json!(7), home.save()));
    assert_eq!(now(&home.open()), json!(7));
}

/// «Nessun limite» → un numero: mai 0, sempre ammesso, e quello consigliato se c'è.
#[test]
fn a_first_number_is_sensible_and_allowed() {
    let home = Home::new();
    let first = |id: &str| home.open().setting_row(&find(id)).unwrap().first_number();
    assert_eq!(first("vuoto"), Some(json!(3)), "il consigliato");
    assert_eq!((first("battle.energy"), first("limits.levelings")), (Some(json!(100)), Some(json!(3.0))));
    for setting in tuning::entries(&GameProfile::parse(PROFILE).unwrap(), &catalog()).iter().chain(fake().iter().map(|f| &f.0)).filter(|s| matches!(s.kind, Kind::Number { .. })) {
        let n = home.open().setting_row(setting).unwrap().first_number().unwrap();
        assert!(n.as_f64() > Some(0.0) && setting.check(&n).is_ok(), "{}: {n}", setting.id);
    }
    assert_eq!(first("interruttore"), None);
}

/// Un valore salvato fuori dai limiti: si dice quale usa davvero il programma, e si può ripristinare.
#[test]
fn a_refused_value_says_what_is_used_and_can_be_reset() {
    let home = Home::new();
    fs::write(home.file("settings.json"), r#"{"numero":{"value":99,"start":2}}"#).unwrap();
    fs::write(home.file("limits.json"), r#"{"budget":{},"max_pieces":80,"min_chance":0.05}"#).unwrap();
    let row = home.open().setting_row(&find("numero")).unwrap();
    assert!(row.resettable() && row.refusal().unwrap().contains("usa il valore consigliato (2 giri)"), "{row:?}");
    let row = home.open().setting_row(&find("limits.max_pieces")).unwrap();
    assert!(row.resettable() && row.refusal().unwrap().contains("usa lo stesso 80 pezzi"), "{:?}", row.refusal());
    for id in ["numero", "limits.max_pieces"] {
        let back = home.put(&find(id), None);
        assert!(!back.resettable() && back.refusal().is_none(), "{back:?}");
    }
    // Un file illeggibile non si ripristina da qui.
    fs::write(home.file("limits.json"), "{rotto").unwrap();
    assert!(!home.open().setting_row(&find("limits.max_pieces")).unwrap().resettable());
}

/// Una voce delle scelte è una bozza: buttata, torna il valore di prima e sul disco non c'è niente.
#[test]
fn a_choice_can_be_thrown_away_before_saving() {
    let home = Home::new();
    let (mut panel, energy) = (home.open(), find("battle.energy"));
    assert!(panel.set_setting(&energy, json!(240), |_| panic!("passa dalla bozza")));
    assert_eq!(panel.setting_row(&energy).unwrap().now.value, json!(240));
    assert!(panel.edit.draft.is_some() && !home.file("choices.json").exists());
    panel.discard();
    assert!(!panel.setting_row(&energy).unwrap().now.mine && panel.edit.draft.is_none());
}

/// Le impostazioni di tutto Ludus illeggibili si vedono anche se nessuna voce le usa ancora.
#[test]
fn an_unreadable_file_of_all_ludus_is_said_when_a_game_opens() {
    let home = Home::new();
    fs::write(home.paths.data.with_file_name("settings.json"), "{rotto").unwrap();
    assert!(home.open().notice.unwrap().contains("settings.json"));
}

/// Le etichette e i voti della finestra seguono un'impostazione appena si rifanno i conti, e tornano com'erano.
#[test]
fn a_changed_setting_is_recounted_away_from_the_window() {
    let mut panel = Panel::default();
    let profile = GameProfile::parse(PROFILE).unwrap();
    panel.open("prova", Ok(ludus_panel::demo::data(profile)));
    let scores = |p: &Panel| format!("{:?}", p.game.as_ref().unwrap().proposals);
    let (before, set) = (scores(&panel), find("score.wrong_main"));
    assert!(panel.refresh().is_none(), "niente da rifare");
    assert!(panel.set_setting(&set, json!(0.05), |_| Ok(())));
    let job = panel.refresh().expect("i conti vanno rifatti");
    // Un altro cambio mentre si calcola non si perde.
    assert!(panel.set_setting(&find("score.wrong_set"), json!(0.1), |_| Ok(())));
    panel.refreshed(job.run());
    let again = panel.refresh().expect("il secondo cambio");
    panel.refreshed(again.run());
    assert!(panel.refresh().is_none());
    let game = panel.game.as_ref().unwrap();
    assert_eq!((game.data.profile.tuning.wrong_main, game.data.profile.tuning.wrong_set), (0.05, 0.1));
    assert_ne!(scores(&panel), before);
    for id in ["score.wrong_main", "score.wrong_set"] {
        assert!(panel.reset_setting(&find(id), |_| Ok(())));
    }
    let job = panel.refresh().unwrap();
    panel.refreshed(job.run());
    assert_eq!(scores(&panel), before);
}

#[test]
fn settings_that_clash_are_refused_before_writing() {
    let home = Home::new();
    fs::write(home.paths.games.join("prova/profile.json"), include_str!("../../../../games/wuwa/profile.json")).unwrap();
    let mut panel = home.open();
    let page = panel.settings_page(&catalog());
    let rows: Vec<Setting> = page.advanced.iter().map(|r| r.setting.clone()).filter(|s| s.id.starts_with("squad.duties.")).collect();
    let done: Vec<bool> = rows.iter().map(|s| panel.set_setting(s, json!(["damage"]), home.save())).collect();
    assert_eq!(done, [false, true, true], "un posto chiede un supporto, e solo la prima classe lo sa fare");
    assert!(panel.notice.as_ref().unwrap().contains("insieme non vanno"));
    assert!(!home.open().setting_row(&rows[0]).unwrap().now.mine);
}

#[test]
fn a_closed_list_says_names_and_what_can_be_added() {
    let home = Home::new();
    fs::write(home.paths.games.join("prova/profile.json"), include_str!("../../../../games/wuwa/profile.json")).unwrap();
    let page = home.open().settings_page(&catalog());
    let row = page.advanced.iter().find(|r| r.setting.id == "squad.seats.2").unwrap();
    assert_eq!(row.text(&row.now.value), "supporto, attacco");
    assert_eq!(row.addable(), Some(vec![("sustain".to_owned(), "cura".to_owned())]));
}

#[test]
fn a_kept_piece_loses_its_label_and_the_rounds_read_it() {
    let home = Home::new();
    let mut panel = Panel::default();
    panel.open("prova", Ok(ludus_panel::demo::data(GameProfile::parse(PROFILE).unwrap())));
    let free = |p: &Panel| p.game.as_ref().unwrap().data.inventory.ready().unwrap().gear.iter().find(|g| g.equipped_by.is_none()).unwrap().clone();
    let gear = free(&panel);
    assert!(panel.keep(&gear.id, true, home.save()));
    assert!(panel.keep(&gear.id, true, home.save()), "due volte è una sola");
    let kept: Vec<ludus_tour::Kept> = store::read(&home.file("kept.json")).unwrap().unwrap();
    assert!(kept.len() == 1 && kept[0].is(&gear));
    let job = panel.refresh().unwrap();
    panel.refreshed(job.run());
    let game = panel.game.as_ref().unwrap();
    assert!(game.keeps(&gear) && game.verdicts.leave.iter().any(|(why, n)| why.contains("scelto tu") && *n == 1));
    let row = game.kept_rows().remove(0);
    assert!(row.found);
    assert!(panel.drop_kept(&row, home.save()) && !panel.drop_kept(&row, home.save()));
    assert!(panel.game.as_ref().unwrap().kept_rows().is_empty());
    fs::write(home.file("kept.json"), "rotto").unwrap();
    assert!(!panel.keep(&gear.id, true, home.save()), "un elenco che non si legge non si sovrascrive");
    assert_eq!(fs::read_to_string(home.file("kept.json")).unwrap(), "rotto");
}

#[test]
fn teams_change_as_a_draft_and_come_back() {
    use ludus_panel::teams::TeamOrigin;
    let mut panel = Panel::default();
    panel.open("prova", Ok(ludus_panel::demo::data(GameProfile::parse(PROFILE).unwrap())));
    let told = panel.team_rows();
    let first = told.iter().find(|t| t.origin == TeamOrigin::Told).unwrap().clone();
    panel.remove_team(&first.key);
    assert!(panel.edit.draft.is_some());
    let find = |p: &Panel| p.team_rows().into_iter().find(|t| t.key == first.key).unwrap();
    assert_eq!((find(&panel).origin, find(&panel).seats), (TeamOrigin::Removed, first.seats.clone()));
    panel.set_team(&first.key, first.ids());
    assert_eq!(panel.team_rows(), told, "rimessa com'era non è una modifica");
    panel.set_team(&first.key, vec![vec![]]);
    assert_eq!((panel.team_rows(), panel.notice.take().is_some()), (told.clone(), true));
    let firsts: Vec<String> = first.ids().into_iter().map(|s| s[0].clone()).rev().collect();
    panel.add_team(firsts.clone());
    assert_eq!(panel.team_rows()[0].origin, TeamOrigin::Mine);
    panel.add_team(firsts);
    assert!(panel.notice.take().unwrap().contains("c'è già"));
    let mine = panel.team_rows()[0].key.clone();
    panel.remove_team(&mine);
    assert_eq!(panel.team_rows(), told);
    // Salvata, si annulla come le altre scelte.
    panel.remove_team(&first.key);
    let job = panel.job().unwrap();
    panel.computed(job.run());
    panel.save(|_, _| Ok(()));
    assert_eq!(find(&panel).origin, TeamOrigin::Removed);
    panel.undo();
    assert_eq!(panel.team_rows(), told);
}

/// Un ludusd vero con una PS5 configurata, e ciò che la finestra gli manda.
fn real_ludusd(dir: &std::path::Path) -> Live {
    let life = serde_json::from_value(json!({ "host": "ps5.test", "nick": "Salotto", "key_file": "/manca" })).unwrap();
    let daemon = ludusd::server::Daemon::new();
    daemon.attach_settings(ludusd::settings::Desk::new(dir.join("settings.json"), Some(&life), None, &|_| None).unwrap()).unwrap();
    let socket = dir.join("s");
    let listener = ludusd::server::bind(&socket).unwrap();
    std::thread::spawn(move || ludusd::server::run(daemon, listener));
    Live { ludusd: Ludusd { socket }, paths: Paths { games: dir.join("g"), data: dir.join("d") }, reading: Default::default(), halt: Default::default() }
}

fn send(live: &Live, panel: &mut Panel, command: Command) {
    let all = std::cell::RefCell::new(Vec::new());
    live.run(command, &|u| all.borrow_mut().push(u));
    all.into_inner().into_iter().for_each(|u| panel.apply(u));
}

#[test]
fn every_setting_of_ludusd_changes_there_and_comes_back() {
    let dir = tempfile::tempdir().unwrap();
    let (live, mut panel) = (real_ludusd(dir.path()), Panel::default());
    let all: Vec<Setting> = catalog().into_iter().filter(|s| s.place == Place::Daemon).collect();
    assert!(panel.setting_row(&all[0]).unwrap().broken.is_some(), "prima della risposta non si sa niente");
    send(&live, &mut panel, Command::Status);
    for setting in &all {
        let before = panel.setting_row(setting).unwrap();
        assert!(before.broken.is_none() && !before.now.mine && before.held.is_none(), "{before:?}");
        assert!(setting.start.as_ref().is_none_or(|s| *s == before.start));
        let value = other(setting, &before.start);
        let ask = panel.ask_setting(setting, Some(value.clone())).expect("si può cambiare");
        send(&live, &mut panel, ask);
        let changed = panel.setting_row(setting).unwrap();
        assert!(changed.now.mine && changed.now.value.as_f64() == value.as_f64() && changed.text(&value) == changed.text(&changed.now.value), "{changed:?} {:?}", panel.notice);
        let ask = panel.ask_setting(setting, None).unwrap();
        send(&live, &mut panel, ask);
        assert_eq!(panel.setting_row(setting).unwrap(), before);
    }
    assert!(panel.safeguards().iter().any(|s| s.value.contains("30 minuti")));
}

#[test]
fn a_ludusd_gone_or_a_variable_in_charge_is_said() {
    let dir = tempfile::tempdir().unwrap();
    let (live, mut panel) = (real_ludusd(dir.path()), Panel::default());
    let walks = find("agent.walks");
    // L'agente legge, e dice che per lui comanda la variabile.
    let held = vec![ludus_proto::settings::Held { setting: "agent.walks".into(), var: "LUDUS_WALK".into(), value: json!(true) }];
    live.ludusd.call(ludus_proto::Command::SettingsList { by: Some(ludus_proto::settings::Reader::Agent), held }).unwrap();
    send(&live, &mut panel, Command::Status);
    let said = panel.setting_row(&walks).unwrap().commanded().unwrap();
    assert!(said.contains("LUDUS_WALK") && said.contains("usa acceso"), "{said}");
    // Un valore rifiutato non parte nemmeno.
    assert!(panel.ask_setting(&find("agent.turns"), Some(json!(0))).is_none() && panel.notice.as_ref().unwrap().contains("da 1 a 500"));
    let gone = Live { ludusd: Ludusd { socket: dir.path().join("niente") }, ..real_ludusd(tempfile::tempdir().unwrap().path()) };
    send(&gone, &mut panel, Command::Status);
    assert_eq!(panel.setting_row(&walks).unwrap().broken.unwrap(), "ludusd non è avviato");
    assert!(panel.ask_setting(&walks, Some(json!(true))).is_none() && panel.safeguards().is_empty());
}

/// La spesa dell'agente, 0,05 $, con un solo «+» diventava 0,6.
#[test]
fn a_step_never_jumps_far_from_the_advice_nor_rounds_it_away() {
    for s in tuning::entries(&GameProfile::parse(PROFILE).unwrap(), &catalog()) {
        let (Kind::Number { min, max, whole, .. }, Some(start)) = (&s.kind, s.start.as_ref().and_then(Value::as_f64)) else { continue };
        let (step, decimals) = number_step(*min, *max, *whole);
        let kept = snap_number(start, *min, *max, *whole, decimals).as_f64().unwrap();
        assert!((kept - start).abs() <= start.abs() * 0.02, "{}: {start} diventa {kept}", s.id);
        assert!(start == 0.0 || step <= start, "{}: un passo è {step}, il consigliato {start}", s.id);
    }
}
