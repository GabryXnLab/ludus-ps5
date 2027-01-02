//! Le battaglie su un gioco finto che perde tasti e addebita energia.

use std::time::{Duration, Instant};

use image::{Rgb, RgbImage};
use ludus_gear::read::Line;
use crate::clock::Clock;
use ludus_tour::{spent, Battle, BattleScreens, Console, Fight, Zone};

const SCREENS: &str = r#"{"size":[400,300],"tap_ms":60,"cursor":{"color":[180,132,66],"near":50},
"enter":[{"button":"OPT","expect":"si apre la guida","needs":{"zone":[0,270,90,10],"text":"Phone"},"shows":{"zone":[0,0,50,10],"text":"Guide"}}],
"category":{"rows":{"first":[10,20,100,30],"step":1.0,"columns":1,"height":130},"name":[5,5,80,20]},
"entry":{"rows":{"first":[150,20,100,30],"step":1.0,"columns":1,"height":130},"name":[5,5,80,20]},
"title":[0,200,90,10],
"sheet":{"button":"T","shows":{"zone":[0,210,90,10],"text":"Challenge"},"price":{"energy":[100,200,50,10],"reserve":[160,200,50,10],"cost":[220,200,50,10]}},
"single":{"zone":[0,220,90,10],"text":"Attempts: 1"},
"team":{"button":"T","shows":{"zone":[0,230,90,10],"text":"Start Challenge"}},
"won":{"zone":[0,240,90,10],"text":"Challenge Completed"},
"again":{"button":"T","shows":{"zone":[0,250,90,10],"text":"One More Time"},"price":{"energy":[100,200,50,10],"reserve":[160,200,50,10],"cost":[220,200,50,10]}},
"waiting":{"zone":[0,260,90,10],"text":"Cast"},
"auto":{"button":"R1","zone":[300,0,20,20],"color":{"color":[205,170,80],"near":60},"pixels":30},
"leave":{"button":"O","expect":"si torna al gioco","shows":{"zone":[0,270,90,10],"text":"Phone"}}}"#;

const CATEGORIES: [&str; 3] = ["Calyx", "Shadow", "Cavern"];
const ENTRIES: [&str; 3] = ["Path of Aria", "Path of Drifting", "Path of Darkness"];

#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    World,
    Categories,
    Entries,
    Sheet,
    Team,
    Fight,
    Won,
}

struct Game {
    at: At,
    rows: [usize; 2],
    energy: String,
    attempts: String,
    title: String,
    auto: bool,
    /// Quante letture mancano alla vittoria, con l'automatico acceso.
    left: usize,
    /// Pressioni che il gioco non sente.
    deaf: Vec<usize>,
    /// La battaglia non fa calare l'energia letta.
    stuck: bool,
    pressed: Vec<String>,
    clock: Clock,
}

impl Game {
    fn new(energy: &str) -> Self {
        Self { at: At::World, rows: [0, 0], energy: energy.into(), attempts: "Attempts: 1".into(), title: "Challenge Completed".into(), auto: false, left: 0, deaf: vec![], stuck: false, pressed: vec![], clock: Clock::default() }
    }

    fn pay(&mut self) {
        let left: u32 = self.energy.split('/').next().unwrap().parse().unwrap();
        self.energy = format!("{}/300", if self.stuck { left } else { left - 40 });
        (self.at, self.auto, self.left) = (At::Fight, false, 3);
    }

    fn paid(&self) -> usize {
        self.pressed.iter().filter(|b| *b == "T").count()
    }
}

impl Console for Game {
    fn press(&mut self, button: &str, _: &str) -> Result<(), String> {
        self.pressed.push(button.into());
        if self.deaf.contains(&self.pressed.len()) {
            return Ok(());
        }
        match (self.at, button) {
            (At::World, "OPT") => self.at = At::Categories,
            (At::Categories, "RT") => self.at = At::Entries,
            (At::Categories, "DN") => self.rows[0] = (self.rows[0] + 1).min(2),
            (At::Entries, "DN") => self.rows[1] = (self.rows[1] + 1).min(2),
            (At::Entries, "UP") => self.rows[1] = self.rows[1].saturating_sub(1),
            (At::Entries, "X") => self.at = At::Sheet,
            (At::Sheet, "T") => self.at = At::Team,
            (At::Team | At::Won, "T") => self.pay(),
            (At::Fight, "R1") => self.auto = !self.auto,
            (At::Entries, "LT") => self.at = At::Categories,
            (At::Won, "O") => self.at = At::Sheet,
            (At::Sheet, "O") => self.at = At::Entries,
            (At::Entries, "O") => self.at = At::Categories,
            (At::Categories, "O") => self.at = At::World,
            other => panic!("tasto fuori posto: {other:?}"),
        }
        Ok(())
    }

    fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
        let price = matches!(self.at, At::Sheet | At::Won);
        let said = zones.iter().map(|&[x, y, ..]| match (x, y) {
            (0, 0) if matches!(self.at, At::Categories | At::Entries) => "Guide".into(),
            (15, y) if y < 180 => CATEGORIES[self.rows[0]].into(),
            (155, y) if y < 180 => ENTRIES[self.rows[1]].into(),
            (0, 200) if self.at == At::Sheet => format!("{}: {}", CATEGORIES[self.rows[0]], ENTRIES[self.rows[1]]),
            (0, 210) if self.at == At::Sheet => "Challenge".into(),
            // La schermata della squadra scrive nello stesso punto.
            (0, 210) if self.at == At::Team => "Start Challenge".into(),
            (0, 220) if self.at == At::Sheet => self.attempts.clone(),
            (0, 230) if self.at == At::Team => "Start Challenge".into(),
            (0, 240) if self.at == At::Won => self.title.clone(),
            (0, 250) if self.at == At::Won => "One More Time".into(),
            (0, 260) if self.at == At::Fight => "Cast".into(),
            (0, 270) if self.at == At::World => "Phone".into(),
            (100, 200) if price => self.energy.clone(),
            (160, 200) if price => "2400".into(),
            (220, 200) if price => "× 40".into(),
            _ => String::new(),
        });
        let lines = said.map(|text: String| if text.is_empty() { vec![] } else { vec![Line { text, rect: [0.0, 0.0, 80.0, 10.0] }] }).collect();
        if self.at == At::Fight && self.auto && zones == [[0, 240, 90, 10]] {
            self.left -= 1;
            if self.left == 0 {
                self.at = At::Won;
            }
        }
        Ok(lines)
    }

    fn pixels(&mut self, [x, y, w, h]: Zone) -> Result<RgbImage, String> {
        let mut image = RgbImage::new(400, 300);
        let mut fill = |x: u32, y: u32, w: u32, h: u32, c: [u8; 3]| (y..y + h).for_each(|y| (x..x + w).for_each(|x| image.put_pixel(x, y, Rgb(c))));
        let row = match self.at {
            At::Categories => Some((10, self.rows[0])),
            At::Entries => Some((150, self.rows[1])),
            _ => None,
        };
        if let Some((x, n)) = row {
            let y = 20 + 40 * n as u32;
            fill(x, y, 101, 31, [180, 132, 66]);
            fill(x + 2, y + 2, 97, 27, [30, 30, 30]);
        }
        if self.at == At::Fight && self.auto {
            fill(300, 0, 20, 20, [205, 170, 80]);
        }
        Ok(image::imageops::crop_imm(&image, x, y, w, h).to_image())
    }

    fn wait(&mut self, time: Duration) {
        self.clock.pass(time);
    }

    fn now(&self) -> Instant {
        self.clock.now()
    }
}

const NOW: u64 = 1_000_000;

fn fight(game: &mut Game, most: usize, book: &mut Vec<Fight>) -> Result<String, String> {
    limited(game, most, None, book)
}

fn limited(game: &mut Game, most: usize, limit: Option<u32>, book: &mut Vec<Fight>) -> Result<String, String> {
    let screens = BattleScreens::parse(SCREENS).unwrap();
    let mut saved = Vec::new();
    let end = Battle { console: game, screens: &screens, limit, now: &|| NOW }.run("Cavern: Path of Drifting", most, book, &mut |b| {
        saved = b.to_vec();
        Ok(())
    });
    if !saved.is_empty() {
        assert_eq!(&saved, book, "il registro salvato è quello finale");
    }
    end
}

fn paid(at: u64, times: usize) -> Vec<Fight> {
    vec![Fight { at, domain: "d".into(), cost: 40, energy: 200, left: Some(160), seconds: Some(60) }; times]
}

#[test]
fn without_a_limit_it_fights_until_the_energy_is_gone() {
    // Ciò che si è già speso oggi non conta.
    for (energy, fights, left) in [("300/300", 7, "20/300"), ("278/300", 6, "38/300"), ("62/300", 1, "22/300")] {
        let mut game = Game::new(energy);
        let mut book = paid(NOW - 80_000, 6);
        let said = fight(&mut game, usize::MAX, &mut book).unwrap();
        assert!(said.starts_with(&format!("{fights} battaglie; restano {}", left.split_once('/').unwrap().0)), "{said}");
        assert_eq!((game.energy.as_str(), game.at, book.len()), (left, At::World, 6 + fights));
    }
}

