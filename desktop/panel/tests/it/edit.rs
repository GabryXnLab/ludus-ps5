use ludus_gear::choices::{BASE, Field, Value};
use ludus_gear::goal::GoalGuide;
use ludus_gear::{Book, GameProfile};
use ludus_panel::data::{GameData, Loaded};
use ludus_panel::farm::FarmView;
use ludus_panel::sheet::{BuildChange, Chosen, Origin, Preview, Sheet};
use ludus_panel::{Panel, Update, demo};

fn panel(role: &str, change: impl FnOnce(&mut GameData)) -> Panel {
    let mut data = demo::data(GameProfile::parse(include_str!("../fixtures/profile.json")).unwrap());
    change(&mut data);
    let mut panel = Panel::default();
    panel.open("prova", Ok(data));
    panel.select(Some(role));
    panel
}

fn sheet(panel: &Panel) -> Sheet {
    panel.sheet().unwrap()
}

/// Come la finestra: calcola altrove, poi se serve salva.
fn compute(panel: &mut Panel) {
    let outcome = panel.job().unwrap().run();
    if panel.computed(outcome) {
        panel.save(|_, _| Ok(()));
    }
}

fn weight(panel: &Panel, stat: &str) -> (f64, Origin) {
    sheet(panel).weights.iter().find(|w| w.stat == stat).map(|w| (w.value, w.origin)).unwrap()
}

#[test]
fn every_value_says_where_it_comes_from() {
    let mut p = panel("r1", |_| {});
    let s = sheet(&p);
    assert_eq!((s.sets.origin, s.mains[0].2.origin, s.weapons.origin, s.touched), (Origin::Guide, Origin::Guide, Origin::Guide, false));
    assert_eq!(weight(&p, "crit").1, Origin::Calculated);
    p.set(Value::Weight("crit".into(), 0.9));
    assert_eq!(weight(&p, "crit"), (0.9, Origin::Yours));
    assert_eq!(weight(&p, "hp").1, Origin::Calculated, "solo il campo toccato");
    p.reset(&Field::Weight("crit".into()));
    assert_eq!((weight(&p, "crit").1, p.preview()), (Origin::Calculated, Preview::Nothing), "tornare al principio non lascia una bozza vuota");
}

#[test]
fn a_draft_shows_its_effect_before_it_can_be_saved() {
    let mut p = panel("r1", |_| {});
    let before = p.game.as_ref().unwrap().proposals.clone();
    p.set(Value::Sets(vec!["Set tre".into()]));
    assert_eq!((p.preview(), p.can_save()), (Preview::Computing, false));
    p.save(|_, _| panic!("senza effetto non si salva"));
    compute(&mut p);
    let Preview::Ready(effect) = p.preview() else { panic!() };
    assert!(effect.lock + effect.discard + effect.leave + effect.builds.len() > 0, "{effect:?}");
    assert_eq!(effect.builds.first().map(|b| b.role.as_str()), Some("r1"), "prima chi si sta cambiando");
    assert_eq!(p.game.as_ref().unwrap().proposals, before, "finché è una bozza non cambia niente");
    let mut saved = None;
    p.save(|_, book| Ok(saved = Some(book.clone())));
    assert!(saved.unwrap().can_undo());
    assert_ne!(p.game.as_ref().unwrap().proposals, before);
    assert_eq!((p.preview(), sheet(&p).sets.origin), (Preview::Nothing, Origin::Yours));
}

/// Un cursore mosso due volte: il calcolo della prima non deve finire sotto la seconda.
#[test]
fn an_old_result_is_ignored_and_a_job_starts_once() {
    let mut p = panel("r1", |_| {});
    p.set(Value::Weight("crit".into(), 0.9));
    let old = p.job().unwrap();
    assert!(p.job().is_none());
    p.set(Value::Weight("crit".into(), 0.1));
    p.computed(old.run());
    assert!(!p.can_save());
    compute(&mut p);
    assert!(p.can_save());
    // Una lettura nuova sotto la bozza: l'effetto si rifà.
    let inventory = p.game.as_ref().unwrap().data.inventory.ready().unwrap().clone();
    p.apply(Update::Inventory { game: "prova".into(), inventory: Box::new(inventory) });
    let refresh = p.refresh().unwrap();
    p.refreshed(refresh.run());
    assert!(!p.can_save() && p.job().is_some());
}

