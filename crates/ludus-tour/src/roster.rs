//! Dalle foto ai dati salvati: i personaggi con ciò che indossano, e l'inventario intero accanto.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use image::RgbImage;
use ludus_gear::read::{self, Doubt, Field, Line};
use ludus_gear::{store, Catalog, GameProfile, Gear, Inventory, Role};
use ludus_sense::cascade::ProcessOcr;

use crate::album::{slot_view, Album, AlbumScreens, At, Column, Photo, Tree, BARE};
use crate::files::{json, live, ocr, text, Files, Reading, Sheet};
use crate::shelf::{crop, Kind, Panel};
use crate::sheet::{apart, sheet, Item, Strip};
use crate::tour::{merge, Console};
use crate::{RoleReport, Slot, Zone};

/// Le foto di un giro e ciò che serve a leggerle senza console.
struct Shots<'a> {
    screens: &'a AlbumScreens,
    profile: &'a GameProfile,
    catalog: &'a Catalog,
    player: String,
}

impl Files {
    fn album(&self) -> Result<AlbumScreens, String> {
        AlbumScreens::parse(&text(&self.games.join("album.json"))?)
    }

    /// Fotografa tutti i personaggi in `album/`. Rende quanti ne ha visti e in quanti secondi. Con `most` solo i primi, in
    /// `album-prova/`: per misurare, senza toccare l'album buono.
    pub fn album_live(&self, most: Option<usize>) -> Result<(usize, f64), String> {
        let screens = self.album()?;
        let dir = self.data.join(if most.is_some() { "album-prova" } else { "album" });
        let (console, shot) = live(screens.size);
        let mut console = console.tapping(screens.tap_ms);
        let end = (|| {
            let player = screens.open(&mut console)?;
            console.wait(Duration::from_millis(700));
            let _ = std::fs::remove_dir_all(&dir);
            let write = |e: std::io::Error| format!("{}: {e}", dir.display());
            std::fs::create_dir_all(&dir).map_err(write)?;
            std::fs::write(dir.join("player"), player).map_err(write)?;
            let mut log = std::fs::File::create(dir.join("photos.jsonl")).map_err(write)?;
            let start = Instant::now();
            let n = Album { console: &mut console, screens: &screens, most: most.unwrap_or(usize::MAX) }.run(&mut |photo, frame, zones| {
                only(&frame, zones).save(file(&dir, &photo)).map_err(|e| e.to_string())?;
                writeln!(log, "{}", serde_json::to_string(&photo).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
            })?;
            std::fs::write(dir.join("done"), n.to_string()).map_err(write)?;
            screens.cursor.follow(screens.size, &mut console, &screens.leave)?;
            Ok((n, start.elapsed().as_secs_f64()))
        })();
        if end.is_err() {
            let _ = std::fs::copy(&shot, self.data.join("fermo-album.png"));
        }
        let _ = std::fs::remove_file(&shot);
        end
    }

    /// Legge le foto dei personaggi e aggiorna `inventory.json`; i dubbi vanno in `reading.json`.
    pub fn album_read(&self, workers: usize) -> Result<Reading, String> {
        let start = Instant::now();
        let (screens, dir) = (self.album()?, self.data.join("album"));
        let profile = self.profile()?;
        let catalog: Catalog = json(&self.data.join("catalog.json"))?;
        let path = self.data.join("inventory.json");
        let mut inventory = store::load(&path)?.unwrap_or_default();
        let shots = Shots { screens: &screens, profile: &profile, catalog: &catalog, player: text(&dir.join("player"))? };
        let mut roles: Vec<Vec<Photo>> = Vec::new();
        for line in text(&dir.join("photos.jsonl"))?.lines() {
            let photo: Photo = serde_json::from_str(line).map_err(|e| format!("{}: {e}", dir.display()))?;
            roles.resize(roles.len().max(photo.role + 1), Vec::new());
            roles[photo.role].push(photo);
        }
        let reports = parallel(&roles, workers, |ocr, photos| shots.role(ocr, &dir, photos))?;
        let mut reading = Reading { seconds: start.elapsed().as_secs_f64(), ..Default::default() };
        if !dir.join("done").exists() {
            reading.error = Some("il giro dei personaggi non è finito: mancano gli ultimi".into());
        }
        for report in reports {
            match report {
                Ok(report) => {
                    merge(&mut inventory, &report);
                    reading.roles.push(report);
                }
                Err(name) => reading.skipped.push(name),
            }
        }
        inventory.roles_complete = reading.error.is_none() && reading.skipped.is_empty();
        store::save(&path, &inventory)?;
        let written = serde_json::to_vec_pretty(&reading).map_err(|e| e.to_string())?;
        std::fs::write(self.data.join("reading.json"), written).map_err(|e| e.to_string())?;
        Ok(reading)
    }

    /// Una riga per personaggio: punteggio oggi e proposto, poi i pezzi da cambiare.
    pub fn proposals(&self) -> Result<Vec<String>, String> {
        let profile = self.profile()?;
        let mut catalog = self.chosen()?;
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun inventario salvato")?;
        let name = |id: &str| inventory.roles.iter().find(|r| r.id == id).map_or(id.to_owned(), |r| r.name.clone());
        let piece = |id: &str| inventory.gear.iter().find(|g| g.id == id).map_or(id.to_owned(), |g| format!("{} +{} {} [{}]", g.set, g.level, g.main, g.id));
        let line = |p: ludus_gear::build::Proposal| {
            let change = p.picks.iter().filter(|p| !p.kept).map(|p| format!("{}: {} ({:.0})", p.slot, p.gear.as_deref().map_or("niente".into(), piece), p.score));
            let mode = if p.mode.is_empty() { String::new() } else { format!(" [modalità {}]", p.mode) };
            format!("{}{mode}\t{:.1} → {:.1}\t{}", name(&p.role), p.now, p.then, change.collect::<Vec<_>>().join("; "))
        };
        Ok(self.settled(&profile, &mut catalog, &inventory)?.0.into_iter().map(line).collect())
    }

    /// Una riga per squadra: contro quali debolezze, chi, con quale modalità e al posto di chi, e la fonte.
    pub fn squads(&self) -> Result<Vec<String>, String> {
        let profile = self.profile()?;
        let mut catalog = self.chosen()?;
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun inventario salvato")?;
        let (_, squads) = self.settled(&profile, &mut catalog, &inventory)?;
        let name = |id: &String| catalog.roles.iter().find(|r| r.id == *id).map_or(id.clone(), |r| r.name.clone());
        let member = |m: &ludus_gear::teams::Member| {
            let mode = if m.mode.is_empty() { String::new() } else { format!(" [modalità {}]", m.mode) };
            let instead = m.instead_of.as_ref().map_or(String::new(), |id| format!(" (al posto di {})", name(id)));
            format!("{}{mode} {:.0}{instead}", name(&m.role), m.strength)
        };
        let line = |s: &ludus_gear::teams::Squad| {
            let hits: Vec<String> = s.hits.iter().map(|e| profile.label(e).to_owned()).collect();
            format!("{:.0}\t{}\t{}\t{}", s.strength, hits.join(", "), s.members.iter().map(member).collect::<Vec<_>>().join(" + "), s.source)
        };
        Ok(squads.iter().map(line).collect())
    }

    /// Una riga per dominio utile, dal migliore: per chi, e con quale squadra o perché nessuna. Quello da fare è segnato.
    pub fn farm(&self) -> Result<Vec<String>, String> {
        let profile = self.profile()?;
        let mut catalog = self.chosen()?;
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun inventario salvato")?;
        // Con la modalità in uso di ognuno, come nella finestra.
        let proposals = self.settled(&profile, &mut catalog, &inventory)?.0;
        let names = |ids: &[String]| ids.iter().map(|id| inventory.roles.iter().find(|r| r.id == *id).map_or(id.as_str(), |r| &r.name)).collect::<Vec<_>>().join(", ");
        let plans = ludus_gear::farm::plans_for(&profile, &catalog, &inventory, &proposals);
        let first = ludus_gear::queue::next(&plans, &self.wanted_pieces()?.1.tips);
        let line = |(n, p): (usize, ludus_gear::farm::Plan)| {
            let squad = p.squad.as_ref().map_or_else(|why| format!("nessuna squadra: {why}"), |s| names(s));
            format!("{:.2}\t{}\t{} energia\t{squad}\tper {}{}", p.value, p.name, p.energy, names(&p.roles[..p.roles.len().min(5)]), if first == Some(n) { "\t← da fare" } else { "" })
        };
        Ok(plans.into_iter().enumerate().map(line).collect())
    }

    /// Unisce `shelf.json` a `inventory.json`. Rende (pezzi, armi) e gli indossati di cui non si sa il personaggio.
    pub fn join_shelf(&self) -> Result<(usize, usize, Vec<String>), String> {
        let path = self.data.join("inventory.json");
        let mut inventory = store::load(&path)?.unwrap_or_default();
        let sheets: Vec<Sheet> = json(&self.data.join("shelf.json"))?;
        let catalog: Catalog = json(&self.data.join("catalog.json"))?;
        let screens = self.shelf()?;
        let mut prints = BTreeMap::new();
        let wide = screens.pages.iter().filter_map(|p| p.wearers.as_ref()?.icon).next();
        let faces = wide.map(|wide| crate::Faces::load(&self.data, &catalog, wide));
        let mut unknown = join(&mut inventory, &sheets, |sheet| {
            // Dove il gioco scrive il nome basta quello; il protagonista porta il nome del giocatore, e resta fra gli ignoti.
            if let Some(Item::Gear { owner: Some(owner), .. }) = &sheet.item {
                return catalog.roles.iter().find(|r| ludus_gear::read::same(&r.name, owner)).map(|r| (r.id.clone(), r.name.clone()));
            }
            let page = screens.pages.iter().find(|p| p.id == sheet.page)?;
            let wearers = page.wearers.as_ref()?;
            let photo = image::open(self.data.join("shelf").join(&sheet.page).join(format!("{:04}.png", sheet.n))).ok()?.into_rgb8();
            if let (Some(faces), Some(face)) = (&faces, page.panel.portrait(&photo)) {
                prints.insert(format!("{}#{}", sheet.page, sheet.n), "(ritratto non riconosciuto)".to_owned());
                let role = faces.who(&face).and_then(|id| catalog.roles.iter().find(|r| r.id == id));
                return role.map(|r| (r.id.clone(), r.name.clone()));
            }
            let ([ox, oy], [x, y, w, h]) = (page.panel.origin(), wearers.zone);
            let print = crate::shelf::print_of(&crop(&photo, [x - ox, y - oy, w, h]));
            let role = wearers.who(&print).and_then(|n| catalog.roles.iter().find(|r| r.name == n));
            prints.insert(format!("{}#{}", sheet.page, sheet.n), print);
            role.map(|r| (r.id.clone(), r.name.clone()))
        });
        // Dove le armi non hanno il ritratto chi le impugna l'ha già detto il giro dei personaggi; altrove un ritratto ignoto si segnala.
        unknown.retain(|id| prints.contains_key(id) || inventory.weapons.iter().all(|w| &w.id != id));
        inventory.roles_complete &= unknown.is_empty();
        // Dove le schede non hanno liste, i posti pieni sono i pezzi indossati, se si sono letti tutti.
        if faces.is_some() && unknown.is_empty() && sheets.iter().all(|s| s.item.is_some()) {
            for role in &mut inventory.roles {
                role.filled = Some(inventory.gear.iter().filter(|g| g.equipped_by.as_deref() == Some(role.id.as_str())).count());
            }
        }
        store::save(&path, &inventory)?;
        // L'impronta è ciò che si scrive in `wearers.known` dopo aver guardato la foto.
        let unknown = unknown.into_iter().map(|id| format!("{id} {}", prints.get(&id).map_or("", String::as_str))).collect();
        Ok((inventory.gear.len(), inventory.weapons.len(), unknown))
    }
}

/// `Gear::equipped_by` di un pezzo che qualcuno indossa senza che si sappia chi: non è libero e non è di nessuno dei letti.
pub const SOMEONE: &str = "?";

/// Lo stesso pezzo, o una sua copia: tutto ciò che lo descrive, rarità compresa, e non le etichette.
pub(crate) fn alike(a: &Gear, b: &Gear) -> bool {
    (&a.name, &a.slot, &a.set, a.rarity, a.level, &a.main, &a.subs) == (&b.name, &b.slot, &b.set, b.rarity, b.level, &b.main, &b.subs)
}

/// L'inventario letto dalle foto sostituisce quello delle foto di prima. Un pezzo indossato è quello che il giro dei personaggi
/// ha già letto addosso a qualcuno: tiene il suo posto e il suo nome. Gli altri li riconosce `who` (id e nome), e chi non era fra i
/// personaggi ci entra senza livelli, cioè non letti. Rende gli indossati che non tornano con nessuno, le armi per ultime.
pub fn join(inventory: &mut Inventory, sheets: &[Sheet], mut who: impl FnMut(&Sheet) -> Option<(String, String)>) -> Vec<String> {
    let pages: std::collections::BTreeSet<&str> = sheets.iter().map(|s| s.page.as_str()).collect();
    let shelved = |id: &str| id.split_once('#').is_some_and(|(page, _)| pages.contains(page));
    inventory.gear.retain(|g| !shelved(&g.id));
    inventory.weapons.retain(|w| !shelved(&w.id));
    // I liberi letti prima dalle liste del gioco sono gli stessi delle foto. Se una foto non si è letta, quello di prima può essere
    // l'unica traccia di quel pezzo: si toglie solo ciò che si è riletto.
    let shot: Vec<&Gear> = sheets.iter().filter_map(|s| if let Some(Item::Gear { gear, .. }) = &s.item { Some(gear) } else { None }).collect();
    let whole = !shot.is_empty() && sheets.iter().all(|s| s.item.is_some());
    inventory.gear.retain(|g| g.equipped_by.is_some() || !(whole || shot.iter().any(|s| alike(g, s))));
    let mut worn: Vec<&mut Gear> = inventory.gear.iter_mut().filter(|g| g.equipped_by.is_some()).collect();
    let mut armed: Vec<(String, String, String, Option<u32>)> = Vec::new();
    let (mut free, mut weapons, mut unknown, mut unarmed, mut new) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::<Role>::new());
    // La stessa foto di prima non è un altro pezzo: per le armi, che hanno copie, sì.
    let copy = |n: usize, gear: &Gear| sheets[n].same && n > 0 && matches!(&sheets[n - 1].item, Some(Item::Gear { gear: before, .. }) if alike(before, gear));
    for (n, sheet) in sheets.iter().enumerate() {
        match &sheet.item {
            Some(Item::Gear { gear, worn: is_worn, .. }) if !copy(n, gear) => {
                let same = |g: &&mut Gear| (&g.name, &g.slot, g.level, &g.main, &g.subs) == (&gear.name, &gear.slot, gear.level, &gear.main, &gear.subs);
                if *is_worn == Some(false) {
                    free.push(gear.clone());
                } else if let Some(at) = worn.iter().position(same) {
                    let known = worn.remove(at);
                    (known.locked, known.discarded) = (known.locked.or(gear.locked), known.discarded.or(gear.discarded));
                } else if let Some((id, name)) = who(sheet) {
                    free.push(Gear { equipped_by: Some(id.clone()), ..gear.clone() });
                    if inventory.roles.iter().chain(&new).all(|r| r.id != id) {
                        new.push(Role { id, name, tracks: Default::default(), weapon: None, filled: None });
                    }
                } else {
                    unknown.push(gear.id.clone());
                    free.push(Gear { equipped_by: Some(SOMEONE.into()), ..gear.clone() });
                }
            }
            Some(Item::Weapon(weapon)) => {
                // Chi la impugna lo dice l'inventario solo dove c'è il ritratto; altrove lo ha già letto il giro dei personaggi.
                match (weapon.worn == Some(true)).then(|| who(sheet)) {
                    Some(Some((id, name))) => armed.push((id, name, weapon.weapon.clone(), weapon.level)),
                    Some(None) => unarmed.push(weapon.id.clone()),
                    None => {}
                }
                weapons.push(weapon.clone());
            }
            _ => {}
        }
    }
    // Chi indossa quei pezzi non è fra i personaggi letti: finché non si trova, l'elenco non è completo.
    inventory.roles_complete &= unknown.is_empty();
    inventory.roles.extend(new);
    for (id, name, weapon, level) in armed {
        if inventory.roles.iter().all(|r| r.id != id) {
            inventory.roles.push(Role { id: id.clone(), name, tracks: Default::default(), weapon: None, filled: None });
        }
        for role in inventory.roles.iter_mut().filter(|r| r.id == id) {
            role.weapon = Some(weapon.clone());
            role.tracks.extend(level.map(|l| ("weapon".to_owned(), l)));
        }
    }
    inventory.gear.extend(free);
    inventory.weapons.extend(weapons);
    unknown.extend(unarmed);
    unknown
}

