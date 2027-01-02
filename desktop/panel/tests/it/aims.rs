//! Gli obiettivi nella finestra, dai file fino alle frasi.

use std::collections::{BTreeMap, BTreeSet};

use ludus_gear::aims::Range;
use ludus_gear::goal::{Base, Bases, Crit, SetBase, Stats};
use ludus_gear::swaps::Seen;
use ludus_gear::total::Shown;
use ludus_gear::{Catalog, GameProfile, Gear, Inventory, Role, RoleGuide, Sub, store};
use ludus_panel::aims::{AimRow, AimState, Kind, Told, VerdictView, Whose, odds};
use ludus_panel::{Panel, Paths, demo};

const PROFILE: &str = include_str!("../../../../games/wuwa/profile.json");

fn stats(list: &[(&str, f64)]) -> Stats {
    list.iter().map(|(s, v)| ((*s).to_owned(), *v)).collect()
}

fn bases() -> Bases {
    let profile = GameProfile::parse(PROFILE).unwrap();
    let mut mains: BTreeMap<String, Stats> = profile.slots.iter().map(|s| (s.id.clone(), s.mains.iter().map(|m| (m.clone(), 20.0)).collect())).collect();
    for (slot, known) in [("cost4", stats(&[("crit_rate", 22.0), ("crit_dmg", 44.0)])), ("cost3", stats(&[("spectro", 30.0)])), ("cost1", stats(&[("atk_pct", 18.0)]))] {
        mains.entry(slot.into()).or_default().extend(known);
    }
    let own = Base { base: stats(&[("atk", 774.0), ("crit_rate", 13.0), ("crit_dmg", 150.0)]), ..Default::default() };
    Bases {
        rarity: 5,
        level: 90,
        scaled: [("atk".into(), "atk_pct".into())].into(),
        crit: Some(Crit { rate: "crit_rate".into(), dmg: "crit_dmg".into() }),
        roles: ["a", "b"].map(|r| (r.to_owned(), own.clone())).into(),
        sets: [("S".into(), SetBase::default())].into(),
        mains,
        ..Default::default()
    }
}

/// Cinque pezzi che stanno insieme; `rate` = la Crit Rate di ognuno, zero = non ce l'ha.
fn five(by: Option<&str>, tag: &str, main: &str, level: u32, rate: [f64; 5]) -> Vec<Gear> {
    let posts = [("cost4", main), ("cost3", "spectro"), ("cost3", "spectro"), ("cost1", "atk_pct"), ("cost1", "atk_pct")];
    let one = |(n, (slot, main)): (usize, (&str, &str))| {
        let junk = [("def", 40.0), ("hp", 320.0), ("def_pct", 8.1), ("heavy", 6.4), ("skill", 6.4)];
        let subs = [("crit_rate", rate[n])].into_iter().filter(|s| s.1 > 0.0).chain(junk).take(if level > 0 { 5 } else { 0 });
        Gear {
            id: format!("{tag}{n}"), name: format!("{tag}{n}"), set: "S".into(), slot: slot.into(), rarity: 5, level, main: main.into(),
            subs: subs.map(|(s, v)| Sub { stat: s.into(), value: v }).collect(), locked: Some(false), discarded: Some(false), equipped_by: by.map(Into::into), pile: None,
        }
    };
    posts.into_iter().enumerate().map(one).collect()
}

struct Home {
    _dir: tempfile::TempDir,
    paths: Paths,
}

