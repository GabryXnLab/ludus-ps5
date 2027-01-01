use std::collections::BTreeMap;
use std::time::Duration;

use image::{Rgb, RgbImage};
use ludus_gear::catalog::CatalogRole;
use ludus_gear::cost::Step;
use ludus_gear::read::Line;
use ludus_gear::{Catalog, GameProfile, Inventory};
use ludus_tour::{merge, rarity, Console, RarityColor, RoleReport, Screens, Slot, Tour, Zone};
use serde::Deserialize;

pub(crate) const GAME: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/wuwa");

#[derive(Deserialize)]
pub(crate) struct Frame {
    button: String,
    pub(crate) zones: BTreeMap<String, Vec<Line>>,
    /// Pixel chiari nelle zone del cursore.
    bright: BTreeMap<String, u32>,
    /// Luce media delle icone di blocco e scarto.
    light: BTreeMap<String, u8>,
    /// Slot che mostrano il «+».
    #[serde(default)]
    vacant: Vec<usize>,
}

/// La registrazione del 2026-12-29 rigiocata: ogni tasto porta al fotogramma che il gioco ha mostrato dopo.
struct Recorded {
    /// Uscito dalle schede: resta solo il menu del gioco.
    left: bool,
    frames: Vec<Frame>,
    at: Option<usize>,
    /// Pressioni (contate da 1) che il gioco perde.
    lost: Vec<usize>,
    pressed: usize,
}

impl Console for Recorded {
    fn press(&mut self, button: &str, _: &str) -> Result<(), String> {
        self.pressed += 1;
        if self.lost.contains(&self.pressed) {
            return Ok(());
        }
        let mut next = self.at.map_or(0, |n| n + 1);
        // Con degli slot vuoti il lettore può uscire prima di averli passati tutti.
        if button == "O" && self.at.is_some_and(|n| !self.frames[n].vacant.is_empty() && self.frames[n].zones.contains_key("40,48,72,30")) {
            next += self.frames[next..].iter().position(|f| f.button == "O").unwrap_or(0);
        }
        // L'uscita verso il mondo non è nella registrazione, che prosegue col personaggio seguente.
        let Some(frame) = self.frames.get(next) else {
            self.left = button == "O";
            return Ok(());
        };
        if (frame.button.as_str(), button) == ("R1", "O") {
            self.left = true;
            return Ok(());
        }
        if frame.button != button {
            return Err(format!("passo {next}: premuto {button}, registrato {}", frame.button));
        }
        self.at = Some(next);
        Ok(())
    }

    fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
        if self.left {
            return self.at.map(|_| vec![self.frames[0].zones.values().next().cloned().unwrap_or_default(); zones.len()]).ok_or_else(String::new);
        }
        // Prima del primo tasto si è nel mondo, dove si legge solo la scritta della mappa.
        let map = |z: &Zone| if *z == [54, 666, 60, 28] { vec![Line { text: "Map".into(), rect: [0.0; 4] }] } else { Vec::new() };
        let Some(frame) = self.at.map(|n| &self.frames[n]) else { return Ok(zones.iter().map(map).collect()) };
        Ok(zones.iter().map(|[x, y, w, h]| frame.zones.get(&format!("{x},{y},{w},{h}")).cloned().unwrap_or_default()).collect())
    }

    /// I fotogrammi della registrazione sono in grigio: fuori dalle zone del cursore il nome è sempre oro.
    fn pixels(&mut self, [x, y, w, h]: Zone) -> Result<RgbImage, String> {
        if let Some(light) = self.at.and_then(|n| self.frames[n].light.get(&format!("{x},{y},{w},{h}"))) {
            return Ok(RgbImage::from_pixel(w, h, Rgb([*light; 3])));
        }
        // La colonna degli slot, riconosciuta dalla forma: nessun'altra zona è così alta e stretta.
        if (w, h) == (27, 352) {
            let vacant = self.at.map_or(&[][..], |n| &self.frames[n].vacant);
            let centers = vacant.iter().map(|n| [165, 276, 348, 420, 492][*n] - i64::from(y));
            let arms: Vec<i64> = centers.collect();
            return Ok(RgbImage::from_fn(w, h, |i, j| {
                let (dx, dy) = (i64::from(i) + i64::from(x) - 74, |c: &i64| i64::from(j) - c);
                let on = arms.iter().any(|c| (dx == 0 && dy(c).abs() <= 9) || (dy(c) == 0 && dx.abs() <= 9));
                Rgb([if on { 230 } else { 25 }; 3])
            }));
        }
        let bright = self.at.and_then(|n| self.frames[n].bright.get(&format!("{x},{y},{w},{h}")));
        Ok(RgbImage::from_fn(w, h, |i, j| match bright {
            Some(n) if j * w + i >= *n => Rgb([20, 20, 20]),
            _ => Rgb([240, 220, 110]),
        }))
    }

    fn wait(&mut self, _: Duration) {}
}

