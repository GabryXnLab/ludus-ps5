//! Un ordine intero sulle schermate: lista finta di [`crate::stock`] più il potenziamento come visto il 29/12 (△ spende, □ è un
//! interruttore, ✕ in griglia equipaggia). Ciò che il gioco vero farebbe di dannoso qui va in panico.

use std::cell::{Cell as Flag, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use image::{Rgb, RgbImage};
use ludus_gear::cost::{add, Cost};
use ludus_gear::improve::{Judge, Move, Order, Post, Take, Wear};
use ludus_gear::raise::{Desk, End, Journal};
use ludus_gear::read::Line;
use ludus_gear::upgrade::Limits;
use ludus_gear::{Catalog, Gear, GameProfile, Inventory, Role, RoleGuide, Sub};
use ludus_tour::{carry_out, print_of, Carried, Console, ForgeScreens, Screens, Tour, Zone};

use crate::stock::{At, Cell, Fake, Labels};
use crate::tour::{catalog, GAME};

const HERO: &str = "1501";
const SET: &str = "Molten Rift";
/// Basta per un pezzo intero (142.600) più i tubi che avanzano, non per due.
const CAP: u64 = 160_000;
/// Le attese di un tasto in ritardo: 5,4 s, sotto il peggiore misurato.
const LATE: usize = 45;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Open {
    No,
    Piece { reveal: bool, full: bool },
    Source,
    Notice,
    /// L'avviso di scambio: il pezzo sotto il cursore è di un altro.
    Taken,
    Done(&'static str),
}

#[derive(Clone)]
struct Piece {
    name: &'static str,
    level: u32,
    subs: Vec<Sub>,
    by: Option<&'static str>,
    pile: u32,
    /// Il pannello della lista non dice quante secondarie mancano (Aero Predator +25 mai sintonizzato, 1/1/2027).
    silent: bool,
}

#[derive(Clone, Default)]
struct Faults {
    /// Tasti (contati da 1, solo fuori dalla lista) persi o in ritardo.
    lost: Vec<usize>,
    late: Vec<usize>,
    /// Il primo materiale è un pezzo.
    gear: bool,
    /// Le impostazioni ammettono i pezzi.
    loose: bool,
    /// (testo, al suo posto) nelle zone del costo, per tante letture.
    misread: Option<(&'static str, &'static str, usize)>,
    /// Il programma muore a questo tasto, dopo che è arrivato.
    die: Option<usize>,
    /// Si chiede lo stop a questo tasto.
    stop: Option<usize>,
}

struct Bench<'a> {
    list: Fake<'a>,
    /// Di chi è la scheda aperta.
    viewed: &'static str,
    forge: &'a ForgeScreens,
    profile: &'a GameProfile,
    open: Open,
    pieces: Vec<Piece>,
    owned: Cost,
    paid: Cost,
    pressed: usize,
    spends: usize,
    /// Spese fatte dopo lo stop.
    after_stop: usize,
    equips: usize,
    coming: Vec<(usize, String)>,
    faults: Faults,
    stop: Rc<Flag<bool>>,
}

fn row(text: &str, y: f64) -> Line {
    Line { text: text.into(), rect: [2.0, y, 60.0, 16.0] }
}

impl Bench<'_> {
    fn stat(&self, sub: &Sub) -> String {
        let def = self.profile.stats.iter().find(|d| d.id == sub.stat).unwrap();
        format!("{} {}{}", def.names[0], sub.value, if def.percent { "%" } else { "" })
    }

    /// Secondarie scoperte, poi quelle da scoprire, poi quelle dei livelli che mancano.
    fn stats(&self, p: &Piece) -> Vec<String> {
        let mut out: Vec<String> = p.subs.iter().map(|s| self.stat(s)).collect();
        (p.subs.len()..p.level as usize / 5).filter(|_| !p.silent).for_each(|_| out.push("To be Tuned".into()));
        (p.level / 5 + 1..6).for_each(|n| out.push(format!("Upgrade to +{} to Tune", n * 5)));
        out
    }

    /// Ciò che la lista mostra di ogni pezzo.
    fn redraw(&mut self) {
        let g = &self.list.screens.gear;
        let cells = self.pieces.iter().map(|p| {
            let mut stats: Vec<Line> = self.stats(p).iter().zip(0..).map(|(t, n)| row(t, 2.0 + 24.0 * f64::from(n))).collect();
            stats.push(row("Scroll", 125.0));
            let action = match p.by { Some(by) if by == self.viewed => "Remove", Some(_) => "Switch", None => "Equip" };
            let owner = p.by.map(|by| if by == HERO { "Equipped by Gabry" } else { "Equipped by Changli" });
            let zones = vec![
                (g.head, vec![row(&format!("{} +{}", p.name, p.level), 3.0), row("COST 1", 30.0)]),
                (g.main, vec![row("ATK 18.0%", 5.0)]),
                (g.subs, stats),
                (g.set, vec![row(&format!("{SET}(2/5)"), 130.0)]),
                (g.action, vec![row(action, 8.0)]),
                (g.owner, owner.map(|o| row(o, 6.0)).into_iter().collect()),
            ];
            let under = if p.level == 0 { p.pile.to_string() } else { format!("+{}", p.level) };
            Cell { locked: p.by.is_some(), discarded: false, dim: false, under, zones }
        });
        self.list.cells = cells.collect();
    }

    fn cost(&self) -> (u64, u64) {
        let p = &self.pieces[self.list.cell];
        let rarity = self.profile.rarity(5).unwrap();
        let exp = rarity.next_step(p.level).unwrap().cost["echo_exp"].div_ceil(1000) * 1000;
        (exp, exp / 10)
    }

    fn pay(&mut self, cost: &[(&str, u64)]) {
        let cost: Cost = cost.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect();
        add(&mut self.paid, &cost);
        for (k, v) in &cost {
            *self.owned.get_mut(k).unwrap() -= v;
        }
        self.spends += 1;
        self.after_stop += usize::from(self.stop.get());
        let at = self.list.cell;
        assert!(self.pieces[at].by.is_none_or(|by| by == HERO), "si potenzia il pezzo di un altro");
        if self.pieces[at].pile > 1 {
            self.pieces[at].pile -= 1;
            let rest = self.pieces[at].clone();
            self.pieces[at].pile = 1;
            self.pieces.push(rest);
        }
    }

    fn worn(&self) -> impl Iterator<Item = usize> + '_ {
        self.pieces.iter().enumerate().filter(|p| p.1.by == Some(self.viewed)).map(|p| p.0)
    }

    /// Il pezzo sotto il cursore va nello slot scelto, e quello che c'era torna libero.
    fn wear(&mut self) {
        // Nella colonna ci sono solo i pezzi di questa lista, nell'ordine in cui stanno.
        let old = self.worn().nth(self.list.slot);
        if let Some(old) = old {
            self.pieces[old].by = None;
        }
        self.pieces[self.list.cell].by = Some(self.viewed);
        self.equips += 1;
        self.redraw();
    }

    fn raise(&mut self) {
        let (exp, coins) = self.cost();
        self.pay(&[("echo_exp", exp), ("shell_credit", coins)]);
        self.pieces[self.list.cell].level += 5;
        self.open = Open::Done("Upgraded");
        self.redraw();
    }

    fn apply(&mut self, button: &str, expect: &str) -> Result<(), String> {
        let piece = self.pieces[self.list.cell].clone();
        self.open = match (self.open, button) {
            (Open::No, "T") if self.list.at == At::Grid => Open::Piece { reveal: false, full: false },
            (Open::No, "X") if self.list.at == At::Grid => {
                assert!(expect.starts_with("mette «"), "✕ in griglia fuori da un ordine: {expect}");
                let at = self.list.cell;
                if self.pieces[at].by.is_some_and(|by| by != self.viewed) {
                    assert!(self.forge.equip.as_ref().unwrap().taken.is_some(), "si toglie un pezzo a un altro senza sapere come");
                    self.open = Open::Taken;
                    return Ok(());
                }
                assert!(self.pieces[at].by.is_none(), "✕ su un pezzo già suo lo toglie");
                self.wear();
                Open::No
            }
            (Open::Taken, "X") => {
                self.wear();
                Open::No
            }
            (Open::No, _) => return self.list.press(button, expect),
            (Open::Piece { full: false, .. }, "O") => Open::No,
            (Open::Piece { reveal: false, full: false }, "R1") => Open::Source,
            (Open::Source, "O") => Open::Piece { reveal: false, full: false },
            (Open::Piece { reveal: false, full }, "Q") => Open::Piece { reveal: false, full: !full },
            (Open::Piece { full: false, .. }, "DN") => Open::Piece { reveal: true, full: false },
            (Open::Piece { reveal: true, .. }, "UP") => Open::Piece { reveal: false, full: false },
            (Open::Piece { reveal: false, full: true }, "T") => {
                assert!(!self.faults.gear && !self.faults.loose, "un pezzo usato come materiale");
                // Dal +5 in su i tubi avanzano sempre qualcosa.
                if piece.level > 0 { Open::Notice } else { self.raise(); return Ok(()) }
            }
            (Open::Notice, "X") => {
                self.raise();
                return Ok(());
            }
            (Open::Piece { reveal: true, .. }, "T") => {
                assert!((piece.subs.len() as u32) < piece.level / 5, "niente da scoprire");
                self.pay(&[("tuner_5", 10), ("shell_credit", 2000)]);
                let free: Vec<_> = self.profile.subs.iter().filter(|d| piece.subs.iter().all(|s| s.stat != d.stat)).collect();
                let d = free[(self.spends * 7) % free.len()];
                let value = d.tiers[self.spends % d.tiers.len()].0;
                self.pieces[self.list.cell].subs.push(Sub { stat: d.stat.clone(), value });
                self.redraw();
                Open::Done("Tuning Successful")
            }
            (Open::Done(what), "X") => Open::Piece { reveal: what != "Upgraded", full: false },
            (open, button) => panic!("{button} su {open:?}: il gioco vero farebbe altro"),
        };
        Ok(())
    }

    fn texts(&self) -> Vec<(Zone, String)> {
        let f = self.forge;
        let p = &self.pieces[self.list.cell];
        let coins = (f.coins.zone, self.owned["shell_credit"].to_string());
        match self.open {
            Open::No => unreachable!(),
            Open::Source => {
                let s = f.source.as_ref().unwrap();
                vec![(s.title.zone, s.title.text.clone()), (s.wanted.zone, s.wanted.text.clone())]
            }
            Open::Notice => {
                let n = f.notice.as_ref().unwrap();
                vec![(n.title.zone, n.title.text.clone()), (n.text.zone, format!("{}. Proceed?", n.text.text))]
            }
            Open::Taken => {
                let n = f.equip.as_ref().unwrap().taken.as_ref().unwrap();
                vec![(n.title.zone, n.title.text.clone()), (n.text.zone, format!("{} another Resonator. Switch?", n.text.text))]
            }
            Open::Done(what) => vec![(f.done, what.into()), (f.next.zone, "Continue".into())],
            Open::Piece { reveal: false, full } => {
                let l = &f.level;
                let (exp, cost) = if p.level < 25 { self.cost() } else { (0, 0) };
                let line = if full { format!("+{} > +{} +{exp} 0/400", p.level, p.level + 5) } else { format!("+{} 0/400", p.level) };
                let mut out = vec![
                    (f.title, l.title.clone()), (f.name, p.name.into()), (l.line, line), (l.main, if full { "ATK 18.0% > 20.0%".into() } else { "ATK 18.0%".into() }),
                    (l.count, format!("Upgrade Consumption ({}/50)", if full { 2 } else { 0 })), (l.filled, if full { l.full_text.clone() } else { l.empty_text.clone() }),
                    (f.cost, format!("Cost @ {}", if full { cost } else { 0 })), (f.action, l.action.clone()), coins,
                ];
                if full {
                    out.extend([0, 1].map(|n| ([l.amount[0] + n * l.step, l.amount[1], l.amount[2], l.amount[3]], "1".into())));
                }
                out
            }
            Open::Piece { reveal: true, .. } => {
                let r = f.reveal.as_ref().unwrap();
                let mut out = vec![(f.title, r.title.clone()), (f.name, p.name.into()), (r.main, "ATK 18.0%".into()), coins];
                if (p.subs.len() as u32) < p.level / 5 {
                    out.extend([(r.item.zone, format!("{}/10", self.owned["tuner_5"])), (r.attempts, "Tuning Attempts: 1".into()), (f.cost, "Cost @ 2000".into()), (f.action, r.action.clone())]);
                }
                out
            }
        }
    }
}

