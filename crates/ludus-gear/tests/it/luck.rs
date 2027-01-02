//! La fortuna dei pezzi, sulle due crescite: dipende solo da ciò che esce a caso.

use ludus_gear::luck::{Fortune, Untold};
use ludus_gear::profile::Odds;
use ludus_gear::{advice, Gear, GameProfile, Inventory, Role, RoleGuide, Sub};

use super::{dps, echo, BAD, PERFECT};

fn odds(full_start: Option<f64>) -> Option<Odds> {
    Some(Odds { source: "prova".into(), full_start })
}

fn reveal() -> GameProfile {
    let mut p = super::wuwa();
    p.rarities[0].odds = odds(None);
    assert_eq!(p.validate(), Vec::<String>::new());
    p
}

fn boost() -> GameProfile {
    let mut p = super::boost();
    (p.rarities[0].least_subs, p.rarities[0].odds) = (Some(3), odds(Some(0.2)));
    assert_eq!(p.validate(), Vec::<String>::new());
    p
}

fn crit() -> RoleGuide {
    super::guide("a", "S", &[("body", &["crit_rate"])], &[("crit_dmg", 1.0), ("atk_pct", 0.5)])
}

fn relic(level: u32, subs: &[(&str, f64)]) -> Gear {
    Gear { slot: "body".into(), ..echo("r", level, subs) }
}

#[test]
fn better_rolls_are_luckier_and_set_or_main_do_not_count() {
    let (p, g) = (reveal(), dps());
    let mut f = Fortune::new(&p);
    let middle = &[("crit_rate", 6.3), ("crit_dmg", 12.6), ("hp", 390.0), ("def", 50.0), ("heavy", 7.9)];
    let [good, mid, bad] = [PERFECT, middle, BAD].map(|s| f.gear(&g, &echo("a", 25, s)).unwrap());
    assert!(good > 99.0 && good > mid && mid > 50.0 && mid > bad && bad < 10.0, "{good} {mid} {bad}");
    let wrong_set = Gear { set: "altro".into(), ..echo("a", 25, middle) };
    assert_eq!(f.gear(&g, &wrong_set), Ok(mid));
    let wrong_main = Gear { main: "heal".into(), ..echo("a", 25, middle) };
    assert_eq!(f.gear(&g, &wrong_main), Ok(mid), "qui la principale non toglie nessuna secondaria");
}

#[test]
fn what_is_missing_stays_missing() {
    let (p, g) = (reveal(), dps());
    let mut f = Fortune::new(&p);
    assert_eq!(f.gear(&g, &echo("a", 0, &[])), Err(Untold::Undrawn));
    assert_eq!(f.gear(&g, &echo("a", 25, &PERFECT[..4])), Err(Untold::Subs));
    assert_eq!(f.gear(&g, &echo("a", 5, &PERFECT[..2])), Err(Untold::Subs));
    assert_eq!(f.gear(&RoleGuide::default(), &echo("a", 25, PERFECT)), Err(Untold::Guide));
    let silent = super::wuwa();
    assert_eq!(Fortune::new(&silent).gear(&g, &echo("a", 25, PERFECT)), Err(Untold::Odds));
    assert_eq!(f.role(&g, &[]).total, Err(Untold::Undrawn));
    // Uno non letto non trascina giù gli altri.
    let (whole, half) = (echo("a", 25, PERFECT), echo("b", 25, &PERFECT[..2]));
    let found = f.role(&g, &[&half, &whole]);
    assert_eq!((found.total, found.pieces[0].1), (f.gear(&g, &whole), Err(Untold::Subs)));
}

