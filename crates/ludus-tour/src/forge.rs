//! Le schermate dove un pezzo cresce, per [`ludus_gear::raise`]: trova il pezzo nella lista, prepara il potenziamento, legge cosa
//! chiede e preme una volta. Zone e tasti stanno in `games/<gioco>/forge.json`.
//!
//! Qui △ spende e □ riempie i materiali ed è un interruttore: ogni tasto parte solo da una schermata letta subito prima.

use std::collections::BTreeSet;
use std::ops::ControlFlow;

use ludus_gear::goal::Stats;
use ludus_gear::improve::{Judge, Move, Order};
use ludus_gear::lift::Whole;
use ludus_gear::raise::{same, Act, Desk, End, Hands, Journal, Materials, Offer, Quote, Run};
use ludus_gear::read::{self, Doubt, Field, GearLines, Line};
use ludus_gear::cost::Cost;
use ludus_gear::{Gear, Inventory};
use serde::{Deserialize, Serialize};

use crate::screens::{Lamp, Press, Sign, Zone};
use crate::shelf::likeness;
use crate::stock::{pile, Ask, Stock};
use crate::tag::LATE;
use crate::tour::{cut, merge, text, Console, Tour, BEAT, PRESSES, TRIES};

/// Distanza fra l'impronta di un materiale e quella registrata: lo stesso tubo in due schermate 1,5; due tubi diversi da 10 (29/12).
const SAME_MATERIAL: f64 = 4.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForgeScreens {
    /// Zone e tasti rivisti dal vivo. Finché è falso si può solo provare senza spendere.
    pub confirmed: bool,
    /// Dalla lista al potenziamento del pezzo sotto il cursore, e ritorno.
    pub open: String,
    pub back: String,
    pub title: Zone,
    pub name: Zone,
    pub coins: Counter,
    /// Il costo in `coins`, uguale nelle due schermate.
    pub cost: Zone,
    /// Il pulsante che spende, e dove sta scritto cosa fa.
    pub commit: String,
    pub action: Zone,
    pub level: LevelScreen,
    /// Assente = in questo gioco le secondarie escono da sole.
    #[serde(default)]
    pub reveal: Option<RevealScreen>,
    /// La schermata dell'esito, e il tasto che la chiude finché si legge `next`.
    pub done: Zone,
    pub done_texts: Vec<String>,
    pub next: Sign,
    /// L'avviso che può comparire dopo `commit`. Ogni altro testo ferma tutto.
    #[serde(default)]
    pub notice: Option<Notice>,
    /// Da dove il gioco prende i materiali. Assente = non ancora registrato, e non si riempie niente.
    #[serde(default)]
    pub source: Option<Source>,
    /// Assente = non ancora registrato, e non si equipaggia.
    #[serde(default)]
    pub equip: Option<EquipScreens>,
}

