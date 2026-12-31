//! Il giro dei personaggi su un gioco finto che perde tasti, li sente in ritardo e ha chi non indossa niente.

use std::time::{Duration, Instant};

use image::{Rgb, RgbImage};
use ludus_gear::read::Line;
use ludus_tour::{Album, AlbumScreens, Console, Zone};

const SCREENS: &str = r#"{"size":[400,300],"tap_ms":60,"cursor":{"color":[180,132,66],"near":50},"enter":[],"leave":[],
"player":[0,0,50,10],"protagonist":"Hero","who":[60,0,100,18],"next_role":"R1","previous_role":"L1",
"tabs":[{"id":"a","menu":[0,40,40,10],"keep":[[60,0,100,18],[250,100,100,20]]},{"id":"b","menu":[0,60,40,10],"keep":[[250,100,100,20]]},{"id":"g","menu":[0,80,40,10],"keep":[[250,100,100,20]]}],
"turn":["DN","UP"],
"gear":{"tab":"g","from":{"zone":[0,0,50,10],"text":"Wheel"},"shows":{"zone":[0,0,50,10],"text":"Bag"},"close":"O",
"marks":[[100,30,30,4],[140,30,30,4]],"color":{"color":[230,230,230],"near":20},"turn":["R1","L1"],"plus":[[100,200],[160,200]],
"panel":{"head":[[250,100,100,20]],"worn":[[250,140,60,10],"Remove"],"rarity":{"zone":[250,20,60,20],"hues":{"5":36}}}},
"read":{"name":{"tab":"a","zone":[250,100,100,20]},"weapon":{"tab":"b","zone":[250,100,100,20]},"no_weapon":"None","tracks":{}}}"#;

#[derive(Default)]
struct Game {
    roles: usize,
    bare: Vec<usize>,
    role: usize,
    tab: usize,
    slot: Option<usize>,
    /// Quando si è arrivati al posto: la linguetta si accende 200 ms dopo il pannello.
    moved: Option<Instant>,
    pressed: usize,
    lost: Vec<usize>,
    /// Sentiti 1,2 s dopo: chi ha ripremuto va oltre.
    late: Vec<usize>,
    owed: Vec<(Instant, String)>,
    /// Quando la lista si è chiusa: per 300 ms il nome resta scritto più piccolo.
    closed: Option<Instant>,
    /// ✕ premuti a lista aperta: ognuno toglierebbe un pezzo.
    removed: usize,
}

impl Game {
    fn feel(&mut self, button: &str) {
        let from = self.slot;
        match (button, self.slot) {
            ("X", None) if self.tab == 2 => self.slot = Some(0),
            ("X", _) => self.removed += 1,
            ("O", _) => (self.slot, self.closed) = (None, Some(Instant::now())),
            ("R1", Some(n)) => self.slot = Some((n + 1).min(1)),
            ("L1", Some(n)) => self.slot = Some(n.saturating_sub(1)),
            ("R1", None) => self.role = (self.role + 1) % self.roles,
            ("L1", None) => self.role = (self.role + self.roles - 1) % self.roles,
            ("DN", None) => self.tab = (self.tab + 1).min(2),
            ("UP", None) => self.tab = self.tab.saturating_sub(1),
            _ => {}
        }
        if self.slot != from {
            self.moved = Some(Instant::now());
        }
    }

    fn tick(&mut self) {
        while let Some(at) = self.owed.iter().position(|o| o.0 <= Instant::now()) {
            let button = self.owed.remove(at).1;
            self.feel(&button);
        }
    }

    fn draw(&self) -> RgbImage {
        let mut image = RgbImage::from_pixel(400, 300, Rgb([20, 20, 24]));
        let mut fill = |x: u32, y: u32, w: u32, h: u32, c: [u8; 3]| (y..y + h).for_each(|y| (x..x + w).for_each(|x| image.put_pixel(x, y, Rgb(c))));
        let mut code = |x: u32, y: u32, id: usize| (0..9).filter(|b| id >> b & 1 == 1).for_each(|b| fill(x + b * 10, y, 8, 18, [230, 230, 230]));
        let small = self.closed.is_some_and(|t| t.elapsed() < Duration::from_millis(300));
        code(if small { 64 } else { 60 }, 0, self.role + 1);
        // Aperta la lista, il pannello resta vuoto e fermo per un momento.
        let blank = self.slot == Some(0) && self.moved.is_some_and(|t| t.elapsed() < Duration::from_millis(150));
        if !blank {
            code(250, 100, (self.role + 1) * 16 + self.slot.map_or(self.tab, |n| 8 + n));
        }
        match self.slot {
            Some(_) if self.moved.is_some_and(|t| t.elapsed() < Duration::from_millis(200)) => {}
            Some(n) => fill(100 + n as u32 * 40, 30, 30, 4, [230, 230, 230]),
            None => fill(0, 40 + self.tab as u32 * 20, 20, 5, [180, 132, 66]),
        }
        if self.slot.is_none() && self.tab == 2 && self.bare.contains(&self.role) {
            for x in [100, 160] {
                fill(x - 9, 200, 19, 1, [220, 220, 220]);
                fill(x, 191, 1, 19, [220, 220, 220]);
            }
        }
        image
    }
}

