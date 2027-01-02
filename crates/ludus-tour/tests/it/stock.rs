//! La lista dei pezzi contro un gioco finto che si comporta come quello vero, visto il 29/12: in griglia ✕ equipaggia.

use std::time::Duration;

use image::{Rgb, RgbImage};
use ludus_gear::labels::{Label, Wanted};
use ludus_gear::read::Line;
use ludus_gear::{GameProfile, Inventory, Role, RoleGuide};
use ludus_tour::{arrow, Ask, Console, Outcome, Rule, Screens, Stock, Tagged, Tour, Zone};

use crate::tour::{Frame, GAME, catalog};

pub(crate) const SETS: [&str; 4] = ["Filter On/Off", "Celestial Light", "Molten Rift", "Void Thunder"];
/// Un set senza pezzi: il filtro non trova nulla e il fuoco passa agli slot (dal vivo, 30/12).
const EMPTY: &str = "Void Thunder";
const SORTS: [[&str; 3]; 4] = [
    ["Show Unequipped First", "Sort by Level", "Sort by Rarity"],
    ["Main: HP%", "Main: ATK%", "Main: DEF%"],
    ["Main: Energy Regen", "Sub: HP", "Sub: HP%"],
    ["Sub: ATK", "Sub: Crit. Rate", "Sub: Crit. DMG"],
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum At {
    World,
    Menu(bool),
    Tab(usize),
    Wheel,
    Slots,
    Grid,
    Sets(usize),
    /// Imbuto (0) o menu dell'ordine (1).
    Bar(usize),
    Sort(usize, usize),
}

#[derive(Clone)]
pub(crate) struct Cell {
    pub(crate) locked: bool,
    pub(crate) discarded: bool,
    /// Icone a mezza luce: né accese né spente.
    pub(crate) dim: bool,
    /// Ciò che è scritto sotto l'icona.
    pub(crate) under: String,
    pub(crate) zones: Vec<(Zone, Vec<Line>)>,
}

pub(crate) struct Fake<'a> {
    pub(crate) screens: &'a Screens,
    pub(crate) at: At,
    pub(crate) page: usize,
    /// Il menu dei set: la prima voce toglie il filtro, poi l'ordine cambia da un personaggio all'altro.
    pub(crate) menu: [&'static str; 4],
    /// Le voci spuntate, in ordine di menu: sono caselle, una non toglie l'altra (dal vivo, 1/1/2027).
    pub(crate) set: Vec<usize>,
    pub(crate) sorted: Vec<&'static str>,
    pub(crate) cell: usize,
    /// Lo slot sotto il cursore, nella colonna.
    pub(crate) slot: usize,
    /// Il pezzo indossato nello slot: è lì che il gioco mette il cursore aprendo il dettaglio.
    pub(crate) worn: usize,
    pub(crate) cells: Vec<Cell>,
    pub(crate) lost: Vec<usize>,
    pub(crate) pressed: usize,
    pub(crate) looks: usize,
    pub(crate) labels: Labels,
}

/// Come il gioco tratta i tasti delle etichette.
#[derive(Default)]
pub(crate) struct Labels {
    /// Quanti se ne perdono, dal primo.
    pub(crate) lose: usize,
    /// Dopo quante attese (120 ms) arrivano.
    pub(crate) late: usize,
    /// Cosa succede alla lista dopo un'etichetta messa.
    pub(crate) then: Option<fn(&mut Vec<Cell>, usize)>,
    /// Arrivati al gioco: (tasto, casella).
    pub(crate) done: Vec<(String, usize)>,
    pub(crate) pressed: usize,
    pub(crate) coming: Vec<(usize, String)>,
}

impl Fake<'_> {
    fn toggle(&mut self, button: &str) {
        let cell = &mut self.cells[self.cell];
        // Una delle due spegne l'altra: visto dal vivo il 30/12 (L3 su uno scarto, «Discard disabled. Echo locked»).
        let (state, other) = if button == "L3" { (&mut cell.locked, &mut cell.discarded) } else { (&mut cell.discarded, &mut cell.locked) };
        (*state, *other) = (!*state, false);
        self.labels.done.push((button.into(), self.cell));
        if let Some(then) = self.labels.then {
            then(&mut self.cells, self.cell);
        }
    }

    fn filter(&self) -> String {
        if self.set.is_empty() { self.menu[0].into() } else { self.set.iter().map(|n| self.menu[*n]).collect::<Vec<_>>().join(",") }
    }

    fn empty(&self) -> bool {
        matches!(self.set.as_slice(), [one] if self.menu[*one] == EMPTY)
    }

    /// Tutto ciò che è scritto adesso, in pixel dello schermo.
    fn texts(&self) -> Vec<(String, [f64; 4])> {
        let s = self.screens;
        let on = |zone: Zone, text: &str| (text.to_owned(), [zone[0] + 2, zone[1] + 6, 40, 16].map(f64::from));
        let tabs = &s.tabs;
        match self.at {
            At::World => s.enter[0].needs.iter().map(|n| on(n.zone, &n.text)).collect(),
            At::Menu(_) => vec![on(s.title, "Terminal"), on(s.protagonist.as_ref().unwrap().player, "Gabry")],
            At::Tab(0) => vec![on(s.title, &tabs[0]), on(s.role_name.zone, "Gabry"), on(s.protagonist.as_ref().unwrap().form, "Spectro")],
            At::Tab(n) => vec![on(s.title, &tabs[n])],
            At::Wheel => vec![on(s.title, &s.gear.tab)],
            // Con un set già scelto il menu si apre scorso fin lì, e la prima voce non si vede (dal vivo, 30/12).
            At::Sets(_) => {
                let names = self.menu.iter().enumerate().skip(usize::from(!self.set.is_empty())).map(|(n, t)| ((*t).to_owned(), [192.0, 124.0 + 43.0 * n as f64, 110.0, 16.0]));
                let written = self.filter();
                names.chain([on(s.stock.as_ref().unwrap().set.chosen_open, &if written.len() > 24 { format!("{}...", &written[..21]) } else { written })]).collect()
            },
            At::Sort(..) => {
                let cells = SORTS.iter().enumerate().flat_map(|(r, line)| line.iter().enumerate().map(move |(c, t)| ((*t).to_owned(), [200.0 + 316.0 * c as f64, 212.0 + 68.0 * r as f64, 110.0, 16.0])));
                cells.chain([on(s.stock.as_ref().unwrap().sort.title, "Sort")]).collect()
            }
            At::Grid | At::Slots | At::Bar(_) => {
                let shown = self.cells[self.cell].zones.iter();
                let total = on(s.gear.total.as_ref().unwrap().zone, "3/12");
                let stock = s.stock.as_ref().unwrap();
                let chosen = on(stock.set.chosen, &self.filter().chars().take(9).chain("...".chars()).collect::<String>());
                let nothing = self.empty().then(|| on(stock.set.empty.zone, "No Filter Result"));
                let first = (self.cell / 3).saturating_sub(3);
                let under = self.cells.iter().enumerate().skip(first * 3).take(15).map(|(n, c)| {
                    let (x, y) = self.place(n);
                    let at = stock.cells.pile;
                    on([x - 9 + at[0], y - 14 + at[1], at[2], at[3]], &c.under)
                });
                [total, chosen].into_iter().chain(under).chain(nothing).chain(shown.flat_map(|(z, lines)| lines.iter().map(|l| (if l.text.contains("Molten Rift") { l.text.replace("Molten Rift", self.set.first().map_or("Molten Rift", |n| self.menu[*n])) } else { l.text.clone() }, [l.rect[0] + f64::from(z[0]), l.rect[1] + f64::from(z[1]), l.rect[2], l.rect[3]])))).collect()
            }
        }
    }

    /// Centro del cursore sulla casella `n`, con la lista scorsa per quella scelta. Oltre la quarta riga il cursore sta sulla
    /// quarta; sull'ultima della lista scende, e tutto è allineato al fondo (dal vivo, 30/12).
    fn place(&self, n: usize) -> (u32, u32) {
        let (row, here, last) = (n as u32 / 3, self.cell as u32 / 3, (self.cells.len() as u32 - 1) / 3);
        let y = if last > 3 && here == last { 576 + 107 * row - 107 * last } else { 158 + 107 * row - 107 * here.saturating_sub(3) };
        (137 + 90 * (n as u32 % 3), y)
    }

    fn cursor(&self) -> Option<(u32, u32)> {
        let s = self.screens;
        let mid = |z: Zone| (z[0] + z[2] / 2, z[1] + z[3] / 2);
        let stock = s.stock.as_ref().unwrap();
        Some(match self.at {
            At::World | At::Menu(false) | At::Tab(0 | 1 | 3) => return None,
            At::Menu(true) => mid(s.enter[1].cursor.unwrap()),
            At::Tab(_) => mid(s.gear.close[1].cursor.unwrap()),
            At::Wheel => mid(s.gear.open[0].cursor.unwrap()),
            At::Slots => mid(s.gear.slots[self.slot]),
            At::Grid => self.place(self.cell),
            At::Sets(n) => (141, 132 + 43 * n as u32),
            At::Bar(n) => mid(stock.sort.open[n].cursor.unwrap()),
            At::Sort(r, c) => (157 + 316 * c as u32, 220 + 68 * r as u32),
        })
    }
}