impl Home {
    /// Ann ha 73,7 di Crit Rate letta nel gioco, Bea 13. Liberi: cinque pezzi mai potenziati, e con `ready` uno finito.
    fn new(ready: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths { games: dir.path().join("games"), data: dir.path().join("data") };
        let (games, data) = (paths.games.join("wuwa"), paths.data.join("wuwa"));
        std::fs::create_dir_all(&games).unwrap();
        std::fs::write(games.join("profile.json"), PROFILE).unwrap();
        let told = serde_json::json!({"thresholds": [
            {"role": "a", "stat": "crit_dmg", "min": 140.0, "source": "sito"},
            {"role": "a", "stat": "atk", "min": 5000.0, "source": "sito", "battle": true},
        ]});
        store::write(&games.join("thresholds.json"), &told).unwrap();
        let guide = |role: &str| RoleGuide {
            role: role.into(),
            sets: vec!["S".into()],
            pieces: [("S".to_owned(), 5)].into(),
            mains: [("cost4", vec!["crit_rate", "crit_dmg"]), ("cost3", vec!["spectro"]), ("cost1", vec!["atk_pct"])].map(|(s, m)| (s.to_owned(), m.into_iter().map(String::from).collect())).into(),
            weights: stats(&[("crit_rate", 1.0), ("crit_dmg", 0.9), ("atk_pct", 0.7)]),
            ..Default::default()
        };
        let role = |id: &str, name: &str| Role { id: id.into(), name: name.into(), tracks: [("level".to_owned(), 90)].into(), weapon: None, filled: Some(5) };
        let (ann, bea) = (five(Some("a"), "ann", "crit_rate", 25, [7.5, 8.1, 8.7, 6.9, 7.5]), five(Some("b"), "bea", "crit_dmg", 25, [0.0; 5]));
        let total = |rate, dmg| Shown { total: stats(&[("atk", 1052.0), ("crit_rate", rate), ("crit_dmg", dmg)]), base: stats(&[("atk", 774.0)]) };
        let seen = |shown, worn: &[Gear]| Seen { read: 1, shown, computed: BTreeSet::new(), worn: worn.to_vec() };
        let totals: BTreeMap<_, _> = [("a", seen(total(73.7, 150.0), &ann)), ("b", seen(total(13.0, 194.0), &bea))].into();
        store::write(&data.join("totals.json"), &totals).unwrap();
        store::write(&data.join("catalog.json"), &Catalog { guides: ["a", "b"].map(guide).into(), bases: Some(bases()), ..Default::default() }).unwrap();
        let mut gear = [ann, bea, five(None, "new", "crit_dmg", 0, [0.0; 5])].concat();
        if ready {
            gear.extend(five(None, "ready", "crit_rate", 25, [7.5; 5]).into_iter().take(1));
        }
        store::save(&data.join("inventory.json"), &Inventory { roles: vec![role("a", "Ann"), role("b", "Bea")], roles_complete: true, gear, ..Default::default() }).unwrap();
        Self { _dir: dir, paths }
    }

    fn open(&self, role: &str) -> Panel {
        let mut panel = Panel::default();
        panel.open("wuwa", self.paths.load("wuwa"));
        panel.open_aims(role);
        settle(&mut panel);
        panel
    }
}

/// Ciò che la finestra fa su altri fili: il verdetto, che non aspetta l'effetto della bozza, e poi quello.
fn settle(panel: &mut Panel) {
    let effect = panel.job();
    let job = panel.aim_job().unwrap_or_else(|| panic!("nessun verdetto da calcolare: {:?}", panel.notice));
    assert!(panel.aim_job().is_none(), "uno alla volta");
    panel.aimed(job.run());
    effect.into_iter().for_each(|job| _ = panel.computed(job.run()));
    assert!(panel.aim_job().is_none() && panel.aims().is_some_and(|a| !a.1), "ora è aggiornato");
}

fn told(panel: &Panel) -> &Told {
    panel.aims().unwrap().0.unwrap()
}

fn verdict(panel: &Panel) -> &VerdictView {
    told(panel).verdict.as_ref().unwrap()
}

fn row<'a>(panel: &'a Panel, stat: &str) -> &'a AimRow {
    told(panel).rows.iter().find(|r| r.stat == stat).unwrap_or_else(|| panic!("{stat}: {:?}", told(panel).rows))
}

fn least(min: f64) -> Range {
    Range { min: Some(min), max: None }
}

fn ask(panel: &mut Panel, stat: &str, range: Range) {
    panel.set_aim(stat, true, range);
    assert_eq!(panel.notice, None);
    settle(panel);
}

