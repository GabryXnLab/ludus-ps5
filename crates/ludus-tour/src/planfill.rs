//! Compila il piano automatico di un set nell'editor del gioco (visto il 31/12). Ogni principale ha due segni indipendenti, scarto e
//! blocco; una senza segni il gioco la lascia stare.
//!
//! Il giro è a serpentina e ogni casella si riconosce dal nome accanto alla freccia: lì L2 e L3 sono interruttori, ✕ salva.

use std::collections::BTreeSet;

use ludus_gear::read::{contains, same};
use ludus_gear::GameProfile;
use serde::{Deserialize, Serialize};

use crate::databank::PlanScreens;
use crate::plans::SetPlan;
use crate::screens::{Lamp, Sign, Zone};
use crate::stock::arrow;
use crate::tour::{lamp, text, Console, BEAT, PRESSES};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Editor {
    pub open: String,
    /// La scritta che c'è solo nell'editor.
    pub title: Sign,
    /// Il nome del set: comincia 9 pixel prima che nell'elenco, dove la sua zona taglierebbe la prima lettera.
    pub set: Zone,
    /// Dove passa l'avviso di ogni segno, e le parole per cui `ludusd` rifiuta il ✕. Il suo OCR arriva dopo il nostro: a schermo già pulito
    /// rifiuta ancora per qualche secondo (31/12), e decide lui quando basta.
    pub notice: Sign,
    /// Le principali com'è disposta la tabella: slot, e da sinistra a destra.
    pub rows: Vec<(String, Vec<String>)>,
    /// Per ogni colonna, dove può stare la freccia, in altezza quanto tutta la tabella.
    pub arrows: Vec<Zone>,
    /// Il nome e i due segni, a partire da [angolo della zona della freccia, centro della freccia]: `dx, dy, w, h`.
    pub name: [i32; 4],
    pub discard: Mark,
    pub lock: Mark,
    /// L'interruttore che attiva il piano quando si salva, e il suo tasto.
    pub enable: (String, Lamp),
    /// La parola accanto al nome del set quando il suo piano è attivo.
    pub enabled: String,
}

/// Un segno: spento è bianco, acceso è colorato.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub button: String,
    pub zone: [i32; 4],
    /// Pixel colorati da cui è acceso, e fin dove è spento.
    pub on: usize,
    pub off: usize,
}

/// Una casella della tabella, com'era e com'è stata lasciata: (scarto, blocco).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Cell {
    pub slot: String,
    pub main: String,
    pub was: [bool; 2],
    pub now: [bool; 2],
}

/// Attese prima di dire che un tasto si è perso.
const LOST: usize = 12;

/// Letture vuote di fila prima di dire che l'avviso di un segno non c'è: compare 0,3 s dopo il tasto e dura 2,9 s (31/12).
const QUIET: usize = 5;

/// Rifiuti di `ludusd` per un avviso già passato, uno al secondo circa, prima di arrendersi.
const REFUSED: usize = 40;

/// Distanza fra i canali da cui un pixel è colorato. Dal vivo il 31/12: il lucchetto acceso è giallo pallido (10 pixel oltre 70, da 65 a 114
/// oltre 40), i segni spenti ne hanno zero.
const TINT: u8 = 40;

/// Cosa segnare di una principale. Uno slot fuori dal piano resta senza segni.
fn wanted(plan: &SetPlan, slot: &str, main: &str) -> [bool; 2] {
    match plan.keep.get(slot) {
        _ if plan.out.contains_key(slot) || plan.leave.get(slot).is_some_and(|mains| mains.contains(main)) => [false; 2],
        Some(keep) if keep.contains(main) => [false, true],
        Some(_) => [true, false],
        None => [false; 2],
    }
}

fn place([x, ..]: Zone, middle: u32, [dx, dy, w, h]: [i32; 4]) -> Zone {
    [x.saturating_add_signed(dx), middle.saturating_add_signed(dy), w.unsigned_abs(), h.unsigned_abs()]
}

