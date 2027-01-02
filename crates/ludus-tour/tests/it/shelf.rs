//! Il giro dell'inventario su una griglia finta che scorre, perde tasti e ha pezzi uguali.

use std::time::{Duration, Instant};

use image::{Rgb, RgbImage};
use ludus_gear::read::Line;
use crate::clock::Clock;
use ludus_tour::{Console, ShelfScreens, Shot, Walk, Zone};

const SCREENS: &str = r#"{"size":[400,300],"tap_ms":60,"cursor":{"color":[180,132,66],"near":50},"enter":[],"leave":[],"turn":["R1","L1"],
"pages":[{"id":"p","kind":"gear","title":{"zone":[0,0,50,10],"text":"Bag"},"count":[300,0,60,10],
"grid":{"first":[20,20,40,40],"step":45.0,"columns":4,"height":190},
"panel":{"head":[[250,100,100,20]],"worn":[[250,140,60,10],"Worn"],"rarity":{"zone":[250,20,60,20],"hues":{"5":36,"4":265}}},"least_rarity":5}]}"#;

/// Tre righe visibili; più in basso scorre la griglia, e i riquadri finiscono 9 pixel più giù.
pub struct Bag {
    /// Righe che girano in tondo.
    pub round: bool,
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
    /// Oltre l'ultima colonna si va a capo, e indietro.
    wraps: bool,
    due: Option<(Instant, String)>,
    /// Da questa pressione il gioco è sordo per un po', e poi sente tutto insieme.
    pub mute: Option<(usize, Duration)>,
    mute_since: Option<Instant>,
    held: Vec<String>,
    pub pressed: usize,
    says: String,
    /// Quanto il cursore resta disegnato sulla casella di prima, col pannello già nuovo.
    trails: Duration,
    was: (usize, Instant),
    /// Quanto il pannello resta quello di prima, col cursore già sulla casella nuova.
    lags: Duration,
    /// La pressione dopo la quale il fuoco è sulla colonna delle pagine, e se ci è adesso.
    strays: Option<usize>,
    astray: bool,
    /// Lo sfondo dietro il pannello, che è il mondo.
    pub ground: [u8; 3],
    /// Fotogrammi dati, e di quanti pixel il riquadro del cursore è più alto in ognuno.
    given: usize,
    pub given_at_mark: usize,
    pub swells: Box<dyn Fn(usize) -> u32>,
    clock: Clock,
    /// Ogni quanti fotogrammi il cursore non si riconosce; 0 = mai.
    blinks: usize,
}

impl Bag {
    pub fn new(ids: Vec<u32>) -> Self {
        let says = format!("{}/900", ids.len());
        let marks = vec![[false; 2]; ids.len()];
        let sets = vec![1; ids.len()];
        let clock = Clock::default();
        Self { ids, sets, marks, deaf: 0, marked: vec![], then: None, poor_from: usize::MAX, alike: false, at: 0, top: 0, lost: vec![], late: vec![], owed: None, twice: vec![], wraps: false, due: None, mute: None, mute_since: None, held: vec![], pressed: 0, says, round: false, trails: Duration::ZERO, lags: Duration::ZERO, strays: None, astray: false, ground: [20, 20, 24], given: 0, given_at_mark: 0, swells: Box::new(|_| 0), blinks: 0, was: (0, clock.now()), clock }
    }