#[test]
fn three_or_four_at_birth_is_luck_too() {
    let (p, g) = (boost(), crit());
    let mut f = Fortune::new(&p);
    let three = f.gear(&g, &relic(0, &[("spd", 2.0), ("atk", 20.0), ("hp_pct", 4.0)])).unwrap();
    let four = f.gear(&g, &relic(0, &[("spd", 2.0), ("atk", 20.0), ("hp_pct", 4.0), ("crit_dmg", 6.0)])).unwrap();
    assert!(three < 20.0 && four > 50.0, "{three} {four}");
    assert_eq!(f.gear(&g, &relic(3, &[("spd", 2.0), ("atk", 20.0), ("hp_pct", 4.0)])), Err(Untold::Subs), "a +3 sono almeno quattro");
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as f64 / (1u64 << 31) as f64
    }

    fn of<T: Copy>(&mut self, all: &[(T, f64)]) -> T {
        let mut x = self.roll() * all.iter().map(|a| a.1).sum::<f64>();
        all.iter().find(|a| { x -= a.1; x < 0.0 }).unwrap_or(&all[all.len() - 1]).0
    }

    /// Un pezzo al massimo, con le regole del gioco riscritte qui da capo.
    fn piece(&mut self, p: &GameProfile, main: &str) -> Vec<Sub> {
        let r = &p.rarities[0];
        let full = r.odds.as_ref().unwrap().full_start.is_none_or(|c| self.roll() < c);
        let born = if full { r.initial_subs } else { r.least_subs.unwrap() };
        let mut subs: Vec<Sub> = Vec::new();
        for _ in 0..born + r.steps.len() {
            let n = if subs.len() < r.max_subs {
                let free: Vec<(&str, f64)> = p.subs.iter().filter(|d| !subs.iter().any(|s| s.stat == d.stat) && !(p.main_excludes_sub && d.stat == main)).map(|d| (d.stat.as_str(), d.weight)).collect();
                subs.push(Sub { stat: self.of(&free).into(), value: 0.0 });
                subs.len() - 1
            } else {
                (self.roll() * subs.len() as f64) as usize
            };
            subs[n].value += self.of(&p.sub(&subs[n].stat).unwrap().tiers);
        }
        subs
    }
}

/// Fra pezzi davvero casuali la fortuna è distribuita alla pari: un decimo in ogni decina, per il pezzo e per chi ne indossa cinque.
#[test]
fn among_random_pieces_every_ten_points_hold_a_tenth() {
    let (reveal, boost) = (reveal(), boost());
    for (p, g, like, level) in [(&reveal, dps(), echo("a", 0, &[]), 25), (&boost, crit(), relic(0, &[]), 15)] {
        let (mut dice, mut f) = (Dice(7), Fortune::new(p));
        let (mut pieces, mut people) = (0.0, [0usize; 10]);
        for _ in 0..1000 {
            let worn: Vec<Gear> = (0..5).map(|_| Gear { level, subs: dice.piece(p, &like.main), ..like.clone() }).collect();
            let found = f.role(&g, &worn.iter().collect::<Vec<_>>());
            people[((found.total.unwrap() / 10.0) as usize).min(9)] += 1;
            pieces += found.pieces.iter().map(|x| x.1.unwrap()).sum::<f64>();
        }
        assert!(people.iter().all(|n| (60..=145).contains(n)), "{}: {people:?}", p.id);
        // Un pezzo solo ha pochi esiti e molti pari, che vanno nella stessa decina: la media però è 50 comunque.
        let mean = pieces / 5000.0;
        assert!((mean - 50.0).abs() < 2.5, "{}: {mean}", p.id);
    }
}

#[test]
fn a_spare_piece_is_judged_for_who_needs_it_most() {
    let p = reveal();
    let other = super::guide("tank", "T", &[("cost4", &["crit_rate"])], &[("def", 1.0), ("hp", 1.0), ("def_pct", 1.0)]);
    let stranger = RoleGuide { role: "non mio".into(), sets: vec!["S".into(), "T".into()], ..other.clone() };
    let role = |id: &str| Role { id: id.into(), name: id.into(), tracks: Default::default(), weapon: None, filled: None };
    let worn = Gear { equipped_by: Some("dps".into()), ..echo("w", 25, PERFECT) };
    let gear = vec![echo("good", 25, PERFECT), echo("bad", 25, BAD), echo("new", 0, &[]), worn];
    let inventory = Inventory { roles: vec![role("dps"), role("tank")], gear, ..Default::default() };
    let guides = [stranger, dps(), other];
    let found: Vec<(&str, &str)> = advice::spare(&p, &guides, &inventory).iter().map(|x| (x.0.id.as_str(), x.1.role.as_str())).collect();
    assert_eq!(found, [("bad", "tank"), ("good", "dps")]);
}

#[test]
fn a_prospect_is_the_luck_of_a_finished_piece_and_an_average_for_a_new_one() {
    let (p, g) = (boost(), crit());
    let mut f = Fortune::new(&p);
    let top = p.rarities[0].steps.last().unwrap().to;
    let done = relic(top, &[("crit_dmg", 20.0), ("atk_pct", 8.0), ("atk", 20.0), ("spd", 2.0)]);
    assert_eq!(f.prospect(&g, &done), f.gear(&g, &done));
    let good = f.prospect(&g, &relic(0, &[("crit_dmg", 6.4), ("atk_pct", 4.3), ("atk", 20.0), ("spd", 2.0)])).unwrap();
    let bad = f.prospect(&g, &relic(0, &[("spd", 2.0), ("hp_pct", 4.3), ("atk", 20.0)])).unwrap();
    assert!(good > 60.0 && bad < 35.0, "{good} {bad}");
}