impl Console for Fake<'_> {
    fn press(&mut self, button: &str, _: &str) -> Result<(), String> {
        self.pressed += 1;
        if self.lost.contains(&self.pressed) {
            return Ok(());
        }
        self.at = match (self.at, button) {
            (At::World, "OPT") => At::Menu(false),
            (At::Menu(_), "DN") => At::Menu(true),
            (At::Menu(true), "X") => At::Tab(0),
            (At::Menu(_), "O") => At::World,
            (At::Tab(0), "O") => At::Menu(true),
            (At::Tab(n), "DN") => At::Tab((n + 1).min(3)),
            (At::Tab(n), "UP") => At::Tab(n.saturating_sub(1)),
            (At::Tab(2), "X") => At::Wheel,
            (At::Wheel, "X") => {
                (self.cell, self.slot) = (self.worn, 0);
                At::Grid
            }
            (At::Wheel, "O") => At::Tab(2),
            (At::Slots, "O") => At::Wheel,
            (At::Slots, "DN") => {
                self.slot = (self.slot + 1).min(4);
                At::Slots
            }
            (At::Slots, "RT") => At::Grid,
            (At::Grid, "O") => At::Slots,
            (At::Grid, "R1") => {
                self.page = (self.page + 1) % 4;
                At::Grid
            }
            (At::Grid | At::Slots, "Q") => At::Sets(self.set.first().copied().unwrap_or(0)),
            (At::Grid, "OPT") => At::Bar(0),
            (At::Grid, "RT" | "LT" | "DN" | "UP") => {
                let next = match button {
                    // Dall'ultimo si torna al primo (dal vivo, 30/12).
                    "RT" => (self.cell + 1) % self.cells.len(),
                    "LT" => self.cell.wrapping_sub(1),
                    "DN" => self.cell + 3,
                    _ => self.cell.wrapping_sub(3),
                };
                self.cell = if next < self.cells.len() { next } else { self.cell };
                At::Grid
            }
            (At::Sets(n), "DN") => At::Sets((n + 1).min(3)),
            (At::Sets(n), "UP") => At::Sets(n.saturating_sub(1)),
            (At::Sets(n), "X") => {
                match self.set.iter().position(|s| *s == n) {
                    _ if n == 0 => self.set.clear(),
                    Some(at) => drop(self.set.remove(at)),
                    None => self.set.push(n),
                }
                self.set.sort();
                At::Sets(n)
            }
            (At::Sets(_), "O") => if self.empty() { At::Slots } else { At::Grid },
            (At::Bar(_), "RT") => At::Bar(1),
            (At::Bar(1), "X") => At::Sort(0, 0),
            (At::Bar(_), "O") => At::Grid,
            (At::Sort(r, c), "DN") => At::Sort((r + 1) % 4, c),
            (At::Sort(r, c), "RT") => At::Sort(r, (c + 1).min(2)),
            (At::Sort(r, c), "LT") => At::Sort(r, c.saturating_sub(1)),
            (At::Sort(r, c), "Q") => {
                self.sorted.clear();
                At::Sort(r, c)
            }
            (At::Sort(r, c), "X") => {
                self.sorted.push(SORTS[r][c]);
                At::Sort(r, c)
            }
            (At::Sort(..), "T") => At::Bar(1),
            (At::Grid, "L2" | "L3") => {
                self.labels.pressed += 1;
                if self.labels.pressed > self.labels.lose {
                    self.labels.coming.push((self.labels.late, button.into()));
                }
                At::Grid
            }
            (at, button) => panic!("{button} su {at:?}: il gioco vero farebbe un danno"),
        };
        Ok(())
    }

    fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
        self.looks += 1;
        let texts = self.texts();
        let inside = |z: &Zone, r: &[f64; 4]| {
            let (x, y) = (r[0] + r[2] / 2.0 - f64::from(z[0]), r[1] + r[3] / 2.0 - f64::from(z[1]));
            x >= 0.0 && y >= 0.0 && x < f64::from(z[2]) && y < f64::from(z[3])
        };
        let relative = |z: &Zone, r: &[f64; 4]| [r[0] - f64::from(z[0]), r[1] - f64::from(z[1]), r[2], r[3]];
        Ok(zones.iter().map(|z| texts.iter().filter(|t| inside(z, &t.1)).map(|t| Line { text: t.0.clone(), rect: relative(z, &t.1) }).collect()).collect())
    }

    fn pixels(&mut self, zone: Zone) -> Result<RgbImage, String> {
        let g = &self.screens.gear;
        let stock = self.screens.stock.as_ref().unwrap();
        let flat = |v| Ok(RgbImage::from_pixel(zone[2], zone[3], Rgb(v)));
        if zone == g.rarity.as_ref().unwrap().zone {
            return flat([240, 220, 110]);
        } else if zone == g.locked.zone {
            let cell = &self.cells[self.cell];
            return flat([if cell.dim { 185 } else if cell.locked { 220 } else { 157 }; 3]);
        } else if zone == g.discarded.zone {
            let cell = &self.cells[self.cell];
            return flat([if cell.dim { 142 } else if cell.discarded { 90 } else { 197 }; 3]);
        } else if let Some(n) = ["cost1", "cost3", "cost4"].iter().position(|p| stock.pages[*p] == zone) {
            return flat([if n + 1 == self.page { 248 } else { 25 }; 3]);
        }
        let mut image = RgbImage::new(zone[2], zone[3]);
        let mut fill = |[x, y, w, h]: Zone, color: [u8; 3]| {
            let (across, down) = (x.max(zone[0])..(x + w).min(zone[0] + zone[2]), y.max(zone[1])..(y + h).min(zone[1] + zone[3]));
            for (x, y) in across.flat_map(|x| down.clone().map(move |y| (x, y))) {
                image.put_pixel(x - zone[0], y - zone[1], Rgb(color));
            }
        };
        // Ogni lettera è i bit del suo codice, uno sotto l'altro: testi diversi, pixel diversi.
        for (text, [x, y, _, _]) in self.texts() {
            for (n, c) in text.chars().enumerate() {
                (0..8).filter(|bit| u32::from(c) >> bit & 1 == 1).for_each(|bit| fill([x as u32 + 5 * n as u32, y as u32 + 2 * bit, 5, 2], [230; 3]));
            }
        }
        for lamp in [&g.locked, &g.discarded] {
            let [r, ..] = self.pixels(lamp.zone)?.get_pixel(0, 0).0;
            fill(lamp.zone, [r; 3]);
        }
        if let Some((x, y)) = self.cursor() {
            fill([x - 4, y - 4, 9, 9], [240, 220, 110]);
        }
        Ok(image)
    }

    fn wait(&mut self, _: Duration) {
        self.labels.coming.iter_mut().for_each(|c| c.0 = c.0.saturating_sub(1));
        while let Some(n) = self.labels.coming.iter().position(|c| c.0 == 0) {
            let (_, button) = self.labels.coming.remove(n);
            self.toggle(&button);
        }
    }
}

