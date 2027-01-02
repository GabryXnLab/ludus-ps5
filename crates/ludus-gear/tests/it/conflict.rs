//! Richieste che si escludono: il gruppo più piccolo, e i compromessi contro tutte le scelte che esistono.

use ludus_gear::aim::{Blocks, Compromise, Conflict, Verdict};
use ludus_gear::total::Bound;
use ludus_gear::GameProfile;

use super::aim::{at_most, blocked, crowd, everything, tiny, Desk};
use super::total::at_least;

fn refused(desk: &Desk, asked: &[Bound]) -> (Vec<Conflict>, Vec<Compromise>) {
    match desk.ask(asked).verdict {
        Verdict::Impossible { conflicts, compromises, .. } => (conflicts, compromises),
        v => panic!("{asked:?}: {v:?}"),
    }
}

fn impossible(desk: &Desk, asked: &[Bound]) -> bool {
    matches!(desk.ask(asked).verdict, Verdict::Impossible { .. })
}

fn ends(asked: &[Bound]) -> Vec<(&str, Option<f64>, Option<f64>)> {
    asked.iter().map(|b| (b.stat.as_str(), b.min, b.max)).collect()
}

/// Ogni gruppo blocca da solo, e senza una qualsiasi delle sue no; fra i gruppi niente in comune; tolti tutti, il resto si può.
fn check_groups(desk: &Desk, asked: &[Bound], conflicts: &[Conflict]) {
    let pick = |keep: &dyn Fn(&String) -> bool| asked.iter().filter(|b| keep(&b.stat)).cloned().collect::<Vec<_>>();
    for (n, c) in conflicts.iter().enumerate() {
        assert!(impossible(desk, &pick(&|s| c.stats.contains(s))), "{c:?} da solo non blocca: {asked:?}");
        for without in &c.stats {
            assert!(!impossible(desk, &pick(&|s| c.stats.contains(s) && s != without)), "{without} è di troppo in {c:?}: {asked:?}");
        }
        assert!(conflicts[n + 1..].iter().all(|d| d.stats.iter().all(|s| !c.stats.contains(s))));
    }
    assert!(!impossible(desk, &pick(&|s| conflicts.iter().all(|c| !c.stats.contains(s)))), "{conflicts:?} non bastano: {asked:?}");
}

#[test]
fn groups_are_minimal_and_compromises_are_what_trying_everything_finds() {
    let (mut pairs, mut single, mut two) = (0, 0, 0);
    for (growth, cap) in [("reveal", None), ("reveal", Some(6)), ("reveal_then_boost", None), ("reveal_then_boost", Some(7))] {
        let desk = tiny(growth, cap);
        let all: Vec<[i64; 3]> = everything(&desk, &[]).into_iter().map(|v| [v.0, v.1, v.2]).collect();
        let top = |n: usize| all.iter().map(|v| v[n]).max().unwrap();
        for turn in 0..48 {
            // Le tre statistiche in ogni ordine di importanza, da facili a troppo alte.
            let order = [[0, 1, 2], [2, 1, 0], [1, 0, 2]][turn % 3];
            let goal = [top(0) - 12 + (turn % 4 * 5) as i64, top(1) - 12 + (turn / 4 % 4 * 5) as i64, top(2) - 9 + (turn / 16 * 4) as i64];
            let asked = order.map(|n| at_least(["a", "b", "c"][n], goal[n] as f64));
            if all.iter().any(|v| (0..3).all(|n| v[n] >= goal[n])) {
                assert!(!impossible(&desk, &asked), "{asked:?}");
                continue;
            }
            let (conflicts, compromises) = refused(&desk, &asked);
            check_groups(&desk, &asked, &conflicts);
            // A mano: ognuna al valore più alto fra chi accontenta già quelle prima.
            let by_hand = |order: &[usize]| {
                let (mut left, mut got) = (all.clone(), goal);
                for n in order {
                    got[*n] = goal[*n].min(left.iter().map(|v| v[*n]).max().unwrap());
                    left.retain(|v| v[*n] >= got[*n]);
                }
                got
            };
            let name = |n: &usize| ["a", "b", "c"][*n].to_owned();
            let mut turned = order;
            for c in &conflicts {
                let at: Vec<usize> = (0..3).filter(|i| c.stats.contains(&name(&order[*i]))).collect();
                at.iter().zip(at.iter().rev()).for_each(|(to, from)| turned[*to] = order[*from]);
            }
            let mut right = vec![by_hand(&order)];
            right.extend(Some(by_hand(&turned)).filter(|t| *t != right[0]));
            let said: Vec<[i64; 3]> = compromises.iter().map(|c| [0, 1, 2].map(|n| c.asked.iter().find(|b| b.stat == name(&n)).unwrap().min.unwrap() as i64)).collect();
            assert_eq!(said, right, "{growth} {cap:?} {asked:?}");
            assert!(compromises.iter().all(|c| c.sure && !impossible(&desk, &c.asked) && c.asked.iter().zip(&asked).all(|(a, b)| a.stat == b.stat)));
            pairs += usize::from(conflicts.iter().any(|c| c.stats.len() > 1));
            single += usize::from(conflicts.iter().any(|c| c.blocks == Blocks::Pieces));
            two += usize::from(compromises.len() == 2);
        }
    }
    assert!(pairs > 10 && single > 10 && two > 10, "{pairs} {single} {two}");
}

