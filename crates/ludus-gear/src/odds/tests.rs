//! Le probabilità esatte contro i numeri di riferimento e contro le estrazioni di [`crate::draw`], sui profili veri.

use super::*;
use crate::draw::{Pool, Rng};

const DRAWS: usize = 40_000;

fn games() -> [GameProfile; 3] {
    [include_str!("../../../../games/wuwa/profile.json"), include_str!("../../../../games/hsr/profile.json"), include_str!("../../../../games/zzz/profile.json")]
        .map(|json| GameProfile::parse(json).unwrap())
}

fn subs(list: &[(&str, f64)]) -> Vec<Sub> {
    list.iter().map(|(s, v)| Sub { stat: s.to_string(), value: *v }).collect()
}

fn exact(profile: &GameProfile, pieces: &[Piece], wants: &[Want]) -> f64 {
    sure(&mut Tables::new(profile), pieces, wants)
}

fn sure(tables: &mut Tables, pieces: &[Piece], wants: &[Want]) -> f64 {
    let c = tables.chance(pieces, wants).unwrap();
    assert!(c.high - c.low < 1e-9 && c.assumed.is_empty(), "non esatta: {c:?}");
    c.low
}

/// La stessa domanda fatta estraendo i pezzi uno per uno.
fn drawn(profile: &GameProfile, pieces: &[Piece], wants: &[Want]) -> f64 {
    let (mut rng, mut hits) = (Rng(0x0DD5), 0);
    let pools: Vec<Pool> = pieces.iter().map(|p| Pool::new(profile, profile.rarity(p.rarity).unwrap(), p.main)).collect();
    for _ in 0..DRAWS {
        let mut grown = vec![0.0; profile.subs.len()];
        for (piece, pool) in pieces.iter().zip(&pools) {
            let rarity = profile.rarity(piece.rarity).unwrap();
            let mut have = Vec::new();
            let steps = match piece.begun {
                Some((level, subs)) => {
                    have.extend(subs.iter().map(|s| profile.subs.iter().position(|d| d.stat == s.stat).unwrap()));
                    rarity.steps.iter().filter(|s| s.to > level).count()
                }
                None => {
                    let full = rarity.odds.as_ref().unwrap().full_start.is_none_or(|p| rng.unit() < p);
                    rarity.steps.len() + if full { rarity.initial_subs } else { rarity.least_subs.unwrap() }
                }
            };
            for _ in 0..steps {
                let Some((i, more)) = pool.step(&mut rng, &mut have) else { break };
                grown[i] += more;
            }
        }
        let fits = |w: &Want| {
            let of = |stat: &str| profile.subs.iter().position(|d| d.stat == stat).map_or(0.0, |i| grown[i]);
            let sum = w.held + w.parts.iter().map(|(s, k)| k * of(s)).sum::<f64>();
            w.min.is_none_or(|m| sum >= m - 1e-6) && w.max.is_none_or(|m| sum <= m + 1e-6)
        };
        hits += usize::from(wants.iter().all(fits));
    }
    hits as f64 / DRAWS as f64
}

/// Dentro quattro scarti tipo della simulazione.
fn agree(exact: f64, drawn: f64, what: &str) {
    let margin = 4.0 * (exact * (1.0 - exact) / DRAWS as f64).sqrt() + 1e-9;
    assert!((exact - drawn).abs() <= margin, "{what}: esatta {exact}, estratta {drawn}, margine {margin}");
}

fn crit(min: f64) -> [Want; 1] {
    [Want::plain("crit_rate", 0.0).at_least(min)]
}