fn file(dir: &Path, photo: &Photo) -> std::path::PathBuf {
    dir.join(format!("{:03}-{}.png", photo.role, photo.view))
}

/// Il fotogramma con le sole zone che contano: il resto è nero e non pesa.
fn only(frame: &RgbImage, zones: &[Zone]) -> RgbImage {
    let mut out = RgbImage::new(frame.width(), frame.height());
    for zone in zones {
        image::imageops::replace(&mut out, &crop(frame, *zone), i64::from(zone[0]), i64::from(zone[1]));
    }
    out
}

/// `work` su ogni elemento, con `workers` OCR; gli esiti nell'ordine degli elementi.
pub(crate) fn parallel<T: Sync, R: Send>(jobs: &[T], workers: usize, work: impl Fn(&mut ProcessOcr, &T) -> Result<R, String> + Sync) -> Result<Vec<R>, String> {
    let next = AtomicUsize::new(0);
    let run = || -> Result<Vec<(usize, R)>, String> {
        let (mut ocr, mut out) = (ocr(), Vec::new());
        while let Some((n, job)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|n| Some((n, jobs.get(n)?))) {
            out.push((n, work(&mut ocr, job)?));
        }
        Ok(out)
    };
    let mut all: Vec<(usize, R)> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..workers.max(1)).map(|_| s.spawn(run)).collect();
        threads.into_iter().map(|t| t.join().unwrap_or_else(|_| Err("un lettore si è fermato".into()))).collect::<Result<Vec<_>, String>>()
    })?
    .into_iter()
    .flatten()
    .collect();
    all.sort_by_key(|a| a.0);
    Ok(all.into_iter().map(|a| a.1).collect())
}