#[test]
fn the_most_important_request_is_kept_first() {
    let desk = Desk::new();
    let (rate, dmg) = (at_least("crit_rate", 100.0), at_least("crit_dmg", 300.0));
    assert!(!impossible(&desk, &[at_least("crit_rate", 90.0), at_least("crit_dmg", 250.0)]), "una coppia che sta insieme non è un conflitto");
    let (conflicts, both) = refused(&desk, &[rate.clone(), dmg.clone()]);
    assert_eq!(conflicts, [blocked(&["crit_rate", "crit_dmg"], Blocks::Together)]);
    // Con Crit Rate a 100 servono i due pezzi da 4 con Crit Rate: 150 + 5 × 21. Con Crit DMG a 300 ne basta uno: 13 + 22 + 5 × 10,5.
    assert_eq!(ends(&both[0].asked), [("crit_rate", Some(100.0), None), ("crit_dmg", Some(255.0), None)]);
    assert_eq!(ends(&both[1].asked), [("crit_rate", Some(65.5), None), ("crit_dmg", Some(300.0), None)]);
    assert_eq!(both.len(), 2);
    let (_, turned) = refused(&desk, &[dmg, rate]);
    assert_eq!(ends(&turned[0].asked), [("crit_dmg", Some(300.0), None), ("crit_rate", Some(65.5), None)]);
}

#[test]
fn two_separate_conflicts_in_one_request() {
    let mut desk = Desk::new();
    // I due pezzi da 3 che indossa danno spettro.
    desk.shown.total.insert("spectro".into(), 60.0);
    // I posti da 4 si contendono le due di critico, quelli da 3 energia e spettro.
    let asked = [at_least("crit_rate", 100.0), at_least("spectro", 60.0), at_least("crit_dmg", 300.0), at_least("energy", 190.0)];
    let (conflicts, compromises) = refused(&desk, &asked);
    check_groups(&desk, &asked, &conflicts);
    assert_eq!(conflicts.len(), 2, "{conflicts:?}");
    assert!(conflicts.iter().all(|c| c.stats.len() == 2 && c.blocks == Blocks::Together), "{conflicts:?}");
    assert_eq!(compromises.len(), 2);
    for c in &compromises {
        assert!(!c.sure && !impossible(&desk, &c.asked), "{c:?}");
    }
    // Con due pezzi da 4 i tre che restano sono da 1, senza spettro: tenendo Crit Rate se ne va, tenendo lui scende Crit Rate.
    assert_eq!((&compromises[0].asked[0], compromises[0].asked[1].min), (&asked[0], Some(0.0)));
    assert!(compromises[1].asked[1] == asked[1] && compromises[1].asked[0].min < asked[0].min, "{compromises:?}");
}

