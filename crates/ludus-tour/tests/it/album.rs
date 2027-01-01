//! Il giro dei personaggi su un gioco finto che perde tasti, li sente in ritardo e ha chi non indossa niente.

use std::time::{Duration, Instant};

use image::{Rgb, RgbImage};
use ludus_gear::read::Line;
use crate::clock::Clock;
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
    /// Quanto dopo il pannello compare il ritratto col colore della rarità.
    fade: Duration,
    clock: Clock,
    /// Quanti personaggi si possiedono, se il gioco mostra anche gli altri.
    owned: Option<usize>,
}

impl Game {
    fn feel(&mut self, button: &str) {
        let from = self.slot;
        match (button, self.slot) {
            ("X", None) if self.tab == 2 => self.slot = Some(0),
            ("X", _) => self.removed += 1,
            ("O", _) => (self.slot, self.closed) = (None, Some(self.now())),
            ("R1", Some(n)) => self.slot = Some((n + 1).min(1)),
            ("L1", Some(n)) => self.slot = Some(n.saturating_sub(1)),
            ("R1", None) => self.role = (self.role + 1) % self.roles,
            ("L1", None) => self.role = (self.role + self.roles - 1) % self.roles,
            ("DN", None) => self.tab = (self.tab + 1).min(2),
            ("UP", None) => self.tab = self.tab.saturating_sub(1),
            _ => {}
        }
        if self.slot != from {
            self.moved = Some(self.now());
        }
    }

    fn tick(&mut self) {
        while let Some(at) = self.owed.iter().position(|o| o.0 <= self.now()) {
            let button = self.owed.remove(at).1;
            self.feel(&button);
        }
    }

    fn draw(&self) -> RgbImage {
        let mut image = RgbImage::from_pixel(400, 300, Rgb([20, 20, 24]));
        let mut fill = |x: u32, y: u32, w: u32, h: u32, c: [u8; 3]| (y..y + h).for_each(|y| (x..x + w).for_each(|x| image.put_pixel(x, y, Rgb(c))));
        let mut code = |x: u32, y: u32, id: usize| (0..9).filter(|b| id >> b & 1 == 1).for_each(|b| fill(x + b * 10, y, 8, 18, [230, 230, 230]));
        let small = self.closed.is_some_and(|t| self.since(t) < Duration::from_millis(300));
        code(if small { 64 } else { 60 }, 0, self.role + 1);
        // Aperta la lista, il pannello resta vuoto e fermo per un momento.
        let blank = self.slot == Some(0) && self.moved.is_some_and(|t| self.since(t) < Duration::from_millis(150));
        if !blank {
            code(250, 100, (self.role + 1) * 16 + self.slot.map_or(self.tab, |n| 8 + n));
        }
        if self.slot.is_some() && self.moved.is_some_and(|t| self.since(t) >= self.fade) {
            fill(250, 20, 60, 20, [200, 120, 40]);
        }
        match self.slot {
            Some(_) if self.moved.is_some_and(|t| self.since(t) < Duration::from_millis(200)) => {}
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
            self.owed.push((self.now() + Duration::from_millis(1000), button.to_owned()));
        } else if !self.lost.contains(&self.pressed) {
            self.feel(button);
        }
        Ok(())
    }
    fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
        self.tick();
        let text = if self.slot.is_some() { "Bag" } else if self.owned.is_some_and(|n| self.role >= n) { "" } else { ["A", "B", "Wheel"][self.tab] };
        let name = format!("Form / {}", self.role);
        Ok(zones.iter().map(|z| vec![Line { text: if z[0] == 60 { name.clone() } else { text.into() }, rect: [0.0, 0.0, 40.0, 10.0] }]).collect())
    }
    fn pixels(&mut self, [x, y, w, h]: Zone) -> Result<RgbImage, String> {
        self.clock.frame();
        self.tick();
        Ok(image::imageops::crop_imm(&self.draw(), x, y, w, h).to_image())
    }
    fn wait(&mut self, time: Duration) {
        self.clock.pass(time);
    }
    fn now(&self) -> Instant {
        self.clock.now()
    }
}