pub(crate) fn lines(ocr: &mut ProcessOcr, image: &image::GrayImage) -> Result<Vec<Line>, String> {
    Ok(ocr.boxes(image).map_err(|e| format!("OCR: {e}"))?.into_iter().map(|(text, rect)| Line { text, rect }).collect())
}

/// La foto di un pannello, dalla lettura più veloce alla più lenta finché resta un dubbio.
pub(crate) fn panel(ocr: &mut ProcessOcr, kind: Kind, panel: &Panel, (profile, catalog): (&GameProfile, &Catalog), id: String, shot: &RgbImage) -> Result<(Option<Item>, Vec<String>), String> {
    let origin = panel.origin();
    let fitted = panel.fitted(origin, shot);
    // La foto comincia dove comincia il pannello intero, anche se le secondarie si leggono in una zona più stretta.
    let panel = &fitted;
    let zones = panel.zones();
    if let Some(at) = panel.skippable() {
        let mut few = zones.clone();
        few.remove(at);
        let strip = Strip::new(&few, origin, shot);
        let mut found = strip.split(&lines(ocr, &strip.image)?);
        found.insert(at, Vec::new());
        let read = sheet(kind, panel, profile, catalog, id.clone(), shot, &found);
        if untouched(&read) {
            return Ok(read);
        }
    }
    let mut separate: Vec<Vec<Line>> = Vec::new();
    let mut best: Option<(Option<Item>, Vec<String>)> = None;
    for way in 0..3 {
        let found = match way {
            0 => {
                let strip = Strip::new(&zones, origin, shot);
                strip.split(&lines(ocr, &strip.image)?)
            }
            1 => {
                separate = apart(&zones, origin, shot).iter().map(|i| lines(ocr, i)).collect::<Result<Vec<_>, _>>()?;
                separate.clone()
            }
            _ => {
                let Some(zone) = panel.stats() else { break };
                let together = panel.split(&lines(ocr, &apart(&[zone], origin, shot)[0])?, zone);
                separate.iter().zip(together).map(|(alone, near)| if near.is_empty() { alone.clone() } else { near }).collect()
            }
        };
        let now = sheet(kind, panel, profile, catalog, id.clone(), shot, &found);
        if best.as_ref().is_none_or(|b| now.1.len() < b.1.len()) {
            best = Some(now);
        }
        if best.as_ref().is_some_and(|b| b.1.is_empty()) {
            break;
        }
    }
    Ok(best.unwrap_or_default())
}

