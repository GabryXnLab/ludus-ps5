//! La prova per pesi contro il limite esatto, sui profili veri: non deve mai dire «impossibile» dove l'altro trova una scelta.

use super::*;
use crate::draw::Rng;
use crate::goal::SetStep;

const AXES: [&str; 5] = ["crit_rate", "crit_dmg", "atk", "hp", "def"];

fn stats(list: &[(&str, f64)]) -> Stats {
    list.iter().map(|(s, v)| (s.to_string(), *v)).collect()
}

/// Un personaggio nudo, con principali e set simili a quelli veri.
fn world(json: &str) -> (GameProfile, Bases, Shown) {
    let profile = GameProfile::parse(json).unwrap();
    let value = |m: &str| match m { "crit_rate" => 32.4, "crit_dmg" => 64.8, "hp" => 705.0, "atk" => 352.0, _ => 43.2 };
    let mains = profile.slots.iter().map(|s| (s.id.clone(), s.mains.iter().map(|m| (m.clone(), value(m))).collect())).collect();
    let set = |two: &str, four: &str| SetBase { steps: vec![SetStep { pieces: 2, bonus: stats(&[(two, 8.0)]) }, SetStep { pieces: 4, bonus: stats(&[(four, 12.0)]) }], unknown: vec![] };
    let sets = [("s0", set("crit_rate", "atk_pct")), ("s1", set("hp_pct", "crit_dmg")), ("s2", set("atk_pct", "crit_rate"))].map(|(n, s)| (n.to_owned(), s)).into();
    let scaled = ["atk", "hp", "def"].map(|s| (s.to_owned(), format!("{s}_pct"))).into();
    let bases = Bases { rarity: profile.rarities.iter().map(|r| r.id).max().unwrap(), scaled, mains, sets, ..Default::default() };
    let base = stats(&[("atk", 1100.0), ("hp", 9000.0), ("def", 800.0)]);
    (profile, bases, Shown { total: base.clone(), base })
}

#[test]
fn weights_never_refuse_what_exists_and_refuse_most_of_the_rest() {
    for json in [include_str!("../../../../games/wuwa/profile.json"), include_str!("../../../../games/hsr/profile.json"), include_str!("../../../../games/zzz/profile.json")] {
        let (profile, bases, shown) = world(json);
        let (axes, mains, sets) = (AXES.map(String::from), BTreeMap::new(), [("s0".to_owned(), 2)]);
        let bare = [5.0, 50.0, 1100.0, 9000.0, 800.0];
        let at = |n: usize| Reach { profile: &profile, bases: &bases, shown: &shown, axes: &axes[..n], bare: &bare[..n], worn: &[], mains: &mains, sets: &sets };
        let none = |n: usize, v: f64| vec![v; n];
        let (low, high) = (f64::NEG_INFINITY, f64::INFINITY);
        let most: Vec<f64> = (0..5).map(|n| at(5).best(n, false, &none(5, low), &none(5, high)).unwrap().unwrap()).collect();
        let part = |n: usize, share: f64| bare[n] + (most[n] - bare[n]) * share;
        let (mut rng, mut yes, mut no, mut wide) = (Rng(7), 0, 0, 0);
        for turn in 0..21 {
            let mins: Vec<f64> = (0..3).map(|n| part(n, 0.35 + 0.6 * rng.unit())).collect();
            // Una volta su tre anche un massimo, poco sopra il minimo.
            let maxs: Vec<f64> = (0..3).map(|n| if turn % 3 == 0 && n == 1 { mins[n] + 20.0 } else { high }).collect();
            let exact = !at(3).ends(&mins, &maxs).unwrap().is_empty();
            let said = at(3).balanced(&mins, &maxs).unwrap();
            assert!(said || !exact, "{}: {mins:?} {maxs:?} esiste", profile.id);
            *(if exact { &mut yes } else { &mut no }) += 1;
            wide += usize::from(said && !exact);
        }
        assert!(yes >= 4 && no >= 4 && wide * 2 <= no, "{}: {yes} {no}, ammesse a torto {wide}", profile.id);
        // Cinque insieme, ognuna da sola a portata.
        let five = |share: f64| at(5).possible(&(0..5).map(|n| part(n, share)).collect::<Vec<_>>(), &none(5, high)).unwrap();
        assert!(five(0.15) && !five(0.6), "{}", profile.id);
    }
}