#[test]
fn reference_numbers_of_the_plan() {
    let [wuwa, hsr, zzz] = games();
    let same = |main, n| vec![Piece::new(5, main); n];
    let four = |mains: &[&'static str]| mains.iter().map(|m| Piece::new(4, m)).collect::<Vec<_>>();
    let real: Vec<Piece> = ["hp", "atk", "atk_pct", "spd", "ice", "energy"].iter().map(|m| Piece::new(5, m)).collect();
    let cases = [
        (&wuwa, same("crit_rate", 5), [0.6442, 0.2812, 0.0450]),
        (&hsr, same("energy", 6), [0.4678, 0.1216, 0.0128]),
        (&zzz, four(&["ice"; 6]), [0.5266, 0.1108, 0.0083]),
        (&hsr, real, [0.5051, 0.1412, 0.0160]),
        (&zzz, four(&["hp", "atk", "def", "atk_pct", "ice", "atk_pct"]), [0.5914, 0.1432, 0.0123]),
    ];
    for (profile, pieces, expected) in &cases {
        for (min, expected) in [10.0, 20.0, 30.0].into_iter().zip(expected) {
            let found = exact(profile, pieces, &crit(min));
            assert!((found - expected).abs() <= 1e-4, "{} ≥ {min}: {found}, atteso {expected}", profile.id);
        }
    }
    let one = |profile, rarity, main| exact(profile, &[Piece::new(rarity, main)], &crit(0.1));
    for (found, expected) in [
        (one(&wuwa, 5, "crit_rate"), 0.3846),
        (one(&hsr, 5, "energy"), 0.2923),
        (one(&hsr, 5, "hp"), 0.3231),
        (one(&hsr, 5, "atk"), 0.3237),
        (one(&hsr, 5, "atk_pct"), 0.3300),
        (one(&hsr, 5, "spd"), 0.3072),
        (one(&zzz, 4, "ice"), 0.4000),
        (one(&zzz, 4, "hp"), 0.4444),
        (one(&zzz, 4, "crit_rate"), 0.0),
    ] {
        assert!((found - expected).abs() <= 1e-4, "{found}, atteso {expected}");
    }
}

#[test]
fn two_wants_on_one_piece_are_not_independent() {
    let [wuwa, ..] = games();
    let both = [Want::plain("crit_rate", 0.0).at_least(0.1), Want::plain("crit_dmg", 0.0).at_least(0.1)];
    let piece = [Piece::new(5, "crit_rate")];
    let (found, one) = (exact(&wuwa, &piece, &both), exact(&wuwa, &piece, &both[..1]));
    assert!((found - 0.1282).abs() <= 1e-4, "{found}");
    assert!((found - one * one).abs() > 0.01, "è il prodotto: {found}");
}

#[test]
fn several_pieces_and_wants_agree_with_the_draws() {
    for profile in games() {
        let best = profile.rarities[0].id;
        let pieces = ["hp", "atk_pct", "crit_rate"].map(|m| Piece::new(best, m));
        let wants = [Want::plain("crit_rate", 40.0).at_least(45.0), Want::plain("crit_dmg", 100.0).at_least(105.0).at_most(125.0)];
        agree(exact(&profile, &pieces, &crit(8.0)), drawn(&profile, &pieces, &crit(8.0)), &profile.id);
        agree(exact(&profile, &pieces, &wants), drawn(&profile, &pieces, &wants), &profile.id);
    }
}

#[test]
fn a_piece_half_done_agrees_with_the_draws() {
    let [wuwa, hsr, zzz] = games();
    let echo = subs(&[("crit_rate", 8.1), ("hp", 320.0)]);
    let relic = subs(&[("crit_rate", 5.8), ("crit_dmg", 5.1), ("def", 19.0), ("break", 5.8)]);
    let young = subs(&[("crit_dmg", 4.8), ("atk", 19.0), ("pen", 9.0)]);
    for (profile, rarity, level, subs) in [(&wuwa, 5, 10, &echo), (&hsr, 5, 6, &relic), (&zzz, 4, 0, &young)] {
        let piece = [Piece { rarity, main: "hp_pct", begun: Some((level, subs)) }];
        let (rate, dmg) = (Want::plain("crit_rate", 8.1).at_least(10.0), Want::plain("crit_dmg", 5.0).at_least(12.0));
        for wants in [vec![rate.clone()], vec![dmg.clone()], vec![rate, dmg]] {
            agree(exact(profile, &piece, &wants), drawn(profile, &piece, &wants), &profile.id);
        }
    }
    // Una secondaria già uscita non torna e non sale: il Crit Rate di questo Echo è finito.
    assert_eq!(exact(&wuwa, &[Piece { rarity: 5, main: "hp_pct", begun: Some((10, &echo)) }], &[Want::plain("crit_rate", 8.1).at_least(8.2)]), 0.0);
}

/// La percentuale e la piatta si contendono i posti dello stesso pezzo, e la tabella è la stessa per ogni base.
#[test]
fn a_total_made_of_two_subs_agrees_with_the_draws_for_any_base() {
    for profile in games() {
        let best = profile.rarities[0].id;
        let pieces = ["hp", "crit_rate"].map(|m| Piece::new(best, m));
        let mut tables = Tables::new(&profile);
        let found = [1050.0, 582.12].map(|base| {
            let want = [Want::scaled(base, "atk_pct", "atk", 2000.0).at_least(2000.0 + base * 0.1)];
            let found = sure(&mut tables, &pieces, &want);
            agree(found, drawn(&profile, &pieces, &want), &format!("{} base {base}", profile.id));
            found
        });
        assert_ne!(found[0], found[1], "{}", profile.id);
        assert_eq!(tables.known.len(), 1 + usize::from(profile.main_excludes_sub), "{}", profile.id);
    }
}

#[test]
fn a_maximum_can_be_broken_by_luck() {
    let [wuwa, ..] = games();
    let dmg = |max| exact(&wuwa, &[Piece::new(5, "crit_rate")], &[Want::plain("crit_dmg", 130.0).at_most(max)]);
    assert!((dmg(135.0) - 8.0 / 13.0).abs() < 1e-9, "anche il tiro minimo sfora: {}", dmg(135.0));
    assert!(dmg(142.6) > dmg(142.5), "il massimo è compreso");
    assert!((dmg(151.0) - 1.0).abs() < 1e-9);
    assert_eq!(dmg(129.0), 0.0, "già oltre senza tirare");
}

fn between(held: f64, min: f64, max: f64) -> Limit {
    Limit::new(&games()[0], &[], &Want { held, min: Some(min), max: Some(max), ..Default::default() })
}

fn halves(a: f64, b: f64) -> Rows {
    [a, b].map(|v| ([(v * TOTAL).round() as i64, 0, 0], 0.5)).to_vec()
}

#[test]
fn values_astride_a_range_are_outside_it() {
    assert_eq!(total(vec![halves(29.6, 35.4)], &[between(100.0, 130.0, 135.0)], ROWS), (0.0, 0.0));
}

/// Raggruppando, il vero resta fra i due limiti: provato con gruppi così larghi da sbagliare di sicuro.
#[test]
fn grouped_sums_still_hold_the_truth() {
    let pieces = || (0..8).map(|n| halves(f64::from(n) * 1.37, 9.1 + f64::from(n * n) * 0.11)).collect::<Vec<_>>();
    let mut wide = 0;
    for (min, max) in [(30.0, 60.0), (45.0, 50.0), (52.0, 53.0)] {
        let truth = total(pieces(), &[between(0.0, min, max)], ROWS);
        assert_eq!(truth.0, truth.1);
        let (low, high) = total(pieces(), &[between(0.0, min, max)], 8);
        assert!(low <= truth.0 + 1e-12 && truth.0 <= high + 1e-12, "{low} {truth:?} {high}");
        wide += usize::from(high > low);
    }
    assert!(wide > 0, "nessun gruppo: la prova non prova niente");
}

/// Tre totali insieme, uno di due secondarie: troppe combinazioni per tenerle tutte.
#[test]
fn a_large_question_gives_an_interval_around_the_draws() {
    let [wuwa, ..] = games();
    let pieces = [Piece::new(5, "crit_rate"); 5];
    let wants = [
        Want::plain("crit_rate", 0.0).at_least(14.0),
        Want::plain("crit_dmg", 0.0).at_least(14.0).at_most(70.0),
        Want::scaled(1050.0, "atk_pct", "atk", 0.0).at_least(150.0),
    ];
    let c = Tables::new(&wuwa).chance(&pieces, &wants).unwrap();
    let (drawn, margin) = (drawn(&wuwa, &pieces, &wants), 4.0 * 0.5 / (DRAWS as f64).sqrt());
    assert!(c.low - margin <= drawn && drawn <= c.high + margin, "{c:?} {drawn}");
    assert!(0.0 < c.low && c.low < c.high && c.high < 1.0, "{c:?}");
}

#[test]
fn a_rarity_without_a_table_gives_an_interval_between_two_hypotheses() {
    for profile in games() {
        let untold = profile.rarities.iter().find(|r| r.odds.is_none()).unwrap();
        let pieces = [Piece::new(untold.id, "ice"), Piece::new(profile.rarities[0].id, "ice")];
        let want = crit(9.0);
        let c = Tables::new(&profile).chance(&pieces, &want).unwrap();
        // Le due ipotesi, scritte come se fossero la tabella.
        let supposed = |even: bool| {
            let mut p = profile.clone();
            let known = p.rarities[0].id;
            let r = p.rarities.iter_mut().find(|r| r.id == untold.id).unwrap();
            r.odds = Some(crate::profile::Odds { source: "ipotesi".into(), full_start: None });
            if even {
                r.initial_subs = r.least_subs.unwrap_or(r.initial_subs);
            }
            let mut tables = Tables::new(&p);
            if !even {
                return sure(&mut tables, &pieces, &want);
            }
            // Alla pari vale solo per la rarità senza tabella: l'altra si prende dal profilo vero.
            let mut flat = p.clone();
            for d in &mut flat.subs {
                d.weight = 1.0;
                d.tiers.iter_mut().for_each(|t| t.1 = 1.0);
            }
            for t in flat.rarities.iter_mut().flat_map(|r| r.tiers.values_mut()).flatten() {
                t.1 = 1.0;
            }
            let stats = tables.stats(&want).unwrap();
            let limits = [Limit::new(&p, &stats, &want[0])];
            let start = |t: &Tables, id| t.start(&Piece::new(id, "ice")).unwrap();
            let mut level = Tables::new(&flat);
            let (a, b) = (start(&level, untold.id), start(&tables, known));
            let rows = vec![project(&level.table(a, Belief::Profile, &stats), &limits), project(&tables.table(b, Belief::Profile, &stats), &limits)];
            total(rows, &limits, ROWS).0
        };
        let (written, even) = (supposed(false), supposed(true));
        assert!((c.low - written.min(even)).abs() < 1e-9 && (c.high - written.max(even)).abs() < 1e-9, "{}: {c:?} {written} {even}", profile.id);
        assert!(c.high > c.low, "{}", profile.id);
        assert_eq!((c.assumed, c.sources.len()), (BTreeSet::from([untold.id]), 1), "{}", profile.id);
    }
}

#[test]
fn what_cannot_be_told_is_not_zero() {
    let [wuwa, hsr, _] = games();
    let mut tables = Tables::new(&wuwa);
    let fresh = [Piece::new(5, "crit_rate")];
    assert_eq!(tables.chance(&[Piece::new(9, "hp")], &crit(1.0)), Err(Gap::Rarity(9)));
    assert_eq!(tables.chance(&fresh, &[Want::plain("inventata", 0.0)]), Err(Gap::Stat("inventata".into())));
    assert_eq!(tables.chance(&fresh, &[(); 4].map(|_| Want::plain("crit_rate", 0.0))), Err(Gap::TooMany));
    for bad in [subs(&[("crit_rate", 8.1)]), subs(&[("crit_rate", 8.1), ("crit_rate", 8.1)]), subs(&[("hp", 320.0), ("heal", 5.0)])] {
        assert_eq!(tables.chance(&[Piece { rarity: 5, main: "hp", begun: Some((10, &bad)) }], &crit(1.0)), Err(Gap::Subs));
    }
    // Nasce con tre o quattro: due vuol dire che una non è stata letta.
    let two = subs(&[("hp", 38.0), ("atk", 19.0)]);
    assert_eq!(Tables::new(&hsr).chance(&[Piece { rarity: 5, main: "ice", begun: Some((0, &two)) }], &crit(1.0)), Err(Gap::Subs));
}

#[test]
fn nothing_left_to_draw_is_certain_and_needs_no_table() {
    let [wuwa, ..] = games();
    let done = subs(&[("crit_rate", 8.1), ("hp", 320.0), ("atk", 40.0), ("def", 40.0)]);
    let piece = [Piece { rarity: 4, main: "hp", begun: Some((20, &done)) }];
    let mut tables = Tables::new(&wuwa);
    for (min, expected) in [(70.0, 1.0), (70.1, 0.0)] {
        let c = tables.chance(&piece, &[Want::plain("crit_rate", 70.0).at_least(min)]).unwrap();
        assert_eq!((c.low, c.high, c.assumed.len(), c.sources.len()), (expected, expected, 0, 0));
    }
    // «heal» esiste ma non esce come secondaria: cercarla è inutile, non un errore.
    assert_eq!(exact(&wuwa, &[Piece::new(5, "heal")], &[Want::plain("heal", 0.0).at_least(1.0)]), 0.0);
    assert_eq!(exact(&wuwa, &[], &[Want::plain("crit_rate", 70.0).at_least(70.0)]), 1.0);
}

/// Tempo di processore di questo filo: l'orologio, a macchina carica, misura gli altri.
fn busy() -> f64 {
    let stat = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap(); // ermetico: solo nella misura ignorata
    stat.split(' ').next().unwrap().parse::<f64>().unwrap() / 1e6
}

/// Per `docs/MISURE.md`: `cargo test --release -p ludus-gear --lib misura_odds -- --ignored --nocapture`.
#[test]
#[ignore = "misura, non prova"]
fn misura_odds() {
    for profile in games() {
        let pieces = vec![Piece::new(profile.rarities[0].id, "ice"); profile.pieces];
        let atk = || Want::scaled(1050.0, "atk_pct", "atk", 0.0).at_least(150.0);
        let rate = || Want::plain("crit_rate", 0.0).at_least(14.0);
        let dmg = || Want::plain("crit_dmg", 0.0).at_least(14.0).at_most(70.0);
        for wants in [vec![rate()], vec![atk()], vec![rate(), dmg()], vec![rate(), dmg(), atk()]] {
            let mut tables = Tables::new(&profile);
            let start = busy();
            let c = tables.chance(&pieces, &wants).unwrap();
            let first = busy() - start;
            tables.chance(&pieces, &wants).unwrap();
            println!("{} {} totali: {:.4}-{:.4}, {first:.1} ms, poi {:.1}", profile.id, wants.len(), c.low, c.high, busy() - start - first);
        }
    }
}