impl Editor {
    pub fn validate(&self, size: [u32; 2]) -> Vec<String> {
        let mut errors = Vec::new();
        if self.open != "T" {
            errors.push(format!("editor: {} non è il tasto che apre l'editor", self.open));
        }
        if [&self.discard, &self.lock].map(|m| m.button.as_str()) != ["L2", "L3"] {
            errors.push("editor: lo scarto è L2 e il blocco è L3".into());
        }
        if self.enable.0 != "R3" || self.enabled.is_empty() {
            errors.push("editor: il piano si attiva con R3, e dopo il gioco lo scrive".into());
        }
        let wide = self.arrows.len();
        if self.rows.iter().any(|(slot, mains)| slot.is_empty() || mains.is_empty() || mains.len() > wide) {
            errors.push("editor: una riga senza principali, o con più colonne delle frecce".into());
        }
        for zone in self.arrows.iter().chain([&self.title.zone, &self.set, &self.notice.zone, &self.enable.1.zone]) {
            if zone[0] + zone[2] > size[0] || zone[1] + zone[3] > size[1] {
                errors.push(format!("editor: zona {zone:?} fuori dallo schermo"));
            }
        }
        errors
    }

    /// Le caselle a serpentina: colonna, slot, principale, e il tasto che ci porta dalla precedente. Le righe `absent` il gioco non le
    /// mostra (Shadow of Shattered Dreams ha solo il costo 4, 1/1).
    fn path(&self, absent: &BTreeSet<String>) -> Vec<(usize, &str, &str, &'static str)> {
        let (mut path, mut column) = (Vec::new(), 0);
        for (n, (slot, mains)) in self.rows.iter().filter(|(slot, _)| !absent.contains(slot)).enumerate() {
            // Dalla colonna di destra una riga corta porta a sinistra.
            let start = column.min(mains.len() - 1);
            let order: Vec<usize> = if start == 0 { (0..mains.len()).collect() } else { (0..mains.len()).rev().collect() };
            for (k, c) in order.iter().enumerate() {
                let button = if k > 0 { if start == 0 { "RT" } else { "LT" } } else if n > 0 { "DN" } else { "" };
                path.push((*c, slot.as_str(), mains[*c].as_str(), button));
                column = *c;
            }
        }
        path
    }
}

impl PlanScreens {
    /// Entra, cerca il set, apre l'editor e segna. Lascia l'editor aperto e non salva.
    pub fn fill(&self, console: &mut impl Console, profile: &GameProfile, plan: &SetPlan) -> Result<Vec<Cell>, String> {
        let editor = self.editor.as_ref().ok_or("in questo gioco l'editor dei piani non si conosce")?;
        self.reach(console, &plan.set)?;
        self.edit(console, profile, editor, plan)
    }

    /// Tutti i piani in un giro dell'elenco: compila, attiva e salva quelli non ancora attivi, poi esce. `seen` riceve ogni set salvato.
    pub fn fill_all(&self, console: &mut impl Console, profile: &GameProfile, plans: &[SetPlan], seen: &mut dyn FnMut(&str, &[Cell])) -> Result<Vec<String>, String> {
        let editor = self.editor.as_ref().ok_or("in questo gioco l'editor dei piani non si conosce")?;
        // Uno slot senza niente da tenere né da scartare non si apre.
        let mut left: Vec<&SetPlan> = plans.iter().filter(|p| !p.keep.is_empty()).collect();
        self.each(console, &mut |screens, console, name| {
            let Some(n) = left.iter().position(|p| same(&p.set, name)) else { return Ok(()) };
            let plan = left.remove(n);
            if screens.active(console, editor, &plan.set)? {
                return Ok(());
            }
            let cells = screens.edit(console, profile, editor, plan)?;
            screens.save(console, editor, &plan.set)?;
            seen(&plan.set, &cells);
            Ok(())
        })?;
        Ok(left.into_iter().map(|p| p.set.clone()).collect())
    }

