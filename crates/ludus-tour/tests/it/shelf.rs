//! Il giro dell'inventario su una griglia finta che scorre, perde tasti e ha pezzi uguali.

use std::time::{Duration, Instant};

use image::{Rgb, RgbImage};
use ludus_gear::read::Line;
use ludus_tour::{Console, ShelfScreens, Shot, Walk, Zone};

const SCREENS: &str = r#"{"size":[400,300],"tap_ms":60,"cursor":{"color":[180,132,66],"near":50},"enter":[],"leave":[],"turn":["R1","L1"],
"pages":[{"id":"p","kind":"gear","title":{"zone":[0,0,50,10],"text":"Bag"},"count":[300,0,60,10],
"grid":{"first":[20,20,40,40],"step":45.0,"columns":4,"height":190},
"panel":{"head":[[250,100,100,20]],"worn":[[250,140,60,10],"Worn"],"rarity":{"zone":[250,20,60,20],"hues":{"5":36,"4":265}}},"least_rarity":5}]}"#;

/// Tre righe visibili; più in basso scorre la griglia, e i riquadri finiscono 9 pixel più giù.
pub struct Bag {
    pub ids: Vec<u32>,
    /// Blocco e scarto di ogni pezzo, e quanti tasti delle etichette si perdono dal primo.
    pub marks: Vec<[bool; 2]>,
    pub deaf: usize,
    /// Tasti delle etichette arrivati: (tasto, casella).
    pub marked: Vec<(String, usize)>,
    /// Il simbolo del set, sotto il nome.
    pub sets: Vec<u32>,
    /// Cosa succede al sacco dopo un'etichetta.
    pub then: Option<fn(&mut Bag)>,
    poor_from: usize,
    /// Tutte le caselle hanno lo stesso disegno: solo il pannello distingue i pezzi.
    alike: bool,
    pub at: usize,
    top: usize,
    lost: Vec<usize>,
    /// Pressioni che il gioco sente solo quando arriva la seguente.
    late: Vec<usize>,
    owed: Option<String>,
    /// Pressioni che il gioco sente due volte, la seconda 60 ms dopo.
    twice: Vec<usize>,
    due: Option<(Instant, String)>,
    pub pressed: usize,
    says: String,
    /// Quanto il cursore resta disegnato sulla casella di prima, col pannello già nuovo.
    trails: Duration,
    was: (usize, Instant),
    /// Quanto il pannello resta quello di prima, col cursore già sulla casella nuova.
    lags: Duration,
}

impl Bag {
    pub fn new(ids: Vec<u32>) -> Self {
        let says = format!("{}/900", ids.len());
        let marks = vec![[false; 2]; ids.len()];
        let sets = vec![1; ids.len()];
        Self { ids, sets, marks, deaf: 0, marked: vec![], then: None, poor_from: usize::MAX, alike: false, at: 0, top: 0, lost: vec![], late: vec![], owed: None, twice: vec![], due: None, pressed: 0, says, trails: Duration::ZERO, lags: Duration::ZERO, was: (0, Instant::now()) }
    }

    fn draw(&self) -> RgbImage {
        let mut image = RgbImage::from_pixel(400, 300, Rgb([20, 20, 24]));
        let mut fill = |x: u32, y: u32, w: u32, h: u32, c: [u8; 3]| (y..y + h).for_each(|y| (x..x + w).for_each(|x| image.put_pixel(x, y, Rgb(c))));
        let down = if self.top > 0 { 9 } else { 0 };
        for (n, id) in self.ids.iter().enumerate().skip(self.top * 4).take(12) {
            let (x, y) = (20 + (n % 4) as u32 * 45, 20 + down + (n / 4 - self.top) as u32 * 45);
            if n == if self.was.1.elapsed() < self.trails { self.was.0 } else { self.at } {
                fill(x, y - 2, 41, 45, [176, 147, 98]);
            }
            fill(x + 3, y + 3, 34, 35, [40, if self.alike { 90 } else { (id * 37 % 200) as u8 }, 60]);
            // Le caselle rare hanno il fondo dello stesso colore del cursore (5 stelle, visto il 2026-12-30).
            fill(x + 3, y + 28, 34, 12, [180, 132, 66]);
        }
        let id = self.ids[if self.was.1.elapsed() < self.lags { self.was.0 } else { self.at }];
        (0..10).filter(|b| id >> b & 1 == 1).for_each(|b| fill(250 + b * 10, 100, 8, 18, [230, 230, 230]));
        fill(250, 124, 6 * self.sets[self.at], 8, [230; 3]);
        for (n, on) in self.marks[self.at].iter().enumerate() {
            fill(330 + 20 * n as u32, 60, 10, 10, if *on { [220; 3] } else { [90; 3] });
        }
        fill(250, 20, 60, 20, if self.at < self.poor_from { [200, 140, 40] } else { [130, 60, 200] });
        image
    }
}

