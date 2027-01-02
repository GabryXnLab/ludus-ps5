//! Più richieste insieme coi pezzi finiti che ci sono, contro la prova di ogni combinazione: minimi, massimi, intervalli, «se possibile»
//! e una statistica da alzare nel resto.

use ludus_gear::aim::{Answer, Verdict};
use ludus_gear::goal::Stats;
use ludus_gear::total::{after, Bound};
use ludus_gear::{GameProfile, Gear};

use super::aim::{at_most, crowd, game, Desk};
use super::total::at_least;

fn between(stat: &str, min: f64, max: f64) -> Bound {
    Bound { max: Some(max), ..at_least(stat, min) }
}

/// Ogni build con i suoi scambi, il totale, e se resta dentro i limiti qualunque sia ciò che lo schermo non mostra.
fn every_build(desk: &Desk, asked: &[Bound]) -> Vec<(usize, Stats, bool)> {
    let pool: Vec<&Gear> = desk.worn.iter().chain(&desk.free).collect();
    let worn: Vec<&Gear> = desk.worn.iter().collect();
    let weight = |g: &Gear| desk.profile.slots.iter().find(|s| s.id == g.slot).unwrap().weight;
    let mut out = Vec::new();
    for mask in (0..1u32 << pool.len()).filter(|m| m.count_ones() as usize == desk.profile.pieces) {
        let gear: Vec<&Gear> = (0..pool.len()).filter(|n| mask >> n & 1 == 1).map(|n| pool[n]).collect();
        let fits = desk.profile.weight_cap.is_none_or(|cap| gear.iter().map(|g| weight(g)).sum::<u32>() <= cap);
        if !fits || (desk.profile.weight_cap.is_none() && desk.profile.slots.iter().any(|s| gear.iter().filter(|g| g.slot == s.id).count() != 1)) {
            continue;
        }
        let total = after(&desk.profile, &desk.bases, &desk.shown, &worn, &gear).unwrap();
        // I tiri dell'Echo si leggono esatti: sbaglia solo il totale, di mezza unità dell'ultima cifra.
        let half = |b: &Bound| if b.stat == "atk" { 0.5 } else { 0.05 };
        let sure = asked.iter().all(|b| b.min.is_none_or(|m| total[&b.stat] >= m + half(b) - 1e-6) && b.max.is_none_or(|m| total[&b.stat] <= m - half(b) + 1e-6));
        if asked.iter().all(|b| b.reached(&total) == Some(true)) {
            out.push((gear.iter().filter(|g| g.equipped_by.is_none() && !desk.worn.iter().any(|w| w.id == g.id)).count(), total, sure));
        }
    }
    out
}

fn met(wishes: &[Bound], total: &Stats) -> Vec<bool> {
    wishes.iter().map(|w| w.reached(total) == Some(true)).collect()
}

/// Cinque addosso e otto finiti liberi, presi ogni volta in un punto diverso dello stesso inventario.
fn benches() -> Vec<Desk> {
    let all = crowd(game(), 400);
    let full: Vec<Gear> = all.free.iter().filter(|g| g.level >= 25).cloned().collect();
    full.chunks_exact(8).take(12).map(|free| Desk { free: free.to_vec(), sets: vec![], ..all.clone() }).collect()
}