#[test]
fn every_verdict_has_its_sentence() {
    let home = Home::new(true);
    let mut ann = home.open("a");
    assert_eq!((verdict(&ann).kind, verdict(&ann).text.as_str()), (Kind::Already, "Ce l'hai già: Crit. DMG 150 %, Crit. Rate 73,7 %."));
    ask(&mut ann, "crit_rate", least(90.0));
    let v = verdict(&ann);
    let f = v.forecast.as_ref().unwrap();
    assert!(v.kind == Kind::Upgrading && v.may_spend && v.text.starts_with("Potenziando: circa 6 volte su 10 ci arrivi con questi materiali ("), "{}", v.text);
    assert!(!f.pieces.is_empty() && !f.costs.is_empty() && f.costs.iter().all(|c| c.mean <= c.unlucky && c.owned.is_none()), "{f:?}");
    ask(&mut ann, "crit_rate", least(105.0));
    assert!(verdict(&ann).kind == Kind::Unlikely && verdict(&ann).text.starts_with("Quasi impossibile: "), "{}", verdict(&ann).text);
    ask(&mut ann, "crit_rate", least(150.0));
    assert_eq!(verdict(&ann).text, "Non si può: il massimo di Crit. Rate è 109,5 %, non bastano nemmeno i pezzi perfetti. Il più vicino: Crit. DMG almeno 140 %, Crit. Rate almeno 109,5 %.");
    assert_eq!(verdict(&ann).kind, Kind::Impossible);

    let mut bea = home.open("b");
    ask(&mut bea, "crit_rate", least(42.0));
    let v = verdict(&bea);
    assert_eq!((v.kind, v.text.as_str()), (Kind::Owned, "Si può fare coi pezzi che hai: 1 scambio. Crit. Rate da 13 % a 42,5 %."));
    assert!(v.swaps.len() == 1 && v.swaps[0].into.id == "ready0" && v.swaps[0].out.as_ref().is_some_and(|g| g.id == "bea0") && v.swaps[0].from.is_none());
    ask(&mut bea, "energy", least(100.0));
    assert!(verdict(&bea).kind == Kind::Unknown && verdict(&bea).text.starts_with("Non lo so ancora: nel totale manca "), "{}", verdict(&bea).text);
}

#[test]
fn requests_that_exclude_each_other_offer_a_compromise_ready_to_take() {
    let home = Home::new(true);
    let mut ann = home.open("a");
    ask(&mut ann, "crit_rate", least(100.0));
    ask(&mut ann, "crit_dmg", least(300.0));
    let v = verdict(&ann);
    assert!(v.text.contains("insieme non stanno. Il più vicino: ") && v.text.contains("; oppure ") && v.offers.len() == 2, "{v:?}");
    assert!(v.offers.iter().all(|o| o.verdict.starts_with("Quasi impossibile")), "{:?}", v.offers);
    let at = v.offers.iter().position(|o| o.text.contains("Crit. Rate almeno 100 %")).unwrap();
    ann.take_offer(at);
    settle(&mut ann);
    assert!(verdict(&ann).kind != Kind::Impossible, "{}", verdict(&ann).text);
    assert_eq!(row(&ann, "crit_rate").least.as_ref().unwrap().value, 100.0);
    let dmg = row(&ann, "crit_dmg").least.as_ref().unwrap();
    assert!(dmg.value < 300.0 && dmg.whose == Whose::Yours);
}

#[test]
fn lending_changes_the_answer_only_when_allowed() {
    let home = Home::new(false);
    let mut bea = home.open("b");
    ask(&mut bea, "crit_rate", least(42.0));
    assert_ne!(verdict(&bea).kind, Kind::Owned, "{}", verdict(&bea).text);
    bea.change_others(|o| o.take = true);
    assert!(bea.aims().unwrap().1, "quello di prima resta, segnato come vecchio");
    settle(&mut bea);
    let v = verdict(&bea);
    assert!(v.kind == Kind::Owned && v.swaps.iter().any(|s| s.from == Some(("a".into(), "Ann".into()))), "{v:?}");
    bea.change_others(|o| _ = o.spare.insert("a".into()));
    settle(&mut bea);
    assert_ne!(verdict(&bea).kind, Kind::Owned);
}