/// Il giro, e per ogni foto se mostra davvero ciò che dice.
fn tour(mut game: Game) -> (usize, Vec<String>) {
    let screens = AlbumScreens::parse(SCREENS).unwrap();
    let mut seen = Vec::new();
    let colored = game.fade < Duration::from_secs(1);
    let n = Album { console: &mut game, screens: &screens, most: usize::MAX }
        .run(&mut |photo, frame, _| {
            let id = (0..9).filter(|b| frame.get_pixel(254 + b * 10, 108).0[0] > 200).map(|b| 1usize << b).sum::<usize>();
            let part = ["a", "b", "g"].iter().position(|t| *t == photo.view).or_else(|| photo.view.strip_prefix("slot").map(|n| 8 + n.parse::<usize>().unwrap()));
            assert_eq!(id, (photo.role + 1) * 16 + part.unwrap_or(2), "{photo:?}");
            assert!(part.unwrap_or(2) < 8 || (frame.get_pixel(260, 30).0[0] == 200) == colored, "ritratto: {photo:?}");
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

/// Il testo è fermo prima che il ritratto sia comparso; se non compare mai si fotografa lo stesso.
#[test]
fn the_photo_waits_for_the_color_of_the_rarity() {
    for fade in [500, 3_600_000].map(Duration::from_millis) {
        assert_eq!(tour(Game { roles: 2, bare: vec![1], fade, ..Default::default() }).1, ALL, "{fade:?}");
    }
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

/// Zenless, l'1/1: dopo i 27 posseduti R1 passa agli altri, e il giro ne ha fotografati 43.
#[test]
fn the_walk_stops_at_the_last_role_owned() {
    let mut json: serde_json::Value = serde_json::from_str(SCREENS).unwrap();
    json.as_object_mut().unwrap().remove("gear");
    json["owned"] = serde_json::json!({"zone": [0, 0, 50, 10], "text": "A"});
    let screens = AlbumScreens::parse(&json.to_string()).unwrap();
    let mut game = Game { roles: 5, owned: Some(2), ..Default::default() };
    let mut seen = Vec::new();
    let n = Album { console: &mut game, screens: &screens, most: usize::MAX }.run(&mut |photo, _, _| {
        seen.push(format!("{}{}", photo.role, photo.view));
        Ok(())
    });
    assert_eq!((n, seen), (Ok(2), ["0a", "0b", "0g", "1a", "1b", "1g"].map(String::from).to_vec()));
}

/// I dati veri passano gli stessi controlli.
#[test]
fn the_real_file_is_valid() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/hsr/album.json");
    AlbumScreens::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
}

/// I menu di Zenless fino alla prima scheda: ogni tasto giusto porta al passo dopo.
struct Menus<'a> {
    screens: &'a AlbumScreens,
    at: usize,
    pressed: Vec<String>,
    /// Fotogrammi dati; uno su due è senza cursore, che pulsa.
    given: usize,
    /// Un'altra schermata, dove OPT fa altro.
    elsewhere: bool,
}

impl Console for Menus<'_> {
    fn press(&mut self, button: &str, _: &str) -> Result<(), String> {
        self.pressed.push(button.into());
        if self.screens.enter.get(self.at).is_some_and(|go| go.button == button) {
            self.at += 1;
        }
        Ok(())
    }

    fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
        let sign = self.at.checked_sub(1).and_then(|n| self.screens.enter[n].shows.as_ref());
        let home = self.screens.enter[0].needs.as_ref().filter(|_| self.at == 0 && !self.elsewhere);
        let sign = sign.or(home);
        let says = |z: &Zone| if *z == self.screens.player { "Hero" } else { sign.filter(|s| s.zone == *z).map_or("", |s| &s.text) };
        Ok(zones.iter().map(|z| vec![Line { text: says(z).into(), rect: [0.0; 4] }]).collect())
    }

    fn pixels(&mut self, [_, _, w, h]: Zone) -> Result<RgbImage, String> {
        let mut frame = RgbImage::new(w, h);
        self.given += 1;
        if let Some([x, y, w, h]) = self.at.checked_sub(1).and_then(|n| self.screens.enter[n].cursor).filter(|_| self.given % 2 == 0) {
            (x..x + w).for_each(|x| frame.put_pixel(x, y + h - 1, Rgb(self.screens.cursor.color)));
        }
        Ok(frame)
    }

    fn wait(&mut self, _: Duration) {}
}

#[test]
fn the_menu_that_leads_to_a_cross_at_once_is_followed_to_the_first_role() {
    let screens = AlbumScreens::parse(include_str!("../../../../games/zzz/album.json")).unwrap();
    let mut menus = Menus { screens: &screens, at: 0, pressed: Vec::new(), given: 0, elsewhere: false };
    assert_eq!(screens.open(&mut menus).as_deref(), Ok("Hero"));
    assert_eq!(menus.pressed, ["OPT", "X", "X"]);
}

/// Dal vivo l'1/1: con lo Storage aperto OPT non apre il menu, apre «Dismantle».
#[test]
fn nothing_is_pressed_where_the_world_is_not_seen() {
    let screens = AlbumScreens::parse(include_str!("../../../../games/zzz/album.json")).unwrap();
    let mut menus = Menus { screens: &screens, at: 0, pressed: Vec::new(), given: 0, elsewhere: true };
    assert!(screens.open(&mut menus).unwrap_err().contains("non premo OPT"));
    assert!(menus.pressed.is_empty());
}