    /// L'elenco è su questo set: il gioco dice che il piano è attivo? Due letture uguali.
    fn active(&self, console: &mut impl Console, editor: &Editor, set: &str) -> Result<bool, String> {
        let mut last = None;
        for _ in 0..LOST {
            let seen = console.look(&[self.title.zone, self.set.zone])?;
            let row = text(&seen[1]);
            let now = (contains(&text(&seen[0]), &self.title.text) && contains(&row, set)).then(|| contains(&row, &editor.enabled));
            if let Some(on) = now.filter(|_| now == last) {
                return Ok(on);
            }
            last = now;
            console.wait(BEAT);
        }
        Err(format!("non si legge se il piano di «{set}» è attivo"))
    }

    /// Accende «attiva quando salvi» e salva. ✕ nell'elenco disattiva: si ripreme solo se l'editor è ancora aperto.
    fn save(&self, console: &mut impl Console, editor: &Editor, set: &str) -> Result<(), String> {
        let (button, light) = &editor.enable;
        let lit = |console: &mut dyn FnMut(Zone) -> Result<image::RgbImage, String>| console(light.zone).map(|p| lamp(light, &p));
        for left in [2, 1, 0] {
            match lit(&mut |z| console.pixels(z))? {
                Some(true) => break,
                None => return Err("l'interruttore che attiva il piano non si legge: non salvo".into()),
                Some(false) if left == 0 => return Err(format!("{button} premuto due volte senza effetto: non salvo")),
                Some(false) => {
                    console.press(button, "il piano si attiva quando si salva")?;
                    for _ in 0..LOST {
                        console.wait(BEAT);
                        if lit(&mut |z| console.pixels(z))? == Some(true) {
                            break;
                        }
                    }
                }
            }
        }
        for _ in 0..2 {
            let mut quiet = 0;
            for _ in 0..LOST * 4 {
                quiet = if text(&console.look(&[editor.notice.zone])?.remove(0)).is_empty() { quiet + 1 } else { 0 };
                if quiet == QUIET {
                    break;
                }
                console.wait(BEAT);
            }
            if quiet < QUIET {
                return Err("l'avviso del gioco non se ne va: non salvo".into());
            }
            let mut left = REFUSED;
            loop {
                self.edits(console, editor, set)?;
                match console.press("X", "salva il piano") {
                    Err(e) if left > 0 && contains(&e, &editor.notice.text) => left -= 1,
                    end => break end?,
                }
                console.wait(BEAT * 8);
            }
            for _ in 0..LOST {
                console.wait(BEAT);
                let seen = console.look(&[editor.title.zone, self.title.zone])?;
                if !contains(&text(&seen[0]), &editor.title.text) && contains(&text(&seen[1]), &self.title.text) {
                    // Il messaggio del gioco passa sopra il nome: si legge quando se ne va.
                    return if self.active(console, editor, set)? { Ok(()) } else { Err(format!("«{set}» salvato ma non attivo")) };
                }
            }
        }
        Err(format!("il piano di «{set}» non si salva"))
    }

    /// L'elenco è sul set del piano: apre l'editor e segna. Lascia l'editor aperto.
    fn edit(&self, console: &mut impl Console, profile: &GameProfile, editor: &Editor, plan: &SetPlan) -> Result<Vec<Cell>, String> {
        console.press(&editor.open, "si apre l'editor del piano")?;
        if self.edits(console, editor, &plan.set).is_err() {
            // Perso: si ripreme solo se si vede ancora l'elenco.
            self.active(console, editor, &plan.set)?;
            console.press(&editor.open, "si apre l'editor del piano")?;
            self.edits(console, editor, &plan.set)?;
        }
        let mut cells = Vec::new();
        for (column, slot, main, button) in editor.path(&plan.absent) {
            let names = &profile.stats.iter().find(|s| s.id == main).ok_or_else(|| format!("«{main}» non è una statistica"))?.names;
            let at = self.step(console, editor, column, names, button)?;
            let was = marks(console, editor, at)?;
            let want = wanted(plan, slot, main);
            for (mark, n) in [(&editor.discard, 0), (&editor.lock, 1)] {
                // Uno dei due tasti può già spegnere l'altro segno: si guarda ogni volta.
                let now = marks(console, editor, at)?;
                if now[n] != want[n] && (want[n] || now[1 - n] == want[1 - n]) {
                    self.toggle(console, editor, at, mark, n)?;
                }
            }
            let now = marks(console, editor, at)?;
            if now != want {
                return Err(format!("{slot} {main}: i segni sono {now:?}, dovevano essere {want:?}; non salvo"));
            }
            cells.push(Cell { slot: slot.to_owned(), main: main.to_owned(), was, now });
        }
        self.edits(console, editor, &plan.set)?;
        Ok(cells)
    }