#[test]
fn several_requests_together_match_trying_every_build() {
    let (mut yes, mut no, mut chosen, mut lost) = (0, 0, 0, 0);
    for desk in benches() {
        let now = &desk.shown.total;
        let (rate, dmg, atk) = (now["crit_rate"], now["crit_dmg"], now["atk"]);
        let wishes = vec![at_least("hp", now["hp"] + 300.0), at_least("crit_rate", 999.0), at_least("def", now["def"] + 30.0), at_most("crit_dmg", dmg + 20.0)];
        for asked in [
            vec![at_least("crit_rate", rate + 2.0), at_least("crit_dmg", dmg - 20.0), at_least("atk", atk - 300.0)],
            vec![between("crit_rate", rate + 3.0, rate + 12.0)],
            vec![between("crit_rate", rate - 10.0, rate + 15.0), at_least("crit_dmg", dmg + 5.0), at_most("atk", atk + 100.0)],
            vec![at_least("crit_rate", rate + 8.0), at_least("crit_dmg", dmg + 15.0), at_least("atk", atk)],
            vec![between("crit_rate", rate + 12.0, rate + 20.0), at_least("crit_dmg", dmg + 25.0), at_least("atk", atk + 100.0)],
        ] {
            let builds = every_build(&desk, &asked);
            let plain = desk.ask(&asked);
            let wishful = Desk { wishes: wishes.clone(), ..desk.clone() }.ask(&asked);
            let most = Desk { wishes: wishes.clone(), most: Some("atk".into()), ..desk.clone() }.ask(&asked);
            if builds.is_empty() {
                no += 1;
                assert!(!matches!(plain.verdict, Verdict::WithOwned { .. } | Verdict::Already), "{asked:?}: {plain:?}");
                assert_eq!((&plain, &plain), (&wishful, &most), "senza una build le preferenze non contano");
                continue;
            }
            yes += 1;
            let certain = builds.iter().any(|b| b.2);
            let builds: Vec<_> = builds.into_iter().filter(|b| b.2 || !certain).collect();
            let of = |a: &Answer| {
                let Verdict::WithOwned { moves, total } = &a.verdict else { panic!("{asked:?}: {a:?}") };
                assert!(a.unsure != certain && !a.unfinished && asked.iter().all(|b| b.reached(total) == Some(true)), "{asked:?}: {a:?}");
                (moves.len(), total.clone())
            };
            assert_eq!(of(&plain).0, builds.iter().map(|b| b.0).min().unwrap(), "{asked:?}");
            // Il primo «se possibile» vale più di tutti quelli dopo; quello che non si può non conta.
            let best = builds.iter().map(|b| met(&wishes, &b.1)).max().unwrap();
            let same: Vec<_> = builds.iter().filter(|b| met(&wishes, &b.1) == best).collect();
            let found = of(&wishful);
            assert_eq!((&wishful.wishes, met(&wishes, &found.1)), (&Some(best.clone()), best.clone()), "{asked:?}");
            assert_eq!(found.0, same.iter().map(|b| b.0).min().unwrap(), "{asked:?}");
            let top = same.iter().map(|b| b.1["atk"]).fold(0.0, f64::max);
            let found = of(&most);
            assert!(met(&wishes, &found.1) == best && (found.1["atk"] - top).abs() < 1e-6, "{asked:?}: {} contro {top}", found.1["atk"]);
            chosen += usize::from(met(&wishes, &of(&plain).1) != best);
            lost += usize::from(!best[1]);
        }
    }
    assert!(yes >= 10 && no >= 5 && chosen >= 3 && lost == yes, "{yes} {no} {chosen} {lost}");
}

#[test]
fn a_maximum_the_character_already_breaks_is_impossible() {
    // Senza pezzi ha 13 e 150: nessun pezzo toglie. E fra 150 e 151 non c'è posto per la principale del pezzo da 4, se ha quella.
    let desk = Desk::new();
    for asked in [vec![at_most("crit_dmg", 149.0)], vec![at_most("crit_dmg", 149.0), at_least("crit_rate", 20.0), at_least("atk", 1000.0)]] {
        assert!(matches!(desk.ask(&asked).verdict, Verdict::Impossible { .. }), "{asked:?}");
    }
    assert!(!matches!(desk.ask(&[at_most("crit_dmg", 151.0)]).verdict, Verdict::Impossible { .. }));
}

/// Un «se possibile» su una statistica che il totale non ha, o che nessuno può avere, lascia ogni risposta com'è.
#[test]
fn a_wish_never_changes_the_verdict() {
    let hsr = GameProfile::parse(include_str!("../../../../games/hsr/profile.json")).unwrap();
    for desk in [Desk::new(), Desk::poor(), crowd(hsr, 60)] {
        for rate in [10.0, 40.0, 60.0, 80.0, 150.0] {
            let asked = [at_least("crit_rate", rate)];
            let plain = desk.ask(&asked);
            let with = Desk { wishes: vec![at_least("energy", 9e9), at_least("crit_dmg", 9e9)], ..desk.clone() }.ask(&asked);
            assert_eq!((&plain.verdict, plain.unsure, plain.unfinished), (&with.verdict, with.unsure, with.unfinished));
            assert!(with.wishes.is_none_or(|w| w == [false, false]));
        }
    }
}
