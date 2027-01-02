//! Dalla foto di un pannello dell'inventario al pezzo o all'arma. Le zone di testo si impilano in una striscia sola: una
//! chiamata all'OCR per pezzo invece di cinque.

use image::{GrayImage, RgbImage};
use ludus_gear::read::{self, Field, GearLines, Line};
use ludus_gear::{Catalog, Gear, GameProfile, Weapon};
use serde::{Deserialize, Serialize};

use crate::screens::Zone;
use crate::shelf::{crop, Kind, Panel};
use crate::tour::{cut, rarity, text};

/// Spazio nero fra una zona e la seguente.
const GAP: u32 = 10;

/// Le zone impilate, e dove comincia ognuna.
pub struct Strip {
    pub image: GrayImage,
    tops: Vec<(u32, u32)>,
}

impl Strip {
    /// `origin`: da quale punto dello schermo comincia la foto.
    pub fn new(zones: &[Zone], [ox, oy]: [u32; 2], shot: &RgbImage) -> Self {
        let width = zones.iter().map(|z| z[2]).max().unwrap_or(1);
        let mut image = GrayImage::new(width, zones.iter().map(|z| z[3] + GAP).sum());
        let (mut top, mut tops) = (0, Vec::new());
        for &[x, y, w, h] in zones {
            image::imageops::replace(&mut image, &image::imageops::grayscale(&crop(shot, [x - ox, y - oy, w, h])), 0, i64::from(top));
            tops.push((top, h));
            top += h + GAP;
        }
        Self { image, tops }
    }

    /// Le righe di ogni zona, col riquadro nella zona.
    pub fn split(&self, lines: &[Line]) -> Vec<Vec<Line>> {
        let within = |l: &Line, (top, h): (u32, u32)| {
            let mid = l.rect[1] + l.rect[3] / 2.0 - f64::from(top);
            (0.0..f64::from(h)).contains(&mid).then(|| Line { text: l.text.clone(), rect: [l.rect[0], l.rect[1] - f64::from(top), l.rect[2], l.rect[3]] })
        };
        self.tops.iter().map(|t| lines.iter().filter_map(|l| within(l, *t)).collect()).collect()
    }
}