/// Se basta un pezzo libero, agli altri non si toglie niente.
#[test]
fn a_free_piece_comes_before_a_lent_one() {
    let home = Home::new(true);
    let mut bea = home.open("b");
    bea.change_others(|o| o.take = true);
    ask(&mut bea, "crit_rate", least(42.0));
    assert!(verdict(&bea).kind == Kind::Owned && verdict(&bea).swaps.iter().all(|s| s.from.is_none()));
}

#[test]
fn each_value_says_whose_it_is_and_goes_back() {
    let home = Home::new(true);
    let mut ann = home.open("a");
    let whose = |p: &Panel, stat: &str| row(p, stat).least.as_ref().unwrap().whose.clone();
    assert_eq!(whose(&ann, "crit_dmg"), Whose::Guide("sito".into()));
    assert!(matches!(whose(&ann, "crit_rate"), Whose::Rule(_)));
    let before = told(&ann).clone();
    assert!(before.battle.len() == 1 && before.battle[0].contains("almeno 5.000"), "{:?}", before.battle);
    assert!(before.more.iter().any(|m| m.0 == "atk") && !before.more.iter().any(|m| m.0 == "crit_rate"));
    ask(&mut ann, "crit_dmg", Range { min: Some(145.0), max: Some(200.0) });
    let r = row(&ann, "crit_dmg");
    assert!(r.least.iter().chain(&r.most).all(|e| e.whose == Whose::Yours) && r.start.as_deref() == Some("almeno 140 %"), "{r:?}");
    ann.reset_aim("crit_dmg");
    settle(&mut ann);
    assert_eq!(*told(&ann), before);
    // Tolta, non torna; rimesso tutto, sì.
    ask(&mut ann, "crit_dmg", Range::default());
    assert!(!told(&ann).rows.iter().any(|r| r.stat == "crit_dmg"));
    ann.reset_aims();
    settle(&mut ann);
    assert_eq!(*told(&ann), before);
}

#[test]
fn a_wish_does_not_decide_and_says_if_it_is_met() {
    let home = Home::new(true);
    let mut bea = home.open("b");
    ask(&mut bea, "crit_rate", least(42.0));
    bea.set_aim("crit_dmg", false, least(180.0));
    settle(&mut bea);
    let wish = row(&bea, "crit_dmg").clone();
    assert!(!wish.must && wish.met == Some(true) && wish.then == Some(false) && verdict(&bea).kind == Kind::Owned, "{wish:?}");
    bea.set_must("crit_dmg", true);
    settle(&mut bea);
    assert!(row(&bea, "crit_dmg").must && told(&bea).rows.len() == 2 && verdict(&bea).kind != Kind::Owned);
    let order = |p: &Panel| told(p).rows.iter().map(|r| r.stat.clone()).collect::<Vec<_>>();
    assert_eq!(order(&bea), ["crit_rate", "crit_dmg"], "chi arriva dopo conta meno");
    bea.move_aim("crit_dmg", true, true);
    settle(&mut bea);
    assert_eq!(order(&bea), ["crit_dmg", "crit_rate"]);
    bea.reset_aim("crit_dmg");
    settle(&mut bea);
    assert_eq!(order(&bea), ["crit_rate"]);
    assert_eq!(bea.choices().mode("b", "").unwrap().aim, Default::default(), "non resta un ordine che nessuno ha scelto");
}

#[test]
fn an_old_answer_is_marked_and_one_for_a_closed_page_is_dropped() {
    let home = Home::new(true);
    let mut ann = home.open("a");
    ann.change_others(|o| o.take = true);
    let old = ann.aim_job().unwrap();
    ann.change_others(|o| o.take = false);
    ann.aimed(old.run());
    assert!(ann.aims().unwrap().1 && ann.aim_job().is_some(), "è di una domanda già cambiata");
    let mut ann = home.open("a");
    ann.change_others(|o| o.take = true);
    let lost = ann.aim_job().unwrap();
    ann.close_aims();
    ann.open_aims("a");
    let new = ann.aim_job().expect("la pagina riaperta non aspetta quella di prima");
    ann.aimed(lost.run());
    assert!(ann.aims().is_none());
    ann.aimed(new.run());
    assert!(ann.aims().is_some_and(|a| !a.1));
    ann.open_aims("b");
    assert!(ann.aims().is_none(), "la risposta di un altro personaggio non si mostra");
}