/// Letto senza guardare le secondarie: basta se il gioco lo tiene in una pila, dove stanno solo i mai potenziati, e il numero di
/// secondarie atteso è zero (altrimenti ci sarebbe un dubbio). Un «+10» letto «+0» non ha pila, e si legge per intero.
fn untouched((item, doubts): &(Option<Item>, Vec<String>)) -> bool {
    doubts.is_empty() && matches!(item, Some(Item::Gear { gear, .. }) if gear.pile.is_some())
}

impl Shots<'_> {
    /// Le righe di ogni zona, una zona per volta.
    fn zones(&self, ocr: &mut ProcessOcr, image: &RgbImage, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
        apart(zones, [0, 0], image).iter().map(|i| lines(ocr, i)).collect()
    }

    /// `Err` interno = il nome a schermo, quando il catalogo non lo conosce.
    #[allow(clippy::type_complexity)]
    fn role(&self, ocr: &mut ProcessOcr, dir: &Path, photos: &[Photo]) -> Result<Result<RoleReport, String>, String> {
        let r = &self.screens.read;
        let open = |photo: &Photo| {
            let path = file(dir, photo);
            image::open(&path).map(image::DynamicImage::into_rgb8).map_err(|e| format!("{}: {e}", path.display()))
        };
        let Some(first) = photos.iter().find(|p| p.view == r.name.tab) else { return Ok(Err(format!("foto senza «{}»", r.name.tab))) };
        let found = self.zones(ocr, &open(first)?, &[r.name.zone, self.screens.who])?;
        let who = crate::tour::text(&found[1]);
        let Some((id, name)) = named(self.catalog, &found[0], &who, &self.player, &self.screens.protagonist) else {
            return Ok(Err(format!("{} ({who})", crate::tour::text(&found[0]))));
        };
        let mut role = Role { id, name, tracks: Default::default(), weapon: None, filled: None };
        let (mut doubts, mut slots) = (Vec::new(), Vec::new());
        let places = self.screens.gear.as_ref().map_or(0, |g| g.marks.len());
        for photo in photos {
            if photo.view == BARE {
                slots = vec![Slot::Empty; places];
            } else if let Some(n) = (0..places).find(|n| slot_view(*n) == photo.view) {
                slots.push(self.slot(ocr, &open(photo)?, &role.id, n, &mut doubts)?);
            } else {
                self.levels(ocr, &open(photo)?, &photo.view, &mut role, &mut doubts)?;
            }
        }
        if slots.len() != places {
            doubts.push(format!("{} posti fotografati su {places}", slots.len()));
            slots.resize(places, Slot::Unread);
        }
        // Senza liste i pezzi indossati li conta l'inventario.
        role.filled = (places > 0).then(|| slots.iter().filter(|s| **s != Slot::Empty).count());
        Ok(Ok(RoleReport { role, slots, doubts, total: None }))
    }

    fn slot(&self, ocr: &mut ProcessOcr, image: &RgbImage, role: &str, n: usize, doubts: &mut Vec<String>) -> Result<Slot, String> {
        let panel = &self.screens.gear.as_ref().ok_or("nessuna lista dei pezzi in album.json")?.panel;
        let shot = crop(image, panel.bounds());
        let (item, found) = self::panel(ocr, Kind::Gear, panel, (self.profile, self.catalog), format!("{role}/{}", n + 1), &shot)?;
        let place = self.profile.slots.get(n).map_or("?", |s| s.id.as_str());
        Ok(match item {
            // Il pannello mostra un pezzo da mettere, non uno indossato.
            Some(Item::Gear { worn: Some(false), .. }) => Slot::Empty,
            Some(Item::Gear { gear, worn: Some(true), .. }) if gear.slot == place => {
                doubts.extend(found.into_iter().map(|d| format!("{place}: {d}")));
                Slot::Worn(Gear { equipped_by: Some(role.to_owned()), ..gear })
            }
            other => {
                doubts.extend(found.into_iter().map(|d| format!("{place}: {d}")));
                doubts.push(format!("{place}: non letto{}", if other.is_some() { ", o di un altro posto" } else { "" }));
                Slot::Unread
            }
        })
    }

    fn tree(&self, ocr: &mut ProcessOcr, image: &RgbImage, tab: &str, role: &mut Role, doubts: &mut Vec<String>) -> Result<(), String> {
        let max = self.catalog.roles.iter().find(|r| r.id == role.id).map(ludus_gear::catalog::CatalogRole::max).unwrap_or_default();
        let fits = |t: &&Tree| t.tab == tab && t.columns.iter().flat_map(|c| &c.tracks).all(|k| max.contains_key(k));
        let Some(tree) = self.screens.read.trees.iter().find(fits) else { return Ok(()) };
        let all = lines(ocr, &apart(&[tree.zone], [0, 0], image)[0])?;
        for column in &tree.columns {
            let mut found = levels(&all, tree.zone[0], tree, column, &max);
            if found.is_err() {
                // Da sola la colonna è più piccola, e l'OCR la vede più grande.
                let zone = [column.x[0].max(tree.zone[0]), tree.zone[1], column.x[1].min(tree.zone[0] + tree.zone[2]) - column.x[0].max(tree.zone[0]), tree.zone[3]];
                let alone = lines(ocr, &apart(&[zone], [0, 0], image)[0])?;
                found = levels(&alone, zone[0], tree, column, &max).or(found);
            }
            match found {
                Ok(found) => role.tracks.extend(found),
                Err(why) => doubts.push(format!("{tab}: {why}")),
            }
        }
        Ok(())
    }

    /// I livelli e l'arma scritti in una scheda.
    fn levels(&self, ocr: &mut ProcessOcr, image: &RgbImage, tab: &str, role: &mut Role, doubts: &mut Vec<String>) -> Result<(), String> {
        let r = &self.screens.read;
        let tracks: Vec<(&str, &At)> = r.tracks.iter().filter(|t| t.1.tab == tab).map(|t| (t.0.as_str(), t.1)).collect();
        let armed = r.weapon.as_ref().filter(|w| w.tab == tab);
        let mut zones: Vec<Zone> = tracks.iter().map(|t| t.1.zone).collect();
        zones.extend(armed.map(|w| w.zone));
        let armed = armed.is_some();
        self.tree(ocr, image, tab, role, doubts)?;
        for lamps in r.lamps.iter().filter(|l| l.tab == tab) {
            match lamps.count(image) {
                Ok(n) => drop(role.tracks.insert(lamps.track.clone(), n)),
                Err(why) => doubts.push(format!("{tab}: {why}")),
            }
        }
        if zones.is_empty() {
            return Ok(());
        }
        let mut found = self.zones(ocr, image, &zones)?;
        let written = if armed { found.pop().unwrap_or_default() } else { Vec::new() };
        if armed && read::contains(&crate::tour::text(&written), &r.no_weapon) {
            return Ok(());
        }
        for ((track, _), lines) in tracks.iter().zip(&found) {
            let read = read::role(self.catalog, &named_line(&role.name), &[(track, lines)]);
            doubts.extend(read.doubts.iter().map(|d| format!("{tab}: {track}: {d:?}, si legge «{}»", crate::tour::text(lines))));
            role.tracks.extend(read.tracks);
        }
        if armed {
            let armory = Catalog { roles: self.catalog.weapons.clone(), ..Default::default() };
            let read = read::role(&armory, &written, &[]);
            doubts.extend(read.doubts.iter().map(|d| format!("{tab}: arma: {d:?}")));
            role.weapon = read.id;
        }
        Ok(())
    }
}

