//! Ciò che si calcola fuori dal filo della finestra vale solo se intanto non è cambiato altro.

use ludus_gear::choices::Value;
use ludus_gear::{GameProfile, Inventory};
use ludus_panel::data::GameData;
use ludus_panel::{Panel, Update, demo};

fn data() -> GameData {
    demo::data(GameProfile::parse(include_str!("../fixtures/profile.json")).unwrap())
}

fn opened() -> Panel {
    let mut panel = Panel::default();
    panel.open("prova", Ok(data()));
    panel
}

fn arrive(panel: &mut Panel, game: &str, pieces: usize) {
    let mut inventory: Inventory = data().inventory.ready().unwrap().clone();
    inventory.gear.truncate(pieces);
    panel.apply(Update::Inventory { game: game.into(), inventory: Box::new(inventory) });
}

fn pieces(panel: &Panel) -> usize {
    panel.game.as_ref().unwrap().data.inventory.ready().unwrap().gear.len()
}

#[test]
fn an_old_opening_never_covers_the_game_chosen_after_it() {
    let mut panel = Panel::default();
    let (slow, quick) = (panel.begin("uno"), panel.begin("due"));
    assert_eq!((panel.opening(), panel.game.is_none()), (Some("due"), true));
    let (slow, quick) = (slow.run(Ok(data())), quick.run(Ok(data())));
    assert!(panel.opened(quick) && !panel.opened(slow));
    assert_eq!((panel.game.as_ref().unwrap().id.as_str(), panel.opening()), ("due", None));
    let broken = panel.begin("tre").run(Err("profilo rotto".into()));
    assert!(panel.opened(broken));
    assert_eq!((panel.game.is_none(), panel.opening(), panel.notice.as_deref()), (true, None, Some("profilo rotto")));
}

/// Una lettura lunga prosegue anche se si guarda un altro gioco: i suoi pezzi finivano in quello aperto.
#[test]
fn pieces_of_another_game_do_not_end_up_in_the_open_one() {
    let mut panel = opened();
    arrive(&mut panel, "altro", 1);
    assert!(panel.refresh().is_none());
    // Quelli di un gioco in apertura aspettano che sia aperto.
    let opening = panel.begin("altro");
    arrive(&mut panel, "altro", 3);
    assert!(panel.refresh().is_none());
    panel.opened(opening.run(Ok(data())));
    let refresh = panel.refresh().unwrap();
    panel.refreshed(refresh.run());
    assert_eq!(pieces(&panel), 3);
}

#[test]
fn only_the_last_pieces_are_counted_and_one_count_runs_at_a_time() {
    let mut panel = opened();
    arrive(&mut panel, "prova", 1);
    let first = panel.refresh().unwrap();
    (2..=5).for_each(|n| arrive(&mut panel, "prova", n));
    assert!(panel.refresh().is_none(), "il primo non è finito");
    panel.game.as_mut().unwrap().limits.max_pieces = 3;
    panel.refreshed(first.run());
    assert_eq!((pieces(&panel), panel.game.as_ref().unwrap().limits.max_pieces), (1, 3), "i limiti sono quelli di adesso");
    let last = panel.refresh().unwrap();
    panel.refreshed(last.run());
    assert_eq!(pieces(&panel), 5);
    assert!(panel.refresh().is_none());
}

#[test]
fn choices_saved_during_a_count_are_not_lost() {
    let mut panel = opened();
    panel.select(Some("r1"));
    arrive(&mut panel, "prova", 4);
    let count = panel.refresh().unwrap();
    panel.set(Value::Weight("crit".into(), 0.9));
    let outcome = panel.job().unwrap().run();
    panel.computed(outcome);
    panel.save(|_, _| Ok(()));
    panel.refreshed(count.run());
    let saved = |p: &Panel| p.game.as_ref().unwrap().data.book.ready().unwrap().can_undo();
    assert!(saved(&panel) && pieces(&panel) != 4);
    let again = panel.refresh().expect("si rifà sulle scelte nuove");
    panel.refreshed(again.run());
    assert_eq!((saved(&panel), pieces(&panel)), (true, 4));
}

/// Aperto un altro gioco e poi di nuovo il primo: il conto di prima non deve finire nel nuovo né bloccarne uno nuovo.
#[test]
fn a_count_from_before_reopening_is_thrown_away() {
    let mut panel = opened();
    arrive(&mut panel, "prova", 1);
    let old = panel.refresh().unwrap();
    arrive(&mut panel, "prova", 1);
    panel.open("prova", Ok(data()));
    let all = pieces(&panel);
    arrive(&mut panel, "prova", 2);
    let new = panel.refresh().unwrap();
    panel.refreshed(old.run());
    assert_eq!(pieces(&panel), all);
    arrive(&mut panel, "prova", 3);
    assert!(panel.refresh().is_none(), "quello nuovo è ancora in corso");
    panel.refreshed(new.run());
    assert_eq!(pieces(&panel), 2);
}
