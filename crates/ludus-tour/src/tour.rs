//! Il giro: una scheda per volta, e niente si crede finché due letture di fila non dicono la stessa cosa.

use std::time::{Duration, Instant};

use image::RgbImage;
use ludus_gear::goal::Stats;
use ludus_gear::read::{self, Doubt, Field, GearLines, GearRead, Line};
use ludus_gear::{Catalog, Gear, GameProfile, Inventory, Role};
use serde::{Deserialize, Serialize};

use crate::screens::{around_plus, From, Lamp, Press, RarityColor, Screens, Sign, Zone};

/// Fra una lettura e l'altra mentre la schermata cambia.
pub(crate) const BEAT: Duration = Duration::from_millis(120);
/// Letture prima di arrendersi: a ~120 ms più l'OCR l'una coprono le animazioni più lente viste.
pub(crate) const TRIES: usize = 12;
/// Pressioni dello stesso tasto prima di arrendersi: sotto carico lo stream ne perde.
pub(crate) const PRESSES: usize = 3;

/// Riletture uguali dopo le quali si tiene anche una lettura con dei dubbi.
const STEADY: usize = 3;

/// Ciò che il giro chiede alla console: vera ([`crate::Live`]) o registrata (nei test).
pub trait Console {
    fn press(&mut self, button: &str, expect: &str) -> Result<(), String>;
    /// Le righe di ogni zona, tutte dallo stesso fotogramma.
    fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String>;
    fn pixels(&mut self, zone: Zone) -> Result<RgbImage, String>;
    /// Come [`Console::pixels`], ma dal fotogramma dell'ultima [`Console::look`]: testo e icone dello stesso istante, senza chiederne un altro.
    fn seen(&mut self, zone: Zone) -> Result<RgbImage, String> {
        self.pixels(zone)
    }
    /// Le righe di una zona dell'ultima lettura dove contano solo nomi, non cifre: lo sfondo che si muove non la fa rileggere.
    fn names(&mut self, zone: Zone) -> Result<Vec<Line>, String> {
        Ok(self.look(&[zone])?.remove(0))
    }
    fn wait(&mut self, time: Duration);
    /// L'orologio con cui il giro misura le attese. Finto nei test: con quello vero una macchina carica fa scadere le attese.
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn since(&self, start: Instant) -> Duration {
        self.now().saturating_duration_since(start)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoleReport {
    pub role: Role,
    /// Uno per slot, nell'ordine del gioco.
    pub slots: Vec<Slot>,
    /// Ogni perplessità, da leggere: niente è stato indovinato.
    pub doubts: Vec<String>,
    /// Le statistiche totali. `None` = non lette.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<Stats>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Empty,
    Worn(Gear),
    /// C'è qualcosa che non si è letto per intero.
    Unread,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Panel {
    Empty,
    Piece { read: GearRead, owner: String, locked: Option<bool>, discarded: Option<bool> },
}

pub struct Tour<'a, C> {
    pub screens: &'a Screens,
    pub profile: &'a GameProfile,
    pub catalog: &'a Catalog,
    pub console: C,
    /// Il nome del giocatore, letto entrando.
    pub player: Option<String>,
}

impl<C: Console> Tour<'_, C> {
    /// Dal gioco alla prima scheda, tutti i personaggi (o solo quelli in `wanted`, per nome), e ritorno. Rende i nomi
    /// a schermo che il catalogo non ha: il protagonista porta quello scelto dal giocatore, e i nuovi mancano.
    /// `emit` riceve ogni personaggio appena letto: un'interruzione non perde i precedenti.
    pub fn run(&mut self, wanted: &[String], emit: &mut dyn FnMut(RoleReport)) -> Result<Vec<String>, String> {
        self.visit(wanted, &mut |tour, id, name| {
            emit(tour.role(id, name)?);
            Ok(())
        })
    }

    /// Tutti i personaggi come [`Tour::run`], ma quelli in `done` (per id) si passano senza rileggerli.
    pub fn resume(&mut self, done: &[String], emit: &mut dyn FnMut(RoleReport)) -> Result<Vec<String>, String> {
        self.visit(&[], &mut |tour, id, name| {
            if !done.contains(&id) {
                emit(tour.role(id, name)?);
            }
            Ok(())
        })
    }

    /// Porta alla prima scheda di ogni personaggio voluto; `each` deve tornarci.
    pub(crate) fn visit(&mut self, wanted: &[String], each: &mut dyn FnMut(&mut Self, String, String) -> Result<(), String>) -> Result<Vec<String>, String> {
        let screens = self.screens;
        self.enter()?;
        let (mut seen, mut skipped, mut found) = (Vec::<String>::new(), Vec::new(), Vec::<String>::new());
        // L'elenco parte da chi è in campo e, in fondo, ricomincia o si ferma: in entrambi i casi torna un nome già visto.
        loop {
            let mut now = self.who(seen.last())?;
            if now.is_none() {
                // In fondo all'elenco o tasto perso: lo dice una seconda pressione.
                self.console.press(&screens.next_role, "il personaggio seguente")?;
                now = self.who(seen.last())?;
            }
            let Some((written, role)) = now else { break };
            if seen.contains(&written) {
                break;
            }
            seen.push(written.clone());
            match role {
                None => skipped.push(written),
                Some((id, name)) if wanted.is_empty() || wanted.iter().any(|w| read::same(w, &name)) => {
                    found.push(name.clone());
                    each(self, id, name)?;
                    if found.len() == wanted.len() {
                        break;
                    }
                }
                Some(_) => {}
            }
            self.console.press(&screens.next_role, "il personaggio seguente")?;
        }
        self.follow(&screens.leave)?;
        let missing: Vec<&String> = wanted.iter().filter(|w| !found.iter().any(|f| read::same(f, w))).collect();
        if missing.is_empty() { Ok(skipped) } else { Err(format!("personaggi non trovati: {missing:?}")) }
    }

    /// Dal gioco alla prima scheda del primo personaggio.
    pub(crate) fn enter(&mut self) -> Result<(), String> {
        let screens = self.screens;
        let (menu, rest) = screens.enter.split_at(1.min(screens.enter.len()));
        self.follow(menu)?;
        if let Some(p) = &screens.protagonist {
            self.player = Some(self.steady(p.player)?).filter(|n| !n.is_empty());
        }
        self.follow(rest)
    }

    pub(crate) fn follow(&mut self, path: &[Press]) -> Result<(), String> {
        for step in path {
            if let Some(sign) = &step.needs {
                self.stands_where(step, sign)?;
            }
            match (&step.until, step.cursor.is_some() || step.shows.is_some()) {
                (Some(title), _) => self.go(&step.button, &step.expect, title)?,
                (None, true) => self.point(step)?,
                (None, false) => self.console.press(&step.button, &step.expect)?,
            }
            // Il titolo compare prima che la schermata accetti tasti.
            self.console.wait(BEAT * 6);
        }
        Ok(())
    }

    /// Si legge ciò che `step` vuole prima di sé, o si è già arrivati.
    fn stands_where(&mut self, step: &Press, sign: &Sign) -> Result<(), String> {
        for _ in 0..TRIES {
            let seen = self.console.look(&[sign.zone, self.screens.title])?;
            if read::contains(&text(&seen[0]), &sign.text) || step.until.as_ref().is_some_and(|t| read::contains(&text(&seen[1]), t)) {
                return Ok(());
            }
            self.console.wait(BEAT);
        }
        Err(format!("«{}»: non leggo «{}», la schermata non è quella di partenza: non premo {}", step.expect, sign.text, step.button))
    }

    /// Preme e aspetta la schermata `title`. Un tasto arrivato durante un'animazione si perde: se il titolo è ancora
    /// quello di prima si ripreme, una volta sola.
    pub(crate) fn go(&mut self, button: &str, expect: &str, title: &str) -> Result<(), String> {
        let before = text(&self.console.look(&[self.screens.title])?.remove(0));
        // Già lì: premere lo stesso porterebbe altrove (un menu lasciato aperto si chiuderebbe).
        if read::contains(&before, title) {
            return Ok(());
        }
        self.console.press(button, expect)?;
        let arrived = self.arrive(title);
        if arrived.is_ok() || text(&self.console.look(&[self.screens.title])?.remove(0)) != before {
            return arrived;
        }
        self.console.press(button, expect)?;
        self.arrive(title)
    }

    /// Preme finché non si vede l'effetto atteso: chi aspetta e basta scambia un tasto perso per uno riuscito.
    pub(crate) fn point(&mut self, step: &Press) -> Result<(), String> {
        let Press { button, expect, .. } = step;
        // Già lì (un menu lasciato aperto ricorda la voce): premere porterebbe oltre.
        if self.reached(step)? {
            return Ok(());
        }
        for _ in 0..PRESSES {
            if let Some(from) = &step.from {
                self.stand(from).map_err(|e| format!("«{expect}»: {e}, non premo {button}"))?;
            }
            self.console.press(button, expect)?;
            for _ in 0..TRIES {
                self.console.wait(BEAT);
                if self.reached(step)? {
                    return Ok(());
                }
            }
        }
        Err(format!("«{expect}»: dopo {PRESSES} pressioni di {button} l'effetto non si vede, mi fermo"))
    }

    fn reached(&mut self, step: &Press) -> Result<bool, String> {
        if let Some(sign) = &step.shows {
            return Ok(text(&self.console.look(&[sign.zone])?.remove(0)).contains(&sign.text));
        }
        step.cursor.map_or(Ok(true), |zone| Ok(lit(&self.console.pixels(zone)?)))
    }

    /// Aspetta di vedere titolo e cursore di partenza; il cursore per ultimo, subito prima di premere.
    fn stand(&mut self, from: &From) -> Result<(), String> {
        let mut last = String::new();
        for _ in 0..TRIES {
            last = text(&self.console.look(&[self.screens.title])?.remove(0));
            if read::contains(&last, &from.title) && lit(&self.console.pixels(from.cursor)?) {
                return Ok(());
            }
            self.console.wait(BEAT);
        }
        Err(format!("non vedo il cursore su «{}» (titolo «{last}»)", from.title))
    }

    /// Aspetta che il titolo della schermata sia `title`.
    fn arrive(&mut self, title: &str) -> Result<(), String> {
        let mut last = String::new();
        for _ in 0..TRIES {
            self.console.wait(BEAT);
            last = text(&self.console.look(&[self.screens.title])?.remove(0));
            // L'icona accanto al titolo a volte diventa una cifra («6Echo», dal vivo il 30/12).
            if read::contains(&last, title) {
                return Ok(());
            }
        }
        Err(format!("attesa la schermata «{title}», si legge «{last}»: mi fermo qui"))
    }

    /// Il nome scritto a schermo e, se il catalogo lo conosce, id e nome. `None` = dopo `before` non cambia più.
    #[allow(clippy::type_complexity)]
    pub(crate) fn who(&mut self, before: Option<&String>) -> Result<Option<(String, Option<(String, String)>)>, String> {
        let mut last = String::new();
        for _ in 0..TRIES {
            self.console.wait(BEAT);
            let lines = self.console.look(&[self.screens.role_name.zone])?.remove(0);
            let written = text(&lines);
            if !written.is_empty() && written == last && Some(&written) != before {
                let role = read::role(self.catalog, &lines, &[]);
                let known = role.id.zip(role.name);
                return Ok(Some((written.clone(), if known.is_some() { known } else { self.protagonist(&written)? })));
            }
            last = written;
        }
        if before == Some(&last) { Ok(None) } else { Err(format!("il nome del personaggio non si legge («{last}»)")) }
    }

    /// Il catalogo non conosce il nome scelto dal giocatore: la forma scritta accanto dice quale personaggio è.
    #[allow(clippy::type_complexity)]
    fn protagonist(&mut self, written: &str) -> Result<Option<(String, String)>, String> {
        let Some(p) = self.screens.protagonist.as_ref().filter(|_| self.player.as_ref().is_some_and(|n| read::same(n, written))) else { return Ok(None) };
        let name = p.name.replace("{}", &self.steady(p.form)?);
        Ok(self.catalog.roles.iter().find(|r| read::same(&r.name, &name)).map(|r| (r.id.clone(), r.name.clone())))
    }

    /// Il testo di una zona, quando due letture di fila coincidono. Vuoto se non ce n'è.
    pub(crate) fn steady(&mut self, zone: Zone) -> Result<String, String> {
        let mut last = String::new();
        for _ in 0..TRIES {
            self.console.wait(BEAT);
            let now = text(&self.console.look(&[zone])?.remove(0));
            if !now.is_empty() && now == last {
                return Ok(now);
            }
            last = now;
        }
        Ok(String::new())
    }

    fn role(&mut self, id: String, name: String) -> Result<RoleReport, String> {
        let screens = self.screens;
        let mut role = Role { id, name, tracks: Default::default(), weapon: None, filled: None };
        let (mut slots, mut doubts, mut total) = (Vec::new(), Vec::new(), None);
        for (n, tab) in screens.tabs.iter().enumerate() {
            if n > 0 {
                self.go(&screens.next_tab, tab, tab)?;
            }
            self.levels(tab, &mut role, &mut doubts)?;
            if let Some(place) = screens.totals.as_ref().filter(|p| p.tab == *tab) {
                total = self.totals(place.zone)?;
            }
            if *tab == screens.gear.tab {
                self.follow(&screens.gear.open)?;
                slots = self.slots(&role, &mut doubts)?;
                self.follow(&screens.gear.close)?;
                self.arrive(tab)?;
                // Nel dettaglio, a slot tutti vuoti, il gioco conta il pezzo evidenziato in griglia (Zani, 29/12: «4»).
                if slots.iter().all(|s| *s == Slot::Empty) {
                    self.check_total(screens.gear.total.as_ref().map(|t| t.closed), &slots, &mut doubts)?;
                }
            }
        }
        for tab in screens.tabs.iter().rev().skip(1) {
            self.go(&screens.previous_tab, "la scheda precedente", tab)?;
        }
        role.filled = Some(slots.iter().filter(|s| **s != Slot::Empty).count());
        Ok(RoleReport { role, slots, doubts, total })
    }

    /// Le statistiche totali, quando due letture di fila coincidono.
    fn totals(&mut self, zone: Zone) -> Result<Option<Stats>, String> {
        let mut last = Stats::new();
        for _ in 0..TRIES {
            self.console.wait(BEAT);
            let now = read::totals(self.profile, &self.console.look(&[zone])?.remove(0));
            if !now.is_empty() && now == last {
                return Ok(Some(now));
            }
            last = now;
        }
        Ok(None)
    }

    /// I livelli scritti in una scheda e, se è la sua, l'arma.
    fn levels(&mut self, tab: &str, role: &mut Role, doubts: &mut Vec<String>) -> Result<(), String> {
        let screens = self.screens;
        let tracks: Vec<(&str, Zone)> = screens.tracks.iter().filter(|t| t.1.tab == tab).map(|t| (t.0.as_str(), t.1.zone)).collect();
        let weapon = screens.weapon_name.as_ref().filter(|w| w.tab == tab).map(|w| w.zone);
        let mut zones: Vec<Zone> = tracks.iter().map(|t| t.1).collect();
        zones.extend(weapon);
        if zones.is_empty() {
            return Ok(());
        }
        // Il livello dell'arma non può superare il massimo del suo catalogo: i nomi si cercano anche fra le armi.
        let armory = Catalog { roles: self.catalog.weapons.clone(), ..Default::default() };
        let mut last = None;
        for _ in 0..TRIES {
            self.console.wait(BEAT);
            let mut lines = self.console.look(&zones)?;
            let held = weapon.map(|_| read::role(&armory, &lines.pop().unwrap_or_default(), &[]));
            let labelled: Vec<(&str, &[Line])> = tracks.iter().zip(&lines).map(|(t, l)| (t.0, l.as_slice())).collect();
            let mut found = read::role(self.catalog, &[], &labelled);
            // Qui il nome non si legge: è già noto.
            found.doubts.retain(|d| !matches!(d, Doubt::Missing { field: Field::Name }));
            found.doubts.extend(held.iter().flat_map(|h| h.doubts.clone()));
            let now = Some((found, held.and_then(|h| h.id)));
            let sure = now.as_ref().is_some_and(|n| n.0.doubts.is_empty()) && now == last;
            last = now;
            if sure {
                break;
            }
        }
        let Some((found, held)) = last else { return Ok(()) };
        doubts.extend(found.doubts.iter().map(|d| format!("{tab}: {d:?}")));
        role.tracks.extend(found.tracks);
        if weapon.is_some() {
            role.weapon = held;
        }
        Ok(())
    }

    fn slots(&mut self, role: &Role, doubts: &mut Vec<String>) -> Result<Vec<Slot>, String> {
        let gear = &self.screens.gear;
        let (mut out, mut before) = (Vec::new(), None);
        let vacant = self.vacant()?;
        let last = (0..gear.slots.len()).rfind(|n| !vacant.contains(n));
        for (n, cursor) in gear.slots.iter().enumerate() {
            // Dopo l'ultimo pezzo non serve nemmeno passarci.
            if last.is_none_or(|last| n > last) {
                out.push(Slot::Empty);
                continue;
            }
            if n > 0 {
                let step = Press { button: gear.next.clone(), expect: "lo slot seguente".into(), until: None, cursor: Some(*cursor), shows: None, from: None, needs: None };
                self.point(&step)?;
            }
            if vacant.contains(&n) {
                out.push(Slot::Empty);
                continue;
            }
            let place = format!("slot {}", n + 1);
            let panel = self.settle(before.as_ref(), std::slice::from_ref(&gear.worn), false)?;
            out.push(match &panel {
                None => {
                    doubts.push(format!("{place}: il pannello non si ferma"));
                    Slot::Unread
                }
                Some(Panel::Empty) => Slot::Empty,
                Some(Panel::Piece { read, owner, locked, discarded }) => {
                    for (what, _) in [("blocco", locked), ("scarto", discarded)].iter().filter(|f| f.1.is_none()) {
                        doubts.push(format!("{place}: {what} non letto"));
                    }
                    doubts.extend(read.doubts.iter().map(|d| format!("{place}: {d:?}")));
                    if let Some(color) = gear.rarity.as_ref().filter(|_| read.rarity.is_none()) {
                        doubts.push(format!("{place}: rarità non riconosciuta, {}", tint(&self.console.pixels(color.zone)?)));
                    }
                    if !self.is_name(owner, &role.name) {
                        doubts.push(format!("{place}: indossato da «{owner}», non da {}", role.name));
                        Slot::Unread
                    } else {
                        piece(read, *locked, *discarded, format!("{}/{}", role.id, n + 1), Some(role.id.clone())).map_or(Slot::Unread, Slot::Worn)
                    }
                }
            });
            before = panel;
        }
        if out.iter().any(|s| *s != Slot::Empty) {
            self.check_total(gear.total.as_ref().map(|t| t.zone), &out, doubts)?;
        }
        Ok(out)
    }

    /// Gli slot dove si vede il «+», due volte di fila. Gli altri si visitano: niente «+» non vuol dire occupato.
    pub(crate) fn vacant(&mut self) -> Result<Vec<usize>, String> {
        let gear = &self.screens.gear;
        let Some(column) = gear.column() else { return Ok(Vec::new()) };
        let mut last = None;
        for _ in 0..TRIES {
            let image = self.console.pixels(column)?;
            let vacant = |center: &[u32; 2]| {
                let [x, y, w, h] = around_plus(*center);
                plus(&image::imageops::crop_imm(&image, x - column[0], y - column[1], w, h).to_image())
            };
            let now: Vec<usize> = gear.plus.iter().enumerate().filter(|(_, c)| vacant(c)).map(|(n, _)| n).collect();
            if last.as_ref() == Some(&now) {
                return Ok(now);
            }
            last = Some(now);
            self.console.wait(BEAT);
        }
        Ok(Vec::new())
    }

    /// Il pannello, quando due letture di fila coincidono. Finché è uguale allo slot prima può essere in ritardo sul
    /// cursore: si aspetta di più, ma non per sempre, perché due pezzi identici esistono.
    /// `brief` = di un pezzo mai potenziato non si leggono le secondarie, che non ha: solo dove il numero sulla pila conferma il +0.
    pub(crate) fn settle(&mut self, before: Option<&Panel>, actions: &[String], brief: bool) -> Result<Option<Panel>, String> {
        let (mut last, mut steady) = (None, 0);
        for _ in 0..TRIES * 2 {
            self.console.wait(BEAT);
            let now = self.panel(actions, brief)?;
            let late = now.as_ref() == before && before != Some(&Panel::Empty);
            let sure = match &now {
                Some(Panel::Empty) => true,
                Some(Panel::Piece { read, locked, discarded, .. }) => read.doubts.is_empty() && locked.is_some() && discarded.is_some(),
                None => false,
            };
            steady = if now == last { steady + 1 } else { 0 };
            // Un dubbio che non passa è della schermata, non dell'animazione: aspettare ancora non lo toglie.
            if steady >= if sure && !late { 1 } else { STEADY } {
                return Ok(now);
            }
            last = now;
        }
        Ok(last)
    }

    /// Il nome a schermo è quello di questo personaggio? Il protagonista porta quello del giocatore.
    fn is_name(&self, written: &str, name: &str) -> bool {
        let hero = self.screens.protagonist.as_ref().and_then(|p| p.name.split("{}").next()).is_some_and(|start| name.starts_with(start));
        read::contains(written, name) || (hero && self.player.as_ref().is_some_and(|p| read::contains(written, p)))
    }

    /// Questo personaggio (id) porta a schermo il nome del giocatore?
    pub(crate) fn is_hero(&self, role: &str) -> bool {
        let start = self.screens.protagonist.as_ref().and_then(|p| p.name.split("{}").next());
        self.catalog.roles.iter().any(|r| r.id == role && start.is_some_and(|s| r.name.starts_with(s)))
    }

    /// `None` = la schermata sta ancora cambiando.
    fn panel(&mut self, actions: &[String], brief: bool) -> Result<Option<Panel>, String> {
        let g = &self.screens.gear;
        let mut lines = self.console.look(&[g.head, g.main, g.action, g.owner])?;
        let owner = text(&lines.pop().unwrap_or_default());
        let action = text(&lines.pop().unwrap_or_default());
        if action.is_empty() {
            return Ok(None);
        }
        if !actions.iter().any(|a| read::contains(&action, a)) {
            return Ok(Some(Panel::Empty));
        }
        let rarity = match &g.rarity {
            Some(color) => rarity(color, &self.console.seen(color.zone)?),
            None => None,
        };
        let locked = lamp(&g.locked, &self.console.seen(g.locked.zone)?);
        let discarded = lamp(&g.discarded, &self.console.seen(g.discarded.zone)?);
        let below = marked(&self.console.names(g.set)?, &g.set_mark, f64::from(g.set[1]));
        let (profile, catalog) = (self.profile, self.catalog);
        let bare = |r: &GearRead| r.level == Some(0) && r.rarity.and_then(|r| profile.rarity(r)).is_some_and(|r| r.initial_subs == 0);
        let (subs, pending) = if brief && bare(&read::gear(profile, catalog, GearLines { head: &lines[0], main: &lines[1], subs: &[] }, rarity)) {
            (Vec::new(), 0)
        } else {
            cut(&self.console.look(&[g.subs])?.remove(0), &g.subs_end, &g.subs_ignore, &g.subs_pending)
        };
        let parse = |head: &[Line]| read::gear(profile, catalog, GearLines { head, main: &lines[1], subs: &subs }, rarity);
        let mut read = parse(&lines[0]);
        // Sempre dallo schermo: il catalogo può dare un set solo e quello sbagliato («Phantom: Lightcrusher», 29/12).
        if read.name.is_some() {
            if below.is_empty() && read.set.is_some() {
                read.doubts.push(Doubt::Missing { field: Field::Set });
            } else if !below.is_empty() {
                let mut head = lines[0].clone();
                head.extend(below);
                read = parse(&head);
            }
        }
        read.doubts.retain(|d| !matches!(d, Doubt::SubCount { read, expected } if read + pending == *expected));
        let owner = owner.replace(&g.owner_mark, "").trim().to_owned();
        Ok(Some(Panel::Piece { read, owner, locked, discarded }))
    }

    /// La somma dei costi scritta dal gioco deve tornare: è la prova che nessuno slot è stato saltato o letto due volte.
    fn check_total(&mut self, zone: Option<Zone>, slots: &[Slot], doubts: &mut Vec<String>) -> Result<(), String> {
        let Some(zone) = zone else { return Ok(()) };
        let written = self.steady(zone)?;
        let written = written.split('/').next().and_then(|n| n.trim().parse::<u32>().ok());
        let read = slots.iter().try_fold(0, |sum, slot| match slot {
            Slot::Empty => Some(sum),
            Slot::Worn(gear) => Some(sum + self.profile.slots.iter().find(|s| s.id == gear.slot)?.weight),
            Slot::Unread => None,
        });
        match (written, read) {
            (Some(w), Some(r)) if w != r => doubts.push(format!("costo totale: il gioco dice {w}, gli slot letti fanno {r}")),
            (None, _) => doubts.push("costo totale non letto: gli slot non sono controllati".into()),
            _ => {}
        }
        Ok(())
    }
}

pub(crate) fn text(lines: &[Line]) -> String {
    lines.iter().map(|l| l.text.trim()).collect::<Vec<_>>().join(" ")
}

/// Le righe sopra `end` che possono essere statistiche, e quante secondarie sono ancora in sospeso. I testi di
/// `pending` non si sommano fra loro (due possono descrivere la stessa secondaria): vale il più frequente.
pub(crate) fn cut(lines: &[Line], end: &str, ignore: &[String], pending: &[String]) -> (Vec<Line>, usize) {
    let bottom = lines.iter().filter(|l| read::contains(&l.text, end)).map(|l| l.rect[1]).fold(f64::MAX, f64::min);
    let above: Vec<&Line> = lines.iter().filter(|l| l.rect[1] + l.rect[3] / 2.0 < bottom).collect();
    let says = |l: &Line, texts: &[String]| texts.iter().any(|t| read::contains(&l.text, t));
    let count = pending.iter().map(|p| above.iter().filter(|l| read::contains(&l.text, p)).count()).max();
    // Una riga in sospeso va via intera: può avere già il suo valore, in un riquadro a parte.
    let waiting: Vec<f64> = above.iter().filter(|l| says(l, pending)).map(|l| l.rect[1] + l.rect[3] / 2.0).collect();
    let beside = |l: &Line| waiting.iter().any(|y| (l.rect[1]..l.rect[1] + l.rect[3]).contains(y));
    let stats = above.into_iter().filter(|l| !says(l, ignore) && !beside(l)).cloned().collect();
    (stats, count.unwrap_or(0))
}

/// Le righe con `mark`, tagliate lì, spostate di `down` perché non si mescolino con quelle della testata.
fn marked(lines: &[Line], mark: &str, down: f64) -> Vec<Line> {
    read::rows(lines)
        .iter()
        .filter_map(|row| {
            let whole = read::joined(row);
            let name = whole[..whole.find(mark)?].trim().to_owned();
            let [x, y, w, h] = row.first()?.rect;
            (!name.is_empty()).then_some(Line { text: name, rect: [x, y + down, w, h] })
        })
        .collect()
}

pub(crate) fn piece(read: &GearRead, locked: Option<bool>, discarded: Option<bool>, id: String, equipped_by: Option<String>) -> Option<Gear> {
    Some(Gear {
        id,
        name: read.name.clone()?,
        set: read.set.clone()?,
        slot: read.slot.clone()?,
        rarity: read.rarity?,
        level: read.level?,
        main: read.main.clone()?,
        subs: read.subs.clone(),
        locked,
        discarded,
        equipped_by,
        pile: None,
    })
}

/// C'è il cursore? Pixel chiari contati nei 58 fotogrammi del giro: 83-131 col cursore, al più 68 senza (e solo
/// sulla griglia, dove passano altre luci; negli slot 21).
fn lit(pixels: &RgbImage) -> bool {
    image::imageops::grayscale(pixels).pixels().filter(|p| p.0[0] > 165).count() >= 75
}

/// Un «+» chiaro su sfondo scuro: i bracci contro le diagonali, cercando il centro qui attorno. Misurato su 263 fotogrammi
/// (30/12): almeno 163 sugli slot vuoti, al più 0 sugli altri.
pub(crate) fn plus(pixels: &RgbImage) -> bool {
    let gray = image::imageops::grayscale(pixels);
    let (w, h) = (i64::from(gray.width()), i64::from(gray.height()));
    let at = |x: i64, y: i64| i32::from(gray.get_pixel(x as u32, y as u32).0[0]);
    (9..w - 9).flat_map(|x| (9..h - 9).map(move |y| (x, y))).any(|(x, y)| {
        let mut arms: Vec<i32> = (-8..=8).flat_map(|d| [at(x + d, y), at(x, y + d)]).collect();
        arms.sort_unstable();
        let corners = [5, 7, 9].iter().flat_map(|d| [at(x - d, y - d), at(x + d, y - d), at(x - d, y + d), at(x + d, y + d)]);
        arms[arms.len() / 10] - corners.max().unwrap_or(255) >= 80
    })
}

pub(crate) fn lamp(lamp: &Lamp, pixels: &RgbImage) -> Option<bool> {
    let gray = image::imageops::grayscale(pixels);
    let mean = gray.pixels().map(|p| f64::from(p.0[0])).sum::<f64>() / f64::from(gray.width() * gray.height());
    let within = |[low, high]: [f64; 2]| (low..=high).contains(&mean);
    match (within(lamp.on), within(lamp.off)) {
        (true, _) => Some(true),
        (_, true) => Some(false),
        _ => None,
    }
}

/// La rarità con la tinta più vicina a quella dei pixel più saturi; `None` se nessuna è vicina. Il minimo è un numero
/// di pixel e non una quota della zona, che boccia i nomi corti: «Jué» ne dà 25-67 secondo l'animazione, lo sfondo del pannello nessuno.
pub fn rarity(color: &RarityColor, pixels: &RgbImage) -> Option<u8> {
    let vivid = hues(pixels);
    if vivid.len() < 12 {
        return None;
    }
    let near = |a: f32, b: f32| {
        let d = (a - b).abs() % 360.0;
        d.min(360.0 - d)
    };
    let votes = |target: f32| vivid.iter().filter(|h| near(**h, target) <= 18.0).count();
    let (id, best) = color.hues.iter().map(|(id, h)| (*id, votes(*h))).max_by_key(|v| v.1)?;
    (best * 2 > vivid.len()).then_some(id)
}

fn hues(pixels: &RgbImage) -> Vec<f32> {
    pixels.pixels().filter_map(|p| hue(p.0)).collect()
}

/// Tinta mediana e quanti pixel la dicono: è la misura che manca in `screens.json` quando una rarità non è riconosciuta.
fn tint(pixels: &RgbImage) -> String {
    let mut all = hues(pixels);
    all.sort_by(f32::total_cmp);
    format!("tinta mediana {:?} su {} pixel", all.get(all.len() / 2), all.len())
}

/// Tinta in gradi di un colore vivo; `None` per grigi e colori scuri.
fn hue([r, g, b]: [u8; 3]) -> Option<f32> {
    let (r, g, b) = (f32::from(r), f32::from(g), f32::from(b));
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    if max < 110.0 || d / max < 0.25 {
        return None;
    }
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    Some(h * 60.0)
}

/// Aggiorna l'inventario con ciò che si è letto. Ciò che non si è letto resta com'era: non è «non c'è».
pub fn merge(inventory: &mut Inventory, report: &RoleReport) {
    let role = &report.role;
    match inventory.roles.iter_mut().find(|r| r.id == role.id) {
        Some(known) => {
            known.name.clone_from(&role.name);
            known.tracks.extend(role.tracks.clone());
            if role.weapon.is_some() {
                known.weapon.clone_from(&role.weapon);
            }
            known.filled = role.filled.or(known.filled);
        }
        None => inventory.roles.push(role.clone()),
    }
    for (n, slot) in report.slots.iter().enumerate() {
        let id = format!("{}/{}", role.id, n + 1);
        match slot {
            Slot::Unread => {}
            Slot::Empty => inventory.gear.retain(|g| g.id != id),
            Slot::Worn(gear) => {
                // Il pezzo che stava qui può essere stato tolto: libero, o di un altro, esiste ancora.
                for old in inventory.gear.iter_mut().filter(|g| g.id == id && g.equipped_by.as_ref() != Some(&role.id)) {
                    old.id.push_str("~tolto");
                }
                inventory.gear.retain(|g| g.id != id);
                inventory.gear.push(gear.clone());
            }
        }
    }
    // Un pezzo appena messo porta ancora il nome che aveva da libero: letti tutti i posti, è uno di quelli.
    if !report.slots.contains(&Slot::Unread) && !report.slots.is_empty() {
        inventory.gear.retain(|g| g.equipped_by.as_ref() != Some(&role.id) || g.id.starts_with(&format!("{}/", role.id)));
    }
}