pub(crate) fn catalog() -> Catalog {
    let steps = |max| vec![Step { to: max, cost: Default::default() }];
    let skills = ["normal", "skill", "forte", "liberation", "intro"].map(|s| (format!("skill.{s}"), steps(10)));
    let role = |id: &str, name: &str| CatalogRole {
        id: id.into(),
        name: name.into(),
        tracks: skills.iter().cloned().chain([("level".into(), steps(90))]).collect(),
    };
    let weapon = |id: &str, name: &str| CatalogRole { id: id.into(), name: name.into(), tracks: BTreeMap::from([("weapon".into(), steps(90))]) };
    let set = |name: &str, sets: &[&str]| (name.to_owned(), sets.iter().map(|s| (*s).to_owned()).collect());
    Catalog {
        roles: vec![role("1205", "Changli"), role("1304", "Jinhsi"), role("1402", "Yangyang")],
        weapons: vec![weapon("a", "Emerald of Genesis"), weapon("b", "Helios Cleaver"), weapon("c", "Sword of Voyager")],
        gear_sets: BTreeMap::from([
            set("Inferno Rider", &["Molten Rift"]),
            set("Violet-Feathered Heron", &["Molten Rift", "Void Thunder"]),
            set("Havoc Dreadmane", &["Molten Rift", "Sun-sinking Eclipse"]),
            set("Traffic Illuminator", &["Molten Rift", "Void Thunder"]),
            set("Fusion Prism", &["Molten Rift"]),
            set("Jué", &["Celestial Light"]),
            set("Whiff Whaff", &["Sierra Gale", "Rejuvenating Glow"]),
        ]),
        ..Default::default()
    }
}

fn read(wanted: &[&str], lost: &[usize]) -> (Result<Vec<String>, String>, Vec<RoleReport>) {
    read_with(catalog(), wanted, lost)
}

fn read_with(catalog: Catalog, wanted: &[&str], lost: &[usize]) -> (Result<Vec<String>, String>, Vec<RoleReport>) {
    read_console(catalog, wanted, lost, |_| {})
}