fn named_line(name: &str) -> Vec<Line> {
    vec![Line { text: name.to_owned(), rect: [0.0, 0.0, 100.0, 20.0] }]
}

/// I livelli di una colonna. Con una riga di più o di meno non si sa quale sia quale.
fn levels(lines: &[Line], left: u32, tree: &Tree, column: &Column, max: &BTreeMap<String, u32>) -> Result<Vec<(String, u32)>, String> {
    let middle = |l: &&Line| (f64::from(column.x[0])..f64::from(column.x[1])).contains(&(f64::from(left) + l.rect[0] + l.rect[2] / 2.0));
    let tops: Vec<u32> = column.tracks.iter().filter_map(|t| max.get(t).copied()).collect();
    let mut rows: Vec<(f64, u32, u32)> = lines.iter().filter(middle).filter_map(|l| fraction(&l.text, &tops, tree).map(|(n, of)| (l.rect[1], n, of))).collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    if rows.len() != column.tracks.len() {
        let seen: Vec<&str> = lines.iter().filter(middle).map(|l| l.text.as_str()).collect();
        return Err(format!("{}: {} livelli invece di {}, si legge {seen:?}", column.tracks.join(" e "), rows.len(), column.tracks.len()));
    }
    let real = |(track, (_, n, of)): (&String, &(f64, u32, u32))| {
        let extra = of.checked_sub(*max.get(track)?).filter(|e| *e <= tree.extra)?;
        n.checked_sub(extra).filter(|n| *n > 0).map(|n| (track.clone(), n))
    };
    column.tracks.iter().zip(&rows).map(real).collect::<Option<_>>().ok_or_else(|| format!("{}: massimi diversi da quelli del catalogo", column.tracks.join(" e ")))
}