/// L'energia che non cala ferma dopo la prima: senza, il giro continuerebbe.
#[test]
fn energy_that_does_not_go_down_stops_it() {
    let mut game = Game::new("200/300");
    game.stuck = true;
    let mut book = Vec::new();
    assert!(fight(&mut game, usize::MAX, &mut book).unwrap_err().contains("prevista 160"));
    assert_eq!(book.len(), 1);
}

#[test]
fn a_chosen_limit_counts_the_last_day() {
    // Quattro già pagate oggi e una di ieri: ne restano due, anche se se ne chiedono cinque.
    let mut book = [paid(NOW - 90_000, 1), paid(NOW - 80_000, 4)].concat();
    let mut game = Game::new("278/300");
    let said = limited(&mut game, 5, Some(240), &mut book).unwrap();
    assert!(said.starts_with("2 battaglie; tetto"), "{said}");
    assert_eq!((game.energy.as_str(), game.at, game.paid()), ("198/300", At::World, 3), "un △ apre la squadra, due pagano");
    assert_eq!(book[6].left, Some(198));
    assert_eq!(spent(&book, NOW), 240);
}

#[test]
fn a_lost_button_is_pressed_again() {
    // OPT, DN, DN, RT, DN, X, △, △, R1: se ne perdono due, il primo RT e il △ che paga.
    let mut game = Game::new("100/300");
    game.deaf = vec![4, 9];
    let mut book = Vec::new();
    fight(&mut game, 1, &mut book).unwrap();
    assert_eq!((game.energy.as_str(), book.len()), ("60/300", 1));
}

#[test]
fn it_starts_from_any_screen_and_goes_back_up_the_list() {
    // Dalla scheda si perde anche il primo ◯.
    for (at, deaf) in [(At::Sheet, vec![1]), (At::Won, vec![]), (At::Entries, vec![])] {
        let mut game = Game::new("100/300");
        (game.at, game.rows[1], game.deaf) = (at, 2, deaf);
        fight(&mut game, 1, &mut Vec::new()).unwrap();
        assert_eq!(game.energy, "60/300", "{at:?}");
    }
}

#[test]
fn too_little_or_unreadable_energy_spends_nothing() {
    let mut book = Vec::new();
    let mut game = Game::new("39/300");
    assert!(fight(&mut game, 3, &mut book).unwrap().starts_with("0 battaglie; restano 39"));
    assert_eq!((game.paid(), game.at), (0, At::World));
    for unread in ["", "278", "/300", "278/", "620/300"] {
        let mut game = Game::new(unread);
        assert!(fight(&mut game, 3, &mut book).is_err(), "{unread}");
        assert_eq!(game.paid(), 0, "{unread}");
    }
    assert!(book.is_empty());
}

#[test]
fn a_misread_title_is_still_a_victory() {
    let mut game = Game::new("278/300");
    game.title = "Chollonae Comnlotod".into();
    assert!(fight(&mut game, 1, &mut Vec::new()).unwrap().starts_with("1 battaglie"));
}

#[test]
fn more_than_one_attempt_is_refused() {
    let mut game = Game::new("278/300");
    game.attempts = "Attempts: 12".into();
    assert!(fight(&mut game, 1, &mut Vec::new()).is_err());
    assert_eq!(game.paid(), 0);
}

#[test]
fn the_real_screens_are_valid() {
    BattleScreens::parse(include_str!("../../../../games/hsr/battle.json")).unwrap();
}

/// Il 31/12 la lista dei domini cominciava 28 pixel più in alto del giorno prima: lato sotto della prima riga a 280, non a 308.
#[test]
fn the_first_domain_is_seen_wherever_the_list_starts() {
    let real: serde_json::Value = serde_json::from_str(include_str!("../../../../games/hsr/battle.json")).unwrap();
    let rows: ludus_tour::Grid = serde_json::from_value(real["entry"]["rows"].clone()).unwrap();
    let cursor = serde_json::from_value(real["cursor"].clone()).unwrap();
    for (top, bottom) in [(193, 282), (221, 310)] {
        let mut frame = image::RgbImage::new(1280, 720);
        for (x, y) in (460..1106).flat_map(|x| (top..=bottom).map(move |y| (x, y))) {
            if x < 465 || x > 1100 || y < top + 4 || y + 4 > bottom {
                frame.put_pixel(x, y, image::Rgb([180, 132, 66]));
            }
        }
        assert!(rows.cursor(&cursor, &frame).is_some_and(|(_, y)| y.abs_diff(bottom) <= 6), "{top}");
    }
}
