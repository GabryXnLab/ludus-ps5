//! I pezzi posseduti, dalla lista del gioco: costo e set coi suoi filtri, statistiche col suo ordinamento.
//!
//! In griglia ✕ equipaggia: qui si preme solo dopo aver visto il cursore su una voce di menu ([`Tour::choose`]).

use std::ops::ControlFlow;

use image::RgbImage;
use ludus_gear::{Gear, Inventory, RoleGuide};
use ludus_gear::read;
use serde::Serialize;

use crate::screens::{Press, SetMenu, StockScreens, Zone};
use crate::tour::{BEAT, Console, PRESSES, Panel, TRIES, Tour, piece, text};

/// Mezza altezza della riga di un menu attorno al cursore.
const ROW: u32 = 21;
/// Voci di un menu prima di dire che quella cercata non c'è.
const MENU: usize = 45;
/// Passi nel menu dell'ordine: due giri scarsi delle sue 12 righe.
const SORT: usize = 22;

/// Cosa cercare: principali e secondarie (id del profilo) dalla più voluta. Senza principali si vuole tutto il set.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Ask {
    pub slot: String,
    pub set: String,
    pub mains: Vec<String>,
    pub subs: Vec<String>,
    /// Si cerca proprio un pezzo con questo nome: quelli con un altro nome possono restare dubbi.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Ask {
    /// Cosa vuole la guida in uno slot, per il primo dei suoi set. `None` = la guida tace.
    pub fn from_guide(guide: &RoleGuide, slot: &str) -> Option<Self> {
        let mut subs: Vec<(&String, &f64)> = guide.weights.iter().filter(|w| *w.1 > 0.0).collect();
        subs.sort_by(|a, b| b.1.total_cmp(a.1));
        Some(Self {
            slot: slot.to_owned(),
            set: guide.sets.first()?.clone(),
            mains: guide.mains.get(slot).filter(|m| !m.is_empty())?.clone(),
            subs: subs.into_iter().map(|s| s.0.clone()).collect(),
            name: None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Stock {
    pub ask: Ask,
    /// Nell'ordine del gioco; `equipped_by` dice chi li usa.
    pub gear: Vec<Gear>,
    pub doubts: Vec<String>,
    /// Visti tutti quelli con la principale voluta: la lista è finita o è passata ad altre.
    pub complete: bool,
}

/// Cosa fare di un pezzo appena letto, col cursore ancora nella sua casella. Chi ne cambia lo stato aggiorna pezzo e pannello.
/// `photo`: lo schermo intero da cui è stato letto, col numero della pila com'era quando si è letto quello.
pub(crate) type Each<'a, C> = dyn FnMut(&mut Tour<'_, C>, Zone, &mut Gear, &mut Option<Panel>, &RgbImage) -> Result<ControlFlow<()>, String> + 'a;

impl Stock {
    fn new(ask: &Ask) -> Self {
        Self { ask: ask.clone(), gear: Vec::new(), doubts: Vec::new(), complete: false }
    }

    /// I liberi appena visti prendono il posto di quelli di prima con lo stesso slot, set e principale. Quelli in uso li
    /// aggiorna il giro dei personaggi.
    pub fn merge(&self, inventory: &mut Inventory) {
        let ask = &self.ask;
        let asked = |g: &Gear| g.slot == ask.slot && g.set == ask.set && (ask.mains.is_empty() || ask.mains.contains(&g.main));
        let new: Vec<&Gear> = self.gear.iter().filter(|g| g.equipped_by.is_none()).collect();
        if self.complete {
            inventory.gear.retain(|g| g.equipped_by.is_some() || !asked(g));
        } else {
            // Una lettura a metà aggiorna ciò che ha visto: gli altri non li ha visti, non è che non ci siano più. Ogni pezzo visto ne
            // sostituisce uno solo uguale, anche se l'altro lettore gli ha dato un id diverso.
            for g in &new {
                let twin = |old: &Gear| old.equipped_by.is_none() && traits(old) == traits(g);
                let at = inventory.gear.iter().position(|old| twin(old) && old.id == g.id);
                if let Some(at) = at.or_else(|| inventory.gear.iter().position(twin)) {
                    inventory.gear.remove(at);
                }
            }
        }
        inventory.gear.extend(new.into_iter().cloned());
    }
}

impl<C: Console> Tour<'_, C> {
    /// Dalla lista di `role`, i pezzi per ogni richiesta. Non cambia nulla: né equipaggia né segna.
    pub fn stock(&mut self, role: &str, asks: &[Ask], emit: &mut dyn FnMut(Stock)) -> Result<(), String> {
        self.list(role, asks, &mut |_, _, _, _, _| Ok(ControlFlow::Continue(())), emit)
    }

    /// Lo stesso, con `each` su ogni casella. Se si ferma a metà, ciò che ha visto esce lo stesso.
    pub(crate) fn list(&mut self, role: &str, asks: &[Ask], each: &mut Each<C>, emit: &mut dyn FnMut(Stock)) -> Result<(), String> {
        self.within(role, &mut |tour, s| {
            let mut plain = false;
            for ask in asks {
                let mut found = Stock::new(ask);
                let end = tour.find(s, ask, &mut plain, &mut found, each);
                if end.is_ok() || !found.gear.is_empty() {
                    emit(found);
                }
                end?;
            }
            Ok(())
        })
    }

    /// Entra nella lista dei pezzi di `role`, fa `body` ed esce.
    fn within(&mut self, role: &str, body: &mut dyn FnMut(&mut Self, &StockScreens) -> Result<(), String>) -> Result<(), String> {
        let s = self.screens.stock.as_ref().ok_or("questo gioco non ha ancora le schermate della lista")?;
        let gear = &self.screens.gear;
        self.visit(&[role.to_owned()], &mut |tour, _, _| {
            let tabs = &tour.screens.tabs;
            let here = tabs.iter().position(|t| *t == gear.tab).unwrap_or(0);
            for tab in &tabs[1..=here] {
                tour.go(&tour.screens.next_tab, tab, tab)?;
            }
            tour.follow(&gear.open[..s.enter])?;
            body(tour, s)?;
            tour.follow(&gear.open[s.enter..])?;
            tour.follow(&gear.close)?;
            for tab in tabs[..here].iter().rev() {
                tour.go(&tour.screens.previous_tab, "la scheda precedente", tab)?;
            }
            Ok(())
        })?;
        Ok(())
    }

    /// Le righe del menu dei set com'è appena aperto.
    pub(crate) fn set_menu(&mut self, role: &str) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        self.within(role, &mut |tour, s| {
            let chosen = tour.steady(s.set.chosen)?;
            tour.open_sets(&s.set, chosen.trim_end_matches(['.', '…', ' ']))?;
            tour.console.wait(BEAT * 4);
            out = tour.console.look(&[s.set.names])?.remove(0).iter().map(|l| l.text.clone()).collect();
            let first = out.first().cloned().ok_or("il menu dei set non si legge")?;
            tour.close_sets(s, s.set.names, &first)
        })?;
        Ok(out)
    }

    /// `plain` = il menu dell'ordine è già stato svuotato da una richiesta prima. Se `each` interrompe, il cursore resta su quella casella.
    pub(crate) fn find(&mut self, s: &StockScreens, ask: &Ask, plain: &mut bool, out: &mut Stock, each: &mut Each<C>) -> Result<(), String> {
        self.page(s, &ask.slot)?;
        self.pick_set(s, &ask.set)?;
        if self.nothing(s)? {
            out.complete = true;
            return Ok(());
        }
        let none = ask.mains.is_empty() && ask.subs.is_empty();
        if !(*plain && none) {
            self.sort(s, ask)?;
            *plain = none;
        }
        self.scan(s, ask, out, each)
    }

    fn page(&mut self, s: &StockScreens, slot: &str) -> Result<(), String> {
        let zone = *s.pages.get(slot).ok_or_else(|| format!("nessuna pagina per «{slot}»"))?;
        for _ in 0..(s.pages.len() + 1) * PRESSES {
            self.console.wait(BEAT * 3);
            if white(&self.console.pixels(zone)?) {
                return Ok(());
            }
            self.console.press(&s.next_page, "la pagina di costo seguente")?;
        }
        Err(format!("la pagina di «{slot}» non si apre"))
    }

    fn pick_set(&mut self, s: &StockScreens, set: &str) -> Result<(), String> {
        let menu = &s.set;
        let chosen = self.steady(menu.chosen)?;
        let chosen = chosen.trim_end_matches(['.', '…', ' ']);
        if !chosen.is_empty() && set.to_lowercase().starts_with(&chosen.to_lowercase()) {
            return Ok(());
        }
        self.open_sets(menu, chosen)?;
        self.untick(menu, set)?;
        // Riaperto a metà, il set cercato può essere più su: in fondo, se l'elenco non ricomincia, si torna indietro.
        // Fermi una volta sola può essere un tasto perso.
        let (mut way, mut last, mut still) = ("DN", None, 0);
        for _ in 0..MENU * 2 {
            let at = self.cursor(menu.cursor)?.ok_or("il cursore non è nel menu dei set")?;
            let line = strip(menu.names, at.1);
            let lines = self.console.look(&[line])?.remove(0);
            // Appena aperto il menu scorre ancora: se il cursore non è più dov'era, la riga letta non è la sua.
            if self.cursor(menu.cursor)?.is_none_or(|now| now.1.abs_diff(at.1) > 4) {
                self.console.wait(BEAT * 2);
                continue;
            }
            if names(&text(&lines), set) {
                let mut written = String::new();
                // Si ripreme solo se il filtro è ancora vuoto: su una voce già spuntata ✕ la toglierebbe.
                for _ in 0..PRESSES {
                    self.choose(around(at), &format!("sceglie il set «{set}»"))?;
                    written = self.header(menu, |w| only(w, set))?;
                    if !read::contains(&written, &menu.first_text) {
                        break;
                    }
                }
                if !only(&written, set) {
                    return Err(format!("scelto il set «{set}», il filtro scrive «{written}»: mi fermo qui"));
                }
                return self.close_sets(s, line, set);
            }
            let here = Some((at.1, text(&lines)));
            still = if here == last { still + 1 } else { 0 };
            if still == PRESSES - 1 {
                (way, still) = (if way == "DN" { "UP" } else { "DN" }, 0);
            }
            last = here;
            self.step(way, menu.cursor, at)?;
        }
        Err(format!("il set «{set}» non è nel menu"))
    }

    /// Le voci sono caselle: una in più si aggiunge, non sostituisce (dal vivo, 1/1/2027: «Dream of the Lost,Law …»). Con un set
    /// solo il menu si apre col cursore su quello, e lo si toglie.
    fn untick(&mut self, menu: &SetMenu, set: &str) -> Result<(), String> {
        let free = |w: &str| read::contains(w, &menu.first_text);
        let before = self.header(menu, |w| !w.is_empty())?;
        if free(&before) {
            return Ok(());
        }
        let at = self.cursor(menu.cursor)?.ok_or("il cursore non è nel menu dei set")?;
        let here = text(&self.console.look(&[strip(menu.names, at.1)])?.remove(0));
        let ticked = here.split_whitespace().any(|word| word.len() > 3 && read::contains(&before, word));
        if before.contains(',') || !ticked {
            return Err(format!("il filtro scrive «{before}» e il cursore è su «{here}»: non tolgo niente"));
        }
        self.choose(around(at), &format!("toglie il set «{here}» per mettere «{set}»"))?;
        let after = self.header(menu, free)?;
        if free(&after) { Ok(()) } else { Err(format!("tolto il set «{here}», il filtro scrive ancora «{after}»: mi fermo qui")) }
    }

    /// Il filtro scritto a menu aperto, appena va bene a `good`; se non succede, l'ultimo letto.
    fn header(&mut self, menu: &SetMenu, good: impl Fn(&str) -> bool) -> Result<String, String> {
        let mut last = String::new();
        for _ in 0..TRIES {
            self.console.wait(BEAT);
            last = text(&self.console.look(&[menu.chosen_open])?.remove(0));
            if good(&last) {
                break;
            }
        }
        Ok(last)
    }

    /// Aperto = si vede la prima voce, o il cursore è sul set già scelto: il menu si riapre scorso fin lì (dal vivo, 30/12).
    fn open_sets(&mut self, menu: &SetMenu, chosen: &str) -> Result<(), String> {
        for _ in 0..PRESSES {
            self.console.press(&menu.open, "si apre il menu dei set")?;
            for _ in 0..TRIES {
                self.console.wait(BEAT);
                if read::contains(&text(&self.console.look(&[menu.first])?.remove(0)), &menu.first_text) {
                    return Ok(());
                }
                let Some(at) = self.cursor(menu.cursor)?.filter(|_| !chosen.is_empty()) else { continue };
                if read::contains(&text(&self.console.look(&[strip(menu.names, at.1)])?.remove(0)), chosen) {
                    return Ok(());
                }
            }
        }
        Err(format!("il menu dei set non si apre dopo {PRESSES} pressioni"))
    }

    /// Chiuso = il nome appena scelto non è più lì e il cursore è su una cella, qualunque sia. Si ripreme ◯ solo se il
    /// nome si vede ancora: uno di troppo uscirebbe dalla lista.
    fn close_sets(&mut self, s: &StockScreens, line: Zone, set: &str) -> Result<(), String> {
        for _ in 0..PRESSES {
            self.console.press("O", "si chiude il menu dei set")?;
            let mut open = true;
            for _ in 0..TRIES {
                self.console.wait(BEAT);
                open = names(&text(&self.console.look(&[line])?.remove(0)), set);
                if !open && (self.cell(s)?.is_some() || self.nothing(s)?) {
                    return Ok(());
                }
            }
            if !open {
                return Err("chiuso il menu dei set, il cursore non è in griglia".into());
            }
        }
        Err(format!("il menu dei set non si chiude dopo {PRESSES} ◯"))
    }

    fn nothing(&mut self, s: &StockScreens) -> Result<bool, String> {
        let sign = &s.set.empty;
        Ok(read::contains(&text(&self.console.look(&[sign.zone])?.remove(0)), &sign.text))
    }

    fn sort(&mut self, s: &StockScreens, ask: &Ask) -> Result<(), String> {
        let menu = &s.sort;
        let label = |ids: &[String], names: &std::collections::BTreeMap<String, String>| ids.iter().filter_map(|i| names.get(i)).cloned().collect::<Vec<_>>();
        let mut wanted = label(&ask.mains, &menu.main);
        wanted.extend(label(&ask.subs, &menu.sub));
        wanted.truncate(menu.max);
        for Press { button, expect, cursor, .. } in &menu.open {
            self.aim(button, expect, cursor.ok_or("sort.open: ogni tasto vuole il suo cursore")?)?;
        }
        // Se il menu non si apre il cursore è ancora sulla voce, e `choose` lo verifica prima di ripremere.
        self.choose(menu.done, "si apre il menu dell'ordine")?;
        if self.shown(menu.title, &menu.title_text).is_err() {
            self.choose(menu.done, "si apre il menu dell'ordine")?;
            self.shown(menu.title, &menu.title_text)?;
        }
        self.console.press(&menu.reset, "toglie gli attributi scelti prima")?;
        self.console.wait(BEAT * 4);
        // Il menu gira su sé stesso: si contano i passi, perché il testo di una riga oscilla durante le animazioni.
        let mut seen = Vec::new();
        for _ in 0..SORT {
            let at = self.cursor(menu.cursor)?.ok_or("il cursore non è nel menu dell'ordine")?;
            // Una zona per colonna: su una striscia larga e bassa l'OCR fonde le voci vicine (visto dal vivo il 29/12).
            let [x, y, w, h] = strip(menu.names, at.1);
            let columns: Vec<Zone> = (0..=menu.cursor[2] / menu.column).map(|c| [x + c * menu.column, y, w, h]).collect();
            let written: Vec<String> = self.console.look(&columns)?.iter().map(|l| text(l)).collect();
            if wanted.is_empty() {
                break;
            }
            for (column, written) in (0..).zip(&written) {
                let Some(n) = wanted.iter().position(|w| read::same(w, written) && w.contains('%') == written.contains('%')) else { continue };
                let target = [menu.cursor[0] + column * menu.column, at.1.saturating_sub(14), 24, 28];
                let now = self.cursor(menu.cursor)?.map_or(0, |p| (p.0 - menu.cursor[0]) / menu.column);
                for step in if now < column { now + 1..=column } else { column..=column } {
                    let zone = [menu.cursor[0] + step * menu.column, target[1], target[2], target[3]];
                    self.aim(if now <= column { "RT" } else { "LT" }, "la colonna accanto", zone)?;
                }
                self.choose(target, &format!("ordina per «{}»", wanted[n]))?;
                self.console.wait(BEAT * 2);
                wanted.remove(n);
            }
            seen.push(format!("{} {written:?}", at.1));
            let at = self.cursor(menu.cursor)?.ok_or("il cursore non è nel menu dell'ordine")?;
            self.step("DN", menu.cursor, at)?;
        }
        if !wanted.is_empty() {
            return Err(format!("voci d'ordine non trovate: {wanted:?}; righe lette: {seen:?}"));
        }
        let mut confirmed = false;
        for _ in 0..PRESSES {
            // Fuori dal menu lo stesso tasto fa altro: a ogni pressione si rilegge il titolo.
            self.shown(menu.title, &menu.title_text)?;
            self.console.press(&menu.confirm, "conferma l'ordine")?;
            for _ in 0..TRIES / 2 {
                self.console.wait(BEAT);
                confirmed = self.under(&[menu.done])?.is_some();
                if confirmed {
                    break;
                }
            }
            if confirmed {
                break;
            }
        }
        if !confirmed {
            return Err(format!("dopo {PRESSES} {} il menu dell'ordine non si chiude", menu.confirm));
        }
        for _ in 0..PRESSES {
            self.console.press(&menu.back, "il fuoco torna in griglia")?;
            self.console.wait(BEAT * 5);
            // In griglia o no, basta che non sia più in basso: un ◯ di troppo uscirebbe dalla lista.
            if self.cursor(menu.done)?.is_none() {
                return Ok(());
            }
        }
        Err("il fuoco non torna in griglia".into())
    }

    /// Le celle una dopo l'altra (a fine riga il gioco va a capo da solo), fino al ritorno al primo o finché la principale è fra quelle volute.
    fn scan(&mut self, s: &StockScreens, ask: &Ask, out: &mut Stock, each: &mut Each<C>) -> Result<(), String> {
        let c = &s.cells;
        let cell = |column: u32, row: u32| -> Zone { [c.first[0] + column * c.step[0], c.first[1] + row * c.step[1], c.first[2], c.first[3]] };
        self.home(s)?;
        let mut before = None;
        for n in 0.. {
            let (row, column) = ((n / c.columns).min(c.rows - 1), n % c.columns);
            let mut zone = cell(column, row);
            if n > 0 {
                let mut goals = vec![zone];
                // Oltre le righe visibili il cursore resta sulla quarta, tranne che nell'ultima riga della lista: lì scende.
                goals.extend((n / c.columns >= c.rows).then(|| [c.last[0] + column * c.step[0], c.last[1], c.last[2], c.last[3]]));
                // Dall'ultimo pezzo → torna al primo. Dal primo non si distingue da un tasto perso.
                goals.extend((n > 1).then(|| cell(0, 0)));
                let at = self.reach("RT", "il pezzo seguente", &goals)?;
                if at.is_none() && n > 1 {
                    out.doubts.push(format!("dopo la cella {n} il cursore non va né avanti né al primo pezzo: possono mancarne"));
                    break;
                }
                let Some(next) = at.filter(|at| n == 1 || at + 1 < goals.len()) else {
                    out.complete = true;
                    break;
                };
                zone = goals[next];
            }
            let mut panel = self.settle(before.as_ref(), &s.actions, true)?;
            let place = format!("cella {}", n + 1);
            if let Some(Panel::Piece { read, owner, locked, discarded }) = &panel.clone() {
                let other = ask.name.as_ref().zip(read.name.as_ref()).is_some_and(|(want, name)| !read::same(want, name));
                out.doubts.extend(read.doubts.iter().filter(|_| !other).map(|d| format!("{place}: {d:?}")));
                if read.set.as_ref().is_some_and(|set| !read::same(set, &ask.set)) {
                    return Err(format!("{place}: il filtro lascia passare il set {:?}, cercavo «{}»", read.set, ask.set));
                }
                if read.main.as_ref().is_some_and(|m| !ask.mains.is_empty() && !ask.mains.contains(m)) {
                    out.complete = true;
                    break;
                }
                let owner = (!owner.is_empty()).then(|| self.owner(owner));
                match piece(read, *locked, *discarded, String::new(), owner) {
                    Some(mut gear) => {
                        gear.id = identity(&gear, &out.gear);
                        let mut photo = self.console.seen(self.whole())?;
                        // Il gioco impila solo i mai potenziati.
                        if gear.level == 0 {
                            let written = self.steady(c.pile_at(zone))?;
                            gear.pile = pile(&written);
                            let at = c.pile_at(zone);
                            image::imageops::replace(&mut photo, &self.console.seen(at)?, i64::from(at[0]), i64::from(at[1]));
                            if gear.pile.is_none() && !written.starts_with('+') {
                                out.doubts.push(format!("{place}: numero della pila non letto («{written}»)"));
                            }
                        }
                        let end = each(self, zone, &mut gear, &mut panel, &photo);
                        out.gear.push(gear);
                        if end?.is_break() {
                            return Ok(());
                        }
                    }
                    None if other => {}
                    None => out.doubts.push(format!("{place}: non letto per intero")),
                }
            } else {
                out.doubts.push(format!("{place}: il pannello non si legge"));
            }
            before = panel;
        }
        Ok(())
    }

    pub(crate) fn whole(&self) -> Zone {
        [0, 0, self.screens.size[0], self.screens.size[1]]
    }

    /// Porta il cursore sulla prima cella da dove si trova.
    fn home(&mut self, s: &StockScreens) -> Result<(), String> {
        let c = &s.cells;
        let mut at = None;
        for _ in 0..TRIES {
            self.console.wait(BEAT);
            at = self.cell(s)?;
            if at.is_some() {
                break;
            }
        }
        let (mut column, mut row) = at.ok_or("il cursore non è in griglia")?;
        while row > 0 || column > 0 {
            let button = if row > 0 { "UP" } else { "LT" };
            if row > 0 { row -= 1 } else { column -= 1 }
            self.aim(button, "verso il primo pezzo", [c.first[0] + column * c.step[0], c.first[1] + row * c.step[1], c.first[2], c.first[3]])?;
        }
        Ok(())
    }

    /// La cella (colonna, riga) col cursore.
    pub(crate) fn cell(&mut self, s: &StockScreens) -> Result<Option<(u32, u32)>, String> {
        let c = &s.cells;
        let all = [c.first[0], c.first[1], c.step[0] * (c.columns - 1) + c.first[2], c.step[1] * (c.rows - 1) + c.first[3]];
        // Solo gli spazi dove sta il cursore: fra le celle ci sono pezzi dorati.
        let grid = self.console.pixels(all)?;
        Ok((0..c.rows).flat_map(|row| (0..c.columns).map(move |column| (column, row))).find(|(column, row)| {
            arrow(&image::imageops::crop_imm(&grid, column * c.step[0], row * c.step[1], c.first[2], c.first[3]).to_image()).is_some()
        }))
    }

    /// Id del catalogo di chi indossa il pezzo, o il nome a schermo se il catalogo non lo conosce.
    fn owner(&self, written: &str) -> String {
        self.catalog.roles.iter().find(|r| read::contains(written, &r.name)).map_or(written.to_owned(), |r| r.id.clone())
    }

    /// L'unico ✕ in griglia e nei suoi menu: solo se il cursore, visto adesso, è in `zone`.
    pub(crate) fn choose(&mut self, zone: Zone, expect: &str) -> Result<(), String> {
        if arrow(&self.console.pixels(zone)?).is_none() {
            return Err(format!("«{expect}»: il cursore non è lì, non premo ✕"));
        }
        self.console.press("X", expect)
    }

    /// Preme finché il cursore non compare in `zone`.
    fn aim(&mut self, button: &str, expect: &str, zone: Zone) -> Result<(), String> {
        let seen = self.reach(button, expect, &[zone])?;
        seen.map(drop).ok_or_else(|| format!("«{expect}»: dopo {PRESSES} pressioni di {button} il cursore non è lì"))
    }

    /// Preme finché il cursore non compare in una di `zones`: quale.
    pub(crate) fn reach(&mut self, button: &str, expect: &str, zones: &[Zone]) -> Result<Option<usize>, String> {
        for _ in 0..PRESSES {
            if let Some(at) = self.under(zones)? {
                return Ok(Some(at));
            }
            self.console.press(button, expect)?;
            for _ in 0..TRIES / 2 {
                self.console.wait(BEAT);
                if let Some(at) = self.under(zones)? {
                    return Ok(Some(at));
                }
            }
        }
        Ok(None)
    }

    fn under(&mut self, zones: &[Zone]) -> Result<Option<usize>, String> {
        for (n, zone) in zones.iter().enumerate() {
            if arrow(&self.console.pixels(*zone)?).is_some() {
                return Ok(Some(n));
            }
        }
        Ok(None)
    }

    /// Un passo in un menu che scorre: il cursore può restare fermo mentre scorre l'elenco, quindi si aspetta e basta.
    fn step(&mut self, button: &str, zone: Zone, from: (u32, u32)) -> Result<(), String> {
        self.console.press(button, "la voce seguente")?;
        let mut last = from;
        for _ in 0..TRIES / 2 {
            self.console.wait(BEAT);
            match self.cursor(zone)? {
                Some(now) if now != from && now == last => break,
                Some(now) => last = now,
                None => {}
            }
        }
        Ok(())
    }

    /// Centro del cursore, in pixel dello schermo.
    fn cursor(&mut self, zone: Zone) -> Result<Option<(u32, u32)>, String> {
        Ok(arrow(&self.console.pixels(zone)?).map(|(x, y)| (zone[0] + x, zone[1] + y)))
    }

    fn shown(&mut self, zone: Zone, title: &str) -> Result<(), String> {
        let mut last = String::new();
        for _ in 0..TRIES {
            self.console.wait(BEAT);
            last = text(&self.console.look(&[zone])?.remove(0));
            if read::contains(&last, title) {
                return Ok(());
            }
        }
        Err(format!("attesa «{title}», si legge «{last}»: mi fermo qui"))
    }
}