#[test]
fn the_other_mandatory_aims_are_never_part_of_the_compromise() {
    let firm = |b: Bound| Bound { firm: true, ..b };
    let keep = |keep: Vec<Bound>| Desk { keep, ..Desk::new() };
    // Un altro obbligatorio vuole Crit Rate a 100: di Crit DMG restano 255.
    let (conflicts, one) = refused(&keep(vec![firm(at_least("crit_rate", 100.0))]), &[at_least("crit_dmg", 300.0)]);
    assert_eq!(conflicts, [blocked(&["crit_dmg", "crit_rate"], Blocks::Together)]);
    assert_eq!(one.iter().map(|c| ends(&c.asked)).collect::<Vec<_>>(), [[("crit_dmg", Some(255.0), None)]]);
    // Chiede il contrario sulla stessa statistica: ci si ferma dove comincia l'altro.
    let (_, one) = refused(&keep(vec![firm(at_least("crit_rate", 50.0))]), &[at_most("crit_rate", 45.0)]);
    assert_eq!(one.iter().map(|c| ends(&c.asked)).collect::<Vec<_>>(), [[("crit_rate", None, Some(50.0))]]);
    // È impossibile già lui: cambiare la richiesta non serve.
    let (conflicts, none) = refused(&keep(vec![firm(at_least("crit_rate", 150.0))]), &[at_least("crit_dmg", 200.0)]);
    assert_eq!((conflicts, none), (vec![blocked(&["crit_rate"], Blocks::Pieces)], vec![]));
}

#[test]
fn a_maximum_moves_up_and_a_range_moves_as_little_as_it_can() {
    let desk = Desk::new();
    let (_, up) = refused(&desk, &[at_most("crit_dmg", 140.0)]);
    assert_eq!(up.iter().map(|c| ends(&c.asked)).collect::<Vec<_>>(), [[("crit_dmg", None, Some(150.0))]]);
    assert!(!up[0].sure, "con un massimo il limite ammette di più");
    let range = |min, max| Bound { max: Some(max), ..at_least("crit_dmg", min) };
    // Sotto il personaggio nudo sale il massimo, sopra i pezzi perfetti (150 + 2 × 44 + 5 × 21) scende il minimo.
    assert_eq!(ends(&refused(&desk, &[range(120.0, 140.0)]).1[0].asked), [("crit_dmg", Some(120.0), Some(150.0))]);
    assert_eq!(ends(&refused(&desk, &[range(400.0, 500.0)]).1[0].asked), [("crit_dmg", Some(343.0), Some(500.0))]);
}

/// Nei tre giochi veri, con da due a cinque richieste: chi accetta un compromesso non si sente ridire «impossibile».
#[test]
fn a_compromise_is_never_refused_in_the_real_games() {
    for (json, pieces) in [(include_str!("../../../../games/wuwa/profile.json"), 20), (include_str!("../../../../games/hsr/profile.json"), 20), (include_str!("../../../../games/zzz/profile.json"), 20)] {
        let desk = Desk { draws: 1, ..crowd(GameProfile::parse(json).unwrap(), pieces) };
        let asked = [at_least("crit_rate", 120.0), at_least("crit_dmg", 320.0), at_least("atk", 5200.0), at_least("hp", 30_000.0), at_least("def", 3000.0)];
        for n in [2, 3, 4, 5] {
            let (conflicts, compromises) = refused(&desk, &asked[..n]);
            if n <= 3 {
                check_groups(&desk, &asked[..n], &conflicts);
            }
            assert!((1..=2).contains(&compromises.len()));
            for c in &compromises {
                assert_eq!(c.sure, n <= 3);
                assert!(!impossible(&desk, &c.asked), "{} {n}: {:?}", desk.profile.id, ends(&c.asked));
            }
        }
    }
}