#[test]
fn undo_and_redo_go_through_the_same_way_and_a_draft_blocks_them() {
    let mut p = panel("r1", |d| d.book = Loaded::Missing);
    assert!(!p.can_undo());
    p.set(Value::Weight("crit".into(), 0.9));
    compute(&mut p);
    p.save(|_, _| Ok(()));
    p.set(Value::Weight("hp".into(), 0.9));
    assert!(!p.can_undo());
    p.discard();
    assert_eq!(weight(&p, "hp").1, Origin::Calculated);
    p.undo();
    compute(&mut p);
    assert_eq!((weight(&p, "crit").1, p.can_undo(), p.can_redo()), (Origin::Calculated, false, true));
    p.redo();
    compute(&mut p);
    assert_eq!(weight(&p, "crit"), (0.9, Origin::Yours));
}

#[test]
fn a_failed_save_keeps_the_draft_and_says_why() {
    let mut p = panel("r1", |_| {});
    p.set(Value::Weight("crit".into(), 0.9));
    compute(&mut p);
    p.save(|_, _| Err("disco pieno".into()));
    assert!(p.notice.as_ref().unwrap().contains("disco pieno") && p.can_save());
    assert_eq!(p.game.as_ref().unwrap().book().unwrap().now.modes("r1").len(), 1);
}