    fn draw(&self) -> RgbImage {
        let mut image = RgbImage::from_pixel(400, 300, Rgb(self.ground));
        let mut fill = |x: u32, y: u32, w: u32, h: u32, c: [u8; 3]| (y..y + h).for_each(|y| (x..x + w).for_each(|x| image.put_pixel(x, y, Rgb(c))));
        let down = if self.top > 0 { 9 } else { 0 };
        for (n, id) in self.ids.iter().enumerate().skip(self.top * 4).take(12) {
            let (x, y) = (20 + (n % 4) as u32 * 45, 20 + down + (n / 4 - self.top) as u32 * 45);
            let hidden = self.blinks > 0 && self.given % self.blinks == 0;
            if !hidden && n == if self.since(self.was.1) < self.trails { self.was.0 } else { self.at } {
                fill(x, y - 2, 41, 45 + (self.swells)(self.given), [176, 147, 98]);
            }
            fill(x + 3, y + 3, 34, 35, [40, if self.alike { 90 } else { (id * 37 % 200) as u8 }, 60]);
            // Le caselle rare hanno il fondo dello stesso colore del cursore (5 stelle, visto il 2026-12-30).
            fill(x + 3, y + 28, 34, 12, [180, 132, 66]);
        }
        let id = self.ids[if self.since(self.was.1) < self.lags { self.was.0 } else { self.at }];
        // Fra un pezzo e l'altro il pannello è nero.
        let black = self.round && self.since(self.was.1) < Duration::from_millis(60);
        (0..10).filter(|b| !black && id >> b & 1 == 1).for_each(|b| fill(250 + b * 10, 100, 8, 18, [230, 230, 230]));
        fill(250, 124, 6 * self.sets[self.at], 8, [230; 3]);
        for (n, on) in self.marks[self.at].iter().enumerate() {
            fill(330 + 20 * n as u32, 60, 10, 10, if *on { [220; 3] } else { [90; 3] });
        }
        fill(250, 20, 60, 20, if self.at < self.poor_from { [200, 140, 40] } else { [130, 60, 200] });
        image
    }
}

impl Bag {
    /// Finita la sordità: i tasti tenuti da parte, tutti insieme.
    fn wake(&mut self) -> Result<(), String> {
        self.mute = None;
        std::mem::take(&mut self.held).iter().try_for_each(|b| self.press(b, "arretrato"))
    }
}

impl Console for Bag {
    fn press(&mut self, button: &str, _: &str) -> Result<(), String> {
        self.pressed += 1;
        if self.astray {
            assert!(button != "DN", "sfoglia le pagine");
            self.astray = button != "RT";
            return Ok(());
        }
        self.astray = self.strays == Some(self.pressed);
        if self.astray || self.lost.contains(&self.pressed) {
            return Ok(());
        }
        if let Some((_, long)) = self.mute.filter(|m| self.pressed >= m.0) {
            let since = *self.mute_since.get_or_insert(self.clock.now());
            if self.since(since) < long {
                self.held.push(button.to_owned());
                return Ok(());
            }
            self.wake()?;
        }
        if self.late.contains(&self.pressed) {
            self.owed = Some(button.to_owned());
            return Ok(());
        }
        if self.twice.contains(&self.pressed) {
            self.due = Some((self.clock.now() + Duration::from_millis(60), button.to_owned()));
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
            self.given_at_mark = self.given;
            self.marked.push((button.to_owned(), self.at));
            if let Some(then) = self.then {
                then(self);
            }
            return Ok(());
        }
        let last = self.ids.len() - 1;
        self.was = (self.at, self.clock.now());
        let row = self.at / 4 * 4;
        match button {
            "RT" if self.round => self.at = if self.at % 4 == 3 || self.at == last { row } else { self.at + 1 },
            "LT" if self.round => self.at = if self.at == row { (row + 3).min(last) } else { self.at - 1 },
            "DN" if self.round && row / 4 == last / 4 => self.at %= 4,
            "RT" if self.wraps && self.at < last => self.at += 1,
            "LT" if self.wraps && self.at > 0 => self.at -= 1,
            "RT" if self.at % 4 < 3 && self.at < last => self.at += 1,
            "LT" if self.at % 4 > 0 => self.at -= 1,
            "DN" if self.at / 4 < last / 4 => self.at = (self.at + 4).min(last),
            "UP" if self.at >= 4 => self.at -= 4,
            "RT" | "LT" | "DN" | "UP" => {}
            other => panic!("{other} nell'inventario"),
        }
        self.top = self.top.clamp((self.at / 4).saturating_sub(2), self.at / 4);
        Ok(())
    }

    fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
        let says = |z: &Zone| if z[1] < 280 { self.says.clone() } else if self.astray { "Confirm".into() } else { "Return".into() };
        Ok(zones.iter().map(|z| vec![Line { text: says(z), rect: [0.0, 0.0, 50.0, 10.0] }]).collect())
    }

    fn pixels(&mut self, [x, y, w, h]: Zone) -> Result<RgbImage, String> {
        if self.mute.zip(self.mute_since).is_some_and(|((_, long), since)| self.since(since) >= long) {
            self.wake()?;
        }
        if let Some((_, button)) = self.due.take_if(|d| d.0 <= self.clock.now()) {
            self.press(&button, "in ritardo")?;
        }
        self.given += 1;
        self.clock.frame();
        Ok(image::imageops::crop_imm(&self.draw(), x, y, w, h).to_image())
    }

    fn wait(&mut self, time: Duration) {
        self.clock.pass(time);
    }

    fn now(&self) -> Instant {
        self.clock.now()
    }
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