fn read_console(catalog: Catalog, wanted: &[&str], lost: &[usize], change: impl Fn(&mut Frame)) -> (Result<Vec<String>, String>, Vec<RoleReport>) {
    let file = |path: &str| std::fs::read_to_string(path).unwrap();
    let screens = Screens::parse(&file(&format!("{GAME}/screens.json"))).unwrap();
    let profile = GameProfile::parse(&file(&format!("{GAME}/profile.json"))).unwrap();
    let mut frames: Vec<Frame> = serde_json::from_str(&file(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/giro.json"))).unwrap();
    frames.iter_mut().for_each(change);
    let console = Recorded { left: false, frames, at: None, lost: lost.to_vec(), pressed: 0 };
    let mut out = Vec::new();
    let wanted: Vec<String> = wanted.iter().map(|w| (*w).to_owned()).collect();
    let end = Tour { screens: &screens, profile: &profile, catalog: &catalog, console, player: None }.run(&wanted, &mut |r| out.push(r));
    (end, out)
}

fn worn(report: &RoleReport) -> Vec<String> {
    let gear = |slot: &Slot| match slot {
        Slot::Worn(g) => {
            let subs: Vec<String> = g.subs.iter().map(|s| format!("{} {}", s.stat, s.value)).collect();
            let flag = |f: Option<bool>, yes| if f == Some(true) { yes } else { "" };
            let flags = format!("{}{}", flag(g.locked, " bloccato"), flag(g.discarded, " scarto"));
            format!("{} +{} {} {} [{}] {}{flags}", g.name, g.level, g.slot, g.main, g.set, subs.join(", "))
        }
        other => format!("{other:?}"),
    };
    report.slots.iter().map(gear).collect()
}

fn levels(report: &RoleReport) -> String {
    report.role.tracks.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ")
}

/// I valori attesi sono letti a occhio sui fotogrammi, non presi dall'uscita.
#[test]
fn the_recorded_tour_reads_what_is_on_screen() {
    let (end, roles) = read(&["Changli"], &[]);
    end.unwrap();
    assert_eq!(roles[0].role.weapon.as_deref(), Some("a"));
    assert_eq!(levels(&roles[0]), "level 90, skill.forte 8, skill.intro 7, skill.liberation 7, skill.normal 7, skill.skill 7, weapon 90");
    assert_eq!(
        worn(&roles[0]),
        [
            "Inferno Rider +25 cost4 crit_rate [Molten Rift] heavy 11.6, crit_rate 7.5, crit_dmg 15, basic 10.1, hp_pct 8.6 bloccato",
            "Violet-Feathered Heron +25 cost3 fusion [Molten Rift] crit_rate 7.5, heavy 8.6, basic 10.1, crit_dmg 15, hp_pct 8.6 bloccato",
            "Havoc Dreadmane +25 cost3 atk_pct [Molten Rift] heavy 9.4, skill 8.6, atk 40, atk_pct 10.1, crit_dmg 16.2 bloccato",
            "Traffic Illuminator +25 cost1 atk_pct [Molten Rift] crit_rate 8.7, def 50, crit_dmg 15, hp_pct 9.4, heavy 7.9",
            "Fusion Prism +25 cost1 atk_pct [Molten Rift] skill 6.4, crit_rate 8.1, def 40, atk_pct 7.9, basic 7.9",
        ]
    );
    assert_eq!(roles[0].doubts, Vec::<String>::new());
}

#[test]
fn an_empty_slot_is_not_the_piece_still_on_the_panel() {
    let (end, roles) = read(&["Yangyang"], &[]);
    // La registrazione tocca gli altri due per intero: qui si passano, e il percorso non coincide più.
    assert!(end.is_err() && roles.is_empty());
    let (end, roles) = read(&[], &[]);
    // Dopo Yangyang la registrazione finisce: il nome non cambia più, quindi l'elenco è finito.
    end.unwrap();
    assert_eq!(roles.iter().map(|r| r.role.name.as_str()).collect::<Vec<_>>(), ["Changli", "Jinhsi", "Yangyang"]);
    let last = &roles[2];
    assert_eq!(worn(last), ["Whiff Whaff +3 cost1 hp_pct [Sierra Gale] ", "Empty", "Empty", "Empty", "Empty"]);
    assert_eq!(levels(last), "level 32, skill.forte 1, skill.intro 1, skill.liberation 1, skill.normal 1, skill.skill 1, weapon 20");
    assert_eq!(last.doubts, Vec::<String>::new());
}

#[test]
fn a_lost_button_is_pressed_again_not_read_as_the_next_screen() {
    // Il quarto tasto è quello verso l'arma, il decimo quello verso il secondo slot.
    let (end, roles) = read(&["Changli"], &[4, 11]);
    end.unwrap();
    assert_eq!(roles, read(&["Changli"], &[]).1);
}

/// «6Echo»: l'icona accanto al titolo letta come cifra ha fermato un giro completo al sedicesimo personaggio (30/12).
#[test]
fn a_stray_character_beside_the_title_does_not_stop_the_tour() {
    let (end, roles) = read_console(catalog(), &["Changli"], &[], |frame| {
        frame.zones.get_mut("44,30,170,34").into_iter().flatten().for_each(|l| l.text = format!("6{}", l.text));
    });
    end.unwrap();
    assert_eq!(roles, read(&["Changli"], &[]).1);
}

#[test]
fn what_was_not_read_stays_as_it_was() {
    let mut inventory = Inventory::default();
    let report = read(&["Changli"], &[]).1.remove(0);
    merge(&mut inventory, &report);
    assert_eq!((inventory.roles.len(), inventory.gear.len()), (1, 5));
    let mut worse = report.clone();
    worse.role.tracks.remove("level");
    worse.role.weapon = None;
    worse.slots[0] = Slot::Unread;
    worse.slots[1] = Slot::Empty;
    merge(&mut inventory, &worse);
    assert_eq!((inventory.roles[0].tracks["level"], inventory.roles[0].weapon.as_deref()), (90, Some("a")));
    assert_eq!(inventory.gear.iter().filter(|g| g.name == "Inferno Rider").count(), 1);
    assert_eq!(inventory.gear.len(), 4);
}

#[test]
fn a_name_the_catalog_does_not_know_is_reported_and_not_read() {
    let mut catalog = catalog();
    catalog.roles.retain(|r| r.name == "Changli");
    // Dopo il primo la registrazione vuole il giro di Jinhsi, che ora si salta: si ferma lì, ma Changli è già salva.
    let (end, roles) = read_with(catalog, &[], &[]);
    assert_eq!(roles.len(), 1);
    assert!(end.unwrap_err().contains("registrato DN"));
}

/// «Jué» dà da 25 a 67 pixel d'oro secondo l'animazione (dal vivo, 29/12); un pannello senza nome nessuno.
#[test]
fn a_short_name_still_tells_its_rarity() {
    let color = RarityColor { zone: [0, 0, 130, 24], hues: BTreeMap::from([(5, 55.0), (2, 130.0)]) };
    let name = |gold: u32| RgbImage::from_fn(130, 24, |x, y| if y * 130 + x < gold { Rgb([240, 220, 110]) } else { Rgb([20, 20, 20]) });
    assert_eq!(rarity(&color, &name(25)), Some(5));
    assert_eq!(rarity(&color, &name(0)), None);
}

/// Zani, dal vivo il 29/12: senza Echo il dettaglio conta il pezzo evidenziato in griglia, la ruota no.
#[test]
fn with_every_slot_empty_the_total_is_read_outside_the_detail() {
    let total = |closed: &'static str| {
        let (_, roles) = read_console(catalog(), &["Changli"], &[], move |frame| {
            let line = |text: &str| vec![Line { text: text.into(), rect: [4.0, 6.0, 40.0, 16.0] }];
            if frame.zones.contains_key("1015,646,110,34") {
                frame.zones.insert("1015,646,110,34".into(), line("Equip"));
                frame.zones.insert("40,48,72,30".into(), line("4/12"));
            }
            frame.zones.insert("886,94,70,26".into(), line(closed));
        });
        (worn(&roles[0]), roles[0].doubts.clone())
    };
    assert_eq!(total("0/12"), (vec!["Empty".to_owned(); 5], vec![]));
    assert_eq!(total("4/12").1, ["costo totale: il gioco dice 4, gli slot letti fanno 0"]);
}

/// Gli slot col «+» si saltano; un «+» visto per sbaglio lo smaschera il costo totale (12: 4, 3, 3, 1, 1).
#[test]
fn slots_showing_a_plus_are_not_visited() {
    let vacant = |slots: &'static [usize]| {
        let (end, roles) = read_console(catalog(), &["Changli"], &[], move |frame| frame.vacant = slots.to_vec());
        end.unwrap();
        let names: Vec<_> = roles[0].slots.iter().map(|s| if let Slot::Worn(g) = s { g.name.clone() } else { format!("{s:?}") }).collect();
        (names.join(", "), roles[0].role.filled, roles[0].doubts.join(" "))
    };
    let doubt = |n| format!("costo totale: il gioco dice 12, gli slot letti fanno {n}");
    assert_eq!(vacant(&[1]), ("Inferno Rider, Empty, Havoc Dreadmane, Traffic Illuminator, Fusion Prism".into(), Some(4), doubt(9)));
    assert_eq!(vacant(&[0, 3, 4]), ("Empty, Violet-Feathered Heron, Havoc Dreadmane, Empty, Empty".into(), Some(2), doubt(6)));
}

