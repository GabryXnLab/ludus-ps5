//! Un gioco coi sei posti in un solo gruppo («4+2»), dove il nome del pezzo dice il posto: il profilo vero di Zenless Zone Zero.

use ludus_gear::catalog::Catalog;
use ludus_gear::choices::{Value, BASE};
use ludus_gear::goal::GoalGuide;
use ludus_gear::labels::{review, Doubt, Label, Roster, Wanted};
use ludus_gear::read::{gear as read_gear, GearLines, Line};
use ludus_gear::{floors, Choices, Gear, GameProfile, RoleGuide, Sub};

use super::build::{picked, propose, strings};
use super::lead::owning;

fn profile() -> GameProfile {
    GameProfile::parse(include_str!("../../../../games/zzz/profile.json")).unwrap()
}

const MAINS: [&str; 6] = ["hp", "atk", "def", "crit_rate", "ice", "atk_pct"];

/// Un disco finito con `rolls` tiri di danno critico.
fn disc(set: &str, slot: usize, rolls: f64) -> Gear {
    let sub = |stat: &str, value| Sub { stat: stat.into(), value };
    let subs = vec![sub("crit_dmg", 4.8 * rolls), sub("pen", 9.0), sub("proficiency", 9.0), sub("hp_pct", 3.0)];
    let id = format!("{set}{slot}");
    Gear { id: id.clone(), name: id, set: set.into(), slot: slot.to_string(), rarity: 4, level: 15, main: MAINS[slot - 1].into(), subs, locked: None, discarded: None, equipped_by: None, pile: None }
}

fn guide(pieces: &[(&str, usize)]) -> RoleGuide {
    let mains = MAINS.iter().enumerate().map(|(n, m)| ((n + 1).to_string(), strings(&[m]))).collect();
    let limits = pieces.iter().map(|(s, n)| (s.to_string(), *n)).collect();
    RoleGuide { role: "a".into(), source: "test".into(), sets: strings(&["W", "T"]), pieces: limits, mains, weights: [("crit_dmg".to_owned(), 1.0)].into(), ..Default::default() }
}

fn best(guide: RoleGuide, gear: Vec<Gear>) -> (Vec<String>, f64) {
    let found = propose(&profile(), vec![guide], &[("a", 60)], gear).remove(0);
    (picked(&found).into_iter().map(str::to_owned).collect(), found.then)
}

#[test]
fn a_set_wanted_for_two_pieces_does_not_take_four_places() {
    let all = |w: f64, t: f64| (1..=6).flat_map(|n| [disc("W", n, w), disc("T", n, if n < 3 { t + 1.0 } else { t })]).collect::<Vec<_>>();
    let limits = [("W", 4), ("T", 2)];
    // I pezzi di T sono migliori dappertutto: senza limite se ne prenderebbero quattro o più.
    let (free, _) = best(guide(&[]), all(3.0, 4.0));
    assert!(free.iter().filter(|p| p.starts_with('T')).count() >= 4, "{free:?}");
    let (kept, score) = best(guide(&limits), all(3.0, 4.0));
    assert_eq!(kept, ["T1", "T2", "W3", "W4", "W5", "W6"]);
    let ideal = 6.0;
    assert!((score - 100.0 * (2.0 * 5.0 + 4.0 * 3.0) / 6.0 / ideal).abs() < 1e-9, "{score}");
}

#[test]
fn a_piece_over_the_limit_counts_as_any_other_set() {
    let only = |set: &str| (1..=6).map(|n| disc(set, n, 6.0)).collect::<Vec<_>>();
    let (_, four) = best(guide(&[("W", 4), ("T", 2)]), only("W"));
    assert!((four - 100.0 * (4.0 + 2.0 * 0.7) / 6.0).abs() < 1e-9, "{four}");
    let (_, two) = best(guide(&[("W", 4), ("T", 2)]), only("T"));
    assert!((two - 100.0 * (2.0 + 4.0 * 0.7) / 6.0).abs() < 1e-9, "{two}");
}

#[test]
fn the_name_of_a_piece_tells_its_place() {
    let line = |text: &str, y: f64| Line { text: text.into(), rect: [0.0, y, 200.0, 20.0] };
    let mut catalog = Catalog::default();
    for n in 1..=6 {
        let name = format!("Branch & Blade Song [{n}]");
        catalog.gear_sets.insert(name.clone(), strings(&["Branch & Blade Song"]));
        catalog.gear_slots.insert(name, n.to_string());
    }
    let read = |name: &str| {
        let head = [line(name, 0.0), line("Lv. 15/15", 30.0)];
        // ATK % può stare nei posti 4, 5 e 6: da sola non dice quale.
        read_gear(&profile(), &catalog, GearLines { head: &head, main: &[line("ATK 30%", 0.0)], subs: &[line("CRIT DMG 14.4%", 0.0), line("PEN 9", 30.0), line("HP 3%", 60.0), line("CRIT Rate 7.2%", 90.0)] }, Some(4))
    };
    let six = read("Branch & Blade Song [6]");
    assert_eq!((six.slot.as_deref(), six.set.as_deref(), six.doubts), (Some("6"), Some("Branch & Blade Song"), vec![]));
    // Il posto 1 ha solo HP: nome e principale non vanno d'accordo, e resta un dubbio.
    assert_eq!(read("Branch & Blade Song [1]").slot, None);
}