/// Dal vivo il 31/12, reliquia 1400: riga verso sinistra, il gioco sordo più a lungo di tutti i tentativi e i ← arrivati dopo il ↓.
#[test]
fn a_deaf_spell_in_the_middle_of_a_row_is_not_the_end_of_it() {
    let mut bag = Bag::new((1..=12).collect());
    // La quinta è il primo ← della seconda riga; i tentativi durano 5 × 400 ms.
    bag.mute = Some((5, Duration::from_millis(2600)));
    let (end, seen, _) = walk(&mut bag);
    assert_eq!((end, seen), (Ok(12), vec![0, 1, 2, 3, 7, 6, 5, 4, 8, 9, 10, 11]));
}

/// Dal vivo il 31/12, cono 22: riga verso destra, sordo anche oltre la seconda serie di →. Il ↓ dato a metà riga non riconosceva la
/// colonna in cui i → arretrati avevano portato il cursore, e scendeva una riga a tentativo fino a «fermo dopo 23 pezzi».
#[test]
fn a_longer_deaf_spell_never_goes_down_from_the_middle_of_a_row() {
    let mut bag = Bag::new((1..=40).collect());
    // La seconda è un → dalla colonna 1. Le due serie e l'attesa in mezzo durano 5,2 s, i ↓ fino a 10.
    bag.mute = Some((2, Duration::from_millis(6000)));
    let (end, seen, _) = walk(&mut bag);
    let rows = (0..10).flat_map(|r| (0..4).map(move |c| r * 4 + if r % 2 == 0 { c } else { 3 - c }));
    assert_eq!((end, seen), (Ok(40), rows.collect::<Vec<_>>()));
}