/// La riga porta questo nome? Parola per parola: di un nome su due righe l'OCR può rendere prima la seconda («Pilgrimage
/// Windward», 2026-12-30, con un'icona accanto).
fn names(line: &str, set: &str) -> bool {
    set.split_whitespace().all(|word| read::contains(line, word))
}

/// Il filtro a menu aperto tiene solo `set`: il nome intero, o il suo inizio coi puntini. Davanti l'OCR può leggere l'icona.
fn only(written: &str, set: &str) -> bool {
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let (cut, name, seen) = (written.contains("..") || written.contains('…'), plain(set), plain(written));
    let starts = |rest: &str| if cut { rest.len() >= 6 && name.starts_with(rest) } else { rest == name };
    !written.contains(',') && seen.char_indices().take(3).any(|(at, _)| starts(&seen[at..]))
}

fn around((x, y): (u32, u32)) -> Zone {
    [x.saturating_sub(12), y.saturating_sub(14), 24, 28]
}

/// La sola riga del cursore: leggere un menu intero a ogni passo costa 3 s (misurato il 29/12).
fn strip([x, y, w, h]: Zone, at: u32) -> Zone {
    let top = at.saturating_sub(ROW).max(y);
    [x, top, w, (at + ROW).min(y + h) - top]
}

/// Solo cifre: «+0» è un livello, e `parse` da solo lo accetterebbe.
pub(crate) fn pile(written: &str) -> Option<u32> {
    written.parse().ok().filter(|n| *n > 0 && written.bytes().all(|b| b.is_ascii_digit()))
}

