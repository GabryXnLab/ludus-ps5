//! Calcolo e guida scritta sulle secondarie. Le forme sono quelle viste sui dati veri il 31/12, i personaggi e i numeri no: le guide
//! altrui non stanno nel repo. Sui dati veri le contraddizioni si guardano con `ludus-tour <gioco> --divari`.

use ludus_gear::choices::{Value, BASE};
use ludus_gear::goal::GoalGuide;
use ludus_gear::weigh::{blend, gaps, ranked};
use ludus_gear::{floors, Choices, RoleGuide};

/// (calcolo, guida): un supporto a cui la guida mette il critico per primo, un attaccante a cui non lo chiede, uno su cui concordano.
fn sources() -> (Vec<RoleGuide>, Vec<RoleGuide>) {
    let rows: [(&str, &[(&str, f64)], &[&[&str]]); 3] = [
        ("support", &[("energy", 1.0), ("atk_pct", 0.7)], &[&["crit_rate"], &["crit_dmg"], &["energy"]]),
        ("tank", &[("crit_rate", 1.0), ("def_pct", 0.7), ("energy", 0.4)], &[&["energy"], &["def_pct"]]),
        ("dps", &[("crit_rate", 1.0), ("atk_pct", 0.7), ("basic", 0.2)], &[&["crit_rate"], &["atk_pct"]]),
    ];
    let calculated = rows.iter().map(|(role, w, _)| RoleGuide { role: role.to_string(), weights: w.iter().map(|(s, w)| (s.to_string(), *w)).collect(), ..Default::default() });
    let told = rows.iter().map(|(role, _, tiers)| {
        let priority = tiers.iter().map(|t| t.iter().map(|s| s.to_string()).collect()).collect();
        GoalGuide { role: role.to_string(), priority, ..Default::default() }.wants(&Default::default())
    });
    (calculated.collect(), told.collect())
}

#[test]
fn large_differences_between_the_sources_are_reported() {
    let (calculated, told) = sources();
    let found: Vec<_> = gaps(&calculated, &told).into_iter().map(|g| (g.role, g.stat, g.calculated > g.told)).collect();
    let expected = [("support", "atk_pct", true), ("support", "crit_dmg", false), ("support", "crit_rate", false), ("tank", "crit_rate", true)];
    assert_eq!(found, expected.map(|(r, s, over)| (r.to_owned(), s.to_owned(), over)));
}

#[test]
fn nothing_the_guide_names_weighs_less_than_what_it_does_not() {
    let (mut calculated, told) = sources();
    floors::lend(&Default::default(), &mut calculated, &told);
    for (guide, told) in calculated.iter().zip(&told) {
        let named = told.weights.keys().map(|s| guide.weight(s)).fold(f64::MAX, f64::min);
        let rest = guide.weights.iter().filter(|(s, _)| !told.weights.contains_key(*s)).map(|(_, w)| *w).fold(0.0, f64::max);
        assert!(named >= rest, "{}: {:?}", guide.role, guide.weights);
        assert!(told.weights.iter().all(|(s, w)| guide.weight(s) == *w), "{}", guide.role);
    }
    assert_eq!(["crit_rate", "crit_dmg", "energy"].map(|s| calculated[0].weight(s)), [1.0, 0.7, 0.5]);
}

#[test]
fn a_silent_guide_changes_nothing_and_a_choice_by_hand_wins() {
    let told = ranked(&Default::default(), &[vec!["crit_rate".into()], vec!["atk_pct".into()]]);
    let calculated = [("energy".to_string(), 1.0), ("heavy".to_string(), 0.2)].into();
    assert_eq!(blend(&Default::default(), &calculated, &Default::default()), calculated);
    let mixed = blend(&Default::default(), &calculated, &told);
    assert_eq!(["crit_rate", "atk_pct", "energy", "heavy"].map(|s| mixed[s]), [1.0, 0.7, 0.5, 0.2]);

    let mut guides = [RoleGuide { role: "a".into(), weights: calculated, ..Default::default() }];
    floors::lend(&Default::default(), &mut guides, &[RoleGuide { role: "a".into(), source: "wiki".into(), weights: told, ..Default::default() }]);
    let mut mine = Choices::default();
    mine.set("a", BASE, Value::Weight("crit_rate".into(), 0.1), Some(&guides[0])).unwrap();
    assert_eq!(mine.guides(&guides)[0].weight("crit_rate"), 0.1);
}