impl Console for Bag {
    fn press(&mut self, button: &str, _: &str) -> Result<(), String> {
        self.pressed += 1;
        if self.lost.contains(&self.pressed) {
            return Ok(());
        }
        if self.late.contains(&self.pressed) {
            self.owed = Some(button.to_owned());
            return Ok(());
        }
        if self.twice.contains(&self.pressed) {
            self.due = Some((Instant::now() + Duration::from_millis(60), button.to_owned()));
        }
        if let Some(owed) = self.owed.take() {
            self.press(&owed, "in ritardo")?;
        }
        if let Some(n) = ["L3", "L2"].iter().position(|b| *b == button) {
            if self.deaf > 0 {
                self.deaf -= 1;
                return Ok(());
            }
            // Una delle due spegne l'altra.
            let on = !self.marks[self.at][n];
            self.marks[self.at] = [on && n == 0, on && n == 1];
            self.marked.push((button.to_owned(), self.at));
            if let Some(then) = self.then {
                then(self);
            }
            return Ok(());
        }
        let last = self.ids.len() - 1;
        self.was = (self.at, Instant::now());
        match button {
            "RT" if self.at % 4 < 3 && self.at < last => self.at += 1,
            "LT" if self.at % 4 > 0 => self.at -= 1,
            "DN" if self.at / 4 < last / 4 => self.at = (self.at + 4).min(last),
            "RT" | "LT" | "DN" => {}
            other => panic!("{other} nell'inventario"),
        }
        self.top = self.top.max((self.at / 4).saturating_sub(2));
        Ok(())
    }

    fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
        Ok(zones.iter().map(|_| vec![Line { text: self.says.clone(), rect: [0.0, 0.0, 50.0, 10.0] }]).collect())
    }

    fn pixels(&mut self, [x, y, w, h]: Zone) -> Result<RgbImage, String> {
        if let Some((_, button)) = self.due.take_if(|d| d.0 <= Instant::now()) {
            self.press(&button, "in ritardo")?;
        }
        Ok(image::imageops::crop_imm(&self.draw(), x, y, w, h).to_image())
    }

    fn wait(&mut self, _: Duration) {}
}

/// I pezzi passati, e quali segnati «uguale al precedente».
fn walk(bag: &mut Bag) -> (Result<usize, String>, Vec<usize>, Vec<usize>) {
    let screens = ShelfScreens::parse(SCREENS).unwrap();
    let ids = bag.ids.clone();
    let (mut seen, mut same) = (vec![], vec![]);
    let end = Walk::new(bag, &screens, &screens.pages[0]).unwrap().patient(Duration::from_millis(400)).run(&mut |shot, panel| {
        let bits: u32 = (0..10).filter(|b| panel.get_pixel(b * 10 + 3, 85).0[0] > 200).map(|b| 1 << b).sum();
        seen.push(ids.iter().position(|id| *id == bits).expect("un pannello che esiste"));
        if shot.same {
            same.push(shot.n);
        }
        Ok(())
    });
    (end, seen, same)
}

#[test]
fn every_piece_once_with_scrolling_lost_presses_and_a_short_last_row() {
    for total in [1, 7, 12, 22] {
        let mut bag = Bag::new((1..=total).collect());
        bag.lost = vec![2, 9, 15];
        let (end, mut seen, same) = walk(&mut bag);
        assert_eq!((end, same.len()), (Ok(total as usize), 0), "{total}");
        seen.sort_unstable();
        assert_eq!(seen, (0..total as usize).collect::<Vec<_>>(), "{total}");
    }
}

#[test]
fn a_late_press_taken_for_lost_does_not_skip_a_piece() {
    let mut bag = Bag::new((1..=12).collect());
    // La seconda a destra, e una verso sinistra nella riga dopo.
    bag.late = vec![2, 8];
    let (end, mut seen, _) = walk(&mut bag);
    seen.sort_unstable();
    assert_eq!((end, seen), (Ok(12), (0..12).collect::<Vec<_>>()));
}

#[test]
fn a_late_press_heard_after_arriving_does_not_loop_or_skip() {
    let mut bag = Bag::new((1..=12).collect());
    bag.twice = vec![2, 8];
    bag.lags = Duration::from_millis(120);
    let (end, mut seen, _) = walk(&mut bag);
    seen.sort_unstable();
    seen.dedup();
    assert_eq!((end, seen), (Ok(12), (0..12).collect::<Vec<_>>()));
}

#[test]
fn several_presses_lost_in_a_row_are_not_the_end_of_it() {
    let mut bag = Bag::new((1..=12).collect());
    // A destra, e poi scendendo.
    bag.lost = vec![2, 3, 4, 7, 8, 9];
    let (end, mut seen, _) = walk(&mut bag);
    seen.sort_unstable();
    assert_eq!((end, seen), (Ok(12), (0..12).collect::<Vec<_>>()));
}