#[test]
fn modes_are_added_shown_used_and_removed() {
    let mut p = panel("r0", |_| {});
    let names = |p: &Panel| sheet(p).modes.iter().map(|m| (m.name.clone(), m.in_use)).collect::<Vec<_>>();
    assert_eq!(names(&p), [("Principale".into(), true), ("Curatore".into(), false)]);
    p.edit.mode = "1".into();
    assert_eq!(sheet(&p).sets.wanted().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Set tre", "Set due"]);
    p.use_mode();
    assert_eq!(names(&p), [("Principale".into(), false), ("Curatore".into(), true)], "le linguette non si spostano");
    p.add_mode(None);
    assert_eq!((sheet(&p).mode, names(&p).len()), ("2".into(), 3));
    p.rename_mode("Curatore");
    assert!(p.notice.take().unwrap().contains("già"));
    p.remove_mode();
    assert_eq!(names(&p).len(), 2);
    p.reset_role();
    assert_eq!((names(&p), sheet(&p).mode.as_str()), (vec![("Principale".into(), true)], BASE));
}

#[test]
fn a_refused_change_leaves_things_as_they_were() {
    let mut p = panel("r1", |_| {});
    let only = sheet(&p).sets;
    p.set(Value::Sets(only.toggled(&only.options[0].id)));
    assert!(p.notice.take().unwrap().contains("almeno un set"));
    assert_eq!((sheet(&p).sets, p.preview()), (only, Preview::Nothing));
    let mut p = panel("r1", |d| d.book = Loaded::Failed("rotto".into()));
    p.set(Value::Weight("crit".into(), 0.9));
    assert!(p.notice.unwrap().contains("rotto") && p.edit.draft.is_none());
}

#[test]
fn order_counts_and_weapons_are_only_those_of_the_right_kind() {
    let p = panel("r1", |_| {});
    let weapons = sheet(&p).weapons;
    assert_eq!(weapons.options.iter().map(|w| (w.id.as_str(), w.on, w.owned)).collect::<Vec<_>>(), [("w0", true, Some(1)), ("w1", true, Some(1)), ("w2", false, Some(1))]);
    assert_eq!((weapons.moved("w1", 0), weapons.toggled("w2")), (vec!["w1".into(), "w0".into()], vec!["w0".into(), "w1".into(), "w2".into()]));
    let unread = panel("r1", |d| if let Loaded::Ready(i) = &mut d.inventory { i.weapons.clear() });
    assert!(sheet(&unread).weapons.options.iter().all(|w| w.owned.is_none()), "elenco non letto non è «zero»");
}

#[test]
fn a_floor_says_what_the_build_reaches_or_why_it_does_not_know() {
    let mut p = panel("r1", |_| {});
    p.set(Value::Floor("crit".into(), Some(60.0)));
    let floor = |p: &Panel| sheet(p).floors.into_iter().find(|f| f.stat == "crit").unwrap();
    assert_eq!((floor(&p).min, floor(&p).reached), (Some(60.0), None), "si sta calcolando");
    compute(&mut p);
    assert!(matches!(floor(&p).reached, Some(Ok(v)) if v > 0.0));
    let mut p = panel("r1", |d| if let Loaded::Ready(c) = &mut d.catalog { c.bases = None });
    p.set(Value::Floor("crit".into(), Some(60.0)));
    compute(&mut p);
    assert!(matches!(floor(&p).reached, Some(Err(_))) && sheet(&p).floors_note.is_some());
}

/// «0 cambiamenti» sarebbe falso: senza sapere se un pezzo è bloccato non lo si tocca.
#[test]
fn unread_locks_are_said_instead_of_no_changes() {
    let mut p = panel("r1", |d| if let Loaded::Ready(i) = &mut d.inventory { i.gear.iter_mut().for_each(|g| g.locked = None) });
    p.set(Value::Weight("crit".into(), 0.9));
    compute(&mut p);
    let Preview::Ready(effect) = p.preview() else { panic!() };
    assert!(effect.note.unwrap().contains("bloccati"));
}

#[test]
fn a_save_does_not_touch_what_was_never_changed() {
    let mut p = panel("r1", |_| {});
    p.set(Value::Weight("crit".into(), 0.9));
    compute(&mut p);
    let mut book = Book::default();
    p.save(|_, b| Ok(book = b.clone()));
    let mode = book.now.mode("r1", BASE).unwrap();
    assert_eq!((mode.weights.len(), &mode.sets, mode.mains.len()), (1, &None, 0));
}

#[test]
fn the_farm_plan_says_for_whom_and_why_there_is_no_team() {
    assert_eq!(panel("r1", |_| {}).game.unwrap().farm, FarmView::Unknown, "il profilo non dice come si compone una squadra");
    let squad = r#"{"seats":[{"duties":["colpisce"],"hits":0.5}],"duties":{"guerriero":[{"does":"colpisce"}]},"ready":{"level":60}}"#;
    let farm = |ready: bool| {
        let mut data = GameProfile::parse(include_str!("../fixtures/profile.json")).unwrap();
        data.squad = Some(serde_json::from_str(squad).unwrap());
        data.pieces = if ready { 2 } else { 9 };
        let mut p = Panel::default();
        p.open("prova", Ok(demo::data(data)));
        let job = p.hunt_job().unwrap();
        p.hunted(job.run());
        let game = p.game.unwrap();
        (game.farm, game.needs)
    };
    let (FarmView::Rows(rows), needs) = farm(true) else { panic!() };
    assert!(rows[0].share == 1.0 && !rows[0].roles.is_empty(), "{rows:?}");
    // Da fare è il dominio di un pezzo che manca, anche se un altro rende di più.
    let [next] = &rows.iter().filter(|r| r.next).collect::<Vec<_>>()[..] else { panic!("{rows:?}") };
    assert_eq!(next.squad.as_ref().unwrap().len(), 1);
    assert!(needs.rows.iter().any(|n| n.places.iter().any(|p| p.text.starts_with(&next.name))), "{next:?} {needs:?}");
    let (FarmView::Rows(rows), _) = farm(false) else { panic!() };
    assert!(rows.iter().all(|r| !r.next && r.squad.is_err()));
}

#[test]
fn a_calculation_of_the_game_left_behind_is_worth_nothing() {
    let mut p = panel("r1", |_| {});
    p.set(Value::Sets(vec!["Set tre".into()]));
    let late = p.job().unwrap().run();
    let data = demo::data(GameProfile::parse(include_str!("../fixtures/profile.json")).unwrap());
    p.open("altro", Ok(data));
    p.select(Some("r1"));
    p.set(Value::Weight("crit".into(), 0.9));
    p.computed(late);
    assert_eq!((p.preview(), p.can_save()), (Preview::Computing, false));
}

#[test]
fn a_draft_is_not_lost_by_changing_game() {
    let mut p = panel("r1", |_| {});
    assert!(p.can_leave());
    p.set(Value::Weight("crit".into(), 0.9));
    assert!(!p.can_leave() && p.notice.is_some());
    p.discard();
    assert!(p.can_leave());
}

#[test]
fn the_build_shown_is_the_one_of_the_mode_and_of_the_draft() {
    let mut p = panel("r0", |_| {});
    let base = p.build();
    p.edit.mode = "1".into();
    let healer = p.build();
    assert!(base.is_some() && healer.is_some() && base != healer, "{base:?}");
    p.set(Value::Sets(vec!["Set quattro".into()]));
    assert_eq!(p.build(), healer, "senza il calcolo resta quella salvata");
    compute(&mut p);
    let draft = p.build();
    assert_ne!(draft, healer);
    p.save(|_, _| Ok(()));
    assert_eq!(p.build(), draft);
}

/// I pezzi indossati si giudicano come la build: con la modalità che si guarda e con la bozza.
#[test]
fn the_worn_pieces_are_judged_by_the_mode_and_by_the_draft() {
    let mut p = panel("r0", |_| {});
    let scores = |p: &Panel| p.worn().iter().map(|w| (w.id.clone(), w.score, w.set_ok)).collect::<Vec<_>>();
    let base = scores(&p);
    p.edit.mode = "1".into();
    let healer = scores(&p);
    assert!(!base.is_empty() && base != healer, "{base:?}");
    let sets = p.worn().into_iter().map(|w| w.set).collect();
    p.set(Value::Sets(sets));
    compute(&mut p);
    assert!(p.worn().iter().all(|w| w.set_ok == Some(true)));
}

/// La colonna non ha posto per tutto: nomina ciò che conta e ciò che ha deciso l'utente, anche se è zero.
#[test]
fn the_short_lists_keep_what_counts_and_what_the_user_removed() {
    let mut p = panel("r1", |_| {});
    let s = sheet(&p);
    assert_eq!(s.viewed().map(|m| m.in_use), Some(true));
    assert!(s.counted().iter().all(|w| w.value > 0.0));
    assert!(s.counted().is_sorted_by(|a, b| a.value >= b.value));
    let first = s.counted()[0].stat.clone();
    p.set(Value::Weight(first.clone(), 0.0));
    let s = sheet(&p);
    assert_eq!(s.counted().last().map(|w| (w.stat.as_str(), w.value)), Some((first.as_str(), 0.0)));
    let free = s.floors.iter().find(|f| f.min.is_none()).unwrap().stat.clone();
    assert!(s.floors_set().iter().all(|f| f.stat != free));
    p.set(Value::Floor(free.clone(), Some(10.0)));
    assert!(sheet(&p).floors_set().iter().any(|f| f.stat == free));
}

#[test]
fn a_small_change_of_score_is_not_written_as_equal() {
    let scores = |before, after| BuildChange { role: String::new(), name: String::new(), mode: String::new(), before, after, pieces: 0, arm: false }.scores();
    assert_eq!([scores(Some(41.2), Some(37.0)), scores(Some(6.3), Some(6.1)), scores(None, Some(5.0)), scores(Some(6.0), Some(6.01))], ["41 → 37", "6,3 → 6,1", "— → 5", "6 → 6"]);
}

/// Alla squadra manca chi cura, e «r0» cura solo nella seconda modalità: passa in uso quella, finché l'utente non sceglie.
#[test]
fn the_team_decides_the_mode_in_use_until_the_user_does() {
    use ludus_gear::farm::{Duty, Seat, SquadRules};
    let duty = |does: &str, wants: Option<&str>, lacks: Option<&str>| Duty { does: does.into(), wants: wants.map(Into::into), lacks: lacks.map(Into::into) };
    let mut p = panel("r0", |data| {
        let stat = data.profile.subs[0].stat.clone();
        let seat = |does: &str, hits| Seat { duties: vec![does.into()], hits };
        data.profile.squad = Some(SquadRules {
            seats: vec![seat("damage", Some(0.5)), seat("sustain", None)],
            duties: [("solo".to_owned(), vec![duty("damage", None, None)]), ("doppio".to_owned(), vec![duty("damage", Some(&stat), None), duty("sustain", None, Some(&stat))])].into(),
            ready: [("level".to_owned(), 1)].into(),
        });
        let Loaded::Ready(catalog) = &mut data.catalog else { panic!() };
        for (id, kind) in [("r0", "doppio"), ("r1", "solo")] {
            catalog.farm.traits.get_mut(id).unwrap().kind = kind.into();
        }
        let Loaded::Ready(book) = &mut data.book else { panic!() };
        let mut choices = book.now.clone();
        let was = catalog.guides.iter().find(|g| g.role == "r0");
        choices.set("r0", BASE, Value::Weight(stat.clone(), 1.0), was).unwrap();
        choices.set("r0", "1", Value::Weight(stat, 0.0), was).unwrap();
        book.commit(choices);
        data.teams = Loaded::Ready(vec![ludus_gear::teams::Team { source: "prova".into(), seats: vec![vec!["r1".into()], vec!["r0".into()]] }]);
    });
    let in_use = |p: &Panel| sheet(p).modes.iter().find(|m| m.in_use).map(|m| m.id.clone()).unwrap();
    assert_eq!((in_use(&p), p.game.as_ref().unwrap().squads.len()), ("1".to_owned(), 1));
    assert_eq!(p.edit.mode, "1", "si apre su quella in uso");
    p.edit.mode = BASE.into();
    let team = Chosen::Squad { place: 0, others: vec!["Personaggio B".into()] };
    assert_eq!(sheet(&p).chosen, team);
    p.use_mode();
    compute(&mut p);
    assert_eq!((in_use(&p), sheet(&p).chosen), (BASE.to_owned(), Chosen::You));
    p.save(|_, _| Ok(()));
    p.free_mode();
    compute(&mut p);
    assert_eq!((in_use(&p), sheet(&p).chosen), ("1".to_owned(), team), "ridata al calcolo");
}

#[test]
fn the_other_source_is_shown_until_the_user_chooses() {
    let told = GoalGuide { role: "r1".into(), source: "wiki".into(), sets: vec![("Set tre".into(), 4), ("Set due".into(), 2)], ..Default::default() };
    let mut p = panel("r1", |d| {
        if let Loaded::Ready(catalog) = &mut d.catalog {
            catalog.guides.iter_mut().for_each(|g| g.pieces = [("Set uno".to_owned(), 4)].into());
        }
        d.more = Loaded::Ready(vec![told.wants(&Default::default())]);
    });
    let s = sheet(&p);
    let other = s.other_sets.unwrap();
    assert_eq!((other.source.as_str(), other.names.join(", ").as_str()), ("wiki", "4 Set tre, 2 Set due"));
    let wanted: Vec<_> = s.sets.wanted().map(|c| (c.id.as_str(), c.pieces)).collect();
    assert_eq!(wanted, [("Set uno", Some(4))], "vale la guida");
    p.set(Value::Sets(other.ids));
    let s = sheet(&p);
    assert_eq!((s.other_sets, s.sets.wanted().map(|c| c.pieces).collect::<Vec<_>>()), (None, vec![Some(4), Some(2)]));
}

/// Segue le scelte senza rileggere i file, e ciò che non si sa non passa per «niente da farmare».
#[test]
fn what_to_farm_follows_the_choices_and_says_what_it_does_not_know() {
    let free = |data: &mut GameData| {
        let Loaded::Ready(inventory) = &mut data.inventory else { panic!() };
        inventory.gear.retain(|g| g.set != "Set tre");
        data.hunt.as_mut().unwrap().layouts = [("r1".to_owned(), data.profile.slots.iter().map(|s| s.id.clone()).collect())].into();
    };
    let mut p = panel("r1", free);
    let rows = |p: &Panel| p.game.as_ref().unwrap().needs.rows.iter().filter(|r| r.role == "r1").cloned().collect::<Vec<_>>();
    assert!(rows(&p).iter().all(|r| !r.sets.contains(&"Set tre".to_owned())));
    p.set(Value::Sets(vec!["Set tre".into()]));
    compute(&mut p);
    p.save(|_, _| Ok(()));
    let now = rows(&p);
    assert!(!now.is_empty() && now.iter().all(|r| r.sets == ["Set tre"] && !r.because.is_empty()), "{now:?} {:?}", p.game.as_ref().unwrap().needs.unsure);
    let blind = panel("r1", |d| {
        free(d);
        d.hunt.as_mut().unwrap().unread = None;
        let Loaded::Ready(inventory) = &mut d.inventory else { panic!() };
        inventory.gear.clear();
    });
    let view = blind.game.unwrap().needs;
    assert!(view.rows.is_empty() && view.unsure.iter().any(|(_, why)| why.contains("fino in fondo")), "{view:?}");
    let broken = panel("r1", |d| d.hunt = Err("places.json: rotto".into()));
    assert_eq!(broken.game.unwrap().needs.error.as_deref(), Some("places.json: rotto"));
}