    /// L'editor è aperto, e su questo set?
    fn edits(&self, console: &mut impl Console, editor: &Editor, set: &str) -> Result<(), String> {
        for _ in 0..LOST * 2 {
            console.wait(BEAT);
            let seen = console.look(&[editor.title.zone, editor.set])?;
            if contains(&text(&seen[0]), &editor.title.text) && contains(&text(&seen[1]), set) {
                return Ok(());
            }
        }
        Err(format!("l'editor del piano di «{set}» non si vede"))
    }

    /// Porta la freccia sulla casella attesa. Un tasto senza effetto si ripreme; una casella diversa da questa e dalla precedente ferma.
    fn step(&self, console: &mut impl Console, editor: &Editor, column: usize, names: &[String], button: &str) -> Result<(usize, u32), String> {
        let mut last = String::new();
        for _ in 0..PRESSES {
            if !button.is_empty() {
                console.press(button, "la principale accanto")?;
            }
            for _ in 0..LOST {
                console.wait(BEAT);
                let Some(at) = pointed(console, editor)? else { continue };
                last = text(&console.look(&[place(editor.arrows[at.0], at.1, editor.name)])?.remove(0));
                // La stessa scritta c'è in altri slot, ma mai nella casella accanto.
                if at.0 == column && names.iter().any(|n| same(n, &last)) && pointed(console, editor)? == Some(at) {
                    return Ok(at);
                }
            }
        }
        Err(format!("aspettavo {names:?}, si legge «{last}»: non premo altro"))
    }

    fn toggle(&self, console: &mut impl Console, editor: &Editor, at: (usize, u32), mark: &Mark, n: usize) -> Result<(), String> {
        let was = marks(console, editor, at)?;
        for _ in 0..2 {
            console.press(&mark.button, "cambia il segno della principale")?;
            for _ in 0..LOST {
                console.wait(BEAT);
                if marks(console, editor, at).is_ok_and(|now| now[n] != was[n]) {
                    // Il messaggio del gioco compare in alto e non copre la tabella, ma il segno si anima: si rilegge fermo.
                    console.wait(BEAT);
                    return marks(console, editor, at).map(|_| ());
                }
            }
        }
        Err(format!("{} premuto due volte senza effetto", mark.button))
    }
}

/// Colonna e altezza della freccia; `None` se non c'è o se ce n'è una per colonna.
fn pointed(console: &mut impl Console, editor: &Editor) -> Result<Option<(usize, u32)>, String> {
    let mut found = None;
    for (n, zone) in editor.arrows.iter().enumerate() {
        if let Some((_, y)) = arrow(&console.pixels(*zone)?) {
            if found.is_some() {
                return Ok(None);
            }
            found = Some((n, zone[1] + y));
        }
    }
    Ok(found)
}

/// Scarto e blocco della casella indicata.
fn marks(console: &mut impl Console, editor: &Editor, (column, y): (usize, u32)) -> Result<[bool; 2], String> {
    let mut read = |mark: &Mark| {
        let seen = console.pixels(place(editor.arrows[column], y, mark.zone))?;
        let tinted = seen.pixels().filter(|p| p.0.iter().max().unwrap_or(&0) - p.0.iter().min().unwrap_or(&0) > TINT).count();
        match tinted {
            n if n >= mark.on => Ok(true),
            n if n <= mark.off => Ok(false),
            n => Err(format!("un segno che non è né acceso né spento: {n} pixel colorati")),
        }
    };
    Ok([read(&editor.discard)?, read(&editor.lock)?])
}