/// Dal vivo il 31/12: due ↓ sentiti insieme hanno saltato sei pezzi. L'ultimo caso arriva dove la griglia scorre.
#[test]
fn a_late_press_down_does_not_skip_a_row() {
    for late in [4, 8, 12] {
        let mut bag = Bag::new((1..=24).collect());
        bag.late = vec![late];
        let (end, seen, _) = walk(&mut bag);
        let rows = (0..6).flat_map(|r| (0..4).map(move |c| r * 4 + if r % 2 == 0 { c } else { 3 - c }));
        assert_eq!((end, seen), (Ok(24), rows.collect::<Vec<_>>()), "{late}");
    }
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

/// Dal vivo il 31/12, Echo 726: il → ripetuto e quello in ritardo, arrivati insieme o uno dopo l'altro sull'ultima colonna, vanno a capo.
/// Terza pressione: verso destra. Settima: verso sinistra. Undicesima: dove la griglia scorre.
#[test]
fn a_late_press_that_wraps_to_the_next_row_is_undone() {
    let rows: Vec<usize> = (0..6).flat_map(|r| (0..4).map(move |c| r * 4 + if r % 2 == 0 { c } else { 3 - c })).collect();
    for n in [3, 7, 11] {
        for together in [true, false] {
            let mut bag = Bag::new((1..=24).collect());
            bag.wraps = true;
            if together {
                bag.late = vec![n];
            } else {
                (bag.lost, bag.twice) = (vec![n], vec![n + 1]);
            }
            let (end, seen, _) = walk(&mut bag);
            assert_eq!((end, seen), (Ok(24), rows.clone()), "{n} {together}");
        }
    }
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

/// Zenless, 1/1, disco 566: perso un ↓, perso anche il ↑ che dopo la riprova controlla la riga.
#[test]
fn a_lost_press_while_checking_the_row_is_repeated() {
    let mut bag = Bag::new((1..=12).collect());
    // Tre a destra, ↓ perso, ↓, ↑ perso.
    bag.lost = vec![4, 6];
    let (end, mut seen, _) = walk(&mut bag);
    seen.sort_unstable();
    assert_eq!((end, seen), (Ok(12), (0..12).collect::<Vec<_>>()));
}

/// Il riquadro di Zenless va dal verde al giallo; la barra arancione delle S gli somiglia. Colori misurati su 297 foto: al picco giallo il
/// cursore spariva (42 foto), e la barra gli dava un lato finto 8 pixel più su, da cui nessun ← combaciava (dischi 531 e 603).
#[test]
fn the_pulsing_cursor_of_zenless_is_seen_at_every_color_and_only_there() {
    let screens = ShelfScreens::parse(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/zzz/shelf.json")).unwrap()).unwrap();
    let grid = &screens.pages[0].grid;
    let [x, y, w, h] = grid.first;
    // Gli ultimi due con la barra, nella luce dell'1/1 mattina: 1,2 volte più chiara.
    let (dark, light) = ([210, 149, 28], [247, 172, 38]);
    for (color, bar) in [([124, 190, 24], dark), ([165, 179, 26], dark), ([196, 174, 19], dark), ([223, 200, 38], dark), ([150, 229, 29], light), ([249, 234, 52], light)] {
        let mut frame = RgbImage::from_pixel(1280, 720, Rgb([10; 3]));
        // La barra di ogni casella, che al cursore arriva fino ai lati.
        for c in 0..grid.columns {
            let left = x + (f64::from(c) * grid.step).round() as u32;
            (y + h - 10..y + h - 6).for_each(|j| (left..left + w).for_each(|i| frame.put_pixel(i, j, Rgb(bar))));
        }
        assert_eq!(grid.cursor(&screens.cursor, &frame), None);
        (y..y + h + 1).for_each(|j| [x, x + w].iter().for_each(|i| frame.put_pixel(*i, j, Rgb(color))));
        (x..x + w).for_each(|i| frame.put_pixel(i, y + h, Rgb(color)));
        assert_eq!(grid.cursor(&screens.cursor, &frame), Some((0, y + h)), "{color:?}");
    }
}

/// Dal vivo il 31/12: il fuoco è passato alla colonna delle pagine, col riquadro ancora acceso in griglia.
#[test]
fn a_focus_gone_to_the_pages_comes_back_to_the_same_piece() {
    let column = r#""leave":[{"button":"O","expect":"","shows":{"zone":[0,285,50,10],"text":"Confirm"}}],"release":1,
        "grasp":[{"button":"RT","expect":"","arrow":[0,20,20,40]}],"turn":["DN","UP"]"#;
    let screens = ShelfScreens::parse(&SCREENS.replace(r#""leave":[],"turn":["R1","L1"]"#, column)).unwrap();
    for strays in 1..=6 {
        let mut bag = Bag::new((1..=12).collect());
        bag.strays = Some(strays);
        let mut columns = vec![];
        let end = Walk::new(&mut bag, &screens, &screens.pages[0]).unwrap().patient(Duration::from_millis(100)).run(&mut |shot, _| {
            columns.push(shot.column);
            Ok(())
        });
        assert_eq!((end, columns), (Ok(12), vec![0, 1, 2, 3, 3, 2, 1, 0, 0, 1, 2, 3]), "{strays}");
    }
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

/// Dal vivo l'1/1 in Zenless: righe dello stesso set, cursore che pulsa e a tratti non si riconosce. Un ↓ su tre non risultava
/// arrivato, e dopo cinque di fila il giro si fermava.
#[test]
fn a_cursor_that_pulses_over_rows_that_look_the_same_still_arrives() {
    let mut bag = Bag::new((1..=20).collect());
    (bag.alike, bag.blinks) = (true, 5);
    bag.swells = Box::new(|n| n as u32 % 2 * 3);
    let (end, seen, _) = walk(&mut bag);
    assert_eq!((end, seen.len()), (Ok(20), 20));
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

/// Zenless (31/12): → in fondo torna all'inizio della riga, ↓ dall'ultima alla prima, e il pannello passa dal nero.
#[test]
fn where_rows_go_round_it_stops_at_the_number_the_game_writes() {
    let screens = ShelfScreens::parse(&SCREENS.replace(r#""least_rarity""#, r#""wraps":true,"fade_ms":20,"least_rarity""#)).unwrap();
    for (total, lost, twice) in [(1, vec![], vec![]), (6, vec![], vec![]), (11, vec![2, 6], vec![]), (12, vec![], vec![2]), (22, vec![9], vec![6])] {
        // Due cifre sempre accese: un pannello scritto ha più luce di una sola.
        let ids: Vec<u32> = (1..=total).map(|n| n + 768).collect();
        let mut bag = Bag::new(ids.clone());
        (bag.round, bag.lost, bag.twice) = (true, lost, twice);
        let mut seen = vec![];
        let end = Walk::new(&mut bag, &screens, &screens.pages[0]).unwrap().patient(Duration::from_millis(400)).run(&mut |_, panel| {
            seen.push((0..10).filter(|b| panel.get_pixel(b * 10 + 3, 85).0[0] > 200).map(|b| 1 << b).sum::<u32>());
            Ok(())
        });
        seen.sort_unstable();
        assert_eq!((end, seen), (Ok(total as usize), ids), "{total}");
    }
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

/// In ogni gioco, chi entra da OPT dice da dove: altrove quel tasto smonta (Zenless) o blocca (Star Rail).
#[test]
fn no_game_file_presses_options_without_saying_from_where() {
    let without = |file: &str| {
        let path = format!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/{}.json"), file);
        let mut json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        json["enter"][0].as_object_mut().unwrap().remove("needs").expect("`needs` nel file vero");
        json.to_string()
    };
    let refused = |e: Option<String>| assert!(e.is_some_and(|e| e.contains("senza `needs`")));
    for file in ["hsr/shelf", "wuwa/shelf", "zzz/shelf"] {
        refused(ShelfScreens::parse(&without(file)).err());
    }
    for file in ["hsr/album", "zzz/album"] {
        refused(ludus_tour::AlbumScreens::parse(&without(file)).err());
    }
    refused(ludus_tour::PlanScreens::parse(&without("wuwa/plans")).err());
    refused(ludus_tour::Screens::parse(&without("wuwa/screens")).err());
    refused(ludus_tour::BattleScreens::parse(&without("hsr/battle")).err());
}

/// Zenless: in griglia □ scarta, △ blocca, OPT smonta. Nessun tasto oltre a quelli che spostano, e un ✕ solo per entrare.
#[test]
fn the_zenless_files_are_valid_and_never_touch_a_piece() {
    let read = |name: &str| std::fs::read_to_string(format!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/zzz/{}.json"), name)).unwrap();
    let shelf = ShelfScreens::parse(&read("shelf")).unwrap();
    // La seconda riga del nome finisce a 221: tagliata di 3 pixel, l'OCR perdeva «Harmony [4]» (21 dischi su 349, 1/1).
    let [_, y, _, h] = shelf.pages[0].panel.head[0];
    assert!(y + h > 222);
    assert_eq!((shelf.labels.is_none(), shelf.enter.iter().filter(|g| g.button == "X").count()), (true, 1));
    let album = ludus_tour::AlbumScreens::parse(&read("album")).unwrap();
    assert!(album.gear.is_none(), "le liste dei dischi, dove ✕ equipaggia, non si aprono");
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
    let wearers = ludus_tour::Wearers { zone: [0, 0, 60, 30], icon: None, known: [("Ann: Harmony".to_owned(), known), ("Bob".to_owned(), "zz".to_owned())].into() };
    let who = |shift| wearers.who(&ludus_tour::print_of(&face(shift))).map(str::to_owned);
    assert_eq!((who(0), who(1), who(4)), (Some("Ann: Harmony".into()), Some("Ann: Harmony".into()), None));
}

/// Star Rail: le due icone stanno nella foto del pannello e non ne cambiano la misura, altrimenti le foto già fatte non si riconoscono
/// più. I tasti che le accendono non sono provati: da lì non si etichetta.
#[test]
fn star_rail_reads_both_marks_and_cannot_press_them_yet() {
    let shelf = ShelfScreens::parse(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/hsr/shelf.json")).unwrap()).unwrap();
    let panel = &shelf.pages.iter().find(|p| p.id == "relics").unwrap().panel;
    assert_eq!((panel.origin(), shelf.labels.is_none()), ([934, 71], true));
    let (lock, mark) = (panel.locked.as_ref().unwrap(), panel.discarded.as_ref().unwrap());
    // Medie misurate su 261 foto: accesa, spenta, spenta perché è accesa l'altra.
    for (lamp, on, off) in [(lock, [126.0, 127.0], [88.0, 110.0]), (mark, [151.0, 152.0], [85.0, 107.0])] {
        assert!(on.iter().all(|v| *v > lamp.on[0]) && off.iter().all(|v| *v > lamp.off[0] && *v < lamp.off[1]) && lamp.off[1] < lamp.on[0]);
    }
}