/// Tinte misurate dal vivo il 29/12 sui nomi a schermo; una rarità fuori elenco non prende quella più vicina.
#[test]
fn each_measured_name_color_tells_its_rarity() {
    let file = std::fs::read_to_string(format!("{GAME}/screens.json")).unwrap();
    let color = Screens::parse(&file).unwrap().gear.rarity.unwrap();
    let name = |rgb: [u8; 3]| rarity(&color, &RgbImage::from_pixel(130, 24, Rgb(rgb)));
    assert_eq!(name([240, 220, 110]), Some(5));
    assert_eq!(name([194, 90, 255]), Some(4));
    assert_eq!(name([90, 153, 255]), Some(3));
    assert_eq!(name([255, 60, 60]), None);
}

/// Nel catalogo vero quel nome aveva un set solo, e sbagliato: a schermo c'è «Celestial Light».
#[test]
fn a_wrong_set_in_the_catalog_does_not_win_over_the_screen() {
    let lightcrusher = |sets: &[&str]| {
        let mut catalog = catalog();
        catalog.gear_sets.insert("Phantom: Lightcrusher".into(), sets.iter().map(|s| (*s).to_owned()).collect());
        let (_, roles) = read_with(catalog, &[], &[]);
        (roles[1].slots[2].clone(), roles[1].doubts.join(" "))
    };
    let (slot, doubts) = lightcrusher(&["Havoc Eclipse"]);
    assert!(matches!(slot, Slot::Unread) && doubts.contains("slot 3: Ambiguous"), "{slot:?} {doubts}");
    let (slot, _) = lightcrusher(&["Havoc Eclipse", "Celestial Light"]);
    assert!(matches!(&slot, Slot::Worn(g) if g.set == "Celestial Light"), "{slot:?}");
}