/// Una risorsa del profilo e dove si legge quanta ce n'è.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counter {
    pub id: String,
    pub zone: Zone,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelScreen {
    pub title: String,
    /// «+0 > +5 +5000 0/400»: il livello, quello promesso e l'esperienza inserita.
    pub line: Zone,
    pub main: Zone,
    pub subs: Zone,
    pub action: String,
    pub experience: String,
    /// Quanta esperienza costa una moneta: due letture della stessa spesa che devono tornare.
    pub per_coin: u64,
    /// L'esperienza del materiale più grande: il gioco ne mette di interi, fino a tanto di troppo. Assente = non si pianifica una spesa.
    #[serde(default)]
    pub largest: Option<u64>,
    /// Il tasto che riempie i materiali **e li toglie**, e cosa dice nei due casi.
    pub fill: String,
    pub filled: Zone,
    pub empty_text: String,
    pub full_text: String,
    pub short: Sign,
    /// «Upgrade Consumption (2/50)»: le caselle piene.
    pub count: Zone,
    /// L'icona nella prima casella, la quantità sotto, e la distanza fra una casella e l'altra.
    pub icon: Zone,
    pub amount: Zone,
    pub step: u32,
    /// Impronte in grigio dei soli oggetti ammessi ([`crate::print_of`]).
    pub items: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevealScreen {
    pub title: String,
    /// Dalla schermata del livello a questa, e ritorno.
    pub go: String,
    pub back: String,
    pub main: Zone,
    pub subs: Zone,
    pub action: String,
    /// «12193/10»: posseduti e chiesti.
    pub item: Counter,
    /// «Tuning Attempts: 1».
    pub attempts: Zone,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notice {
    pub title: Sign,
    pub text: Sign,
    /// Il cursore sulla conferma.
    pub cursor: Zone,
}

/// Le impostazioni del riempimento automatico.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub open: String,
    pub close: String,
    pub title: Sign,
    /// Ciò che si deve leggere, e il segno che è la voce scelta.
    pub wanted: Sign,
    pub chosen: Lamp,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquipScreens {
    /// Dalla colonna degli slot alla griglia.
    pub grid: String,
    /// Cosa scrive il pulsante quando ✕ mette il pezzo nello slot.
    pub actions: Vec<String>,
    /// L'avviso quando il pezzo è di un altro personaggio. Assente = non ancora registrato.
    #[serde(default)]
    pub taken: Option<Notice>,
}

impl ForgeScreens {
    pub fn parse(json: &str) -> Result<Self, String> {
        let s: Self = serde_json::from_str(json).map_err(|e| format!("schermate del potenziamento illeggibili: {e}"))?;
        let errors = s.validate();
        if errors.is_empty() { Ok(s) } else { Err(errors.join("\n")) }
    }

    /// `None` = il materiale più grande non è registrato.
    pub fn whole(&self) -> Option<Whole> {
        Some(Whole { experience: self.level.experience.clone(), unit: self.level.largest?, coin: self.coins.id.clone(), per_coin: self.level.per_coin })
    }

    fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        if [&self.open, &self.commit, &self.level.fill].iter().any(|b| *b == "X") {
            errors.push("✕ equipaggia in griglia e conferma negli avvisi: non apre, non riempie e non spende".into());
        }
        if self.commit == self.level.fill || self.commit == self.back {
            errors.push("il tasto che spende è anche un altro".into());
        }
        if self.level.per_coin == 0 || self.level.step == 0 {
            errors.push("level: `per_coin` e `step` sono almeno 1".into());
        }
        errors
    }

    /// Cosa manca per eseguire proprio quest'ordine. Chi scambia e basta non ha bisogno delle schermate che spendono.
    pub fn lacks(&self, order: &Order) -> Result<(), String> {
        self.missing(order.dry, !order.takes.is_empty(), order.only.as_ref().is_none_or(|o| !o.is_empty()))
    }

    /// Cosa manca per eseguire, prima di premere il primo tasto. `takes` = si prendono pezzi di altri; `raises` = si potenzia.
    pub fn missing(&self, dry: bool, takes: bool, raises: bool) -> Result<(), String> {
        let not = |what: &str| Err(format!("non ancora registrato: {what}"));
        if raises && self.source.is_none() {
            return not("da dove il gioco prende i materiali");
        }
        if dry {
            return Ok(());
        }
        match &self.equip {
            _ if raises && !self.confirmed => not("le schermate del potenziamento non sono ancora confermate dal vivo; si può solo provare senza spendere"),
            None => not("come si mette un pezzo nel suo posto"),
            Some(e) if takes && e.taken.is_none() => not("come si prende un pezzo a un altro personaggio"),
            Some(_) => Ok(()),
        }
    }
}

/// Dove si trova il gioco, per quanto ne sa chi preme.
#[derive(Clone, Debug, PartialEq)]
enum At {
    World,
    /// Nella lista dei pezzi di questo personaggio, col cursore in griglia.
    List(String),
    /// Sul potenziamento di questo pezzo, aperto dalla lista di `role`.
    Piece { role: String, gear: Gear },
    /// A metà fra due schermate, dopo un errore.
    Lost,
}

pub struct Forge<'t, 'a, C> {
    tour: &'t mut Tour<'a, C>,
    screens: &'t ForgeScreens,
    /// Dalla lista di chi si guardano i pezzi (id).
    role: String,
    stop: &'t dyn Fn() -> bool,
    at: At,
    /// Le impostazioni dei materiali sono state lette in questo giro.
    checked: bool,
    /// Ciò che si leggeva alla conferma: subito prima del tasto deve essere uguale.
    ready: Option<(Act, Vec<String>)>,
}

impl<'t, 'a, C: Console> Forge<'t, 'a, C> {
    pub fn new(tour: &'t mut Tour<'a, C>, screens: &'t ForgeScreens, role: &str, stop: &'t dyn Fn() -> bool) -> Self {
        Self { tour, screens, role: role.to_owned(), stop, at: At::World, checked: false, ready: None }
    }

    /// Torna al mondo, se si sa dove si è.
    pub fn leave(&mut self) -> Result<(), String> {
        self.shut()?;
        if self.at == At::World {
            return Ok(());
        }
        self.at = At::Lost;
        let gear = &self.tour.screens.gear;
        self.column()?;
        self.tour.follow(&gear.close)?;
        let tabs = &self.tour.screens.tabs;
        let here = tabs.iter().position(|t| *t == gear.tab).unwrap_or(0);
        for tab in tabs[..here].iter().rev() {
            self.tour.go(&self.tour.screens.previous_tab, "la scheda precedente", tab)?;
        }
        self.tour.follow(&self.tour.screens.leave)?;
        self.at = At::World;
        Ok(())
    }

    /// Dalla griglia alla colonna degli slot: il cursore torna su quello da cui si era entrati, non per forza il primo. Rende quale.
    fn column(&mut self) -> Result<usize, String> {
        let screens = self.tour.screens;
        let (gear, stock) = (&screens.gear, screens.stock.as_ref().ok_or("questo gioco non ha la lista dei pezzi")?);
        let [step] = &gear.open[stock.enter..] else {
            self.tour.follow(&gear.open[stock.enter..])?;
            return Ok(0);
        };
        self.tour.reach(&step.button, &step.expect, &gear.slots)?.ok_or_else(|| format!("«{}»: il cursore non è su nessuno slot", step.expect))
    }

    /// Dal potenziamento alla lista. Con dei materiali inseriti li toglie prima.
    fn shut(&mut self) -> Result<(), String> {
        let role = match &self.at {
            At::Lost => return Err("non so più in che schermata è il gioco: non premo altro".into()),
            At::World | At::List(_) => return Ok(()),
            At::Piece { role, .. } => role.clone(),
        };
        self.dismissed()?;
        self.emptied()?;
        self.at = At::Lost;
        let s = self.tour.screens.stock.as_ref().ok_or("questo gioco non ha la lista dei pezzi")?;
        for _ in 0..PRESSES {
            // Un ◯ di troppo uscirebbe dalla lista: si ripreme solo se il titolo è ancora quello.
            self.tour.console.press(&self.screens.back, "si torna alla lista")?;
            let mut inside = true;
            for _ in 0..LATE {
                self.tour.console.wait(BEAT);
                inside = self.titled()?.is_some();
                if !inside && self.tour.cell(s)?.is_some() {
                    self.at = At::List(role);
                    return Ok(());
                }
            }
            if !inside {
                return Err("chiuso il potenziamento, il cursore non è in griglia".into());
            }
        }
        Err("il potenziamento non si chiude".into())
    }

    /// Porta alla lista di `role`.
    fn list(&mut self, role: &str) -> Result<(), String> {
        self.shut()?;
        if self.at == At::List(role.to_owned()) {
            return Ok(());
        }
        self.leave()?;
        let name = self.tour.catalog.roles.iter().find(|r| r.id == role).map(|r| r.name.clone()).ok_or_else(|| format!("«{role}» non è nel catalogo"))?;
        let screens = self.tour.screens;
        let s = screens.stock.as_ref().ok_or("questo gioco non ha la lista dei pezzi")?;
        self.at = At::Lost;
        self.tour.enter()?;
        let mut seen: Vec<String> = Vec::new();
        loop {
            let mut now = self.tour.who(seen.last())?;
            if now.is_none() {
                self.tour.console.press(&screens.next_role, "il personaggio seguente")?;
                now = self.tour.who(seen.last())?;
            }
            let Some((written, known)) = now.filter(|n| !seen.contains(&n.0)) else {
                // Si è comunque su una prima scheda: da lì si esce.
                self.tour.follow(&screens.leave)?;
                self.at = At::World;
                return Err(format!("{name} non è fra i personaggi"));
            };
            if known.is_some_and(|k| k.0 == role) {
                break;
            }
            seen.push(written);
            self.tour.console.press(&screens.next_role, "il personaggio seguente")?;
        }
        let here = screens.tabs.iter().position(|t| *t == screens.gear.tab).unwrap_or(0);
        for tab in &screens.tabs[1..=here] {
            self.tour.go(&screens.next_tab, tab, tab)?;
        }
        self.tour.follow(&screens.gear.open[..s.enter])?;
        self.at = At::List(role.to_owned());
        Ok(())
    }

    /// Guarda i pezzi con slot, set e principale di `gear` finché `take` non ne vuole uno: il cursore resta lì. `Ok(None)` = visti tutti.
    fn search(&mut self, role: &str, gear: &Gear, take: &mut dyn FnMut(&Gear) -> bool) -> Result<Option<(Gear, Zone)>, String> {
        self.list(role)?;
        let s = self.tour.screens.stock.as_ref().ok_or("questo gioco non ha la lista dei pezzi")?;
        let ask = Ask { slot: gear.slot.clone(), set: gear.set.clone(), mains: vec![gear.main.clone()], subs: vec![], name: Some(gear.name.clone()) };
        let (mut out, mut hit, stop) = (Stock { ask: ask.clone(), gear: Vec::new(), doubts: Vec::new(), complete: false }, None, self.stop);
        self.at = At::Lost;
        let hero = self.tour.is_hero(role);
        self.tour.find(s, &ask, &mut false, &mut out, &mut |tour, zone, seen, _, _| {
            if hero && seen.equipped_by.as_ref().zip(tour.player.as_ref()).is_some_and(|(by, player)| read::contains(by, player)) {
                seen.equipped_by = Some(role.to_owned());
            }
            if stop() {
                return Ok(ControlFlow::Break(()));
            }
            if take(seen) {
                hit = Some((seen.clone(), zone));
                return Ok(ControlFlow::Break(()));
            }
            Ok(ControlFlow::Continue(()))
        })?;
        self.at = At::List(role.to_owned());
        match hit {
            Some(hit) => Ok(Some(hit)),
            None if stop() => Err("fermato".into()),
            None if out.complete && out.doubts.is_empty() => Ok(None),
            None => Err(format!("«{}» non si trova, e la lista non si è letta tutta: {:?}", gear.name, out.doubts)),
        }
    }

    /// Il pezzo com'è adesso: uguale a `gear`, o lo stesso cresciuto se ce n'è uno solo. Il cursore resta sulla sua casella.
    fn locate(&mut self, gear: &Gear) -> Result<Gear, String> {
        let role = self.role.clone();
        let mut grown: Vec<Gear> = Vec::new();
        let exact = self.search(&role, gear, &mut |g| {
            if same(g, gear) && g.equipped_by == gear.equipped_by {
                return true;
            }
            let more = |g: &Gear| gear.subs.iter().all(|s| g.subs.iter().any(|n| n.stat == s.stat && n.value >= s.value));
            if g.name == gear.name && g.rarity == gear.rarity && g.equipped_by == gear.equipped_by && g.level >= gear.level && more(g) {
                grown.push(g.clone());
            }
            false
        })?;
        if let Some((found, _)) = exact {
            return Ok(found);
        }
        let [one] = &grown[..] else {
            return Err(format!("«{}» +{} non è più nella lista com'era ({} pezzi che potrebbero essere lui): va riletto", gear.name, gear.level, grown.len()));
        };
        self.search(&role, gear, &mut |g| same(g, one))?.map(|f| f.0).ok_or_else(|| format!("«{}» è sparito dalla lista", gear.name))
    }

    /// Apre il potenziamento di `gear`, se non lo è già, e dice com'è adesso.
    fn open(&mut self, gear: &Gear) -> Result<Gear, String> {
        if let At::Piece { gear: here, .. } = &self.at {
            if here.id == gear.id {
                return Ok(here.clone());
            }
        }
        let mut found = self.locate(gear)?;
        found.id.clone_from(&gear.id);
        let role = self.role.clone();
        self.at = At::Lost;
        for _ in 0..PRESSES {
            self.tour.console.press(&self.screens.open, "si apre il potenziamento del pezzo")?;
            // Sul potenziamento lo stesso tasto spende: prima di ripremere si aspetta oltre il ritardo peggiore.
            for _ in 0..LATE {
                self.tour.console.wait(BEAT);
                if self.titled()?.is_some() {
                    self.at = At::Piece { role, gear: found.clone() };
                    self.ready = None;
                    let now = self.state(&found)?;
                    if !same(&now, &found) {
                        return Err(format!("si è aperto un pezzo diverso da «{}»", gear.name));
                    }
                    return Ok(found);
                }
            }
        }
        Err("il potenziamento non si apre".into())
    }

    fn look(&mut self, zone: Zone) -> Result<String, String> {
        Ok(text(&self.tour.console.look(&[zone])?.remove(0)))
    }

    /// La schermata aperta: `Some(true)` = quella delle secondarie. `None` = nessuna delle due.
    fn titled(&mut self) -> Result<Option<bool>, String> {
        let title = self.look(self.screens.title)?;
        if self.screens.reveal.as_ref().is_some_and(|r| read::contains(&title, &r.title)) {
            return Ok(Some(true));
        }
        Ok(read::contains(&title, &self.screens.level.title).then_some(false))
    }

    fn said(&mut self, sign: &Sign) -> Result<bool, String> {
        Ok(read::contains(&self.look(sign.zone)?, &sign.text))
    }

    /// Passa fra livello e secondarie.
    fn turn(&mut self, reveal: bool) -> Result<(), String> {
        for _ in 0..=PRESSES {
            let mut now = None;
            // Un tasto in ritardo più uno nuovo porterebbero a una scheda più in là.
            for _ in 0..LATE {
                now = self.titled()?;
                if now == Some(reveal) {
                    return Ok(());
                }
                self.tour.console.wait(BEAT);
            }
            let Some(now) = now else { return Err("non vedo la schermata del potenziamento".into()) };
            let screen = self.screens.reveal.as_ref().ok_or("questo gioco non ha la schermata delle secondarie")?;
            self.tour.console.press(if now { &screen.back } else { &screen.go }, "l'altra scheda del potenziamento")?;
        }
        Err("la scheda del potenziamento non cambia".into())
    }

    /// Toglie i materiali inseriti, se ce ne sono.
    fn emptied(&mut self) -> Result<(), String> {
        if self.titled()? != Some(false) {
            return Ok(());
        }
        let level = &self.screens.level;
        for _ in 0..PRESSES {
            let mut written = String::new();
            for _ in 0..TRIES {
                written = self.look(level.filled)?;
                if read::contains(&written, &level.empty_text) {
                    return Ok(());
                }
                if read::contains(&written, &level.full_text) {
                    break;
                }
                self.tour.console.wait(BEAT);
            }
            if !read::contains(&written, &level.full_text) {
                return Err(format!("non so se ci sono materiali inseriti («{written}»)"));
            }
            self.tour.console.press(&level.fill, "toglie i materiali inseriti")?;
            for _ in 0..LATE {
                self.tour.console.wait(BEAT);
                if read::contains(&self.look(level.filled)?, &level.empty_text) {
                    return Ok(());
                }
            }
        }
        Err("i materiali inseriti non si tolgono".into())
    }

    /// Il pezzo aperto, riletto qui: nome, livello, principale e secondarie. Set, slot e chi lo indossa sono quelli della lista.
    fn state(&mut self, known: &Gear) -> Result<Gear, String> {
        self.emptied()?;
        let reveal = self.titled()?.ok_or("non vedo la schermata del potenziamento")?;
        let s = self.screens;
        let (main, subs) = match &s.reveal {
            Some(r) if reveal => (r.main, r.subs),
            _ => (s.level.main, s.level.subs),
        };
        let mut last: Option<Gear> = None;
        let mut why = String::new();
        for _ in 0..TRIES * 2 {
            self.tour.console.wait(BEAT);
            let mut lines = self.tour.console.look(&[s.name, s.level.line, main, subs])?;
            let (subs, main, line, name) = (lines.pop().unwrap_or_default(), lines.pop().unwrap_or_default(), lines.pop().unwrap_or_default(), lines.pop().unwrap_or_default());
            let now = if reveal { Ok(known.level) } else { self.levels(&line).and_then(|l| if let [level] = l[..] { Ok(level as u32) } else { Err(format!("livello: {l:?}")) }) };
            let now = now.and_then(|level| self.piece(known, level, name, &main, &subs));
            match now {
                Ok(now) if last.as_ref() == Some(&now) => return Ok(now),
                Ok(now) => last = Some(now),
                Err(e) => (last, why) = (None, e),
            }
        }
        Err(format!("«{}» non si legge nella schermata del potenziamento: {why}", known.name))
    }

    /// I numeri dopo un «+» della riga del livello, da sinistra.
    fn levels(&self, line: &[Line]) -> Result<Vec<u64>, String> {
        let written = read::rows(line).iter().map(|r| read::joined(r)).collect::<Vec<_>>().join(" ");
        written.split('+').skip(1).map(|part| leading(part).ok_or_else(|| format!("riga del livello non letta: «{written}»"))).collect()
    }

    fn piece(&self, known: &Gear, level: u32, name: Vec<Line>, main: &[Line], subs: &[Line]) -> Result<Gear, String> {
        let g = &self.tour.screens.gear;
        let (subs, pending) = cut(subs, &g.subs_end, &g.subs_ignore, &g.subs_pending);
        let mut head = name;
        head.push(Line { text: format!("+{level}"), rect: [0.0, 1000.0, 40.0, 16.0] });
        let seen = read::gear(self.tour.profile, self.tour.catalog, GearLines { head: &head, main, subs: &subs }, Some(known.rarity));
        let fine = |d: &Doubt| match d {
            Doubt::Missing { field } | Doubt::Ambiguous { field, .. } => matches!(field, Field::Set | Field::Slot),
            Doubt::SubCount { read, expected } => read + pending == *expected,
            _ => false,
        };
        if let Some(d) = seen.doubts.iter().find(|d| !fine(d)) {
            return Err(format!("{d:?}"));
        }
        if seen.name.as_ref() != Some(&known.name) || seen.main.as_ref() != Some(&known.main) {
            return Err(format!("si legge {:?} {:?}", seen.name, seen.main));
        }
        Ok(Gear { level, subs: seen.subs, ..known.clone() })
    }

    /// Chiude la schermata dell'esito, finché c'è.
    fn dismissed(&mut self) -> Result<(), String> {
        for _ in 0..PRESSES {
            let mut shown = false;
            for _ in 0..LATE {
                if self.titled()?.is_some() {
                    return Ok(());
                }
                shown = self.said(&self.screens.next)?;
                if shown {
                    break;
                }
                self.tour.console.wait(BEAT);
            }
            let done = self.look(self.screens.done)?;
            if !shown || !self.screens.done_texts.iter().any(|t| read::contains(&done, t)) {
                return Err(format!("dopo il tasto vedo una schermata che non conosco («{done}»)"));
            }
            self.tour.console.press("X", "chiude la schermata dell'esito, che mostra cosa è già successo")?;
            // Sotto, ✕ apre la scelta dei materiali: si ripreme solo se dopo il ritardo peggiore l'esito è ancora lì.
            for _ in 0..LATE {
                self.tour.console.wait(BEAT);
                if !self.said(&self.screens.next)? {
                    break;
                }
            }
        }
        Err("la schermata dell'esito non si chiude".into())
    }

    /// I materiali vengono solo dagli oggetti: lo dicono le impostazioni del gioco, lette una volta per giro.
    fn sourced(&mut self) -> Result<(), String> {
        if self.checked {
            return Ok(());
        }
        let source = self.screens.source.as_ref().ok_or("non ancora registrato: da dove il gioco prende i materiali")?;
        let open = |f: &mut Self, button: &str, wanted: bool| -> Result<(), String> {
            for _ in 0..PRESSES {
                f.tour.console.press(button, "le impostazioni dei materiali")?;
                for _ in 0..LATE {
                    f.tour.console.wait(BEAT);
                    if f.said(&source.title)? == wanted {
                        return Ok(());
                    }
                }
            }
            Err("le impostazioni dei materiali non rispondono".into())
        };
        open(self, &source.open, true)?;
        self.tour.console.wait(BEAT * 4);
        let lit = crate::tour::lamp(&source.chosen, &self.tour.console.pixels(source.chosen.zone)?);
        let right = self.said(&source.wanted)? && lit == Some(true);
        open(self, &source.close, false)?;
        if !right {
            return Err(format!("nelle impostazioni del gioco non è scelto «{}»: potrebbe consumare dei pezzi", source.wanted.text));
        }
        self.checked = true;
        Ok(())
    }

    fn materials(&mut self, count: u64) -> Result<Materials, String> {
        let level = &self.screens.level;
        let at = |[x, y, w, h]: Zone, n: u64| [x + level.step * n as u32, y, w, h];
        // La lista a schermo ne mostra quattro: oltre, non si vedono uno per uno.
        if !(1..=4).contains(&count) {
            return Ok(Materials::Unknown);
        }
        for n in 0..count {
            let amount = self.tour.steady(at(level.amount, n))?;
            // I pezzi portano «+livello» dove gli oggetti portano quanti sono.
            if amount.starts_with('+') {
                return Ok(Materials::Gear);
            }
            if pile(&amount).is_none() || !self.item(at(level.icon, n))? {
                return Ok(Materials::Unknown);
            }
        }
        // Una casella piena in più di quelle contate: il conto è sbagliato.
        Ok(if count < 4 && self.item(at(level.icon, count))? { Materials::Unknown } else { Materials::Items })
    }

    fn item(&mut self, zone: Zone) -> Result<bool, String> {
        let gray = image::DynamicImage::ImageLuma8(image::imageops::grayscale(&self.tour.console.pixels(zone)?)).into_rgb8();
        let print = crate::print_of(&gray);
        Ok(self.screens.level.items.iter().any(|i| likeness(i, &print) < SAME_MATERIAL))
    }

    /// Ciò che si legge alla conferma, in ordine: titolo, costo, pulsante, poi riga del livello o tentativi.
    fn terms(&mut self, act: Act) -> Result<Vec<String>, String> {
        let s = self.screens;
        let mut zones = vec![s.title, s.cost, s.action];
        match (act, &s.reveal) {
            (Act::Reveal, Some(r)) => zones.extend([r.attempts, r.item.zone]),
            _ => zones.extend([s.level.line, s.level.count, s.level.filled]),
        }
        zones.push(s.coins.zone);
        let seen = self.tour.console.look(&zones)?;
        Ok(seen.iter().map(|l| read::rows(l).iter().map(|r| read::joined(r)).collect::<Vec<_>>().join(" ")).collect())
    }

    /// [`Forge::terms`] e ciò che vogliono dire, quando due letture di fila coincidono.
    fn quote(&mut self, act: Act, level: u32) -> Result<(Vec<String>, Quote), String> {
        let (mut last, mut why) = (Vec::new(), String::new());
        for _ in 0..TRIES * 2 {
            self.tour.console.wait(BEAT);
            let now = self.terms(act)?;
            if now == last {
                match self.understood(act, level, &now) {
                    Ok(quote) => return Ok((now, quote)),
                    Err(e) => why = e,
                }
            }
            last = now;
        }
        Err(format!("la conferma non si legge: {why}"))
    }

    fn understood(&self, act: Act, level: u32, terms: &[String]) -> Result<Quote, String> {
        let s = self.screens;
        let need = |what: &str, n: Option<u64>| n.ok_or_else(|| format!("{what} in {terms:?}"));
        let coins = need("costo", trailing(&terms[1]))?;
        let mut owned = Cost::from([(s.coins.id.clone(), need("monete", trailing(terms.last().map_or("", |t| t)))?)]);
        let mut cost = Cost::from([(s.coins.id.clone(), coins)]);
        let action = if act == Act::Reveal { s.reveal.as_ref().map_or("", |r| &r.action) } else { &s.level.action };
        if !read::same(terms[2].trim_start_matches(|c: char| !c.is_alphabetic()), action) {
            return Err(format!("sul pulsante c'è «{}»", terms[2]));
        }
        if let (Act::Reveal, Some(r)) = (act, &s.reveal) {
            if trailing(&terms[3]) != Some(1) {
                return Err(format!("i tentativi non sono uno: «{}»", terms[3]));
            }
            let (had, asked) = terms[4].split_once('/').ok_or_else(|| format!("«{}» non è posseduti/chiesti", terms[4]))?;
            owned.insert(r.item.id.clone(), need("posseduti", trailing(had))?);
            cost.insert(r.item.id.clone(), need("chiesti", leading(asked))?);
            return Ok(Quote { cost, owned, materials: Materials::Items, to: level });
        }
        let line = [Line { text: terms[3].clone(), rect: [0.0, 0.0, 300.0, 16.0] }];
        let [from, to, experience] = self.levels(&line)?[..] else { return Err(format!("riga del livello «{}»", terms[3])) };
        if from != u64::from(level) {
            return Err(format!("il pezzo è a +{from}, non a +{level}"));
        }
        if coins * s.level.per_coin != experience {
            return Err(format!("{experience} di esperienza e {coins} monete non tornano fra loro"));
        }
        cost.insert(s.level.experience.clone(), experience);
        Ok(Quote { cost, owned, materials: Materials::Unknown, to: to as u32 })
    }

    /// Un avviso: si conferma solo se il testo è quello atteso e il cursore è sulla conferma.
    fn agree(&mut self, notice: &Notice, expect: &str) -> Result<(), String> {
        for _ in 0..PRESSES {
            self.tour.console.wait(BEAT * 4);
            if !self.said(&notice.text)? {
                let written = self.look(notice.text.zone)?;
                return Err(format!("avviso che non conosco: «{written}»"));
            }
            self.tour.choose(notice.cursor, expect)?;
            for _ in 0..LATE {
                self.tour.console.wait(BEAT);
                if !self.said(&notice.title)? {
                    return Ok(());
                }
            }
        }
        Err("l'avviso non si chiude".into())
    }
}

impl<C: Console> Hands for Forge<'_, '_, C> {
    fn read(&mut self, gear: &Gear) -> Result<Gear, String> {
        match &self.at {
            At::Piece { gear: here, role } if here.id == gear.id => {
                let (role, here) = (role.clone(), here.clone());
                self.dismissed()?;
                let now = self.state(&here)?;
                self.at = At::Piece { role, gear: now.clone() };
                Ok(now)
            }
            _ => self.open(gear),
        }
    }

    fn grown(&mut self, gear: &Gear, act: Act) -> Result<Gear, String> {
        let (level, subs) = if let Act::Level(to) = act { (to, gear.subs.len()) } else { (gear.level, gear.subs.len() + 1) };
        let (role, mut found) = (self.role.clone(), Vec::new());
        self.search(&role, gear, &mut |g| {
            let kept = gear.subs.iter().all(|s| g.subs.contains(s));
            if g.name == gear.name && g.rarity == gear.rarity && g.equipped_by == gear.equipped_by && g.level == level && g.subs.len() >= subs && kept {
                found.push(g.clone());
            }
            false
        })?;
        if found.len() == 1 { Ok(found.remove(0)) } else { Err(format!("«{}»: {} pezzi potrebbero essere quello potenziato", gear.name, found.len())) }
    }

    fn offer(&mut self, gear: &Gear, act: Act) -> Result<Offer, String> {
        self.ready = None;
        let here = self.open(gear)?;
        if !same(&here, gear) {
            return Err(format!("«{}» non è più come prima", gear.name));
        }
        if act == Act::Reveal {
            self.turn(true)?;
            let (terms, quote) = self.quote(act, gear.level)?;
            self.ready = Some((act, terms));
            return Ok(Offer::Ready(quote));
        }
        self.turn(false)?;
        self.sourced()?;
        self.emptied()?;
        let level = &self.screens.level;
        let mut full = false;
        'press: for _ in 0..PRESSES {
            self.tour.console.press(&level.fill, "mette i materiali fino al livello seguente: non spende")?;
            for _ in 0..LATE {
                self.tour.console.wait(BEAT);
                let seen = self.tour.console.look(&[level.filled, level.short.zone])?;
                full = read::contains(&text(&seen[0]), &level.full_text);
                if full {
                    break 'press;
                }
                if read::contains(&text(&seen[1]), &level.short.text) {
                    return Ok(Offer::Short);
                }
            }
        }
        if !full {
            return Err("i materiali non si inseriscono".into());
        }
        let (terms, mut quote) = self.quote(act, gear.level)?;
        let count = terms[4].split_once('(').and_then(|c| leading(c.1)).unwrap_or(0);
        quote.materials = self.materials(count)?;
        self.ready = Some((act, terms));
        Ok(Offer::Ready(quote))
    }

    fn commit(&mut self) -> Result<(), String> {
        let (act, terms) = self.ready.take().ok_or("nessuna conferma pronta")?;
        let mut now = self.terms(act)?;
        for _ in 0..TRIES {
            if now == terms {
                break;
            }
            self.tour.console.wait(BEAT);
            now = self.terms(act)?;
        }
        if now != terms {
            return Err(format!("la conferma è cambiata prima del tasto, non premo: {now:?} invece di {terms:?}"));
        }
        self.tour.console.press(&self.screens.commit, "potenzia il pezzo al costo appena letto")?;
        let s = self.screens;
        for _ in 0..LATE {
            self.tour.console.wait(BEAT);
            if let Some(notice) = &s.notice {
                if self.said(&notice.title)? {
                    self.agree(notice, "conferma: l'esperienza che avanza torna come oggetti")?;
                }
            }
            if self.said(&s.next)? {
                return Ok(());
            }
        }
        // Niente è cambiato: lo dirà la rilettura.
        Ok(())
    }

    fn owned(&mut self) -> Result<Cost, String> {
        let s = self.screens;
        let mut owned = Cost::from([(s.coins.id.clone(), trailing(&self.tour.steady(s.coins.zone)?).ok_or("le monete non si leggono")?)]);
        // Scoperte tutte le secondarie, la schermata non dice più quanti oggetti restano.
        if let Some(r) = s.reveal.as_ref().filter(|_| matches!(self.titled(), Ok(Some(true)))) {
            if let Some(left) = self.tour.steady(r.item.zone)?.split_once('/').and_then(|p| trailing(p.0)) {
                owned.insert(r.item.id.clone(), left);
            }
        }
        Ok(owned)
    }

    fn back(&mut self) -> Result<(), String> {
        self.ready = None;
        self.emptied()
    }

    fn equip(&mut self, m: &Move, gear: &Gear) -> Result<(), String> {
        let e = self.screens.equip.as_ref().ok_or("non ancora registrato: come si mette un pezzo nel suo posto")?;
        let taken = match &m.from {
            Some(_) => Some(e.taken.as_ref().ok_or("non ancora registrato: come si prende un pezzo a un altro personaggio")?),
            None => None,
        };
        self.list(&m.role)?;
        let screens = self.tour.screens;
        let (g, s) = (&screens.gear, screens.stock.as_ref().ok_or("questo gioco non ha la lista dei pezzi")?);
        self.at = At::Lost;
        let mut here = self.column()?;
        let slot = match &m.replaces {
            // I pezzi indossati si chiamano «personaggio/posto».
            Some(id) => id.strip_prefix(&format!("{}/", m.role)).and_then(|n| n.parse::<usize>().ok()).and_then(|n| n.checked_sub(1)),
            None => self.tour.vacant()?.first().copied(),
        };
        let slot = slot.filter(|n| *n < g.slots.len()).ok_or_else(|| format!("non so in che posto va «{}»: il personaggio va riletto", gear.name))?;
        if here > slot {
            // La colonna si sa percorrere solo in avanti: riaprendola si riparte dal primo.
            self.tour.follow(&g.close[..1])?;
            self.tour.follow(&g.open[1..s.enter])?;
            here = self.column()?;
        }
        if here > slot {
            return Err(format!("il cursore è sullo slot {} e non torna al {}", here + 1, slot + 1));
        }
        for cursor in &g.slots[here + 1..=slot] {
            self.tour.point(&Press { button: g.next.clone(), expect: "lo slot seguente".into(), until: None, cursor: Some(*cursor), shows: None, from: None, needs: None })?;
        }
        let mut inside = false;
        for _ in 0..PRESSES {
            self.tour.console.press(&e.grid, "dallo slot alla griglia")?;
            for _ in 0..TRIES {
                self.tour.console.wait(BEAT);
                inside = self.tour.cell(s)?.is_some();
                if inside {
                    break;
                }
            }
            if inside {
                break;
            }
        }
        if !inside {
            return Err("dallo slot non si torna in griglia".into());
        }
        self.at = At::List(m.role.clone());
        let (_, zone) = self.search(&m.role, gear, &mut |g| same(g, gear) && g.equipped_by == m.from)?.ok_or_else(|| format!("«{}» non è nella lista", gear.name))?;
        let action = self.tour.steady(g.action)?;
        if !e.actions.iter().any(|a| read::contains(&action, a)) {
            return Err(format!("sul pulsante c'è «{action}»: non premo"));
        }
        self.at = At::Lost;
        self.tour.choose(zone, &format!("mette «{}» nel posto scelto", gear.name))?;
        if let Some(notice) = taken {
            for _ in 0..LATE {
                self.tour.console.wait(BEAT);
                if self.said(&notice.title)? {
                    self.agree(notice, "prende il pezzo all'altro personaggio, come deciso nell'ordine")?;
                    break;
                }
            }
        } else {
            self.tour.console.wait(BEAT * LATE as u32);
        }
        if self.tour.cell(s)?.is_none() {
            return Err("dopo ✕ il cursore non è in griglia".into());
        }
        self.at = At::List(m.role.clone());
        Ok(())
    }

    fn wearer(&mut self, m: &Move, gear: &Gear) -> Result<Option<String>, String> {
        let mut others: Vec<Option<String>> = Vec::new();
        let role = &m.role;
        let hit = self.search(role, gear, &mut |g| {
            let twin = same(g, gear);
            let here = twin && g.equipped_by.as_ref() == Some(role);
            if twin && !here {
                others.push(g.equipped_by.clone());
            }
            here
        })?;
        if hit.is_some() {
            return Ok(Some(role.clone()));
        }
        // Di due pezzi uguali conta quello che l'ordine si aspetta.
        let at = others.iter().position(|o| *o == m.from).unwrap_or(0);
        if others.is_empty() { Err(format!("«{}» non è nella lista", gear.name)) } else { Ok(others.swap_remove(at)) }
    }
}