/// Un'icona riconoscibile: strisce di grigi che dipendono da `n`.
fn icon(zone: Zone, n: u32) -> RgbImage {
    RgbImage::from_fn(zone[2], zone[3], |x, y| Rgb([((x / 5 * (n + 3) + y / 7 * 5) * 37 % 200) as u8; 3]))
}

fn cursor(image: &mut RgbImage) {
    (8..17).flat_map(|x| (8..17).map(move |y| (x, y))).for_each(|(x, y)| image.put_pixel(x, y, Rgb([240, 220, 110])));
}

impl Console for Bench<'_> {
    fn press(&mut self, button: &str, expect: &str) -> Result<(), String> {
        if self.open == Open::No && !(self.list.at == At::Grid && (button == "T" || expect.starts_with("mette «"))) {
            if self.list.at == At::Tab(0) && button == "R1" {
                self.viewed = if self.viewed == HERO { "1205" } else { HERO };
                self.redraw();
                return Ok(());
            }
            return self.list.press(button, expect);
        }
        self.pressed += 1;
        let n = self.pressed;
        if self.faults.stop == Some(n) {
            self.stop.set(true);
        }
        if self.faults.lost.contains(&n) {
            return Ok(());
        }
        if self.faults.late.contains(&n) {
            self.coming.push((LATE, button.into()));
            return Ok(());
        }
        self.apply(button, expect)?;
        if self.faults.die == Some(n) { Err("il programma muore".into()) } else { Ok(()) }
    }

    fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
        if self.open == Open::No {
            let mut out = self.list.look(zones)?;
            let name = self.list.screens.role_name.zone;
            if self.list.at == At::Tab(0) && self.viewed != HERO {
                out.iter_mut().zip(zones).filter(|(_, z)| **z == name).for_each(|(lines, _)| *lines = vec![row("Changli", 6.0)]);
            }
            return Ok(out);
        }
        let texts = self.texts();
        let subs = match self.open {
            Open::Piece { reveal, .. } => Some((if reveal { self.forge.reveal.as_ref().unwrap().subs } else { self.forge.level.subs }, self.stats(&self.pieces[self.list.cell]))),
            _ => None,
        };
        let mut wrong = self.faults.misread.filter(|m| m.2 > 0);
        let out = zones.iter().map(|z| {
            if let Some((_, stats)) = subs.as_ref().filter(|s| s.0 == *z) {
                return stats.iter().zip(0..).map(|(t, n)| row(t, 4.0 + 29.0 * f64::from(n))).collect();
            }
            let inside = |t: &Zone| (z[0]..z[0] + z[2]).contains(&(t[0] + 20)) && (z[1]..z[1] + z[3]).contains(&(t[1] + 12));
            texts.iter().filter(|t| inside(&t.0)).map(|t| {
                let mut text = t.1.clone();
                if let Some((from, to, left)) = wrong.as_mut().filter(|w| *z == self.forge.cost && text.ends_with(w.0)) {
                    text = text.replace(*from, to);
                    *left -= 1;
                    self.faults.misread = Some((from, to, *left));
                }
                row(&text, 6.0)
            }).collect()
        });
        Ok(out.collect())
    }

    fn pixels(&mut self, zone: Zone) -> Result<RgbImage, String> {
        if self.open == Open::No {
            let mut image = self.list.pixels(zone)?;
            let inside = |x: u32, y: u32| (zone[0]..zone[0] + zone[2]).contains(&x) && (zone[1]..zone[1] + zone[3]).contains(&y);
            for [x, y] in self.list.screens.gear.plus.iter().skip(self.worn().count()).filter(|_| self.list.at == At::Slots) {
                let arms = (0..19).flat_map(|d| [(x + d - 9, *y), (*x, y + d - 9)]);
                arms.filter(|(x, y)| inside(*x, *y)).for_each(|(x, y)| image.put_pixel(x - zone[0], y - zone[1], Rgb([240; 3])));
            }
            return Ok(image);
        }
        let l = &self.forge.level;
        let full = matches!(self.open, Open::Piece { full: true, .. });
        if let Some(n) = (0..4).find(|n| zone == [l.icon[0] + n * l.step, l.icon[1], l.icon[2], l.icon[3]]) {
            return Ok(if full && n < 2 { icon(zone, if self.faults.gear { 9 } else { n }) } else { RgbImage::new(zone[2], zone[3]) });
        }
        let mut image = RgbImage::new(zone[2], zone[3]);
        if self.forge.source.as_ref().is_some_and(|s| zone == s.chosen.zone) {
            image = RgbImage::from_pixel(zone[2], zone[3], Rgb([if self.faults.loose { 40 } else { 220 }; 3]));
        } else if self.open == Open::Notice && self.forge.notice.as_ref().is_some_and(|n| zone == n.cursor) {
            cursor(&mut image);
        } else if self.open == Open::Taken && self.forge.equip.as_ref().and_then(|e| e.taken.as_ref()).is_some_and(|n| zone == n.cursor) {
            cursor(&mut image);
        }
        Ok(image)
    }

    fn wait(&mut self, time: Duration) {
        self.list.wait(time);
        for _ in 0..(time.as_millis() / 120).max(1) {
            self.coming.iter_mut().for_each(|c| c.0 = c.0.saturating_sub(1));
            while let Some(n) = self.coming.iter().position(|c| c.0 == 0) {
                let (_, button) = self.coming.remove(n);
                self.apply(&button, "mette «in ritardo»").unwrap();
            }
        }
    }
}

