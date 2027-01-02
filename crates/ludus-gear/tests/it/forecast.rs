//! La simulazione contro i conti esatti.

use ludus_gear::aim::Verdict;
use ludus_gear::forecast::{joint, Forecast};
use ludus_gear::odds::{Piece, Tables, Want};
use ludus_gear::upgrade::Limits;
use ludus_gear::{GameProfile, Gear};

use super::aim::{by_hand, game, wide, Desk};
use super::total::at_least;

/// Un posto solo, mai fermarsi per poca speranza.
fn single(need: f64, draws: u32) -> Forecast {
    let mut desk = Desk { limits: Limits { min_chance: 0.0, ..wide(1) }, draws, ..Desk::poor() };
    desk.free.truncate(1);
    match desk.ask(&[at_least("crit_rate", 13.0 + need)]).verdict {
        Verdict::ByUpgrading(f) | Verdict::AlmostImpossible { forecast: f, .. } => f,
        v => panic!("{v:?}"),
    }
}

#[test]
fn one_post_and_one_request_match_the_exact_value() {
    let p = game();
    for (need, tenths) in [(6.3, 63), (7.5, 75), (8.1, 81), (9.9, 99)] {
        let f = single(need, 20_000);
        let gear = super::echo("x", 0, &[]);
        let exact = Tables::new(&p).chance(&[Piece::of(&gear)], &[Want::plain("crit_rate", 0.0).at_least(need)]).unwrap();
        assert!((exact.low - by_hand(1, tenths)).abs() < 1e-6);
        assert!((f.chance - exact.low).abs() <= f.margin && f.margin < 0.01, "≥ {need}: {} ± {} invece di {}", f.chance, f.margin, exact.low);
    }
}

#[test]
fn the_spending_is_the_one_counted_by_hand() {
    // Serve ≥ 8,1, tre volte su dieci quando esce. Se esce basso ci si ferma lì; se non esce o esce alto si arriva in fondo.
    let f = single(8.1, 20_000);
    let risen = [4_400.0, 16_500.0, 39_600.0, 79_100.0, 142_600.0];
    let mean = (8.0 / 13.0 + 5.0 / 13.0 * 0.3) * 142_600.0 + risen.iter().map(|c| c * 0.7 / 13.0).sum::<f64>();
    let got = f.mean.cost["echo_exp"] as f64;
    assert!((got / mean - 1.0).abs() < 0.02, "{got} invece di {mean}");
    assert_eq!(f.unlucky.cost["echo_exp"], 142_600);
    assert!((f.unlucky.levelings - 1.0).abs() < 1e-9 && f.mean.levelings < 1.0);
}

/// Crit Rate ≥ 8,1 e un Crit DMG qualsiasi sullo stesso pezzo. Dopo quattro secondarie si va avanti in 32 casi su 100: (55 × 0,3 + 165 × 0,3 + 165) / 715.
#[test]
fn the_unlucky_case_is_one_in_ten_and_not_the_usual_one() {
    let mut desk = Desk { limits: Limits { min_chance: 0.0, ..wide(1) }, draws: 4_000, ..Desk::poor() };
    desk.free.truncate(1);
    let (Verdict::ByUpgrading(f) | Verdict::AlmostImpossible { forecast: f, .. }) = desk.ask(&[at_least("crit_rate", 21.1), at_least("crit_dmg", 206.0)]).verdict else { panic!() };
    assert_eq!(f.unlucky.cost["echo_exp"], 142_600);
    assert!(f.mean.cost["echo_exp"] < 100_000, "{f:?}");
}

#[test]
fn the_same_question_has_the_same_answer() {
    assert_eq!(single(8.1, 500), single(8.1, 500));
    let (few, many) = (single(8.1, 200), single(8.1, 5_000));
    assert!(few.margin > 2.0 * many.margin, "meno prove, margine più largo: {} {}", few.margin, many.margin);
}

#[test]
fn many_posts_without_stopping_match_the_exact_value() {
    for (need, pieces) in [(10.0, 5), (20.0, 5), (30.0, 5)] {
        let desk = Desk { limits: Limits { min_chance: 0.0, ..wide(5) }, draws: 4_000, ..Desk::poor() };
        let Verdict::ByUpgrading(f) = desk.ask(&[at_least("crit_rate", 13.0 + need)]).verdict else { panic!() };
        let exact = by_hand(pieces, (need * 10.0) as i64);
        // Con la soglia a zero la regola smette solo quando in nessuna delle sue prove ce la fa: perde meno di un punto.
        assert!(f.chance <= exact + f.margin && f.chance >= exact - f.margin - 0.01, "≥ {need}: {} ± {} invece di {exact}", f.chance, f.margin);
    }
}

#[test]
fn a_wide_interval_is_simulated_with_its_margin() {
    let p = game();
    let new: Vec<Gear> = (0..5).map(|n| super::echo(&format!("n{n}"), 0, &[])).collect();
    let pieces: Vec<&Gear> = new.iter().collect();
    let three = [Want::plain("crit_rate", 0.0).at_least(12.0), Want::plain("crit_dmg", 0.0).at_least(24.0), Want::scaled(774.0, "atk_pct", "atk", 0.0).at_least(150.0)];
    let starts: Vec<Piece> = pieces.iter().map(|g| Piece::of(g)).collect();
    let exact = Tables::new(&p).chance(&starts, &three).unwrap();
    assert!(exact.high - exact.low > 0.03, "{exact:?}");
    let j = joint(&p, &pieces, &three, 2_000).unwrap();
    assert!(j.simulated && j.margin > 0.0 && j.margin < 0.03, "{j:?}");
    assert!(j.chance + j.margin >= exact.low && j.chance - j.margin <= exact.high, "{j:?} {exact:?}");
    // Dove il calcolo è esatto non si simula.
    let one = joint(&p, &pieces, &three[..1], 2_000).unwrap();
    assert!(!one.simulated && one.margin < 1e-9 && (one.chance - by_hand(5, 120)).abs() < 1e-6);
}

#[test]
fn boosted_pieces_follow_the_same_numbers() {
    let p = GameProfile::parse(include_str!("../../../../games/zzz/profile.json")).unwrap();
    // Nato con quattro secondarie fra cui il critico: cinque salite, ognuna sua una volta su quattro. Ne servono due.
    let subs = [("crit_rate", 2.4), ("atk_pct", 3.0), ("hp", 112.0), ("def", 15.0)];
    let g = Gear { rarity: 4, main: "hp_pct".into(), ..super::echo("d", 0, &subs) };
    let want = [Want::plain("crit_rate", 2.4).at_least(7.2), Want::plain("atk_pct", 3.0).at_most(1e9), Want::plain("crit_dmg", 0.0).at_most(1e9), Want::plain("def", 15.0).at_most(1e9)];
    // Quattro totali insieme `odds` non li fa: si simula, e deve venire 1 − 0,75⁵ − 5 × 0,25 × 0,75⁴.
    let exact = 1.0 - 0.75f64.powi(5) - 5.0 * 0.25 * 0.75f64.powi(4);
    let j = joint(&p, &[&g], &want, 10_000).unwrap();
    assert!(j.simulated && (j.chance - exact).abs() <= j.margin, "{j:?} invece di {exact}");
}