#[test]
fn a_stopped_walk_goes_on_from_the_last_photo() {
    let screens = ShelfScreens::parse(SCREENS).unwrap();
    let page = &screens.pages[0];
    // Fermo a metà di una riga verso sinistra, e subito dopo essere sceso.
    for stop in [6, 9] {
        let mut bag = Bag::new((1..=22).collect());
        let mut shots: Vec<(Shot, RgbImage)> = vec![];
        let end = Walk::new(&mut bag, &screens, page).unwrap().run(&mut |shot, photo| {
            shots.push((shot, photo));
            if shots.len() == stop { Err("interrotto".into()) } else { Ok(()) }
        });
        assert!(end.is_err());
        let before: Vec<Shot> = shots.iter().map(|s| s.0.clone()).collect();
        let mut walk = Walk::new(&mut bag, &screens, page).unwrap().patient(Duration::from_millis(400));
        assert!(walk.stands_on(&before[stop - 1], &shots[stop - 1].1));
        assert!(!walk.stands_on(&before[stop - 2], &shots[stop - 2].1));
        let end = walk.resume(&before, &mut |shot, photo| {
            shots.push((shot, photo));
            Ok(())
        });
        assert_eq!(end, Ok(22));
        assert_eq!(shots.iter().map(|s| s.0.n).collect::<Vec<_>>(), (0..22).collect::<Vec<_>>());
        let panels: std::collections::BTreeSet<Vec<u8>> = shots.iter().map(|s| s.1.as_raw().clone()).collect();
        assert_eq!(panels.len(), 22, "ogni pezzo una volta");
    }
}

#[test]
fn rows_that_look_the_same_still_scroll() {
    let mut bag = Bag::new((1..=24).collect());
    bag.alike = true;
    assert_eq!(walk(&mut bag).0, Ok(24));
}

#[test]
fn a_panel_faster_than_the_cursor_is_not_a_scroll() {
    let mut bag = Bag::new((1..=12).collect());
    bag.trails = Duration::from_millis(250);
    let (end, mut seen, _) = walk(&mut bag);
    seen.sort_unstable();
    assert_eq!((end, seen), (Ok(12), (0..12).collect::<Vec<_>>()));
}

#[test]
fn twins_are_kept_and_flagged() {
    let (end, seen, same) = walk(&mut Bag::new(vec![1, 2, 2, 3]));
    assert_eq!((end, seen, same), (Ok(4), vec![0, 1, 1, 3], vec![2]));
}

#[test]
fn a_total_that_does_not_match_is_an_error() {
    let mut bag = Bag::new(vec![1, 2, 3]);
    bag.says = "4/900".into();
    assert!(walk(&mut bag).0.unwrap_err().contains("4/900"));
}

#[test]
fn it_stops_after_a_whole_row_below_the_wanted_rarity() {
    let mut bag = Bag::new((1..=40).collect());
    bag.poor_from = 6;
    // A serpentina la seconda riga si legge 7, 6, 5, 4: la prima tutta sotto è la terza.
    assert_eq!(walk(&mut bag).0, Ok(12));
}

#[test]
fn the_game_file_is_valid_and_only_moves_inside_the_bag() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/hsr/shelf.json");
    let json = std::fs::read_to_string(path).unwrap();
    ShelfScreens::parse(&json).unwrap();
    assert!(ShelfScreens::parse(&json.replace(r#""R1""#, r#""OPT""#)).is_err());
}

/// Wuthering Waves: in griglia R1 è un comando e □ smonta. Si sfoglia solo dalla colonna, quindi con le croci.
#[test]
fn where_the_shoulder_buttons_act_pages_turn_from_the_column() {
    let json = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/wuwa/shelf.json")).unwrap();
    let game = ShelfScreens::parse(&json).unwrap();
    let errors = |change: &dyn Fn(&mut ShelfScreens)| {
        let mut changed = game.clone();
        change(&mut changed);
        changed.validate().len()
    };
    assert_eq!(errors(&|_| {}), 0);
    assert_eq!(errors(&|g| g.turn[0] = "R1".into()), 1);
    assert_eq!(errors(&|g| g.release = 0), 2);
    assert_eq!(errors(&|g| g.grasp[0].button = "Q".into()), 1);
    assert_eq!(errors(&|g| g.enter[4].arrow = None), 2, "✕ senza cursore, e un tasto che non dice cosa si vede");
}

/// Le distanze sono quelle misurate sulle foto vere: fino a 1,4 lo stesso ritratto, da 4,0 un altro.
#[test]
fn a_face_never_seen_is_nobody() {
    let face = |shift: u8| image::RgbImage::from_fn(60, 30, |x, y| image::Rgb([(x * 3) as u8 + shift, (y * 5) as u8 + shift, 90 + shift]));
    let known = ludus_tour::print_of(&face(0));
    let wearers = ludus_tour::Wearers { zone: [0, 0, 60, 30], known: [("Ann: Harmony".to_owned(), known), ("Bob".to_owned(), "zz".to_owned())].into() };
    let who = |shift| wearers.who(&ludus_tour::print_of(&face(shift))).map(str::to_owned);
    assert_eq!((who(0), who(1), who(4)), (Some("Ann: Harmony".into()), Some("Ann: Harmony".into()), None));
}