#[derive(Clone)]
struct Disk {
    saved: Rc<RefCell<Option<(Journal, Inventory)>>>,
    stop: Rc<Flag<bool>>,
}

impl Desk for Disk {
    fn stop(&self) -> bool {
        self.stop.get()
    }

    fn now(&self) -> u64 {
        0
    }

    fn earlier(&self) -> Result<Vec<ludus_gear::limits::Paid>, String> {
        Ok(Vec::new())
    }

    fn save(&mut self, journal: &Journal, inventory: &Inventory) -> Result<(), String> {
        *self.saved.borrow_mut() = Some((journal.clone(), inventory.clone()));
        Ok(())
    }
}

/// Il gioco, che resta com'è fra un'esecuzione e l'altra.
struct World {
    screens: Screens,
    forge: ForgeScreens,
    profile: GameProfile,
    catalog: Catalog,
    pieces: Vec<Piece>,
    owned: Cost,
    paid: Cost,
    pressed: usize,
    equips: usize,
    after_stop: usize,
    disk: Disk,
}

fn worn() -> Vec<Sub> {
    [("hp", 320.0), ("def", 40.0), ("heavy", 6.4), ("skill", 6.4), ("crit_dmg", 12.6)].map(|(s, value)| Sub { stat: s.into(), value }).into()
}

