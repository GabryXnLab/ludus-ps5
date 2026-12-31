use ludus_gear::GameProfile;
use ludus_gear::teams::Team;
use ludus_panel::data::{GameData, Loaded};
use ludus_panel::squads::{SquadRow, SquadsView};
use ludus_panel::{Panel, demo};

const RULES: &str = r#"{"seats":[{"duties":["colpisce"],"hits":0.5}],"duties":{"guerriero":[{"does":"colpisce"}]},"ready":{"level":60}}"#;

fn view(change: impl FnOnce(&mut GameData)) -> SquadsView {
    let mut profile = GameProfile::parse(include_str!("../fixtures/profile.json")).unwrap();
    profile.squad = Some(serde_json::from_str(RULES).unwrap());
    let mut data = demo::data(profile);
    change(&mut data);
    let mut panel = Panel::default();
    panel.open("prova", Ok(data));
    panel.game.unwrap().squads_view()
}

fn team(source: &str, seats: &[&[&str]]) -> Team {
    Team { source: source.into(), seats: seats.iter().map(|s| s.iter().map(|r| (*r).to_owned()).collect()).collect() }
}

#[test]
fn each_reason_for_no_team_is_told_apart() {
    assert_eq!(view(|d| d.profile.squad = None), SquadsView::Unknown);
    assert_eq!(view(|d| d.inventory = Loaded::Missing), SquadsView::Unread);
    assert_eq!(view(|d| d.teams = Loaded::Missing), SquadsView::NotImported);
    assert_eq!(view(|d| d.teams = Loaded::Failed("rotto".into())), SquadsView::Unreadable("rotto".into()));
    assert_eq!(view(|d| d.teams = Loaded::Ready(vec![team("a", &[&["assente"]])])), SquadsView::Nothing);
}

#[test]
fn a_team_says_what_it_hits_who_was_replaced_and_what_stays_uncovered() {
    // «r0» e «r2» sono dello stesso elemento, «r1» di un altro; il terzo elemento non lo colpisce nessuno.
    let SquadsView::Rows { rows, uncovered } = view(|d| d.teams = Loaded::Ready(vec![team("a", &[&["r0"]]), team("b", &[&["assente", "r1"], &["r2"]])])) else { panic!() };
    let names = |r: &SquadRow| r.members.iter().map(|m| m.name.clone()).collect::<Vec<_>>();
    let ids = |all: &[ludus_panel::squads::Element]| all.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
    let second = rows.iter().find(|r| r.source == "b").unwrap();
    assert_eq!(names(second), ["Personaggio B", "Personaggio C"]);
    assert_eq!(second.members[0].instead_of, Some(("assente".into(), "assente".into())));
    assert_eq!((second.members[1].instead_of.clone(), &second.members[1].mode), (None, &None));
    assert_eq!(second.members[0].does, ["colpisce"]);
    assert_eq!(ids(&second.hits), ["fuoco", "gelo"]);
    assert_eq!(ids(&uncovered), ["tuono"]);
    let added: Vec<String> = rows.iter().flat_map(|r| ids(&r.adds)).collect();
    assert_eq!(added.len(), 2, "ogni elemento lo porta una squadra sola: {added:?}");
}

/// Le squadre finte servono alle catture: devono far vedere più di una squadra e un sostituto.
#[test]
fn the_demo_shows_teams_of_a_real_game() {
    let profile = GameProfile::parse(include_str!("../../../../games/hsr/profile.json")).unwrap();
    let mut panel = Panel::default();
    panel.open("prova", Ok(demo::data(profile)));
    let SquadsView::Rows { rows, .. } = panel.game.unwrap().squads_view() else { panic!() };
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().flat_map(|r| &r.members).any(|m| m.instead_of.is_some()));
}

/// Senza le squadre la modalità in uso può cambiare: il file rotto si dice anche a chi non apre quella vista.
#[test]
fn an_unreadable_team_list_is_said_at_once() {
    let mut data = demo::data(GameProfile::parse(include_str!("../fixtures/profile.json")).unwrap());
    data.teams = Loaded::Failed("rotto".into());
    let mut panel = Panel::default();
    panel.open("prova", Ok(data));
    assert_eq!(panel.notice.as_deref(), Some("rotto"));
}
