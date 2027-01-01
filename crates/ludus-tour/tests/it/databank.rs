//! La lettura dei piani su un gioco finto: menu, colonna delle schermate, elenco dei set.

use std::time::{Duration, Instant};

use image::{Rgb, RgbImage};
use ludus_gear::read::Line;
use crate::clock::Clock;
use ludus_tour::{Console, PlanScreens, Zone};

const PAGES: [&str; 6] = ["Data Bank", "Echo Gallery", "Sonata Gallery", "Data Merge", "Data Modify", "Echo Management"];
const SETS: [(&str, u32); 4] = [("Vow for Tomorrow", 0), ("Molten Rift", 2), ("Void Thunder", 1), ("Midnight Veil", 0)];

#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    World,
    Menu(usize),
    Page(usize),
    List(usize),
}

struct Game {
    screens: PlanScreens,
    at: At,
    pressed: usize,
    lost: Vec<usize>,
    /// Il tasto verso l'elenco non ci porta: il fuoco resta sulla colonna, dove giù cambia schermata.
    stuck: bool,
    /// Nel mondo c'è un cespuglio del colore del cursore, dove il menu avrebbe il suo.
    golden: bool,
    clock: Clock,
}

impl Console for Game {
    fn press(&mut self, button: &str, _: &str) -> Result<(), String> {
        self.pressed += 1;
        if self.lost.contains(&self.pressed) {
            return Ok(());
        }
        self.at = match (self.at, button) {
            (At::World, "OPT") => At::Menu(0),
            (At::Menu(0), "DN") => At::Menu(1),
            (At::Menu(n @ 1..), "RT") => At::Menu((n + 1).min(4)),
            (At::Menu(3), "X") => At::Page(0),
            (At::Menu(_), "O") => At::World,
            (At::Page(n), "DN") => At::Page((n + 1) % 6),
            (At::Page(5), "RT") => if self.stuck { At::Page(5) } else { At::List(0) },
            (At::Page(_) | At::List(_), "O") => At::Menu(3),
            (At::List(n), "DN") => At::List((n + 1).min(SETS.len() - 1)),
            (at, button) => panic!("{button} su {at:?}: il gioco vero farebbe un danno"),
        };
        Ok(())
    }

    fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
        let s = &self.screens;
        let page = match self.at {
            At::Page(n) => Some(n),
            At::List(_) => Some(5),
            _ => None,
        };
        let set = if let At::List(n) = self.at { n } else { 0 };
        let line = |t: String, y: f64| Line { text: t, rect: [0.0, y, 90.0, 18.0] };
        Ok(zones.iter().map(|z| match (page, self.at) {
            (None, At::World) if *z == s.leave[1].shows.as_ref().unwrap().zone => vec![line("Map".into(), 0.0)],
            (None, At::Menu(_)) if *z == s.leave[0].shows.as_ref().unwrap().zone => vec![line("Terminal".into(), 0.0)],
            (Some(n), _) if *z == s.title.zone => vec![line(PAGES[n].into(), 0.0)],
            (Some(5), _) if *z == s.set.zone => vec![line(format!("{} Management Plan", SETS[set].0), 0.0)],
            (Some(5), _) if *z == s.list => SETS.iter().enumerate().map(|(n, (set, plans))| line(format!("{set} ({plans})"), 65.0 * n as f64)).collect(),
            (Some(5), _) if *z == s.counts["cost3"] => vec![line(SETS[set].1.to_string(), 0.0)],
            _ => vec![],
        }).collect())
    }

    fn pixels(&mut self, zone: Zone) -> Result<RgbImage, String> {
        let mut image = RgbImage::from_pixel(zone[2], zone[3], Rgb([20; 3]));
        let arrow = if let At::Menu(n) = self.at { self.screens.enter.get(n).and_then(|g| g.arrow) } else { None };
        let bush = self.golden && self.at == At::World && self.screens.enter.iter().any(|g| g.arrow == Some(zone));
        if arrow == Some(zone) || bush {
            (0..81).for_each(|n| image.put_pixel(8 + n % 9, 8 + n / 9, Rgb([240, 220, 110])));
        }
        Ok(image)
    }

    fn wait(&mut self, time: Duration) {
        self.clock.pass(time);
    }

    fn now(&self) -> Instant {
        self.clock.now()
    }
}

fn game(lost: &[usize]) -> Game {
    let json = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/wuwa/plans.json")).unwrap();
    Game { screens: PlanScreens::parse(&json).unwrap(), at: At::World, pressed: 0, lost: lost.to_vec(), stuck: false, golden: false, clock: Clock::default() }
}

fn survey(game: &mut Game) -> Result<Vec<(String, Option<u32>)>, String> {
    let screens = game.screens.clone();
    screens.survey(game).map(|s| {
        assert_eq!(s.junk, Some(false));
        assert!(s.sets.iter().all(|l| l.by_slot["cost3"] == l.owned && l.by_slot["cost4"].is_none()), "ciò che non si legge non è zero");
        s.sets.into_iter().map(|l| (l.set, l.owned)).collect()
    })
}

#[test]
fn every_set_is_listed_with_its_plans_and_the_game_is_left_as_it_was() {
    // Anche col secondo passo nell'elenco perso (dopo i 10 per entrare e quello verso l'elenco).
    for lost in [&[][..], &[13]] {
        let mut game = game(lost);
        let all: Vec<_> = SETS.iter().map(|(set, n)| ((*set).to_owned(), Some(*n))).collect();
        assert_eq!((survey(&mut game), game.at), (Ok(all), At::World), "{lost:?}");
    }
}

/// Dal vivo il 31/12: il percorso ripartiva da metà menu, e i suoi tasti cambiavano personaggio nel mondo.
#[test]
fn a_golden_bush_in_the_world_is_not_the_cursor_of_the_menu() {
    let mut game = game(&[]);
    game.golden = true;
    assert_eq!((survey(&mut game).map(|s| s.len()), game.at), (Ok(SETS.len()), At::World));
}

/// Se il fuoco resta sulla colonna, giù porta a un'altra schermata: ci si ferma lì, prima di un altro tasto.
#[test]
fn a_different_screen_stops_it() {
    let mut game = game(&[]);
    game.stuck = true;
    assert!(survey(&mut game).unwrap_err().contains("Data Bank"));
    assert_eq!((game.at, game.pressed), (At::Page(0), 12));
}

#[test]
fn nothing_but_moving_is_allowed_inside() {
    let screens = game(&[]).screens;
    let errors = |change: &dyn Fn(&mut PlanScreens)| {
        let mut changed = screens.clone();
        change(&mut changed);
        changed.validate().len()
    };
    assert_eq!(errors(&|_| {}), 0);
    for button in ["T", "Q", "R2", "L1", "X", "TP", "O"] {
        assert_eq!(errors(&|s| s.into = button.into()), 1, "{button}");
    }
    assert_eq!(errors(&|s| s.enter[7].button = "X".into()), 1);
    assert_eq!(errors(&|s| s.leave[0].button = "T".into()), 1);
    assert_eq!(errors(&|s| s.enter[3].arrow = Some([1270, 0, 36, 36])), 1);
}