fn world() -> World {
    let file = |name: &str| std::fs::read_to_string(format!("{GAME}/{name}.json")).unwrap();
    let mut forge = ForgeScreens::parse(&file("forge")).unwrap();
    // Le schermate mai registrate: posti inventati, per provare chi le usa.
    forge.confirmed = true;
    forge.source = Some(serde_json::from_value(serde_json::json!({
        "open": "R1", "close": "O", "title": {"zone": [300, 60, 300, 30], "text": "Auto-Select Settings"},
        "wanted": {"zone": [300, 400, 300, 30], "text": "Only Echo EXP items"}, "chosen": {"zone": [280, 400, 12, 12], "on": [190, 255], "off": [0, 80]}
    })).unwrap());
    forge.equip = Some(serde_json::from_value(serde_json::json!({"grid": "RT", "actions": ["Equip", "Switch"]})).unwrap());
    forge.level.items = vec![print_of(&icon(forge.level.icon, 0)), print_of(&icon(forge.level.icon, 1))];
    let mut catalog = catalog();
    catalog.roles.push(ludus_gear::catalog::CatalogRole { id: HERO.into(), name: "Rover: Spectro".into(), tracks: BTreeMap::new() });
    let piece = |name, level, subs, by, pile| Piece { name, level, subs, by, pile, silent: false };
    World {
        screens: Screens::parse(&file("screens")).unwrap(),
        forge,
        profile: GameProfile::parse(&file("profile")).unwrap(),
        catalog,
        pieces: vec![
            piece("Traffic Illuminator", 25, worn(), Some(HERO), 1),
            piece("Fusion Prism", 25, worn(), Some(HERO), 1),
            piece("Fusion Prism", 25, worn(), Some("1205"), 1),
            piece("Fusion Prism", 0, vec![], None, 3),
            piece("Traffic Illuminator", 0, vec![], None, 1),
        ],
        owned: [("echo_exp", 900_000), ("tuner_5", 5000), ("shell_credit", 8_194_696)].map(|(k, v)| (k.to_owned(), v)).into(),
        paid: Cost::new(),
        pressed: 0,
        equips: 0,
        after_stop: 0,
        disk: Disk { saved: Rc::default(), stop: Rc::default() },
    }
}

