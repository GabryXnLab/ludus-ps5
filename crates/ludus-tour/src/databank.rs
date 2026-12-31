//! I piani automatici com'è impostato il gioco: per ogni set quanti ce ne sono e quante principali tengono. Sola lettura.
//!
//! La schermata dove un piano si modifica non si è mai vista: qui non c'è nessun tasto che la apra.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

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
    /// Slot → dove il gioco scrive quante principali tiene. Solo quelli che si vedono senza scorrere.
    pub kept: BTreeMap<String, Zone>,
    /// Lo scarto automatico sotto la rarità massima.
    pub junk: Lamp,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Listed {
    pub set: String,
    /// `None` = non letto, che non è zero.
    pub plans: Option<u32>,
    pub kept: BTreeMap<String, Option<u32>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Survey {
    pub junk: Option<bool>,
    pub sets: Vec<Listed>,
}

/// Set nell'elenco prima di dire che gira in tondo senza che ce ne si accorga.
const SETS: usize = 80;
/// I passi di `enter` e `leave` si confermano dai testi e dalla freccia: nessun riquadro.
const NO_FRAME: Frame = Frame { color: [0; 3], near: 0 };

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
        zones.extend(self.kept.values().chain(steps().flat_map(|g| [g.arrow.as_ref(), g.shows.as_ref().map(|s| &s.zone)]).flatten()));
        for [x, y, w, h] in zones {
            if w == 0 || h == 0 || x + w > self.size[0] || y + h > self.size[1] {
                errors.push(format!("zona [{x}, {y}, {w}, {h}] fuori da {}×{}", self.size[0], self.size[1]));
            }
        }
        if steps().any(|g| g.cursor.is_some() || (g.arrow.is_none() && g.shows.is_none())) {
            errors.push("ogni tasto dice cosa si vede dopo (`arrow` o `shows`)".into());
        }
        // Dopo l'unico ✕, quello che entra, ci si sposta soltanto: △, □, R2, L1 e il touchpad qui cambiano o cancellano piani.
        let entered = self.enter.iter().position(|g| g.button == "X").unwrap_or(self.enter.len());
        if entered == 0 || self.enter.get(entered - 1).is_some_and(|g| g.arrow.is_none()) {
            errors.push("✕ senza un cursore visto subito prima".into());
        }
        let moves = |b: &String| ["RT", "LT", "DN", "UP"].contains(&b.as_str());
        let inside = self.enter.iter().skip(entered + 1).map(|g| &g.button).chain([&self.into]);
        errors.extend(inside.filter(|b| !moves(b)).map(|b| format!("{b} dentro la schermata: solo croci")));
        errors.extend(self.leave.iter().filter(|g| g.button != "O").map(|g| format!("leave: {} non è ◯", g.button)));
        errors
    }

    /// Entra, scorre tutti i set, esce.
    pub fn survey(&self, console: &mut impl Console) -> Result<Survey, String> {
        NO_FRAME.follow(self.size, console, &self.enter)?;
        let junk = lamp(&self.junk, &console.pixels(self.junk.zone)?);
        console.press(&self.into, "il fuoco va all'elenco dei set")?;
        console.wait(Duration::from_millis(500));
        let mut sets: Vec<Listed> = Vec::new();
        let (mut before, mut still) = (String::new(), 0);
        while still < PRESSES && sets.len() < SETS {
            let Some(name) = self.shown(console, &before)? else {
                // In fondo il tasto non fa nulla; una volta sola può essersi perso.
                still += 1;
                console.press("DN", "il set seguente")?;
                continue;
            };
            still = 0;
            if sets.first().is_some_and(|s| same(&s.set, &name)) {
                break;
            }
            sets.push(self.listed(console, &name)?);
            before = name;
            console.press("DN", "il set seguente")?;
        }
        NO_FRAME.follow(self.size, console, &self.leave)?;
        if sets.len() < 2 {
            return Err("l'elenco dei set non scorre: il fuoco non ci è arrivato".into());
        }
        Ok(Survey { junk, sets })
    }

    /// Il set mostrato, quando è diverso da `before` e si legge uguale due volte. `None` = è ancora quello.
    fn shown(&self, console: &mut impl Console, before: &str) -> Result<Option<String>, String> {
        let (start, mut last) = (Instant::now(), String::new());
        while start.elapsed() < Duration::from_millis(1200) {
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
        zones.extend(self.kept.values());
        let mut seen = console.look(&zones)?.into_iter();
        let list = seen.next().unwrap_or_default();
        let plans = rows(&list).iter().find_map(|row| {
            let line = joined(row);
            let (set, n) = line.rsplit_once('(')?;
            same(set, name).then(|| n.trim_end_matches([')', ' ']).parse().ok()).flatten()
        });
        let kept = self.kept.keys().cloned().zip(seen.map(|l| text(&l).chars().filter(char::is_ascii_digit).collect::<String>().parse().ok())).collect();
        Ok(Listed { set: name.to_owned(), plans, kept })
    }
}
