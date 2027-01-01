//! I piani automatici com'è impostato il gioco: per ogni set quanti ce ne sono e quante principali tengono. Sola lettura.
//!
//! L'editor di un piano sta in [`crate::planfill`]: qui non c'è nessun tasto che lo apra.

use std::collections::BTreeMap;
use std::time::Duration;

use ludus_gear::read::{contains, joined, rows, same};
use serde::{Deserialize, Serialize};

use crate::screens::{Lamp, Sign, Zone};
use crate::shelf::{Frame, Go};
use crate::tour::{lamp, text, Console, PRESSES};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanScreens {
    pub size: [u32; 2],
    pub tap_ms: u32,
    /// Dal gioco alla schermata dei piani, e ritorno.
    pub enter: Vec<Go>,
    pub leave: Vec<Go>,
    /// La scritta che c'è solo in questa schermata. Le schermate accanto fondono e rifanno i pezzi: se sparisce ci si ferma.
    pub title: Sign,
    /// Il tasto che porta dalla colonna delle schermate all'elenco dei set.
    pub into: String,
    /// Dove sta scritto di quale set è il piano mostrato, e le parole che seguono il nome.
    pub set: Sign,
    /// L'elenco dei set, uno per riga: «Nome (2)».
    pub list: Zone,
    /// Slot → dove il gioco scrive quanti pezzi del set si hanno. Solo quelli che si vedono senza scorrere.
    #[serde(rename = "kept")]
    pub counts: BTreeMap<String, Zone>,
    /// Lo scarto automatico sotto la rarità massima.
    pub junk: Lamp,
    #[serde(default)]
    pub editor: Option<crate::planfill::Editor>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Listed {
    pub set: String,
    /// Quanti pezzi del set si hanno, in tutto e per slot: il numero accanto al nome non conta i piani (visto il 31/12).
    /// `None` = non letto, che non è zero.
    pub owned: Option<u32>,
    pub by_slot: BTreeMap<String, Option<u32>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Survey {
    pub junk: Option<bool>,
    pub sets: Vec<Listed>,
}

/// Set nell'elenco prima di dire che gira in tondo senza che ce ne si accorga.
const SETS: usize = 80;
/// I passi di `enter` e `leave` si confermano dai testi e dalla freccia: nessun riquadro.
const NO_FRAME: Frame = Frame { color: [0; 3], near: 0, to: None };

impl PlanScreens {
    pub fn parse(json: &str) -> Result<Self, String> {
        let s: Self = serde_json::from_str(json).map_err(|e| format!("piani: schermate illeggibili: {e}"))?;
        let errors = s.validate();
        if errors.is_empty() { Ok(s) } else { Err(errors.join("\n")) }
    }

    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        let steps = || self.enter.iter().chain(&self.leave);
        let mut zones = vec![self.title.zone, self.set.zone, self.list, self.junk.zone];
        zones.extend(self.counts.values().chain(steps().flat_map(|g| [g.arrow.as_ref(), g.shows.as_ref().map(|s| &s.zone), g.needs.as_ref().map(|s| &s.zone)]).flatten()));
        for [x, y, w, h] in zones {
            if w == 0 || h == 0 || x + w > self.size[0] || y + h > self.size[1] {
                errors.push(format!("zona [{x}, {y}, {w}, {h}] fuori da {}×{}", self.size[0], self.size[1]));
            }
        }
        if steps().any(|g| g.cursor.is_some() || (g.arrow.is_none() && g.shows.is_none())) {
            errors.push("ogni tasto dice cosa si vede dopo (`arrow` o `shows`)".into());
        }
        errors.extend(crate::shelf::unguarded(&self.enter));
        // Dopo l'unico ✕, quello che entra, ci si sposta soltanto: △, □, R2, L1 e il touchpad qui cambiano o cancellano piani.
        let entered = self.enter.iter().position(|g| g.button == "X").unwrap_or(self.enter.len());
        if entered == 0 || self.enter.get(entered - 1).is_some_and(|g| g.arrow.is_none()) {
            errors.push("✕ senza un cursore visto subito prima".into());
        }
        let moves = |b: &String| ["RT", "LT", "DN", "UP"].contains(&b.as_str());
        let inside = self.enter.iter().skip(entered + 1).map(|g| &g.button).chain([&self.into]);
        errors.extend(inside.filter(|b| !moves(b)).map(|b| format!("{b} dentro la schermata: solo croci")));
        errors.extend(self.leave.iter().filter(|g| g.button != "O").map(|g| format!("leave: {} non è ◯", g.button)));
        errors.extend(self.editor.iter().flat_map(|e| e.validate(self.size)));
        errors
    }

    /// Entra e scorre l'elenco fino al set, senza aprire nulla.
    pub(crate) fn reach(&self, console: &mut impl Console, set: &str) -> Result<(), String> {
        NO_FRAME.follow(self.size, console, &self.enter)?;
        console.press(&self.into, "il fuoco va all'elenco dei set")?;
        console.wait(Duration::from_millis(500));
        let (mut first, mut before, mut still): (Option<String>, _, _) = (None, String::new(), 0);
        for _ in 0..SETS {
            match self.shown(console, &before)? {
                Some(name) if same(&name, set) => return Ok(()),
                Some(name) if first.as_ref().is_some_and(|f| same(f, &name)) => break,
                Some(name) => {
                    first.get_or_insert_with(|| name.clone());
                    (before, still) = (name, 0);
                }
                None if still == PRESSES => break,
                None => still += 1,
            }
            console.press("DN", "il set seguente")?;
        }
        Err(format!("«{set}» non è nell'elenco dei piani"))
    }

    /// Entra, scorre tutti i set, esce.
    pub fn survey(&self, console: &mut impl Console) -> Result<Survey, String> {
        NO_FRAME.follow(self.size, console, &self.enter)?;
        let junk = lamp(&self.junk, &console.pixels(self.junk.zone)?);
        let mut sets: Vec<Listed> = Vec::new();
        self.scroll(console, &mut |s, console, name| {
            sets.push(s.listed(console, name)?);
            Ok(())
        })?;
        Ok(Survey { junk, sets })
    }

    /// Entra, si ferma su ogni set dell'elenco, esce.
    pub(crate) fn each<C: Console>(&self, console: &mut C, act: &mut dyn FnMut(&Self, &mut C, &str) -> Result<(), String>) -> Result<(), String> {
        NO_FRAME.follow(self.size, console, &self.enter)?;
        self.scroll(console, act)
    }

    fn scroll<C: Console>(&self, console: &mut C, act: &mut dyn FnMut(&Self, &mut C, &str) -> Result<(), String>) -> Result<(), String> {
        console.press(&self.into, "il fuoco va all'elenco dei set")?;
        console.wait(Duration::from_millis(500));
        let (mut first, mut count): (Option<String>, usize) = (None, 0);
        let (mut before, mut still) = (String::new(), 0);
        while still < PRESSES && count < SETS {
            let Some(name) = self.shown(console, &before)? else {
                // In fondo il tasto non fa nulla; una volta sola può essersi perso.
                still += 1;
                console.press("DN", "il set seguente")?;
                continue;
            };
            still = 0;
            if first.as_ref().is_some_and(|f| same(f, &name)) {
                break;
            }
            act(self, console, &name)?;
            first.get_or_insert_with(|| name.clone());
            count += 1;
            before = name;
            console.press("DN", "il set seguente")?;
        }
        NO_FRAME.follow(self.size, console, &self.leave)?;
        if count < 2 {
            return Err("l'elenco dei set non scorre: il fuoco non ci è arrivato".into());
        }
        Ok(())
    }

    /// Il set mostrato, quando è diverso da `before` e si legge uguale due volte. `None` = è ancora quello.
    fn shown(&self, console: &mut impl Console, before: &str) -> Result<Option<String>, String> {
        let (start, mut last) = (console.now(), String::new());
        while console.since(start) < Duration::from_millis(1200) {
            let mut seen = console.look(&[self.title.zone, self.set.zone])?;
            let (set, title) = (text(&seen.remove(1)), text(&seen.remove(0)));
            if !title.is_empty() && !contains(&title, &self.title.text) {
                return Err(format!("si legge «{title}», non «{}»: non premo altro", self.title.text));
            }
            let name = set.find(&self.set.text).map(|at| set[..at].trim().to_owned()).unwrap_or_default();
            if !name.is_empty() && name == last && !same(&name, before) {
                return Ok(Some(name));
            }
            last = name;
            console.wait(Duration::from_millis(80));
        }
        Ok(None)
    }

    fn listed(&self, console: &mut impl Console, name: &str) -> Result<Listed, String> {
        let mut zones = vec![self.list];
        zones.extend(self.counts.values());
        let mut seen = console.look(&zones)?.into_iter();
        let list = seen.next().unwrap_or_default();
        let owned = rows(&list).iter().find_map(|row| {
            let line = joined(row);
            let (set, n) = line.rsplit_once('(')?;
            same(set, name).then(|| n.trim_end_matches([')', ' ']).parse().ok()).flatten()
        });
        let by_slot = self.counts.keys().cloned().zip(seen.map(|l| text(&l).chars().filter(char::is_ascii_digit).collect::<String>().parse().ok())).collect();
        Ok(Listed { set: name.to_owned(), owned, by_slot })
    }
}