impl World {
    fn inventory(&self) -> Inventory {
        let mut slots = 0;
        let gear = self.pieces.iter().enumerate().map(|(n, p)| {
            let mine = p.by == Some(HERO);
            slots += usize::from(mine);
            Gear {
                id: if mine { format!("{HERO}/{slots}") } else { format!("p{n}") }, slot: "cost1".into(), set: SET.into(), name: p.name.into(), main: "atk_pct".into(), rarity: 5, level: p.level,
                subs: p.subs.clone(), locked: Some(p.by.is_some()), discarded: Some(false), equipped_by: p.by.map(Into::into), pile: (p.level == 0).then_some(p.pile),
            }
        });
        Inventory { gear: gear.collect(), roles: vec![Role { id: HERO.into(), name: "Rover: Spectro".into(), tracks: BTreeMap::new(), weapon: None, filled: None }], ..Default::default() }
    }

    fn order(&self, pieces: usize, exp: u64, dry: bool) -> Journal {
        let post = |n: usize| Post { slot: "cost1".into(), set: SET.into(), lead: false, worn: Some(format!("{HERO}/{n}")) };
        let budget = [("echo_exp".to_owned(), exp), ("tuner_5".to_owned(), 200), ("shell_credit".to_owned(), 200_000)].into();
        let limits = Limits { budget, max_pieces: pieces, min_chance: 0.05, ..Default::default() };
        Journal::new(Order { game: "wuwa".into(), role: HERO.into(), mode: String::new(), posts: vec![post(1), post(2)], limits, takes: vec![], only: None, dry, wear: None, lift: None }, 0.0)
    }

    fn go(&mut self, journal: Journal, inventory: Inventory, faults: Faults) -> Result<Carried, String> {
        self.disk.stop.set(false);
        let weights = [("crit_rate", 1.0), ("crit_dmg", 1.0), ("atk_pct", 0.7)].map(|(k, v)| (k.to_owned(), v)).into();
        let guide = RoleGuide { role: HERO.into(), sets: vec![SET.into()], mains: [("cost1".to_owned(), vec!["atk_pct".to_owned()])].into(), weights, ..Default::default() };
        let catalog = Catalog { guides: vec![guide], ..self.catalog.clone() };
        let list = Fake { screens: &self.screens, at: At::World, page: 0, menu: crate::stock::SETS, set: vec![], sorted: vec![], cell: 0, slot: 0, worn: 0, cells: vec![], lost: vec![], pressed: 0, looks: 0, labels: Labels::default() };
        let mut console = Bench {
            list, viewed: HERO, forge: &self.forge, profile: &self.profile, open: Open::No, pieces: self.pieces.clone(), owned: self.owned.clone(), paid: Cost::new(), pressed: 0, spends: 0, after_stop: 0, equips: 0,
            coming: vec![], faults, stop: self.disk.stop.clone(),
        };
        console.redraw();
        let mut tour = Tour { screens: &self.screens, profile: &self.profile, catalog: &catalog, console, player: None };
        let judge = Judge { profile: &self.profile, catalog: &catalog, guide: &catalog.guides[0] };
        let stop = self.disk.stop.clone();
        let out = carry_out(&mut tour, &self.forge, judge, self.disk.clone(), &|| stop.get(), inventory, journal);
        let Bench { pieces, owned, paid, pressed, equips, open, list, after_stop, .. } = tour.console;
        if out.as_ref().is_ok_and(|o| o.left.is_none()) {
            assert_eq!((open, list.at), (Open::No, At::World), "non si torna al mondo");
        }
        (self.pieces, self.owned, self.pressed, self.equips, self.after_stop) = (pieces, owned, pressed, self.equips + equips, after_stop);
        add(&mut self.paid, &paid);
        out
    }