#[test]
fn a_change_shows_its_effect_before_saving_and_a_bad_one_is_refused() {
    let home = Home::new(true);
    let mut ann = home.open("a");
    ann.set_aim("crit_rate", true, Range { min: Some(80.0), max: Some(70.0) });
    assert!(ann.notice.take().is_some_and(|n| n.contains("supera il massimo")) && ann.edit.draft.is_none());
    ask(&mut ann, "crit_rate", least(80.0));
    assert!(ann.edit.draft.as_ref().unwrap().effect().is_some() && ann.can_save());
    assert!(!home.paths.data.join("wuwa/choices.json").exists());
    ann.save(|id, book| home.paths.save_choices(id, book));
    settle(&mut ann);
    assert_eq!(row(&ann, "crit_rate").least.as_ref().unwrap().value, 80.0);
    assert_eq!(row(&home.open("a"), "crit_rate").least.as_ref().unwrap().value, 80.0);
}

/// Una statistica che la schermata non mostrava è calcolata anche dentro un totale letto.
#[test]
fn a_computed_number_is_never_told_as_read() {
    let home = Home::new(true);
    let path = home.paths.data.join("wuwa/totals.json");
    let mut totals: BTreeMap<String, Seen> = store::read(&path).unwrap().unwrap();
    totals.values_mut().for_each(|s| s.computed = ["crit_rate".to_owned()].into());
    store::write(&path, &totals).unwrap();
    let panel = home.open("a");
    let states = &panel.game.as_ref().unwrap().aims;
    assert_eq!(states["a"], AimState::Reckoned);
    assert!(states["a"].text().contains("secondo i conti"));
    assert_eq!(states["b"].text(), "manca Crit. Rate (37,1 %, calcolato)");
    assert!(!row(&panel, "crit_rate").read && row(&panel, "crit_dmg").read);
    let view = verdict(&panel);
    assert!(view.kind == Kind::Already && view.text.starts_with("Secondo i conti ce l'hai già, ma nel gioco non l'ho letto") && !view.may_spend, "{view:?}");
    assert!(view.notes.iter().any(|n| n.contains("calcolato e mai letto")), "{view:?}");
}

#[test]
fn the_list_says_where_each_one_stands() {
    let home = Home::new(true);
    let panel = home.open("a");
    let states = &panel.game.as_ref().unwrap().aims;
    assert_eq!(states["a"], AimState::Reached);
    assert_eq!(states["b"].text(), "manca Crit. Rate (37,1 %)");
    std::fs::write(home.paths.data.join("wuwa/totals.json"), "{").unwrap();
    let mut panel = Panel::default();
    panel.open("wuwa", home.paths.load("wuwa"));
    panel.open_aims("a");
    settle(&mut panel);
    assert!(panel.aims().unwrap().0.unwrap_err().contains("non si leggono"));
    assert!(matches!(panel.game.as_ref().unwrap().aims["a"], AimState::Unknown(_)));
}

#[test]
fn the_demo_answers_for_everyone() {
    let profile = GameProfile::parse(include_str!("../fixtures/profile.json")).unwrap();
    let mut panel = Panel::default();
    panel.open("prova", Ok(demo::data(profile)));
    for role in ["r0", "r1", "r2", "r3", "r4"] {
        panel.open_aims(role);
        settle(&mut panel);
        let _ = panel.aims().unwrap().0;
    }
}

#[test]
fn odds_are_said_in_words_and_never_promise() {
    for (p, text) in [(0.0, "meno di 1 volta su 100"), (0.012, "circa 1 volta su 100"), (0.03, "circa 3 volte su 100"), (0.1, "circa 1 volta su 10"), (0.58, "circa 6 volte su 10"), (0.94, "circa 9 volte su 10"), (0.97, "circa 97 volte su 100"), (1.0, "almeno 99 volte su 100")] {
        assert_eq!(odds(p), text);
    }
}
