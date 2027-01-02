//! Qualità e fortuna dei pezzi, e la loro classifica.

use ludus_gear::GameProfile;
use ludus_gear::profile::Odds;
use ludus_panel::data::{GameData, Loaded};
use ludus_panel::quality::{By, RankRow, Which};
use ludus_panel::state::Game;
use ludus_panel::demo;

fn game(change: impl FnOnce(&mut GameData)) -> Game {
    let mut data = demo::data(GameProfile::parse(include_str!("../fixtures/profile.json")).unwrap());
    for r in &mut data.profile.rarities {
        (r.least_subs, r.odds) = (Some(r.initial_subs), Some(Odds { source: "prova".into(), full_start: None }));
    }
    change(&mut data);
    assert_eq!(data.profile.validate(), Vec::<String>::new());
    Game::new("prova".into(), data)
}

#[test]
fn the_ranking_goes_both_ways_and_keeps_worn_and_free_apart() {
    let game = game(|d| {
        let Loaded::Ready(i) = &mut d.inventory else { unreachable!() };
        let more: Vec<_> = i.gear.iter().map(|g| ludus_gear::Gear { id: format!("{}-bis", g.id), ..g.clone() }).collect();
        i.gear.extend(more);
    });
    let all = |which, by, best| game.quality.ranking(which, by, best);
    let scores = |rows: Vec<&RankRow>| rows.iter().map(|r| r.score).collect::<Vec<_>>();
    let (up, down) = (scores(all(Which::All, By::Score, false)), scores(all(Which::All, By::Score, true)));
    assert!(up.len() > 12 && up.windows(2).all(|w| w[0] <= w[1]), "tutti, non solo i 12 peggiori: {up:?}");
    assert_eq!(up, down.into_iter().rev().collect::<Vec<_>>());
    let (worn, free) = (all(Which::Worn, By::Score, false), all(Which::Free, By::Score, false));
    assert!(worn.iter().all(|r| r.worn) && free.iter().all(|r| !r.worn));
    assert_eq!((worn.len() + free.len(), free.is_empty()), (up.len(), false));
}

#[test]
fn a_piece_without_luck_is_last_from_either_side_and_says_why() {
    let game = game(|_| {});
    for best in [false, true] {
        let rows = game.quality.ranking(Which::Worn, By::Luck, best);
        let known = rows.iter().take_while(|r| r.luck.points.is_some()).count();
        assert!(known > 0 && known < rows.len(), "servono tutti e due i casi: {known} di {}", rows.len());
        assert!(rows[known..].iter().all(|r| r.luck.points.is_none() && r.luck.why.is_some() && r.luck.text() == "—"));
    }
}

#[test]
fn every_role_has_one_first_piece_to_replace_and_it_is_its_worst() {
    let game = game(|_| {});
    for role in game.roles.iter().filter(|r| r.gear.is_some()) {
        let own: Vec<&RankRow> = game.quality.ranking(Which::Worn, By::Score, false).into_iter().filter(|r| r.role == role.id).collect();
        assert_eq!(own.iter().filter(|r| r.first).count(), 1);
        assert_eq!(game.quality.weakest_of(&role.id), Some(own[0]));
    }
}

/// Un gioco di cui non si sanno le probabilità: i punteggi restano, la fortuna non si inventa.
#[test]
fn without_odds_scores_stay_and_luck_is_not_invented() {
    let game = game(|d| d.profile.rarities.iter_mut().for_each(|r| r.odds = None));
    let rows = game.quality.ranking(Which::All, By::Score, false);
    assert!(game.quality.sources.is_empty() && !rows.is_empty());
    assert!(rows.iter().all(|r| r.luck.points.is_none() && r.luck.why.is_some_and(|w| w.contains("probabilità"))));
    assert!(game.roles.iter().all(|r| r.luck.points.is_none()));
}

#[test]
fn nothing_read_is_nothing_ranked() {
    let game = game(|d| d.inventory = Loaded::Missing);
    assert!(game.quality.ranking(Which::All, By::Score, false).is_empty() && game.quality.unjudged == 0);
}

/// «Non è uscita nessuna secondaria» di chi non ha niente addosso farebbe credere che i pezzi ci siano.
#[test]
fn who_wears_nothing_and_pieces_without_substats_are_told() {
    let game = game(|d| {
        let Loaded::Ready(i) = &mut d.inventory else { unreachable!() };
        let bare = i.roles[0].id.clone();
        i.gear.retain(|g| g.equipped_by.as_ref() != Some(&bare));
        let blank = ludus_gear::Gear { id: "vuoto".into(), level: 0, subs: vec![], equipped_by: None, ..i.gear[0].clone() };
        i.gear.push(blank);
    });
    let bare = &game.data.inventory.ready().unwrap().roles[0].id;
    assert!(game.quality.of_role(bare, "").why.is_some_and(|w| w.contains("indossato")));
    let quality = &game.quality;
    let ranked = quality.ranking(Which::All, By::Score, false).len();
    assert_eq!(ranked + quality.unjudged + quality.blank, game.data.inventory.ready().unwrap().gear.len());
}