    fn resume(&mut self) -> Carried {
        let (journal, inventory) = self.disk.saved.borrow().clone().unwrap();
        self.go(journal, inventory, Faults::default()).unwrap()
    }
}

fn finished(end: &End) -> bool {
    matches!(end, End::Finished | End::Limit)
}

/// La rilettura finale segue le schermate degli slot, che la lista finta non ha: qui non conta.
fn whole(faults: Faults) -> (World, Carried) {
    let mut w = world();
    let (journal, inventory) = (w.order(1, CAP, false), w.inventory());
    let out = w.go(journal, inventory, faults).unwrap();
    (w, out)
}

#[test]
fn an_order_runs_on_the_screens_and_counts_what_the_game_took() {
    let (w, out) = whole(Faults::default());
    assert!(finished(&out.end), "{:?}", out.end);
    assert!(!out.journal.steps.is_empty());
    assert_eq!(out.journal.spent, w.paid);
    assert!(w.paid["echo_exp"] <= CAP);
}

/// Ogni tasto, uno per volta, perso o in ritardo: mai oltre il tetto, mai una spesa non contata, mai un tasto dannoso.
#[test]
fn no_lost_or_late_button_spends_twice() {
    let clean = whole(Faults::default()).0.pressed;
    assert!(clean > 8, "{clean}");
    std::thread::scope(|scope| {
        for part in 0..4 {
            scope.spawn(move || {
                for n in (1 + part..=clean).step_by(4) {
                    for faults in [Faults { lost: vec![n], ..Default::default() }, Faults { late: vec![n], ..Default::default() }] {
                        let (w, out) = whole(faults.clone());
                        assert!(w.paid.get("echo_exp").is_none_or(|e| *e <= CAP));
                        assert!(finished(&out.end), "tasto {n}, perso {}: {:?}", !faults.lost.is_empty(), out.end);
                        assert_eq!(out.journal.spent, w.paid, "tasto {n}");
                    }
                }
            });
        }
    });
}

/// Il programma muore dopo un tasto qualsiasi: ripartendo dal disco la spesa torna, e non si paga due volte.
#[test]
fn a_crash_at_any_button_is_resumed_without_paying_twice() {
    let clean = whole(Faults::default()).0.pressed;
    assert!(clean > 8, "{clean}");
    std::thread::scope(|scope| {
        for part in 0..4 {
            scope.spawn(move || {
                for n in (1 + part..=clean).step_by(4) {
                    let (mut w, out) = whole(Faults { die: Some(n), ..Default::default() });
                    if finished(&out.end) {
                        continue;
                    }
                    let again = w.resume();
                    assert!(finished(&again.end), "tasto {n}: {:?}", again.end);
                    assert_eq!(again.journal.spent, w.paid, "tasto {n}");
                    assert!(w.paid["echo_exp"] <= CAP);
                }
            });
        }
    });
}

#[test]
fn gear_as_material_or_allowed_as_material_is_never_confirmed() {
    for faults in [Faults { gear: true, ..Default::default() }, Faults { loose: true, ..Default::default() }] {
        let (w, out) = whole(faults);
        assert!(matches!(out.end, End::Doubt(_)), "{:?}", out.end);
        assert!(w.paid.is_empty() && out.left.is_none(), "{:?}", out.left);
    }
}

/// Una cifra letta male per poco si rilegge; per sempre, ci si ferma.
#[test]
fn a_cost_that_reads_wrong_is_never_paid() {
    let (w, out) = whole(Faults { misread: Some(("500", "50", 3)), ..Default::default() });
    assert!(finished(&out.end) && out.journal.spent == w.paid, "{:?}", out.end);
    let (w, out) = whole(Faults { misread: Some(("500", "50", usize::MAX)), ..Default::default() });
    assert!(matches!(out.end, End::Doubt(_)) && w.paid.is_empty(), "{:?}", out.end);
}

#[test]
fn a_stop_ends_at_the_step_in_progress_and_leaves_the_game_clean() {
    for n in [1, 5, 7, 9] {
        let (mut w, out) = whole(Faults { stop: Some(n), ..Default::default() });
        assert_eq!((out.end, out.left), (End::Stopped, None), "tasto {n}");
        assert_eq!(out.journal.spent, w.paid);
        assert!(w.after_stop <= 1, "tasto {n}: {} spese dopo lo stop", w.after_stop);
        let again = w.resume();
        assert!(finished(&again.end) && again.journal.spent == w.paid, "{:?}", again.end);
    }
}

#[test]
fn a_dry_run_reaches_the_confirmation_and_spends_nothing() {
    let mut w = world();
    let (journal, inventory) = (w.order(3, 3 * CAP, true), w.inventory());
    let out = w.go(journal, inventory, Faults::default()).unwrap();
    assert!(finished(&out.end) && out.left.is_none(), "{:?} {:?}", out.end, out.left);
    assert!(w.paid.is_empty() && w.equips == 0 && !out.journal.would.is_empty());
}