/// Righe vere del 31/12: gli aumenti stanno accanto al nome, staccati dal valore, e il nome può andare a capo.
#[test]
fn a_boost_beside_a_short_name_is_not_its_value() {
    let line = |text: &str, x: f64, y: f64| Line { text: text.into(), rect: [x, y, 40.0, 18.0] };
    let mut catalog = Catalog::default();
    catalog.gear_sets.insert("Woodpecker Electro [4]".into(), strings(&["Woodpecker Electro"]));
    catalog.gear_slots.insert("Woodpecker Electro [4]".into(), "4".into());
    let head = [line("Woodpecker", 0.0, 1.0), line("Electro[4]", 0.0, 18.0), line("Lv.15/15", 0.0, 46.0)];
    let subs = [("ATK+1", "38"), ("DEF +1", "9.6%"), ("CRIT DMG +2", "14.4%"), ("PEN", "9")];
    let subs: Vec<Line> = subs.iter().enumerate().flat_map(|(n, (name, value))| [line(name, 0.0, 34.0 * n as f64), line(value, 240.0, 34.0 * n as f64)]).collect();
    let found = read_gear(&profile(), &catalog, GearLines { head: &head, main: &[line("CRIT Rate", 0.0, 0.0), line("24%", 240.0, 0.0)], subs: &subs }, Some(4));
    let read: Vec<(&str, f64)> = found.subs.iter().map(|s| (s.stat.as_str(), s.value)).collect();
    assert_eq!((read, found.slot.as_deref(), found.doubts), (vec![("atk", 38.0), ("def_pct", 9.6), ("crit_dmg", 14.4), ("pen", 9.0)], Some("4"), vec![]));
}

/// Come [`guide`], dalle due fonti: la prima è quella del gioco.
fn sources(told: &[(&str, usize)]) -> (RoleGuide, RoleGuide) {
    let mains = MAINS.iter().enumerate().map(|(n, m)| ((n + 1).to_string(), vec![strings(&[m])])).collect();
    let sets = told.iter().map(|(s, n)| (s.to_string(), *n)).collect();
    (guide(&[("W", 4), ("T", 2)]), GoalGuide { role: "a".into(), source: "wiki".into(), sets, mains, ..Default::default() }.wants(&Default::default()))
}

#[test]
fn where_the_sources_disagree_on_the_main_set_the_game_wins_and_nothing_of_it_is_discarded() {
    let mut p = profile();
    p.labels.discard_is_label = true;
    let bag = owning(&["a"], vec![]);
    let judge = |guides: &[RoleGuide], set: &str| {
        // Principale che nessuno vuole: solo il disaccordo può fermare lo scarto.
        let fresh = Gear { level: 0, subs: vec![], main: "def_pct".into(), locked: Some(false), ..disc(set, 6, 0.0) };
        let grown = Gear { locked: Some(false), main: "def_pct".into(), ..disc(set, 6, 0.0) };
        let wanted = Wanted::new(&p, guides, &bag, &[]);
        (wanted.fresh(&p, &fresh), review(&p, &Roster::new(&p, guides, &bag, &[]), &grown, 0.05).label, wanted.doubt(&fresh))
    };
    let (own, told) = sources(&[("X", 4), ("T", 2)]);
    let mut lent = [own.clone()];
    floors::lend(&Default::default(), &mut lent, &[told]);
    let dissent = lent[0].dissent.clone().unwrap();
    assert_eq!((dissent.source.as_str(), dissent.disputed), ("wiki", strings(&["W", "X"])));
    assert_eq!((&lent[0].sets, lent[0].pieces.get("X")), (&own.sets, Some(&4)), "vale il gioco; scelto l'altro, si sa quanti pezzi");
    for set in ["W", "X"] {
        assert_eq!(judge(&lent, set), (Label::Leave, Label::Leave, Some(Doubt::Sets(strings(&["a"])))), "{set}");
    }
    assert_eq!(judge(&lent, "T"), (Label::Discard, Label::Discard, None), "su questo concordano");

    let mut choices = Choices::default();
    choices.set("a", BASE, Value::Sets(strings(&["X", "T"])), Some(&lent[0])).unwrap();
    assert_eq!(judge(&choices.guides(&lent), "W").0, Label::Discard, "chi sceglie chiude il disaccordo");

    // Basta un set da quattro in comune; e dove il gioco non distingue i set non c'è disaccordo.
    let (own, told) = sources(&[("W", 4), ("X", 2)]);
    let mut same = [own.clone(), RoleGuide { pieces: Default::default(), ..own }];
    floors::lend(&Default::default(), &mut same[..1], &[told]);
    floors::lend(&Default::default(), &mut same[1..], &[sources(&[("X", 4)]).1]);
    assert_eq!((same[0].dissent.clone(), same[1].dissent.clone(), same[1].pieces.len()), (None, None, 0));
}