/// Ciò che distingue un pezzo da un altro, senza l'etichetta e il numero della pila.
fn traits(g: &Gear) -> impl PartialEq + '_ {
    (&g.slot, &g.set, &g.name, &g.main, g.level, g.rarity, &g.subs)
}

/// Il gioco non dà un nome ai singoli pezzi: li distingue ciò che hanno, e gli identici si contano.
fn identity(gear: &Gear, seen: &[Gear]) -> String {
    let subs: Vec<String> = gear.subs.iter().map(|s| format!("{}{}", s.stat, s.value)).collect();
    let base = format!("{}|{}|{}|{}|+{}|{}", gear.slot, gear.set, gear.name, gear.main, gear.level, subs.join(","));
    let twins = seen.iter().filter(|g| g.id.starts_with(&base)).count();
    format!("{base}#{}", twins + 1)
}

/// Centro della freccia gialla del cursore. Contati il 29/12: 45-78 pixel dove c'è, al più 14 dove non c'è. In una zona
/// larga ci sono altri gialli (bordi, pezzi dorati): vale il gruppo più fitto, non la media di tutti.
pub fn arrow(pixels: &RgbImage) -> Option<(u32, u32)> {
    let mut gold: Vec<(u32, u32)> =
        pixels.enumerate_pixels().filter(|(_, _, p)| p.0[0] > 180 && i32::from(p.0[0]) - i32::from(p.0[2]) > 70).map(|(x, y, _)| (x, y)).collect();
    densest(&mut gold, |p| p.1);
    densest(&mut gold, |p| p.0);
    let n = gold.len() as u32;
    // Molti di più sono il modello del pezzo, dorato, che gira dietro la griglia: 415 dal vivo il 30/12.
    (30..=110).contains(&n).then(|| (gold.iter().map(|p| p.0).sum::<u32>() / n, gold.iter().map(|p| p.1).sum::<u32>() / n))
}