/// Il file vero di oggi: impostazioni ed equipaggiamento non registrati, niente si preme.
#[test]
fn what_is_not_recorded_stops_before_the_first_button() {
    let mut w = world();
    w.forge = ForgeScreens::parse(&std::fs::read_to_string(format!("{GAME}/forge.json")).unwrap()).unwrap();
    for dry in [true, false] {
        let (journal, inventory) = (w.order(1, CAP, dry), w.inventory());
        assert!(w.go(journal, inventory, Faults::default()).err().unwrap().contains("non ancora registrato"));
    }
    assert_eq!(w.pressed, 0);
}

/// Il pezzo di Changli è già buono: l'ordine lo prende senza spendere, se lo scambio è registrato.
fn swap(faults: Faults) -> (World, Result<Carried, String>) {
    let mut w = world();
    let taken = serde_json::json!({"title": {"zone": [226, 126, 90, 30], "text": "Notice"}, "text": {"zone": [310, 210, 660, 34], "text": "This Echo is equipped by"}, "cursor": [764, 505, 40, 34]});
    w.forge.equip.as_mut().unwrap().taken = Some(serde_json::from_value(taken).unwrap());
    w.pieces[2].subs = [("crit_rate", 10.5), ("crit_dmg", 21.0), ("atk_pct", 11.6), ("hp", 320.0), ("def", 40.0)].map(|(s, value)| Sub { stat: s.into(), value }).into();
    // Nessun pezzo libero: non c'è niente da potenziare, e a chi cede va quello che torna libero.
    w.pieces.truncate(3);
    let (mut journal, inventory) = (w.order(1, CAP, false), w.inventory());
    journal.order.takes = vec![Take { gear: "p2".into(), from: "1205".into(), post: 1, gains: 50.0, loses: None, instead: None }];
    let out = w.go(journal, inventory, faults);
    (w, out)
}

fn swapped(w: &World) -> bool {
    w.pieces[2].by == Some(HERO) && w.pieces.iter().filter(|p| p.by == Some("1205")).count() == 1
}

#[test]
fn the_piece_of_another_is_taken_only_as_ordered_and_read_back() {
    let (w, out) = swap(Faults::default());
    let out = out.unwrap();
    assert!(finished(&out.end), "{:?}", out.end);
    assert!(swapped(&w) && w.equips == 2 && w.paid.is_empty(), "{:?}", w.pieces.iter().map(|p| p.by).collect::<Vec<_>>());
    assert_eq!(out.journal.moved[0].to.from.as_deref(), Some("1205"));
    assert!(out.journal.moves.is_empty());
}

#[test]
fn a_lost_late_or_last_button_never_moves_the_wrong_piece() {
    let clean = swap(Faults::default()).0.pressed;
    for n in 1..=clean {
        for faults in [Faults { lost: vec![n], ..Default::default() }, Faults { late: vec![n], ..Default::default() }, Faults { die: Some(n), ..Default::default() }] {
            let (mut w, out) = swap(faults.clone());
            let mut out = out.unwrap();
            if !finished(&out.end) {
                out = w.resume();
            }
            assert!(finished(&out.end), "tasto {n} {:?} {:?}: {:?}", faults.lost, faults.late, out.end);
            assert!(swapped(&w) && w.pieces.iter().all(|p| p.by.is_some()), "tasto {n}: {:?}", w.pieces.iter().map(|p| p.by).collect::<Vec<_>>());
        }
    }
}

#[test]
fn a_raised_piece_ends_up_worn() {
    let (w, out) = whole(Faults::default());
    let better = w.equips > 0;
    assert_eq!(better, !out.journal.moved.is_empty());
    assert_eq!(w.pieces.iter().filter(|p| p.by == Some(HERO)).count(), 2, "nessun posto resta vuoto");
}

/// Un ordine di soli scambi, col file vero di oggi: le schermate che spendono non sono confermate e non servono.
#[test]
fn an_order_of_swaps_alone_needs_only_the_recorded_swap_and_spends_nothing() {
    let run = |faults: Faults| {
        let mut w = world();
        w.forge = ForgeScreens::parse(&std::fs::read_to_string(format!("{GAME}/forge.json")).unwrap()).unwrap();
        assert!(!w.forge.confirmed && w.forge.source.is_none());
        w.pieces[2].by = None;
        w.pieces[2].subs = [("crit_rate", 10.5), ("crit_dmg", 21.0), ("atk_pct", 11.6), ("hp", 320.0), ("def", 40.0)].map(|(s, value)| Sub { stat: s.into(), value }).into();
        let (mut journal, inventory) = (w.order(1, CAP, false), w.inventory());
        journal.order.only = Some(Default::default());
        let out = w.go(journal, inventory, faults);
        (w, out)
    };
    let clean = run(Faults::default()).0.pressed;
    for n in 0..=clean {
        for faults in [Faults { lost: vec![n], ..Default::default() }, Faults { late: vec![n], ..Default::default() }] {
            let (w, out) = run(faults);
            let out = out.unwrap();
            let worn: Vec<_> = w.pieces.iter().map(|p| p.by).collect();
            assert!(w.paid.is_empty(), "tasto {n}");
            assert!(w.pieces.iter().filter(|p| p.by == Some(HERO)).count() == 2, "tasto {n}: un posto è rimasto vuoto {worn:?}");
            if finished(&out.end) {
                assert!(w.pieces[2].by == Some(HERO) && w.equips == 1, "tasto {n}: {worn:?}");
            }
        }
    }
}