/// «8/12» con un massimo possibile per la colonna. L'OCR legge a volte la barra come 1 («616») o aggiunge un punto («8/10.»).
fn fraction(text: &str, tops: &[u32], tree: &Tree) -> Option<(u32, u32)> {
    let text = text.trim_matches(|c: char| !c.is_ascii_digit());
    let possible = |of: &u32| tops.iter().any(|t| (*t..=t + tree.extra).contains(of));
    let split = |at: usize| Some((text.get(..at)?.parse().ok()?, text.get(at + 1..)?.parse().ok()?)).filter(|(n, of): &(u32, u32)| *n > 0 && n <= of && possible(of));
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    if tree.padded {
        return (digits.len() == 4).then(|| Some((digits[..2].parse().ok()?, digits[2..].parse().ok()?)))?.filter(|(n, of)| *n > 0 && n <= of && possible(of));
    }
    match text.find('/') {
        Some(at) => split(at),
        None => text.char_indices().filter(|c| matches!(c.1, '1' | 'l' | 'I' | '|')).find_map(|c| split(c.0)),
    }
}

/// Id e nome nel catalogo. `who` è «Forma / Nome»: chi ha più forme nel catalogo si chiama «Nome: Forma», e il protagonista porta il
/// nome del giocatore.
fn named(catalog: &Catalog, name: &[Line], who: &str, player: &str, protagonist: &str) -> Option<(String, String)> {
    let form = who.split('/').next().unwrap_or_default().trim();
    let known = |text: &str| {
        let found = read::role(catalog, &named_line(text), &[]);
        found.doubts.iter().all(|d| !matches!(d, Doubt::Missing { field: Field::Name } | Doubt::Ambiguous { .. })).then_some(())?;
        found.id.zip(found.name)
    };
    let rows = read::rows(name);
    let written: Vec<String> = rows.iter().map(|r| read::joined(r)).collect();
    let shown = |n: &str| if !player.is_empty() && read::same(n, player) { protagonist.to_owned() } else { n.to_owned() };
    // Prima le righe unite: «Dan Heng •» da solo è già il nome di un altro.
    let whole = written.windows(2).map(|w| format!("{} {}", w[0], w[1]));
    let all: Vec<String> = whole.chain(written.iter().cloned()).collect();
    // Per intero prima di tutto: «Silver Wolf LV.999» non è «Silver Wolf» a un certo livello.
    let exact = all.iter().find_map(|n| catalog.roles.iter().find(|r| read::same(&r.name, n))).map(|r| (r.id.clone(), r.name.clone()));
    exact.or_else(|| all.iter().find_map(|n| known(&shown(n)))).or_else(|| all.iter().find_map(|n| known(&format!("{}: {form}", shown(n)))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ludus_gear::catalog::CatalogRole;
    use ludus_gear::Sub;

    fn line(text: &str, y: f64) -> Line {
        Line { text: text.into(), rect: [0.0, y, 100.0, 20.0] }
    }

    #[test]
    fn forms_and_the_player_name_lead_to_the_right_role() {
        let role = |id: &str, name: &str| CatalogRole { id: id.into(), name: name.into(), ..Default::default() };
        let roles = vec![role("1", "Kafka"), role("2", "March 7th: Preservation"), role("3", "March 7th: The Hunt"), role("4", "Hero: Harmony"), role("5", "Dan Heng"), role("6", "Dan Heng • Permansor Terrae"), role("7", "Silver Wolf"), role("8", "Silver Wolf LV.999")];
        let catalog = Catalog { roles, ..Default::default() };
        let id = |name: &[Line], who: &str| named(&catalog, name, who, "Ann", "Hero").map(|r| r.0);
        assert_eq!(id(&[line("Kafka", 0.0), line("Nihility", 25.0)], "Nihility / Kafka").as_deref(), Some("1"));
        assert_eq!(id(&[line("March 7th", 0.0), line("The Hunt", 25.0)], "The Hunt / March 7th").as_deref(), Some("3"));
        assert_eq!(id(&[line("Ann", 0.0), line("Harmony", 25.0)], "Harmony / Ann").as_deref(), Some("4"));
        assert_eq!(id(&[line("Dan Heng •", 0.0), line("Permansor Terrae", 25.0)], "Preservation / Dan Heng").as_deref(), Some("6"));
        assert_eq!(id(&[line("Silver Wolf LV.999", 0.0), line("Elation", 25.0)], "Elation / Silver Wolf LV.9").as_deref(), Some("8"));
        assert_eq!(id(&[line("Silver Wolf", 0.0), line("Nihility", 25.0)], "Nihility / Silver Wolf").as_deref(), Some("7"));
        assert_eq!(id(&[line("Nobody", 0.0)], "Harmony / Nobody"), None);
    }

    #[test]
    fn a_tree_gives_the_paid_level_and_never_guesses_a_row() {
        let at = |text: &str, x: f64, y: f64| Line { text: text.into(), rect: [x - 20.0, y, 40.0, 16.0] };
        let max: BTreeMap<String, u32> = [("basic", 6), ("talent", 10), ("ultimate", 10)].map(|(k, v)| (k.to_owned(), v)).into();
        let column = |x: [u32; 2], tracks: &[&str]| Column { x, tracks: tracks.iter().map(|t| (*t).to_owned()).collect() };
        let (left, middle) = (column([600, 720], &["basic"]), column([720, 810], &["talent", "ultimate"]));
        let tree = |padded| Tree { tab: "t".into(), zone: [600, 0, 300, 400], columns: vec![], extra: if padded { 4 } else { 2 }, padded };
        let read = |lines: &[Line], c: &Column| levels(lines, 600, &tree(false), c, &max).map(|l| l.into_iter().map(|l| l.1).collect::<Vec<_>>());
        // La riga 1/1 sotto non è un livello, un'icona letta come testo nemmeno; 8/12 è un 6 con due livelli regalati.
        let rows = [at("8/12", 167.0, 90.0), at("ag", 167.0, 30.0), at("7/10.", 167.0, 180.0), at("1/1", 167.0, 300.0), at("616", 74.0, 150.0)];
        assert_eq!(read(&rows, &middle), Ok(vec![6, 7]));
        assert_eq!(read(&rows, &left), Ok(vec![6]));
        assert_eq!(read(&[at("217", 74.0, 150.0)], &left), Ok(vec![1]));
        assert!(read(&rows[..2], &middle).is_err(), "manca una riga");
        assert!(read(&[at("2/7", 74.0, 90.0), at("8/12", 74.0, 150.0)], &column([600, 720], &["talent", "basic"])).is_err(), "ordine diverso da quello del catalogo");
        assert!(read(&[at("1/7", 74.0, 90.0)], &left).is_err(), "sotto il livello regalato");
        // Zenless: due cifre sempre, e la barra che si perde; 14/16 è un 10 con quattro livelli regalati.
        let max = [("basic".to_owned(), 12)].into();
        let padded = |text: &str| levels(&[at(text, 74.0, 90.0)], 600, &tree(true), &left, &max).ok().map(|l| l[0].1);
        assert_eq!(["01/12", "1112", "14 16", "112", "13/12"].map(padded), [Some(1), Some(11), Some(10), None, None]);
    }

    fn gear(id: &str, spd: f64, by: Option<&str>) -> Gear {
        let subs = vec![Sub { stat: "spd".into(), value: spd }];
        Gear { id: id.into(), name: "Boots".into(), set: "S".into(), slot: "feet".into(), rarity: 5, level: 15, main: "atk".into(), subs, locked: None, discarded: None, equipped_by: by.map(Into::into), pile: None }
    }

    /// Dal vivo il 2026-12-30: due Echo uguali tranne il simbolo del set, e il secondo passava per la foto del primo.
    #[test]
    fn a_photo_taken_for_the_one_before_is_dropped_only_if_it_reads_the_same() {
        let sheet = |n: usize, set: &str, same| {
            let gear = Gear { set: set.into(), ..gear(&format!("echoes#{n}"), 5.0, None) };
            Sheet { page: "echoes".into(), n, item: Some(Item::Gear { gear, worn: Some(false), owner: None }), doubts: vec![], same }
        };
        let mut inventory = Inventory::default();
        join(&mut inventory, &[sheet(0, "A", false), sheet(1, "B", true), sheet(2, "B", true)], |_| None);
        assert_eq!(inventory.gear.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["echoes#0", "echoes#1"]);
    }

    #[test]
    fn a_free_piece_from_the_lists_is_not_kept_beside_its_photo() {
        let listed = || vec![gear("cost1|a", 5.0, None), gear("cost1|b", 6.0, None), gear("1/1", 7.0, Some("1"))];
        let sheet = |n: usize, item| Sheet { page: "echoes".into(), n, item, doubts: vec![], same: false };
        let read = |n: usize, spd| sheet(n, Some(Item::Gear { gear: gear(&format!("echoes#{n}"), spd, None), worn: Some(false), owner: None }));
        let ids = |sheets: &[Sheet]| {
            let mut inventory = Inventory { gear: listed(), ..Default::default() };
            join(&mut inventory, sheets, |_| None);
            inventory.gear.into_iter().map(|g| g.id).collect::<Vec<_>>()
        };
        assert_eq!(ids(&[read(0, 5.0)]), ["1/1", "echoes#0"]);
        assert_eq!(ids(&[read(0, 5.0), sheet(1, None)]), ["cost1|b", "1/1", "echoes#0"], "una foto non letta può essere quel pezzo");
    }

    /// Zenless (31/12): il ritratto di Miyabi su un W-Engine non era riconosciuto, e nessuno lo diceva.
    #[test]
    fn a_weapon_worn_by_nobody_known_is_told() {
        let weapon = |n: usize, worn| {
            let weapon = ludus_gear::Weapon { id: format!("weapons#{n}"), weapon: "w".into(), name: "W".into(), rarity: Some(4), level: Some(60), rank: Some(1), locked: None, worn };
            Sheet { page: "weapons".into(), n, item: Some(Item::Weapon(weapon)), doubts: vec![], same: false }
        };
        let sheets = [weapon(0, Some(true)), weapon(1, Some(false)), weapon(2, Some(true))];
        let who = |s: &Sheet| (s.n == 2).then(|| ("8".to_owned(), "Ann".to_owned()));
        let mut inventory = Inventory::default();
        assert_eq!(join(&mut inventory, &sheets, who), ["weapons#0"]);
        assert_eq!(inventory.roles.iter().map(|r| (r.id.as_str(), r.weapon.as_deref())).collect::<Vec<_>>(), [("8", Some("w"))]);
    }

    #[test]
    fn a_worn_piece_is_never_saved_as_free_nor_twice() {
        let mut inventory = Inventory { gear: vec![gear("1/4", 5.0, Some("1")), gear("relics#9", 9.0, None)], roles_complete: true, ..Default::default() };
        let sheet = |n: usize, spd: f64, worn, same| Sheet { page: "relics".into(), n, item: Some(Item::Gear { gear: gear(&format!("relics#{n}"), spd, None), worn, owner: None }), doubts: vec![], same };
        let sheets = [sheet(0, 5.0, Some(true), false), sheet(1, 6.0, Some(true), false), sheet(2, 7.0, Some(false), false), sheet(3, 7.0, Some(false), true), sheet(4, 8.0, None, false)];
        let ids = |i: &Inventory| i.gear.iter().map(|g| (g.id.clone(), g.equipped_by.clone())).collect::<Vec<_>>();
        let someone = Some(SOMEONE.to_owned());
        let wanted = vec![("1/4".into(), Some("1".to_owned())), ("relics#1".into(), someone.clone()), ("relics#2".into(), None), ("relics#4".into(), someone)];
        assert_eq!(join(&mut inventory, &sheets, |_| None), ["relics#1", "relics#4"]);
        assert_eq!(ids(&inventory), wanted);
        assert!(!inventory.roles_complete, "qualcuno indossa pezzi che il giro non ha visto");
        join(&mut inventory, &sheets, |_| None);
        assert_eq!(ids(&inventory), wanted, "unire due volte non cambia nulla");
        // Riconosciuto dal ritratto: il pezzo è suo, e lui c'è, coi livelli non letti.
        inventory.roles_complete = true;
        for _ in 0..2 {
            assert!(join(&mut inventory, &sheets, |_| Some(("8".into(), "Ann: Harmony".into()))).is_empty());
        }
        assert_eq!(ids(&inventory)[1], ("relics#1".into(), Some("8".to_owned())));
        assert_eq!(inventory.roles.iter().map(|r| (r.id.as_str(), r.tracks.len(), r.filled)).collect::<Vec<_>>(), [("8", 0, None)]);
        assert!(inventory.roles_complete);
    }
}