/// Com'è andato un ordine.
pub struct Carried {
    pub end: End,
    pub journal: Journal,
    pub inventory: Inventory,
    /// Ciò che non è riuscito dopo la fine: uscire dalle schermate, rileggere chi ha cambiato pezzi.
    pub left: Option<String>,
    /// Il totale del personaggio dell'ordine, riletto dopo.
    pub total: Option<Stats>,
}

/// Porta avanti un ordine dal mondo al mondo, poi rilegge i personaggi a cui ha cambiato dei pezzi.
pub fn carry_out<C: Console, D: Desk>(tour: &mut Tour<C>, screens: &ForgeScreens, judge: Judge, desk: D, stop: &dyn Fn() -> bool, inventory: Inventory, journal: Journal) -> Result<Carried, String> {
    let order = &journal.order;
    screens.lacks(order)?;
    let already = journal.moved.len();
    let role = order.role.clone();
    let mut run = Run { judge, hands: Forge::new(tour, screens, &role, stop), desk, inventory, journal };
    let end = run.run();
    let (mut left, mut total) = (run.hands.leave().err(), None);
    let Run { mut desk, mut inventory, journal, .. } = run;
    let changed: BTreeSet<&String> = journal.moved[already..].iter().map(|m| &m.to.role).collect();
    let names: Vec<String> = tour.catalog.roles.iter().filter(|r| changed.contains(&r.id)).map(|r| r.name.clone()).collect();
    if left.is_none() && !names.is_empty() && !stop() && journal.moves.is_empty() {
        let read = tour.run(&names, &mut |report| {
            if report.role.id == journal.order.role {
                total.clone_from(&report.total);
            }
            merge(&mut inventory, &report);
        });
        left = read.and_then(|_| desk.save(&journal, &inventory)).err();
    }
    Ok(Carried { end, journal, inventory, left, total })
}

/// Il numero in testa, con le sole cifre: «5 0/400» → 5.
fn leading(text: &str) -> Option<u64> {
    let text = text.trim_start();
    text[..text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len())].parse().ok()
}

/// Il numero in coda: l'icona accanto può diventare una lettera («Cost ® 500»).
fn trailing(text: &str) -> Option<u64> {
    let text = text.trim_end();
    text[text.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |at| at + text[at..].chars().next().map_or(1, char::len_utf8))..].parse().ok()
}