/// L'ordine deciso sul totale fa proprio quello scambio, anche se a punti il pezzo nuovo vale meno, e si riprende da ogni tasto.
#[test]
fn an_order_decided_on_the_total_wears_exactly_that_and_spends_nothing() {
    let run = |faults: Faults| {
        let mut w = world();
        w.forge = ForgeScreens::parse(&std::fs::read_to_string(format!("{GAME}/forge.json")).unwrap()).unwrap();
        w.pieces[2].by = None;
        w.pieces[2].subs = [("hp", 320.0), ("def", 40.0), ("def_pct", 8.1), ("hp_pct", 6.4), ("atk", 30.0)].map(|(s, value)| Sub { stat: s.into(), value }).into();
        let (mut journal, inventory) = (w.order(1, CAP, false), w.inventory());
        let to = Move { role: HERO.into(), gear: "p2".into(), slot: "cost1".into(), replaces: Some(format!("{HERO}/2")), from: None };
        journal.order.wear = Some(Wear { moves: vec![to], then: BTreeMap::new() });
        journal.order.posts.clear();
        journal.order.only = Some(Default::default());
        let out = w.go(journal, inventory, faults);
        (w, out)
    };
    let clean = run(Faults::default()).0.pressed;
    for n in 0..=clean {
        for faults in [Faults { lost: vec![n], ..Default::default() }, Faults { late: vec![n], ..Default::default() }, Faults { die: Some(n).filter(|n| *n > 0), ..Default::default() }] {
            let (mut w, out) = run(faults);
            let mut out = out.unwrap();
            if !finished(&out.end) {
                out = w.resume();
            }
            assert!(finished(&out.end) && w.paid.is_empty(), "tasto {n}: {:?}", out.end);
            assert!(w.pieces[2].by == Some(HERO) && w.pieces.iter().filter(|p| p.by == Some(HERO)).count() == 2, "tasto {n}");
            assert_eq!(out.journal.moved.len(), 1, "tasto {n}");
        }
    }
}

/// Un pezzo che non si legge per intero ferma la ricerca solo se può essere quello cercato.
#[test]
fn a_doubt_on_another_piece_does_not_stop_the_swap() {
    let run = |twin: bool| {
        let mut w = world();
        w.pieces[2].by = None;
        // Diverso da quelli che il personaggio ha già: uno uguale direbbe che lo scambio è già fatto.
        w.pieces[2].subs = [("hp", 320.0), ("def", 40.0), ("def_pct", 8.1), ("hp_pct", 6.4), ("atk", 30.0)].map(|(s, value)| Sub { stat: s.into(), value }).into();
        let name = if twin { w.pieces[2].name } else { w.pieces.iter().map(|p| p.name).find(|n| *n != w.pieces[2].name).unwrap() };
        w.pieces.push(Piece { name, level: 25, subs: vec![], by: None, pile: 1, silent: true });
        let (mut journal, inventory) = (w.order(1, CAP, false), w.inventory());
        let to = Move { role: HERO.into(), gear: "p2".into(), slot: "cost1".into(), replaces: Some(format!("{HERO}/2")), from: None };
        journal.order.wear = Some(Wear { moves: vec![to], then: BTreeMap::new() });
        journal.order.posts.clear();
        let out = w.go(journal, inventory, Faults::default()).unwrap();
        (out.end, w.equips)
    };
    let (end, equips) = run(false);
    assert!(finished(&end) && equips == 1, "{end:?}");
    let (end, equips) = run(true);
    assert!(matches!(&end, End::Doubt(why) if why.contains("non si è letta tutta")) && equips == 0, "{end:?}");
}

/// I tubi sono interi: finire un Echo da zero può chiedere più del costo teorico, in esperienza e in crediti.
#[test]
fn the_worst_case_of_a_whole_piece_counts_the_leftover_material() {
    let w = world();
    let rarity = w.profile.rarity(5).unwrap();
    let whole = w.forge.whole().unwrap();
    let most = ludus_gear::lift::worst(rarity, &rarity.cost_from(0), 0, &whole);
    assert_eq!(rarity.cost_from(0), Cost::from([("echo_exp".into(), 142_600), ("shell_credit".into(), 24_260), ("tuner_5".into(), 50)]));
    assert_eq!(most, Cost::from([("echo_exp".into(), 150_000), ("shell_credit".into(), 25_000), ("tuner_5".into(), 50)]));
}