/// Tiene i punti nella finestra di 20 pixel che ne contiene di più.
fn densest(points: &mut Vec<(u32, u32)>, of: impl Fn(&(u32, u32)) -> u32) {
    let mut along: Vec<u32> = points.iter().map(&of).collect();
    along.sort_unstable();
    let count = |start: u32| along.partition_point(|v| *v < start + 20) - along.partition_point(|v| *v < start);
    if let Some(best) = along.iter().copied().max_by_key(|s| count(*s)) {
        points.retain(|p| (best..best + 20).contains(&of(p)));
    }
}

/// La pagina aperta è bianca (248), le altre scure (al più 36).
fn white(pixels: &RgbImage) -> bool {
    let gray = image::imageops::grayscale(pixels);
    gray.pixels().map(|p| u32::from(p.0[0])).sum::<u32>() > 190 * gray.width() * gray.height()
}

#[cfg(test)]
mod tests {
    use super::{names, Ask, Gear, Inventory, Stock};

    /// L'altro lettore dà id suoi: senza confrontare i pezzi, una lista interrotta li metteva due volte nell'inventario.
    #[test]
    fn half_a_list_replaces_one_twin_for_each_piece_it_saw() {
        let gear = |id: &str, main: &str, discarded| Gear { id: id.into(), slot: "a".into(), set: "S".into(), name: "N".into(), main: main.into(), rarity: 5, level: 0, subs: vec![], locked: Some(false), discarded: Some(discarded), equipped_by: None, pile: None };
        let mut bag = Inventory { gear: vec![gear("p#1", "x", false), gear("p#2", "x", false), gear("p#3", "y", false)], ..Default::default() };
        let ask = Ask { slot: "a".into(), set: "S".into(), mains: vec![], subs: vec![], name: None };
        let half = Stock { ask, gear: vec![gear("a|S|N|x#1", "x", true)], doubts: vec![], complete: false };
        half.merge(&mut bag);
        half.merge(&mut bag);
        let left: Vec<_> = bag.gear.iter().map(|g| (g.id.as_str(), g.discarded)).collect();
        assert_eq!(left, [("p#2", Some(false)), ("p#3", Some(false)), ("a|S|N|x#1", Some(true))]);
        Stock { complete: true, ..half }.merge(&mut bag);
        assert_eq!(bag.gear.len(), 1);
    }

    #[test]
    fn a_name_on_two_lines_is_read_in_any_order() {
        assert!(names("Pilgrimage Windward", "Windward Pilgrimage"));
        assert!(!names("Rejuvenating Glow", "Windward Pilgrimage"));
        assert!(!names("Windward", "Windward Pilgrimage"));
    }
}