/// Ogni zona come immagine a sé: più lento della striscia, ma l'OCR vede anche le cifre isolate («SPD 2»), che lì perde.
pub fn apart(zones: &[Zone], [ox, oy]: [u32; 2], shot: &RgbImage) -> Vec<GrayImage> {
    zones.iter().map(|&[x, y, w, h]| image::imageops::grayscale(&crop(shot, [x - ox, y - oy, w, h]))).collect()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Item {
    /// `worn`: c'è scritto che qualcuno lo indossa. `None` = scritto a metà.
    /// `owner`: il nome a schermo di chi lo indossa, dove il gioco lo scrive.
    Gear {
        gear: Gear,
        worn: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        owner: Option<String>,
    },
    Weapon(Weapon),
    /// Una casella che non è né l'uno né l'altra: un materiale nella stessa pagina.
    Other,
}

/// Il pezzo e ogni dubbio. Senza pezzo, ciò che manca impedisce di salvarlo.
pub fn sheet(kind: Kind, panel: &Panel, profile: &GameProfile, catalog: &Catalog, id: String, shot: &RgbImage, lines: &[Vec<Line>]) -> (Option<Item>, Vec<String>) {
    let [ox, oy, ..] = panel.bounds();
    let part = |[x, y, w, h]: Zone| crop(shot, [x - ox, y - oy, w, h]);
    let mut lines = lines.iter().map(Vec::as_slice);
    let mut take = |present: bool| if present { lines.next().unwrap_or_default() } else { &[] };
    // Più zone diventano una testata sola: si abbassano perché le righe non si mescolino.
    let mut head: Vec<Line> = Vec::new();
    for zone in &panel.head {
        head.extend(take(true).iter().map(|l| moved(l, zone)));
    }
    let (main, subs, set) = (take(panel.main.is_some()), take(panel.subs.is_some()), take(panel.set.is_some()));
    let rank = take(panel.rank.is_some());
    if panel.other.as_ref().is_some_and(|(_, word)| read::contains(&text(take(true)), word)) {
        return (Some(Item::Other), Vec::new());
    }
    let piled = panel.pile.as_ref().map(|(_, word)| after(&text(take(true)), word).and_then(|n| n.trim_start_matches(':').trim().parse::<u32>().ok()));
    let (worn, owner) = match &panel.worn {
        Some((_, word)) => {
            let worn = text(take(true));
            let owner = after(&worn, word).map(str::to_owned).filter(|o| !o.is_empty());
            (if read::contains(&worn, word) { Some(true) } else { (!read::contains(&worn, middle(word))).then_some(false) }, owner)
        }
        None => (Some(panel.portrait(shot).is_some()), None),
    };
    head.extend(set.iter().zip(panel.set.iter().cycle()).map(|(l, z)| moved(l, z)));
    // Sotto tutto il resto, come una scritta che nessun'altra riga può inglobare.
    let emblem = panel.emblem.as_ref().and_then(|e| e.read(&part(e.zone)));
    head.extend(emblem.map(|set| Line { text: set.to_owned(), rect: [0.0, 9000.0, 200.0, 20.0] }));
    let stars = rarity(&panel.rarity, &part(panel.rarity.zone));
    let [locked, discarded] = panel.lamps(shot);
    let mut doubts = unlit(panel, [locked, discarded]);
    if worn.is_none() {
        doubts.push("indossato non letto".into());
    }
    let item = match kind {
        Kind::Gear => {
            let (subs, pending) = cut(subs, &panel.subs_end, &[], &panel.subs_pending);
            let mut found = read::gear(profile, catalog, GearLines { head: &head, main, subs: &subs }, stars);
            found.doubts.retain(|d| !matches!(d, read::Doubt::SubCount { read, expected } if read + pending == *expected));
            doubts.extend(found.doubts.iter().map(|d| format!("{d:?}")));
            crate::tour::piece(&found, locked, discarded, id, None).map(|mut gear| {
                gear.pile = piled.flatten();
                Item::Gear { gear, worn, owner }
            })
        }
        Kind::Weapon => {
            let armory = Catalog { roles: catalog.weapons.clone(), ..Default::default() };
            let found = read::role(&armory, &head, &[("weapon", &head)]);
            doubts.extend(found.doubts.iter().map(|d| format!("{d:?}")));
            let word = panel.rank.as_ref().map(|r| r.1.as_str());
            let rank = word.and_then(|word| {
                let all = text(rank);
                let rest = &all[all.find(word)? + word.len()..];
                rest.chars().find(char::is_ascii_digit)?.to_digit(10)
            });
            let rank = rank.or_else(|| Some(panel.lit_stars(shot)).filter(|n| *n > 0));
            if (word.is_some() || !panel.stars.is_empty()) && rank.is_none() {
                doubts.push("grado non letto".into());
            }
            if stars.is_none() {
                doubts.push(format!("{:?}", read::Doubt::Missing { field: Field::Rarity }));
            }
            let level = found.tracks.get("weapon").copied();
            found.id.zip(found.name).map(|(weapon, name)| Item::Weapon(Weapon { id, weapon, name, rarity: stars, level, rank, locked, worn }))
        }
    };
    (item, doubts)
}

/// Ciò che segue `word`.
fn after<'a>(written: &'a str, word: &str) -> Option<&'a str> {
    written.find(word).map(|at| written[at + word.len()..].trim())
}

/// Il centro di una parola: resta anche quando la zona ne taglia un bordo (visto il 2026-12-30: «quipped»).
fn middle(word: &str) -> &str {
    let n = word.len() / 4;
    word.get(n..word.len() - n).unwrap_or(word)
}

fn moved(line: &Line, zone: &Zone) -> Line {
    let [x, y, w, h] = line.rect;
    Line { text: line.text.clone(), rect: [x + f64::from(zone[0]), y + f64::from(zone[1]), w, h] }
}