/// Un'icona né accesa né spenta (assente, in dissolvenza) non è un «no»: resta un dubbio.
#[test]
fn an_icon_that_cannot_be_read_is_unknown_not_off() {
    let (_, roles) = read_console(catalog(), &["Changli"], &[], |frame| frame.light.values_mut().for_each(|v| *v = 30));
    let Slot::Worn(gear) = &roles[0].slots[0] else { panic!("{:?}", roles[0].slots[0]) };
    assert_eq!((gear.locked, gear.discarded), (None, None));
    assert!(roles[0].doubts.contains(&"slot 1: blocco non letto".to_owned()), "{:?}", roles[0].doubts);
}

/// Rover: Havoc, dal vivo il 30/12: mai sintonizzato, al posto delle secondarie solo righe in sospeso. Righe sintetiche.
#[test]
fn a_secondary_still_to_be_tuned_is_not_a_lost_one() {
    const ZONE: &str = "1025,202,221,142";
    // Il primo pezzo di Changli ne ha cinque: le prime `kept` restano, sotto vanno le righe date.
    let subs = |kept: usize, rows: &'static [&'static str]| {
        let (end, roles) = read_console(catalog(), &["Changli"], &[], move |frame| {
            if !frame.zones.get("996,94,250,52").into_iter().flatten().any(|l| l.text == "Inferno Rider") {
                return;
            }
            let Some(lines) = frame.zones.get_mut(ZONE) else { return };
            // Il nome della statistica e il valore possono essere due riquadri sulla stessa riga.
            let heights = [2.0, 24.0, 48.0, 73.0, 94.0];
            lines.retain(|l| kept > 0 && l.rect[1] < heights[kept - 1] + 8.0);
            let below = |(n, text): (usize, &&str)| Line { text: (*text).into(), rect: [0.0, heights[kept + n], 180.0, 20.0] };
            lines.extend(rows.iter().enumerate().map(below));
        });
        end.unwrap();
        let Slot::Worn(gear) = &roles[0].slots[0] else { panic!("{:?}", roles[0].slots[0]) };
        (gear.subs.len(), roles[0].doubts.join(" "))
    };
    let lost = |read: usize| format!("slot 1: SubCount {{ read: {read}, expected: 5 }}");
    const TUNE: &str = "To be Tuned";
    const ACTIVATE: &str = "Activate New Substat";
    assert_eq!(subs(3, &[TUNE, TUNE]), (3, String::new()));
    assert_eq!(subs(3, &[ACTIVATE, ACTIVATE]), (3, String::new()));
    assert_eq!(subs(0, &[TUNE; 5]), (0, String::new()));
    // Una riga persa dall'OCR resta un dubbio.
    assert_eq!(subs(3, &[TUNE]), (3, lost(3)));
    assert_eq!(subs(3, &[]), (3, lost(3)));
    // «Upgrade to» non sta per nessuna secondaria.
    assert_eq!(subs(3, &["Upgrade to +20 to Tune", "Upgrade to +25 to Tune"]), (3, lost(3)));
    // I due testi insieme possono essere la stessa secondaria: contano una volta.
    assert_eq!(subs(3, &[TUNE, ACTIVATE]), (3, lost(3)));
}