impl Console for Game {
    fn press(&mut self, button: &str, _: &str) -> Result<(), String> {
        self.pressed += 1;
        if self.late.contains(&self.pressed) {
            self.owed.push((Instant::now() + Duration::from_millis(1000), button.to_owned()));
        } else if !self.lost.contains(&self.pressed) {
            self.feel(button);
        }
        Ok(())
    }
    fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
        self.tick();
        let text = if self.slot.is_some() { "Bag" } else { ["A", "B", "Wheel"][self.tab] };
        let name = format!("Form / {}", self.role);
        Ok(zones.iter().map(|z| vec![Line { text: if z[0] == 60 { name.clone() } else { text.into() }, rect: [0.0, 0.0, 40.0, 10.0] }]).collect())
    }
    fn pixels(&mut self, [x, y, w, h]: Zone) -> Result<RgbImage, String> {
        self.tick();
        Ok(image::imageops::crop_imm(&self.draw(), x, y, w, h).to_image())
    }
    fn wait(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// Il giro, e per ogni foto se mostra davvero ciò che dice.
fn tour(mut game: Game) -> (usize, Vec<String>) {
    let screens = AlbumScreens::parse(SCREENS).unwrap();
    let mut seen = Vec::new();
    let n = Album { console: &mut game, screens: &screens, most: usize::MAX }
        .run(&mut |photo, frame, _| {
            let id = (0..9).filter(|b| frame.get_pixel(254 + b * 10, 108).0[0] > 200).map(|b| 1usize << b).sum::<usize>();
            let part = ["a", "b", "g"].iter().position(|t| *t == photo.view).or_else(|| photo.view.strip_prefix("slot").map(|n| 8 + n.parse::<usize>().unwrap()));
            assert_eq!(id, (photo.role + 1) * 16 + part.unwrap_or(2), "{photo:?}");
            seen.push(format!("{}{}", photo.role, photo.view));
            Ok(())
        })
        .unwrap();
    assert_eq!(game.removed, 0, "nessun ✕ a lista aperta");
    (n, seen)
}

const ALL: [&str; 9] = ["0a", "0b", "0g", "0slot0", "0slot1", "1g", "1bare", "1b", "1a"];

#[test]
fn every_view_of_every_role_once() {
    assert_eq!(tour(Game { roles: 2, bare: vec![1], ..Default::default() }), (2, ALL.map(String::from).to_vec()));
}

/// Dopo la lista il nome si riscrive a un'altra grandezza proprio mentre si passa oltre, e il tasto si perde.
#[test]
fn a_name_drawn_again_is_not_the_end_of_the_list() {
    assert_eq!(tour(Game { roles: 3, lost: vec![8, 13], ..Default::default() }).0, 3);
}

#[test]
fn lost_and_late_presses_do_not_skip_a_view() {
    for (lost, late) in [(vec![1, 3, 4, 6], vec![]), (vec![], vec![2]), (vec![], vec![4])] {
        assert_eq!(tour(Game { roles: 2, bare: vec![1], lost, late, ..Default::default() }).1, ALL, "in ritardo o perso");
    }
}

#[test]
fn the_cross_needs_a_cursor_and_the_other_buttons_only_move() {
    let bad = SCREENS.replace(r#""next_role":"R1""#, r#""next_role":"Q""#).replace(r#""close":"O""#, r#""close":"X""#);
    let errors = AlbumScreens::parse(&bad).unwrap_err();
    assert_eq!(errors.lines().count(), 2, "{errors}");
}

/// «Relics» si legge anche in «Relic Switch».
#[test]
fn the_title_before_the_cross_is_not_the_one_of_the_list() {
    let errors = AlbumScreens::parse(&SCREENS.replace(r#""text":"Bag""#, r#""text":"Whee lbag""#)).unwrap_err();
    assert_eq!(errors.lines().count(), 1, "{errors}");
}

/// I dati veri passano gli stessi controlli.
#[test]
fn the_real_file_is_valid() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/hsr/album.json");
    AlbumScreens::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
}