/// Un dubbio per ogni icona di cui si sa dove sta e non si capisce se è accesa.
pub(crate) fn unlit(panel: &crate::shelf::Panel, seen: [Option<bool>; 2]) -> Vec<String> {
    let known = [("blocco", &panel.locked), ("scarto", &panel.discarded)];
    known.into_iter().zip(seen).filter(|((_, lamp), seen)| lamp.is_some() && seen.is_none()).map(|((what, _), _)| format!("{what} non letto")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pending_row_goes_away_with_its_value() {
        let line = |text: &str, x: f64, y: f64| Line { text: text.into(), rect: [x, y, 40.0, 18.0] };
        let rows = [line("HP", 0.0, 0.0), line("42", 200.0, 1.0), line("SPD (+3 to activate)", 0.0, 26.0), line("2", 200.0, 27.0)];
        let (kept, pending) = cut(&rows, "", &[], &["to activate".into()]);
        assert_eq!((kept, pending), (rows[..2].to_vec(), 1));
    }

    /// Una pagina di armi con le sole zone che servono, e le righe di ognuna.
    fn worn(written: &str) -> (Option<bool>, Vec<String>) {
        let page = r#"{"id":"w","kind":"weapon","title":{"zone":[0,0,9,9],"text":"Bag"},"count":[0,0,9,9],"least_rarity":4,
            "grid":{"first":[0,0,9,9],"step":9.0,"columns":2,"height":9},
            "panel":{"head":[[0,0,90,20]],"worn":[[0,30,90,20],"Equipped"],"rarity":{"zone":[0,0,90,20],"hues":{"5":36}}}}"#;
        let page: crate::shelf::Page = serde_json::from_str(page).unwrap();
        let profile = GameProfile::parse(include_str!("../../../games/hsr/profile.json")).unwrap();
        let steps = vec![ludus_gear::cost::Step { to: 80, cost: Default::default() }];
        let weapon = ludus_gear::catalog::CatalogRole { id: "1".into(), name: "Long Bow".into(), tracks: [("weapon".to_owned(), steps)].into() };
        let catalog = Catalog { weapons: vec![weapon], ..Default::default() };
        let line = |text: &str| Line { text: text.into(), rect: [0.0, 0.0, 80.0, 18.0] };
        let head = vec![line("Long Bow"), Line { rect: [0.0, 20.0, 80.0, 18.0], ..line("Lv. 30/80") }];
        let (item, doubts) = sheet(page.kind, &page.panel, &profile, &catalog, "w#0".into(), &RgbImage::new(90, 50), &[head, vec![line(written)]]);
        let Some(Item::Weapon(weapon)) = item else { panic!("{doubts:?}") };
        assert_eq!((weapon.level, weapon.name.as_str()), (Some(30), "Long Bow"));
        (weapon.worn, doubts.into_iter().filter(|d| d.contains("indossato")).collect())
    }

    #[test]
    fn a_material_among_the_weapons_is_not_a_doubt() {
        let panel = r#"{"head":[[0,0,90,20]],"rank":[[0,30,90,20],"Rank"],"other":[[0,60,90,20],"EXP Material"],"worn":[[0,90,90,20],"Equipped"],"rarity":{"zone":[0,0,90,20],"hues":{}}}"#;
        let panel: Panel = serde_json::from_str(panel).unwrap();
        let profile = GameProfile::parse(include_str!("../../../games/wuwa/profile.json")).unwrap();
        let read = |kind: &str| {
            let line = |text: &str| vec![Line { text: text.into(), rect: [0.0, 0.0, 80.0, 18.0] }];
            let lines = [line("Premium Energy Core"), vec![], line(kind), vec![]];
            sheet(Kind::Weapon, &panel, &profile, &Catalog::default(), "w#0".into(), &RgbImage::new(90, 120), &lines)
        };
        assert_eq!(read("Weapon EXP Material"), (Some(Item::Other), vec![]));
        let (item, doubts) = read("Sword");
        assert!(item.is_none() && !doubts.is_empty());
    }

    #[test]
    fn a_cut_word_is_a_doubt_and_not_a_no() {
        assert_eq!(worn("Equipped"), (Some(true), vec![]));
        assert_eq!(worn("for her little sister"), (Some(false), vec![]));
        assert_eq!(worn("quipped"), (None, vec!["indossato non letto".into()]));
    }
}