/// Un pezzo della registrazione, con chi lo indossa e, se serve, un'altra principale.
fn cell(frame: &Frame, action: &str, owner: Option<&str>, main: Option<&str>, screens: &Screens) -> Cell {
    let g = &screens.gear;
    let line = |text: &str| vec![Line { text: text.into(), rect: [4.0, 6.0, 80.0, 16.0] }];
    let zones = [g.head, g.main, g.subs, g.set].map(|z| {
        let mut lines = frame.zones.get(&format!("{},{},{},{}", z[0], z[1], z[2], z[3])).cloned().unwrap_or_default();
        if let Some(name) = main.filter(|_| z == g.main) {
            lines.iter_mut().filter(|l| l.text.contains("ATK")).for_each(|l| l.text = l.text.replace("ATK", name));
        }
        (z, lines)
    });
    let mut zones = zones.to_vec();
    zones.push((g.action, line(action)));
    zones.extend(owner.map(|o| (g.owner, line(&format!("Equipped by {o}")))));
    Cell { locked: false, discarded: false, dim: false, under: "+25".into(), zones }
}

fn stock(lost: &[usize], set: &str) -> (Result<(), String>, Vec<Stock>, At, Vec<&'static str>) {
    stock_from(0, lost, set)
}

fn stock_from(worn: usize, lost: &[usize], set: &str) -> (Result<(), String>, Vec<Stock>, At, Vec<&'static str>) {
    let ask = Ask { slot: "cost1".into(), set: set.into(), mains: vec!["atk_pct".into()], subs: vec!["crit_rate".into(), "crit_dmg".into()], name: None };
    stock_asks(worn, lost, &[ask], 0)
}

/// `more`: pezzi liberi in fondo alla lista, oltre le righe che si vedono.
fn stock_asks(worn: usize, lost: &[usize], asks: &[Ask], more: usize) -> (Result<(), String>, Vec<Stock>, At, Vec<&'static str>) {
    stock_with(worn, lost, asks, more, |_| {})
}

fn stock_with(worn: usize, lost: &[usize], asks: &[Ask], more: usize, change: impl Fn(&mut [Cell])) -> (Result<(), String>, Vec<Stock>, At, Vec<&'static str>) {
    stock_in(SETS, worn, lost, asks, more, change)
}

fn stock_in(menu: [&'static str; 4], worn: usize, lost: &[usize], asks: &[Ask], more: usize, change: impl Fn(&mut [Cell])) -> (Result<(), String>, Vec<Stock>, At, Vec<&'static str>) {
    let file = |path: &str| std::fs::read_to_string(path).unwrap();
    let screens = Screens::parse(&file(&format!("{GAME}/screens.json"))).unwrap();
    let profile = GameProfile::parse(&file(&format!("{GAME}/profile.json"))).unwrap();
    let frames: Vec<Frame> = serde_json::from_str(&file(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/giro.json"))).unwrap();
    let mut catalog = catalog();
    catalog.roles.push(ludus_gear::catalog::CatalogRole { id: "1501".into(), name: "Rover: Spectro".into(), tracks: Default::default() });
    // Il gioco finto scrive sul pezzo il set filtrato: i nomi della registrazione devono poterlo avere, o il pezzo resta un dubbio.
    for own in catalog.gear_sets.values_mut().filter(|own| own.iter().any(|s| s == "Molten Rift")) {
        own.extend(menu[1..].iter().filter(|s| **s != "Molten Rift").map(|s| s.to_string()));
    }
    let mut cells = vec![
        cell(&frames[10], "Switch", Some("Changli"), None, &screens),
        cell(&frames[11], "Equip", None, None, &screens),
        cell(&frames[11], "Equip", None, None, &screens),
        cell(&frames[11], "Equip", None, Some("HP"), &screens),
        cell(&frames[10], "Equip", None, None, &screens),
    ];
    cells.extend((0..more).map(|n| cell(&frames[[10, 11][n % 2]], "Equip", None, None, &screens)));
    change(&mut cells);
    let console = Fake { screens: &screens, at: At::World, page: 0, menu, set: vec![], sorted: vec!["Main: DEF%"], cell: 0, slot: 0, worn, cells, lost: lost.to_vec(), pressed: 0, looks: 0, labels: Labels::default() };
    let mut tour = Tour { screens: &screens, profile: &profile, catalog: &catalog, console, player: None };
    let mut out = Vec::new();
    let end = tour.stock("Rover: Spectro", asks, &mut |s| out.push(s));
    (end, out, tour.console.at, tour.console.sorted)
}

/// Costo e set filtrati, ordine giusto; in uso, liberi e gemelli distinti; ci si ferma alla prima principale sbagliata.
#[test]
fn the_list_tells_free_pieces_from_used_ones_and_stops_at_the_wrong_main() {
    let (end, out, at, sorted) = stock(&[], "Molten Rift");
    end.unwrap();
    assert_eq!(at, At::World);
    assert_eq!(sorted, ["Main: ATK%", "Sub: Crit. Rate", "Sub: Crit. DMG"]);
    let seen: Vec<_> = out[0].gear.iter().map(|g| (g.name.as_str(), g.equipped_by.as_deref())).collect();
    assert_eq!(seen, [("Traffic Illuminator", Some("1205")), ("Fusion Prism", None), ("Fusion Prism", None)]);
    assert_ne!(out[0].gear[1].id, out[0].gear[2].id);
    assert!(out[0].complete && out[0].doubts.is_empty(), "{:?}", out[0]);
}

/// Il gioco finto va in panico se ✕ arriva in griglia: nessun tasto perso, dovunque cada, deve portarci lì.
#[test]
fn no_lost_button_ever_leads_to_equipping() {
    let whole = stock(&[], "Molten Rift").1;
    std::thread::scope(|scope| {
        for start in 1..5 {
            let whole = &whole;
            scope.spawn(move || {
                for n in (start..60).step_by(4) {
                    let (end, out, ..) = stock(&[n], "Molten Rift");
                    assert!(end.is_err() || out == *whole, "tasto {n} perso: letto altro senza dirlo\n{out:?}");
                }
            });
        }
    });
}

/// Baizhi, dal vivo il 29/12: il pezzo indossato era nella seconda cella, il lettore guardava la prima e ripremeva ✕.
#[test]
fn opening_on_any_cell_never_presses_again() {
    let whole = stock(&[], "Molten Rift").1;
    for worn in 1..5 {
        let (end, out, at, _) = stock_from(worn, &[], "Molten Rift");
        assert_eq!((end, out, at), (Ok(()), whole.clone(), At::World), "pezzo indossato nella cella {}", worn + 1);
    }
    // Il ✕ verso il dettaglio è il settimo tasto: perso, si ripreme una volta sola e dalla ruota.
    for n in 1..12 {
        let (end, out, ..) = stock_from(4, &[n], "Molten Rift");
        assert_eq!((end, out), (Ok(()), whole.clone()), "tasto {n} perso");
    }
}

fn whole_set(slot: &str, set: &str) -> Ask {
    Ask { slot: slot.into(), set: set.into(), mains: vec![], subs: vec![], name: None }
}

/// Oltre la quarta riga la lista scorre e il cursore resta lì, tranne che sull'ultima, dove scende: il 30/12 le ultime due
/// caselle di Windward Pilgrimage restavano fuori e la lista passava per completa.
#[test]
fn a_whole_set_is_read_past_the_visible_rows() {
    for more in 5..16 {
        let (end, out, at, _) = stock_asks(0, &[], &[whole_set("cost1", "Molten Rift")], more);
        assert_eq!((end, at, out[0].gear.len(), out[0].complete), (Ok(()), At::World, 5 + more, true), "{:?}", out[0].doubts);
        assert!(out[0].doubts.is_empty(), "{:?}", out[0].doubts);
    }
}

/// Tre → persi di fila a metà lista non sono la sua fine. Sul primo pezzo non si distinguono da una lista di uno solo.
#[test]
fn a_cursor_that_stops_halfway_is_not_the_end_of_the_list() {
    let all = |lost: &[usize]| stock_asks(0, lost, &[whole_set("cost1", "Molten Rift")], 12).1.remove(0);
    let halfway = (20..60).map(|n| all(&[n, n + 1, n + 2])).filter(|s| (2..17).contains(&s.gear.len())).collect::<Vec<_>>();
    assert!(!halfway.is_empty());
    for s in halfway {
        assert!(!s.complete && s.doubts.iter().any(|d| d.contains("possono mancarne")), "{} pezzi, {:?}", s.gear.len(), s.doubts);
    }
}

/// Un pezzo mai potenziato, con ciò che la sua casella scrive sotto l'icona.
fn make_fresh(cell: &mut Cell, under: &str, screens: &Screens) {
    cell.under = under.into();
    cell.zones.iter_mut().filter(|z| z.0 == screens.gear.subs).for_each(|z| z.1.clear());
    cell.zones.iter_mut().filter(|z| z.0 == screens.gear.head).flat_map(|z| &mut z.1).for_each(|l| l.text = l.text.replace("+25", "+0"));
}

/// Dal vivo il 30/12: sotto l'icona di un +0 c'è quanti ce n'è, sotto gli altri il livello. Non letto non è 1.
#[test]
fn a_pile_says_how_many_and_a_level_is_not_a_pile() {
    let screens = Screens::parse(&std::fs::read_to_string(format!("{GAME}/screens.json")).unwrap()).unwrap();
    let written = ["4", "+0", "", "é 3", "12"];
    // Tredici pezzi in più: gli ultimi stanno oltre la quarta riga, dove la lista scorre.
    let (end, out, ..) = stock_with(0, &[], &[whole_set("cost1", "Molten Rift")], 13, |cells| {
        cells[13..].iter_mut().zip(written).for_each(|(cell, under)| make_fresh(cell, under, &screens));
    });
    end.unwrap();
    assert!(out[0].gear[..13].iter().all(|g| g.level == 25 && g.pile.is_none()));
    let piles: Vec<_> = out[0].gear[13..].iter().map(|g| (g.level, g.pile)).collect();
    assert_eq!(piles, [(0, Some(4)), (0, None), (0, None), (0, None), (0, Some(12))]);
    assert_eq!(out[0].doubts, ["cella 16: numero della pila non letto («»)", "cella 17: numero della pila non letto («é 3»)"]);
}

/// Il filtro resta fra un costo e l'altro: riscegliere lo stesso set lo toglierebbe.
#[test]
fn the_same_set_is_not_chosen_twice() {
    let (end, out, ..) = stock_asks(0, &[], &[whole_set("cost1", "Molten Rift"), whole_set("cost3", "Molten Rift")], 0);
    assert_eq!((end, out.len(), out[1].gear.len()), (Ok(()), 2, 5));
}

/// Windward Pilgrimage, costo 4, dal vivo il 30/12: zero pezzi è una risposta, non un errore.
#[test]
fn a_filter_with_no_result_is_an_empty_complete_list() {
    let (end, out, at, _) = stock_asks(0, &[], &[whole_set("cost1", "Void Thunder")], 0);
    assert_eq!((end, at, out[0].gear.len(), out[0].complete), (Ok(()), At::World, 0, true));
}

/// Il primo passo nel menu dell'ordine si perde spesso (dal vivo, 29/12): la lettura deve riuscire lo stesso.
#[test]
fn most_lost_buttons_are_recovered() {
    let failed: Vec<(usize, String)> = (1..60).filter_map(|n| Some((n, stock(&[n], "Molten Rift").0.err()?))).collect();
    assert!(failed.len() <= 1 && failed.iter().all(|f| f.1.contains("il filtro lascia passare")), "{failed:?}");
}

/// Dal vivo il 30/12 il secondo set di un giro fermava tutto: il menu si riapre su quello scelto prima, e qui il prossimo sta più su.
#[test]
fn the_set_menu_reopens_on_the_one_chosen_before() {
    let (end, out, at, _) = stock_asks(0, &[], &[whole_set("cost1", "Void Thunder"), whole_set("cost1", "Molten Rift")], 0);
    assert_eq!((end, at), (Ok(()), At::World));
    assert_eq!(out.iter().map(|s| (s.gear.len(), s.complete)).collect::<Vec<_>>(), [(0, true), (5, true)]);
}

/// Le voci sono caselle: il secondo set si aggiungeva al primo e la lista li mostrava insieme (dal vivo, 1/1/2027).
#[test]
fn a_second_set_replaces_the_first_one() {
    for sets in [["Celestial Light", "Molten Rift"], ["Molten Rift", "Celestial Light"]] {
        let (end, out, at, _) = stock_asks(0, &[], &sets.map(|set| whole_set("cost1", set)), 0);
        assert_eq!((end, at), (Ok(()), At::World), "{sets:?}");
        let seen: Vec<Vec<&str>> = out.iter().map(|s| s.gear.iter().map(|g| g.set.as_str()).collect()).collect();
        assert_eq!(seen, sets.map(|set| vec![set; 5]));
    }
}

/// Il gioco mette per primo il set che consiglia al personaggio: l'ordine cambia, e quello cercato può essere il primo o l'ultimo.
#[test]
fn a_set_is_found_by_name_wherever_it_is_in_the_menu() {
    for menu in [["Filter On/Off", "Molten Rift", "Void Thunder", "Celestial Light"], ["Filter On/Off", "Void Thunder", "Celestial Light", "Molten Rift"]] {
        let asks = ["Molten Rift", "Celestial Light", "Molten Rift"].map(|set| whole_set("cost1", set));
        let (end, out, ..) = stock_in(menu, 0, &[], &asks, 0, |_| {});
        assert_eq!(end, Ok(()), "{menu:?}");
        assert!(out.iter().zip(&asks).all(|(s, ask)| s.gear.len() == 5 && s.gear.iter().all(|g| g.set == ask.set)), "{menu:?}");
    }
}

#[test]
fn a_set_that_is_not_in_the_menu_is_an_error() {
    assert!(stock(&[], "Sierra Gale").0.unwrap_err().contains("non è nel menu"));
}

/// Menu dei set, dal vivo il 29/12: 27 pixel del bordo in alto spostavano il centro di 30 righe.
#[test]
fn other_gold_does_not_move_the_cursor() {
    let mut image = RgbImage::new(26, 460);
    let gold = Rgb([240, 220, 110]);
    (0..26).for_each(|x| image.put_pixel(x, 10, gold));
    (0..64).for_each(|n| image.put_pixel(8 + n % 8, 100 + n / 8, gold));
    assert_eq!(arrow(&image), Some((11, 103)));
}

/// Uno vuole il set con ATK% e basta: ATK si blocca, HP si scarta.
struct Tagging {
    end: Result<(), String>,
    seen: Vec<Tagged>,
    stock: Vec<Stock>,
    done: Vec<(String, usize)>,
    pressed: usize,
    looks: usize,
    at: At,
}

const EVERYONE: u32 = u32::MAX;

fn tagging(complete: bool, apply: bool, most: u32, labels: Labels, change: impl Fn(&mut Vec<Cell>)) -> Tagging {
    let file = |path: &str| std::fs::read_to_string(path).unwrap();
    let screens = Screens::parse(&file(&format!("{GAME}/screens.json"))).unwrap();
    let profile = GameProfile::parse(&file(&format!("{GAME}/profile.json"))).unwrap();
    let frames: Vec<Frame> = serde_json::from_str(&file(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/giro.json"))).unwrap();
    let mut catalog = catalog();
    catalog.roles.push(ludus_gear::catalog::CatalogRole { id: "1501".into(), name: "Rover: Spectro".into(), tracks: Default::default() });
    let fresh = |frame: usize, main, under| {
        let mut cell = cell(&frames[frame], "Equip", None, main, &screens);
        make_fresh(&mut cell, under, &screens);
        cell
    };
    // Il primo in uso, il quarto libero ma livellato: nessuno dei due si tocca.
    let mut cells = vec![
        cell(&frames[10], "Switch", Some("Changli"), None, &screens),
        fresh(11, None, "1"),
        fresh(11, Some("HP"), "4"),
        cell(&frames[11], "Equip", None, Some("HP"), &screens),
        fresh(10, Some("HP"), "1"),
    ];
    change(&mut cells);
    let role = Role { id: "1205".into(), name: "Changli".into(), tracks: Default::default(), weapon: None, filled: None };
    let inventory = Inventory { roles: vec![role], roles_complete: complete, ..Default::default() };
    let mains = [("cost1".to_owned(), vec!["atk_pct".to_owned()])].into();
    let guide = RoleGuide { role: "1205".into(), source: "prova".into(), sets: vec!["Molten Rift".into()], mains, ..Default::default() };
    let wanted = Wanted::new(&profile, &[guide], &inventory, &[]);
    let console = Fake { screens: &screens, at: At::World, page: 0, menu: SETS, set: vec![], sorted: vec![], cell: 0, slot: 0, worn: 0, cells, lost: vec![], pressed: 0, looks: 0, labels };
    let mut tour = Tour { screens: &screens, profile: &profile, catalog: &catalog, console, player: None };
    let (mut seen, mut stock) = (Vec::new(), Vec::new());
    let rule = Rule { wanted: &wanted, roles_complete: complete, apply, most };
    let end = tour.tag("Rover: Spectro", &[whole_set("cost1", "Molten Rift")], &rule, &mut |t| seen.push(t.clone()), &mut |s| stock.push(s));
    let Fake { labels, at, pressed, looks, .. } = tour.console;
    // Nessun tasto ancora in viaggio: cambierebbe un'etichetta dopo che si è detto com'è.
    assert!(labels.coming.is_empty());
    Tagging { end, seen, stock, done: labels.done, pressed, looks, at }
}

fn press(button: &str, cell: usize) -> (String, usize) {
    (button.into(), cell)
}

fn states(t: &Tagging) -> Vec<(Option<bool>, Option<bool>)> {
    t.stock[0].gear.iter().map(|g| (g.locked, g.discarded)).collect()
}

const NONE: (Option<bool>, Option<bool>) = (Some(false), Some(false));
const LOCKED: (Option<bool>, Option<bool>) = (Some(true), Some(false));
const DISCARDED: (Option<bool>, Option<bool>) = (Some(false), Some(true));
const UNREAD: (Option<bool>, Option<bool>) = (None, None);

#[test]
fn wanted_is_locked_unwanted_is_discarded_and_the_rest_is_left_alone() {
    let t = tagging(true, true, EVERYONE, Labels::default(), |_| {});
    assert_eq!((&t.end, t.at), (&Ok(()), At::World));
    assert_eq!(t.done, [press("L3", 1), press("L2", 2), press("L2", 4)]);
    assert_eq!(states(&t), [NONE, LOCKED, DISCARDED, NONE, DISCARDED]);
    let seen: Vec<_> = t.seen.iter().map(|s| (s.label.clone(), s.outcome.clone())).collect();
    use Outcome::{Done, Nothing};
    assert_eq!(seen, [(Label::Keep, Nothing), (Label::Lock, Done), (Label::Discard, Done), (Label::Leave, Nothing), (Label::Discard, Done)]);
    assert!(t.stock[0].complete);
}

#[test]
fn without_apply_nothing_is_pressed() {
    let t = tagging(true, false, EVERYONE, Labels::default(), |_| {});
    assert_eq!((&t.end, t.done.len()), (&Ok(()), 0));
    assert_eq!(states(&t), [NONE; 5]);
    assert_eq!(t.seen.iter().filter(|s| s.outcome == Outcome::Would).map(|s| s.gear.pile).collect::<Vec<_>>(), [Some(1), Some(4), Some(1)]);
}

#[test]
fn a_lost_button_is_pressed_again_once() {
    let t = tagging(true, true, 1, Labels { lose: 1, ..Default::default() }, |_| {});
    assert_eq!((&t.end, &t.done[..], states(&t)[1]), (&Ok(()), &[press("L3", 1)][..], LOCKED));
    // Due persi: ci si ferma, senza dire com'è.
    let t = tagging(true, true, 1, Labels { lose: 9, ..Default::default() }, |_| {});
    assert!(t.end.as_ref().unwrap_err().contains("due pressioni"), "{:?}", t.end);
    assert_eq!((t.done.len(), states(&t)), (0, vec![NONE, UNREAD]));
}

/// Fino a 6 s (50 attese), il ritardo peggiore misurato, un tasto in ritardo non è un tasto perso.
#[test]
fn a_late_button_is_not_pressed_twice() {
    for late in [1, 5, 12, 25, 50, 60] {
        let t = tagging(true, true, 1, Labels { late, ..Default::default() }, |_| {});
        assert_eq!((&t.end, &t.done[..], states(&t)[1]), (&Ok(()), &[press("L3", 1)][..], LOCKED), "{late} attese");
    }
}

/// Fino a 16 s: il secondo tasto annulla il primo, e non si dice mai «fatto».
#[test]
fn a_button_later_than_the_first_wait_never_ends_in_done() {
    for late in 66..135 {
        let t = tagging(true, true, 1, Labels { late, ..Default::default() }, |_| {});
        let done = t.seen.iter().any(|s| s.outcome == Outcome::Done);
        assert_eq!(done, t.end.is_ok() && t.done.len() == 1, "{late} attese: {:?}", t.end);
        assert!(done || states(&t)[1] == UNREAD, "{late} attese");
    }
}

/// Il pezzo si legge una volta: prima e dopo il tasto bastano i pixel, e il numero della pila non si rilegge.
#[test]
fn a_label_does_not_read_the_piece_again() {
    let looks = |apply| tagging(true, apply, EVERYONE, Labels::default(), |_| {}).looks;
    assert_eq!(looks(true), looks(false));
}

#[test]
fn labels_put_by_hand_are_put_right_and_the_unread_are_left_alone() {
    let t = tagging(true, true, EVERYONE, Labels::default(), |cells| {
        cells[1].discarded = true; // serve a qualcuno, ma è già scarto
        cells[2].locked = true;
        cells[4].discarded = true;
        let mut dim = cells[1].clone();
        (dim.discarded, dim.dim) = (false, true);
        cells.push(dim);
        let mut unread = cells[4].clone();
        (unread.discarded, unread.under) = (false, String::new());
        cells.push(unread);
    });
    assert_eq!((&t.end, &t.done[..]), (&Ok(()), &[press("L3", 1), press("L2", 2)][..]));
    assert_eq!(states(&t), [NONE, LOCKED, DISCARDED, NONE, DISCARDED, UNREAD, NONE]);
    let skipped: Vec<_> = t.seen.iter().filter(|s| matches!(s.outcome, Outcome::Skipped(_))).map(|s| s.label.clone()).collect();
    assert_eq!(skipped, [Label::Leave, Label::Discard], "{:?}", t.seen);
}

/// Cosa fa il gioco vero dopo un'etichetta non si sa: qualunque sorpresa ferma, e nessun altro pezzo viene toccato.
#[test]
fn any_surprise_after_a_label_stops() {
    let surprises: [(&str, fn(&mut Vec<Cell>, usize)); 4] = [
        ("riordinata", |cells, at| {
            let cell = cells.remove(at);
            cells.push(cell);
        }),
        ("pila divisa", |cells, at| cells[at].under = "3".into()),
        ("illeggibile", |cells, at| cells[at].dim = true),
        ("anche l'altra icona", |cells, at| cells[at].discarded = true),
    ];
    for (name, then) in surprises {
        let t = tagging(true, true, EVERYONE, Labels { then: Some(then), ..Default::default() }, |_| {});
        assert!(t.end.is_err(), "{name}");
        assert_eq!((&t.done[..], states(&t)), (&[press("L3", 1)][..], vec![NONE, UNREAD]), "{name}");
    }
}

/// Una pila divisa lascia sotto il cursore i pezzi senza etichetta: sembra un tasto perso, ma ripremere ne toccherebbe altri.
#[test]
fn a_split_pile_is_not_a_lost_button() {
    let split: fn(&mut Vec<Cell>, usize) = |cells, at| {
        let mut one = cells[at].clone();
        one.under = "1".into();
        (cells[at].discarded, cells[at].under) = (false, "3".into());
        cells.push(one);
    };
    let t = tagging(true, true, EVERYONE, Labels { then: Some(split), ..Default::default() }, |cells| drop(cells.remove(1)));
    assert!(t.end.is_err());
    assert_eq!(t.done, [press("L2", 1)]);
}

/// Anche il blocco: `fresh` lo direbbe lo stesso.
#[test]
fn without_every_role_nothing_starts() {
    let t = tagging(false, true, EVERYONE, Labels::default(), |_| {});
    assert!(t.end.unwrap_err().contains("non è completo"));
    assert_eq!(t.pressed, 0);
    let t = tagging(false, false, EVERYONE, Labels::default(), |_| {});
    assert_eq!((t.end, t.done.len()), (Ok(()), 0));
}

/// Il tetto conta i pezzi: una pila da 4 non passa con un tetto di 2, il pezzo dopo sì.
#[test]
fn the_limit_counts_pieces_not_cells() {
    let with = |most| tagging(true, true, most, Labels::default(), |_| {}).done;
    assert_eq!(with(0), []);
    assert_eq!(with(1), [press("L3", 1)]);
    assert_eq!(with(2), [press("L3", 1), press("L2", 4)]);
    assert_eq!(with(5), [press("L3", 1), press("L2", 2)]);
}
