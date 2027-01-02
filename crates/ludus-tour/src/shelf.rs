//! L'inventario intero dalla schermata del gioco, in due tempi: prima si fotografa il pannello di ogni pezzo alla velocità
//! della console, poi si leggono le foto, in parallelo e quante volte serve, senza console.
//!
//! Il passo è a ciclo chiuso: si preme, si aspetta che il cursore lasci la casella e che il pannello cambi, e solo allora
//! si preme di nuovo. Si usano solo i tasti di spostamento.

use std::time::{Duration, Instant};

use image::RgbImage;
use ludus_gear::read::Line;
use serde::{Deserialize, Serialize};

use crate::screens::{RarityColor, Sign, Zone};
use crate::stock::arrow;
use crate::tour::{BEAT, rarity, text, Console};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShelfScreens {
    pub size: [u32; 2],
    /// Quanto si tiene premuto un tasto: il minimo che il gioco sente sempre.
    pub tap_ms: u32,
    pub cursor: Frame,
    /// Dal gioco alla schermata dell'inventario, e ritorno.
    pub enter: Vec<Go>,
    pub leave: Vec<Go>,
    /// I primi passi di `leave` che portano dalla griglia a dove si sfogliano le pagine. Assente = si sfoglia dalla griglia.
    #[serde(default)]
    pub release: usize,
    /// I tasti che sfogliano le pagine, avanti e indietro.
    pub turn: [String; 2],
    /// Dalla pagina appena trovata alla sua griglia.
    #[serde(default)]
    pub grasp: Vec<Go>,
    pub pages: Vec<Page>,
    /// I tasti che in griglia mettono e tolgono blocco e scarto. Assente = non provati, e da qui non si etichetta.
    #[serde(default)]
    pub labels: Option<LabelButtons>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelButtons {
    pub lock: String,
    pub discard: String,
}

/// Il colore del riquadro attorno a ciò che è scelto, e lo scarto ammesso per canale: deve coprirne la pulsazione.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub color: [u8; 3],
    pub near: u8,
    /// L'altro estremo del battito. Con questo vale la tinta, non la luce: la stessa schermata di Zenless era 1,2 volte più chiara
    /// l'1/1 che il giorno prima, e il cursore usciva dal colore in 10 fotogrammi su 24.
    #[serde(default)]
    pub to: Option<[u8; 3]>,
}

/// Sotto questa differenza fra i canali la tinta è rumore: il cursore ne ha almeno 110 anche sui bordi.
const VIVID: u8 = 90;

/// La tinta: il colore senza la parte grigia, a luce piena. Sui bordi il video ci mescola del chiaro.
fn hue(p: [u8; 3]) -> Option<[i32; 3]> {
    let (low, top) = (*p.iter().min()?, *p.iter().max()?);
    (top - low >= VIVID).then(|| p.map(|c| i32::from(c - low) * 255 / i32::from(top - low)))
}

/// Un tasto e cosa si deve vedere dopo: il cursore (riquadro o freccia), un testo, o tutti e due.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Go {
    pub button: String,
    pub expect: String,
    #[serde(default)]
    pub cursor: Option<Zone>,
    /// Dove deve stare la freccia gialla del cursore, nei menu che non hanno un riquadro.
    #[serde(default)]
    pub arrow: Option<Zone>,
    #[serde(default)]
    pub shows: Option<Sign>,
    /// Cosa si deve leggere prima di premere, a ogni pressione. Obbligatorio per OPT ([`unguarded`]).
    #[serde(default)]
    pub needs: Option<Sign>,
}

/// OPT apre il menu solo dal mondo: con lo Storage di Zenless aperto smonta (01/01, dal vivo), nell'inventario di Star Rail blocca.
pub(crate) fn unguarded(enter: &[Go]) -> Option<String> {
    enter.iter().find(|g| g.button == "OPT" && g.needs.is_none()).map(|g| format!("OPT («{}») senza `needs`: in un'altra schermata non apre il menu", g.expect))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Gear,
    Weapon,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub id: String,
    pub kind: Kind,
    /// Il titolo che la dice aperta. Il gioco riapre l'inventario sull'ultima pagina vista: si sfoglia finché non compare.
    pub title: Sign,
    pub grid: Grid,
    pub panel: Panel,
    /// Dove il gioco scrive quanti pezzi ha la pagina («240/1500»): arrivati in fondo i conti devono tornare.
    pub count: Zone,
    /// La lista è ordinata per rarità: ci si ferma dopo una riga intera sotto questa.
    pub least_rarity: u8,
    #[serde(default)]
    pub wearers: Option<Wearers>,
    /// → in fondo a una riga torna alla sua prima casella, e ↓ dall'ultima riga alla prima: la fine non si vede, e ci si ferma al
    /// numero che il gioco scrive in `count`.
    #[serde(default)]
    pub wraps: bool,
    /// Il pannello compare in dissolvenza: quanto deve restare uguale per crederlo fermo.
    #[serde(default = "quick")]
    pub fade_ms: u64,
}

fn quick() -> u64 {
    17
}

/// Chi indossa un pezzo quando il giro dei personaggi non lo può vedere: lo stesso personaggio in un'altra forma. Lo dice
/// l'aspetto della zona col suo ritratto, sempre disegnata negli stessi pixel.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wearers {
    pub zone: Zone,
    /// Nome nel catalogo → impronta (vedi [`print_of`]), presa da una foto guardata a occhio.
    #[serde(default)]
    pub known: std::collections::BTreeMap<String, String>,
    /// Il gioco mostra il ritratto del personaggio, lo stesso delle icone del catalogo: quanti pixel è largo a schermo.
    #[serde(default)]
    pub icon: Option<u32>,
}

/// Distanza media per canale fra due impronte dello stesso personaggio: misurata fino a 1,4; fra personaggi diversi da 4,0.
const SAME_LOOK: f64 = 2.5;

/// L'impronta di una zona: colore medio di 10×5 riquadri, in esadecimale.
pub fn print_of(area: &RgbImage) -> String {
    let (w, h) = (area.width() / 10, area.height() / 5);
    let mean = |x: u32, y: u32, c: usize| {
        let sum: u32 = (0..h).flat_map(|b| (0..w).map(move |a| (a, b))).map(|(a, b)| u32::from(area.get_pixel(x * w + a, y * h + b).0[c])).sum();
        sum / (w * h).max(1)
    };
    (0..5).flat_map(|y| (0..10).map(move |x| (x, y))).flat_map(|(x, y)| (0..3).map(move |c| (x, y, c))).map(|(x, y, c)| format!("{:02x}", mean(x, y, c))).collect()
}

impl Wearers {
    /// Il nome di chi somiglia a questa impronta; un volto mai visto non è nessuno dei noti.
    pub fn who(&self, print: &str) -> Option<&str> {
        let print = bytes(print);
        self.known.iter().map(|(name, look)| (away(&bytes(look), &print), name.as_str())).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|(d, _)| *d < SAME_LOOK).map(|(_, n)| n)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grid {
    /// Il riquadro del cursore sulla prima casella, e quanto dista una colonna dalla seguente.
    pub first: Zone,
    pub step: f64,
    pub columns: u32,
    /// Fin dove arriva la griglia, dal lato sopra della prima casella.
    pub height: u32,
}

/// Il set detto da un simbolo e non da una scritta. Sta accanto al livello, quindi si sposta con la sua larghezza: `zone` è
/// dove può essere, e si cerca lì il quadrato di `side` pixel che gli somiglia di più.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Emblem {
    pub zone: Zone,
    pub side: u32,
    /// Distanza media per canale oltre la quale non è nessuno dei noti.
    pub near: f64,
    /// Nome del set nel catalogo → impronta (vedi [`print_of`]).
    pub known: std::collections::BTreeMap<String, String>,
}

/// Quante volte più lontano dev'essere il secondo simbolo. Dietro il pannello si vede il mondo, quindi la distanza da sola cambia col
/// posto: fino a 14,9 il 31/12 e a 17,6 l'1/1. Il rapporto no: su 1794 foto mai sotto 1,55, e il più vicino era sempre quello giusto.
const APART: f64 = 1.4;

impl Emblem {
    pub fn read(&self, area: &RgbImage) -> Option<&str> {
        let looks: Vec<(&str, Vec<u8>)> = self.known.iter().map(|(name, look)| (name.as_str(), bytes(look))).collect();
        let places = (0..=area.height().checked_sub(self.side)?).flat_map(|y| (0..=area.width().saturating_sub(self.side)).map(move |x| (x, y)));
        let seen = places.map(|(x, y)| bytes(&print_of(&crop(area, [x, y, self.side, self.side]))));
        let mut best = vec![f64::INFINITY; looks.len()];
        for print in seen {
            best.iter_mut().zip(&looks).for_each(|(d, (_, look))| *d = d.min(away(look, &print)));
        }
        let mut best: Vec<(f64, &str)> = best.into_iter().zip(&looks).map(|(d, (name, _))| (d, *name)).collect();
        best.sort_by(|a, b| a.0.total_cmp(&b.0));
        let alone = |d: f64| best.get(1).is_none_or(|second| second.0 >= d * APART);
        best.first().filter(|(d, _)| *d < self.near && alone(*d)).map(|(_, name)| *name)
    }
}

fn bytes(print: &str) -> Vec<u8> {
    (0..print.len() / 2).filter_map(|n| u8::from_str_radix(print.get(2 * n..2 * n + 2)?, 16).ok()).collect()
}

/// Quanto sono lontane due impronte di [`print_of`].
pub(crate) fn likeness(a: &str, b: &str) -> f64 {
    away(&bytes(a), &bytes(b))
}

/// Distanza media per canale fra due impronte.
fn away(a: &[u8], b: &[u8]) -> f64 {
    if a.is_empty() || a.len() != b.len() { f64::INFINITY } else { a.iter().zip(b).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / a.len() as f64 }
}

/// Le zone del pannello. `text` si legge con l'OCR in un colpo solo; `rarity` e le icone dai colori.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    /// Nome, livello e posto.
    pub head: Vec<Zone>,
    #[serde(default)]
    pub main: Option<Zone>,
    #[serde(default)]
    pub subs: Option<Zone>,
    /// La colonna di bollini a destra dei valori e il loro colore: quando ci sono, `subs` finisce dove cominciano loro.
    #[serde(default)]
    pub badges: Option<(Zone, Frame)>,
    #[serde(default)]
    pub subs_pending: Vec<String>,
    /// La riga sotto le secondarie: da lì in giù non sono più statistiche.
    #[serde(default)]
    pub subs_end: String,
    /// Dove il gioco scrive quanti pezzi uguali tiene la casella, e la parola che precede il numero.
    #[serde(default)]
    pub pile: Option<(Zone, String)>,
    #[serde(default)]
    pub set: Option<Zone>,
    #[serde(default)]
    pub emblem: Option<Emblem>,
    /// Dove sta il grado di un'arma, e la parola che lo precede.
    #[serde(default)]
    pub rank: Option<(Zone, String)>,
    /// Dove il gioco dice che la casella non è un pezzo ma altro (un materiale), e le parole che lo dicono.
    #[serde(default)]
    pub other: Option<(Zone, String)>,
    /// Il grado di un'arma in stelle: il centro di ognuna. Accese sono le chiare.
    #[serde(default)]
    pub stars: Vec<[u32; 2]>,
    /// Dove si legge che è indossato, e la parola che lo dice. Ciò che la segue, se c'è, è il nome di chi lo indossa.
    #[serde(default)]
    pub worn: Option<(Zone, String)>,
    /// Dove sta il ritratto di chi lo indossa, nei giochi che mostrano quello: i centri possibili, dal più basso.
    #[serde(default)]
    pub portraits: Vec<[u32; 2]>,
    pub rarity: RarityColor,
    #[serde(default)]
    pub locked: Option<crate::screens::Lamp>,
    #[serde(default)]
    pub discarded: Option<crate::screens::Lamp>,
}

/// Quanto del ritratto si guarda attorno al centro, dentro il suo bordo; e di una stella.
const FACE: u32 = 8;
const STAR: u32 = 1;

fn around([x, y]: [u32; 2], half: u32) -> Zone {
    [x - half, y - half, 2 * half + 1, 2 * half + 1]
}

/// Pagine da sfogliare in un verso prima di arrendersi.
const PAGES: usize = 12;

/// Punti di un lato (su 10) che dicono che il riquadro è lì.
const WHOLE: usize = 7;

impl Frame {
    /// Quanti punti di questa riga di pixel hanno il colore del riquadro.
    fn along(&self, x: u32, w: u32, y: u32, frame: &RgbImage) -> usize {
        let good = |x: u32| frame.get_pixel_checked(x, y).is_some_and(|p| self.is(p));
        (1..=10).filter(|n| good(x + w * n / 11)).count()
    }

    /// Quanti punti dei due lati verticali (su 18) hanno il colore del riquadro.
    fn beside(&self, [x, y, w, h]: Zone, frame: &RgbImage) -> usize {
        let near = |x: u32, y: u32| (x.saturating_sub(2)..=x + 1).any(|x| frame.get_pixel_checked(x, y).is_some_and(|p| self.is(p)));
        (1..=9).flat_map(|n| [(x, y + h * n / 10), (x + w, y + h * n / 10)]).filter(|(x, y)| near(*x, *y)).count()
    }

    fn is(&self, p: &image::Rgb<u8>) -> bool {
        let Some(to) = self.to else {
            return p.0.iter().zip(self.color).all(|(a, b)| a.abs_diff(b) <= self.near);
        };
        let (Some(seen), Some(from), Some(to)) = (hue(p.0), hue(self.color), hue(to)) else { return false };
        (0..=8).any(|t| (0..3).all(|i| (seen[i] - from[i] - (to[i] - from[i]) * t / 8).abs() <= i32::from(self.near)))
    }

    /// Segue un percorso confermando ogni tasto. Se un passo più avanti è già a schermo si riparte da lì.
    pub(crate) fn follow(&self, size: [u32; 2], console: &mut impl Console, path: &[Go]) -> Result<(), String> {
        let mut from = 0;
        for (n, go) in path.iter().enumerate().rev() {
            // Un cespuglio dorato passa per il cursore (31/12, dal vivo): il cursore da solo non dice in che schermata si è.
            let sign = path[..n].iter().rev().find_map(|g| g.shows.as_ref()).filter(|_| go.shows.is_none());
            if self.seen(size, console, go)? && sign.map_or(Ok(true), |s| written(console, s))? {
                from = n + 1;
                break;
            }
        }
        for (n, go) in path.iter().enumerate().skip(from) {
            let mut done = false;
            for tries in 0..3 {
                // Il cursore che pulsa può uscire dal suo colore per qualche fotogramma (Zenless, 1/1): si aspetta di rivederlo.
                let since = console.now();
                while go.button == "X" && !self.seen(size, console, &path[n - 1])? {
                    // Un OCR lento (3-8 s a PC carico, 1/1) dice tardi che il ✕ di prima era arrivato: la schermata nuova è già qui.
                    done = tries > 0 && go.shows.is_some() && self.seen(size, console, go)?;
                    if done {
                        break;
                    }
                    if console.since(since) > Duration::from_millis(2500) {
                        return Err(format!("«{}»: il cursore non è dove serve, non premo ✕", go.expect));
                    }
                    console.wait(Duration::from_millis(60));
                }
                while let Some(sign) = go.needs.as_ref().filter(|_| !done) {
                    if written(console, sign)? {
                        break;
                    }
                    // Un menu lento ad aprirsi: il mondo non si vede più, e ripremere lo chiuderebbe.
                    done = self.seen(size, console, go)?;
                    if done {
                        break;
                    }
                    if console.since(since) > Duration::from_millis(2500) {
                        return Err(format!("«{}»: non leggo «{}», la schermata non è quella di partenza: non premo {}", go.expect, sign.text, go.button));
                    }
                    console.wait(Duration::from_millis(60));
                }
                if done {
                    break;
                }
                console.press(&go.button, &go.expect)?;
                let start = console.now();
                while !done && console.since(start) < Duration::from_millis(2500) {
                    console.wait(Duration::from_millis(60));
                    done = self.seen(size, console, go)?;
                }
                if done {
                    break;
                }
            }
            if !done {
                return Err(format!("«{}»: dopo 3 pressioni di {} non si vede, mi fermo", go.expect, go.button));
            }
        }
        Ok(())
    }

    pub(crate) fn seen(&self, size: [u32; 2], console: &mut impl Console, go: &Go) -> Result<bool, String> {
        if let Some(zone) = go.cursor {
            let frame = console.pixels([0, 0, size[0], size[1]])?;
            if !self.under(zone, &frame) {
                return Ok(false);
            }
        }
        if let Some(zone) = go.arrow {
            if arrow(&console.pixels(zone)?).is_none() {
                return Ok(false);
            }
        }
        match &go.shows {
            Some(sign) => written(console, sign),
            None => Ok(true),
        }
    }

    /// Quanti pixel di `zone` hanno questo colore.
    pub(crate) fn within(&self, [x, y, w, h]: Zone, frame: &RgbImage) -> usize {
        (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y))).filter(|(x, y)| frame.get_pixel_checked(*x, *y).is_some_and(|p| self.is(p))).count()
    }

    /// Il lato sotto di `zone` è acceso?
    fn under(&self, [x, y, w, h]: Zone, frame: &RgbImage) -> bool {
        ((y + h).saturating_sub(4)..=y + h + 4).any(|y| self.along(x, w, y, frame) >= WHOLE)
    }
}

fn written(console: &mut impl Console, sign: &Sign) -> Result<bool, String> {
    Ok(ludus_gear::read::contains(&text(&console.look(&[sign.zone])?.remove(0)), &sign.text))
}

impl ShelfScreens {
    pub fn parse(json: &str) -> Result<Self, String> {
        let s: Self = serde_json::from_str(json).map_err(|e| format!("inventario: schermate illeggibili: {e}"))?;
        let errors = s.validate();
        if errors.is_empty() { Ok(s) } else { Err(errors.join("\n")) }
    }

    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        let steps = || self.enter.iter().chain(&self.leave).chain(&self.grasp);
        let mut zones: Vec<Zone> = steps().flat_map(|g| [g.cursor, g.arrow, g.shows.as_ref().map(|s| s.zone), g.needs.as_ref().map(|s| s.zone)]).flatten().collect();
        zones.extend(self.pages.iter().flat_map(|p| [p.grid.area(), p.panel.bounds(), p.title.zone, p.count]));
        for page in &self.pages {
            if page.panel.worn.is_some() != page.panel.portraits.is_empty() {
                errors.push(format!("{}: chi lo indossa si dice con `worn` o con `portraits`, uno dei due", page.id));
            }
            if page.wearers.as_ref().is_some_and(|w| !crate::album::contains(page.panel.bounds(), w.zone)) {
                errors.push(format!("{}: il ritratto di chi indossa sta fuori dalla foto", page.id));
            }
        }
        for [x, y, w, h] in zones {
            if w == 0 || h == 0 || x + w > self.size[0] || y + h > self.size[1] {
                errors.push(format!("zona [{x}, {y}, {w}, {h}] fuori da {}×{}", self.size[0], self.size[1]));
            }
        }
        for (before, go) in self.enter.iter().zip(self.enter.iter().skip(1)).filter(|(_, go)| go.button == "X") {
            if before.cursor.is_none() && before.arrow.is_none() {
                errors.push(format!("✕ («{}») senza un cursore visto subito prima", go.expect));
            }
        }
        errors.extend(unguarded(&self.enter));
        // Dentro l'inventario ci si sposta soltanto: gli altri tasti potenziano, bloccano o distruggono.
        let turns: &[&str] = if self.release == 0 { &["L1", "R1", "L2", "R2"] } else { &["DN", "UP"] };
        for button in self.turn.iter().filter(|b| !turns.contains(&b.as_str())) {
            errors.push(format!("turn: {button} non è un tasto che sfoglia"));
        }
        for go in self.grasp.iter().filter(|g| !["RT", "LT", "DN", "UP"].contains(&g.button.as_str())) {
            errors.push(format!("grasp: {} non è un tasto che sposta", go.button));
        }
        // Gli altri tasti della griglia smontano, potenziano o equipaggiano.
        if self.labels.as_ref().is_some_and(|l| l.lock == l.discard || [&l.lock, &l.discard].iter().any(|b| !["L2", "L3"].contains(&b.as_str()))) {
            errors.push("labels: solo L2 e L3, uno per etichetta".into());
        }
        if self.release > self.leave.len() {
            errors.push("release: più passi di `leave`".into());
        }
        if steps().any(|g| g.cursor.is_none() && g.arrow.is_none() && g.shows.is_none()) {
            errors.push("ogni tasto dice cosa si vede dopo (`cursor`, `arrow` o `shows`)".into());
        }
        errors
    }

    pub fn follow(&self, console: &mut impl Console, path: &[Go]) -> Result<(), String> {
        self.cursor.follow(self.size, console, path)
    }

    pub fn entered(&self, console: &mut impl Console) -> Result<bool, String> {
        self.enter.last().map_or(Ok(false), |go| self.cursor.seen(self.size, console, go))
    }

    pub fn shown(&self, console: &mut impl Console, page: &Page) -> Result<bool, String> {
        Ok(ludus_gear::read::contains(&text(&console.look(&[page.title.zone])?.remove(0)), &page.title.text))
    }

    /// Sfoglia fino alla pagina, prima avanti e, se in fondo non si gira, indietro.
    pub fn open(&self, console: &mut impl Console, page: &Page) -> Result<(), String> {
        let title = |console: &mut _| -> Result<String, String> { Ok(text(&Console::look(console, &[page.title.zone])?.remove(0))) };
        let mut now = title(console)?;
        for button in &self.turn {
            // Una pressione durante l'animazione si perde: in fondo si è solo dopo tre a vuoto.
            let mut lost = 0;
            for _ in 0..PAGES {
                if ludus_gear::read::contains(&now, &page.title.text) {
                    return self.follow(console, &self.grasp);
                }
                console.press(button, "la pagina accanto")?;
                let (before, start) = (now.clone(), console.now());
                while (now == before || now.is_empty()) && console.since(start) < Duration::from_millis(1500) {
                    console.wait(Duration::from_millis(60));
                    now = title(console)?;
                }
                lost = if now == before { lost + 1 } else { 0 };
                if lost == 3 {
                    break;
                }
                console.wait(Duration::from_millis(200));
            }
        }
        Err(format!("{}: la pagina «{}» non compare, si legge «{now}»", page.id, page.title.text))
    }
}

impl Panel {
    /// Le zone di testo, nell'ordine in cui stanno nella striscia.
    pub fn zones(&self) -> Vec<Zone> {
        let mut all = self.head.clone();
        all.extend([self.main, self.subs, self.set, self.rank.as_ref().map(|r| r.0), self.other.as_ref().map(|o| o.0), self.pile.as_ref().map(|p| p.0), self.worn.as_ref().map(|w| w.0)].into_iter().flatten());
        all
    }

    /// Il posto delle secondarie in [`Panel::zones`], quando sotto di loro c'è una descrizione: leggerla costa 3-4 s a foto (30/12), e
    /// un pezzo mai potenziato lì non ha altro.
    pub(crate) fn skippable(&self) -> Option<usize> {
        (self.subs.is_some() && self.pile.is_some() && !self.subs_end.is_empty()).then(|| self.head.len() + usize::from(self.main.is_some()))
    }

    /// Il pannello com'è in questa foto, che comincia a `origin`.
    pub(crate) fn fitted(&self, [ox, oy]: [u32; 2], shot: &RgbImage) -> Self {
        let mut panel = self.clone();
        if let (Some(subs), Some(([x, y, w, h], color))) = (&mut panel.subs, &self.badges) {
            if color.within([x - ox, y - oy, *w, *h], shot) > 25 {
                subs[2] = x - subs[0];
            }
        }
        panel
    }

    /// C'è scritto un pezzo? Aprendo, il pannello resta vuoto e fermo per un momento: il 2026-12-30 è passato per il primo posto, e
    /// uno vero è rimasto fuori. Pixel chiari nella testata: 47 da vuoto (le stelle dello sfondo), da 1035 in su in 239 foto.
    pub(crate) fn written(&self, frame: &RgbImage) -> bool {
        let bright = |&[x, y, w, h]: &Zone| {
            let mut light: Vec<i32> = crop(frame, [x, y, w, h]).pixels().map(|p| p.0.iter().map(|c| i32::from(*c)).sum()).collect();
            light.sort_unstable();
            let ground = light[light.len() / 2];
            light.iter().rev().take_while(|l| **l - ground > 200).count()
        };
        self.head.iter().map(bright).sum::<usize>() >= 200
    }

    /// Tutto ciò che si guarda: i testi, le icone e il colore della rarità.
    pub(crate) fn parts(&self) -> Vec<Zone> {
        let lamps = [&self.locked, &self.discarded].into_iter().flatten().map(|l| l.zone).chain(self.emblem.as_ref().map(|e| e.zone));
        let dots = self.stars.iter().map(|s| around(*s, STAR)).chain(self.portraits.iter().map(|p| around(*p, FACE)));
        self.zones().into_iter().chain(lamps).chain(dots).chain([self.rarity.zone]).collect()
    }

    /// Il rettangolo che contiene tutto ciò che si guarda.
    pub fn bounds(&self) -> Zone {
        let all = self.parts();
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
        for [x, y, w, h] in all {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + w), y1.max(y + h));
        }
        [x0, y0, x1 - x0, y1 - y0]
    }

    /// Principale e secondarie in un ritaglio solo: con le altre righe attorno l'OCR vede anche «SPD 4», che da solo perde.
    pub(crate) fn stats(&self) -> Option<Zone> {
        let ([ax, ay, aw, ah], [bx, by, bw, bh]) = (self.main?, self.subs?);
        let (x, y) = (ax.min(bx), ay.min(by));
        Some([x, y, (ax + aw).max(bx + bw) - x, (ay + ah).max(by + bh) - y])
    }

    /// Le righe lette nel ritaglio `[ox, oy, ..]` dello schermo, divise fra le zone in cui cade il loro centro.
    pub(crate) fn split(&self, lines: &[Line], [ox, oy, ..]: Zone) -> Vec<Vec<Line>> {
        let within = |l: &Line, [x, y, w, h]: Zone| {
            let (left, top) = (l.rect[0] + f64::from(ox) - f64::from(x), l.rect[1] + f64::from(oy) - f64::from(y));
            let inside = (0.0..f64::from(w)).contains(&(left + l.rect[2] / 2.0)) && (0.0..f64::from(h)).contains(&(top + l.rect[3] / 2.0));
            inside.then(|| Line { text: l.text.clone(), rect: [left, top, l.rect[2], l.rect[3]] })
        };
        self.zones().iter().map(|z| lines.iter().filter_map(|l| within(l, *z)).collect()).collect()
    }

    /// Il ritratto di chi lo indossa, in una foto del pannello. Dove non c'è, il fondo è scuro.
    pub(crate) fn portrait(&self, shot: &RgbImage) -> Option<RgbImage> {
        let [ox, oy] = self.origin();
        let lit = |p: &image::Rgb<u8>| p.0.iter().map(|c| u32::from(*c)).sum::<u32>() > 150;
        self.portraits.iter().map(|[x, y]| crop(shot, around([x - ox, y - oy], FACE))).find(|a| a.pixels().filter(|p| lit(p)).count() * 5 > a.pixels().len() * 2)
    }

    pub(crate) fn lit_stars(&self, shot: &RgbImage) -> u32 {
        let [ox, oy] = self.origin();
        let bright = |[x, y]: &[u32; 2]| {
            let star = crop(shot, around([x - ox, y - oy], STAR));
            star.pixels().map(|p| p.0.iter().map(|c| u32::from(*c)).sum::<u32>()).sum::<u32>() / star.pixels().len() as u32 > 450
        };
        self.stars.iter().filter(|s| bright(s)).count() as u32
    }

    pub fn origin(&self) -> [u32; 2] {
        let [x, y, ..] = self.bounds();
        [x, y]
    }

    /// Blocco e scarto in una foto del pannello.
    pub(crate) fn lamps(&self, photo: &RgbImage) -> [Option<bool>; 2] {
        let [ox, oy] = self.origin();
        let part = |[x, y, w, h]: Zone| crop(photo, [x - ox, y - oy, w, h]);
        [&self.locked, &self.discarded].map(|l| l.as_ref().and_then(|l| crate::tour::lamp(l, &part(l.zone))))
    }

    /// Ciò che cambia da un pezzo all'altro: i testi e il simbolo del set, senza lo sfondo animato attorno.
    fn changed(&self, a: &RgbImage, b: &RgbImage) -> bool {
        let zones: Vec<Zone> = self.zones().into_iter().chain(self.emblem.as_ref().map(|e| e.zone)).collect();
        changed(&zones, a, b)
    }
}

impl Grid {
    /// Colonna del cursore e altezza del suo lato sotto. Le righe non servono: scorrendo, il gioco le ferma dove vuole.
    pub fn cursor(&self, color: &Frame, frame: &RgbImage) -> Option<(u32, u32)> {
        let [x, y, w, h] = self.first;
        let bottom = (y + self.height).min(frame.height());
        let left = |c: u32| x + (f64::from(c) * self.step).round() as u32;
        // Il lato sotto e i due verticali, che passano nello spazio scuro fra le caselle: il fondo delle caselle più rare ha
        // lo stesso colore. Misurato su 5 fotogrammi: 17-18 punti dei verticali col cursore, al più 8 senza.
        let framed = |c: u32, y: u32| {
            let below = color.along(left(c), w, y, frame);
            let sides = if below >= WHOLE { color.beside([left(c), y - h, w, h], frame) } else { 0 };
            (sides >= 14).then_some((below + sides, y, c))
        };
        // Il più netto, non il primo: il 2026-12-30 un disegno chiaro sotto il cursore ne faceva un altro, 7 punti e 15 contro 10 e 18.
        (y + h - 4..bottom).flat_map(|y| (0..self.columns).map(move |c| (c, y))).filter_map(|(c, y)| framed(c, y)).max().map(|(_, y, c)| (c, y))
    }

    fn area(&self) -> Zone {
        [self.first[0], self.first[1], (f64::from(self.columns - 1) * self.step).round() as u32 + self.first[2], self.height]
    }
}

/// Un pezzo fotografato.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    pub n: usize,
    pub column: u32,
    pub rarity: Option<u8>,
    /// Il pannello non è cambiato rispetto al pezzo prima: due pezzi uguali, o un pannello in ritardo.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub same: bool,
    pub ms: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum Move {
    /// Casella e pannello nuovi.
    Done,
    /// Casella nuova, pannello uguale fino alla scadenza.
    Same,
    /// Il cursore non si è mosso, nemmeno ripremendo.
    Stuck,
}

/// Quanto si aspetta il cursore prima di dire che il tasto si è perso, e il pannello. Di solito bastano 100 e 250 ms, ma il
/// 2026-12-30 un cursore è arrivato dopo 450: ripremendo si è saltato un pezzo.
const CURSOR: Duration = Duration::from_millis(1000);
const SCROLL: Duration = Duration::from_millis(70);
/// Per quanto il cursore che pulsa può non riconoscersi restando fermo dov'è.
const BLINK: Duration = Duration::from_millis(150);
/// Quanto resta fermo il cursore quando a dire che la griglia è scorsa è solo il pannello: più del suo ritardo. Il 2026-12-30 il
/// pannello è cambiato prima che il cursore scendesse, e il giro si è creduto ancora sulla riga di sopra.
const UNSEEN: Duration = Duration::from_millis(600);
/// Armi uguali in fila sono la norma; fra i pezzi con statistiche a caso un pannello uguale è quasi sempre in ritardo (tre su 2551
/// il 2026-12-30), e si aspetta il triplo.
const PANEL: Duration = Duration::from_millis(400);
/// Quante volte, a metà riga, si lasciano arrivare i tasti arretrati prima di arrendersi: con le riprove 45 s.
const DEAF: usize = 5;
/// Quanto può restare vuoto un pannello prima di fermarsi: misurato 230-330 ms, con margine per un PC carico.
const EMPTY: Duration = Duration::from_secs(3);

pub struct Walk<'a, C> {
    pub console: &'a mut C,
    pub(crate) screens: &'a ShelfScreens,
    pub(crate) page: &'a Page,
    pub(crate) frame: RgbImage,
    pub(crate) at: (u32, u32),
    patience: Duration,
}

impl<'a, C: Console> Walk<'a, C> {
    pub fn new(console: &'a mut C, screens: &'a ShelfScreens, page: &'a Page) -> Result<Self, String> {
        let start = console.now();
        loop {
            let frame = console.pixels([0, 0, screens.size[0], screens.size[1]])?;
            // Dove il pannello passa dal nero, il cursore c'è già prima della scritta.
            let ready = !page.wraps || page.panel.written(&frame);
            if let Some(at) = page.grid.cursor(&screens.cursor, &frame).filter(|_| ready) {
                return Ok(Self { console, screens, page, frame, at, patience: CURSOR });
            }
            if console.since(start) > Duration::from_secs(3) {
                return Err(format!("{}: non vedo il cursore nella griglia, non premo", page.id));
            }
            console.wait(Duration::from_millis(30));
        }
    }

    /// Quanto aspettare un cursore fermo prima di ripremere.
    pub fn patient(self, patience: Duration) -> Self {
        Self { patience, ..self }
    }

    /// Il cursore è ancora sull'ultimo pezzo fotografato? Allora il giro può proseguire da lì.
    pub fn stands_on(&self, last: &Shot, photo: &RgbImage) -> bool {
        let bounds = self.page.panel.bounds();
        let mut then = self.frame.clone();
        if photo.dimensions() != (bounds[2], bounds[3]) {
            return false;
        }
        image::imageops::replace(&mut then, photo, i64::from(bounds[0]), i64::from(bounds[1]));
        self.at.0 == last.column && !rewritten(&self.page.panel.zones(), &then, &self.frame)
    }

    /// Tutti i pezzi dall'inizio, a serpentina: `keep` riceve la foto del pannello di ognuno.
    pub fn run(&mut self, keep: &mut dyn FnMut(Shot, RgbImage) -> Result<(), String>) -> Result<usize, String> {
        self.resume(&[], keep)
    }

    /// Come [`Walk::run`], dopo i pezzi già fotografati di `before`.
    pub fn resume(&mut self, before: &[Shot], keep: &mut dyn FnMut(Shot, RgbImage) -> Result<(), String>) -> Result<usize, String> {
        self.each(before, &mut |_, shot, photo| keep(shot, photo))
    }

    /// Lo stesso, ma `visit` può usare la console col cursore ancora sul pezzo. Se lo cambia aggiorna `frame`.
    pub(crate) fn each(&mut self, before: &[Shot], visit: &mut dyn FnMut(&mut Self, Shot, RgbImage) -> Result<(), String>) -> Result<usize, String> {
        if before.is_empty() && (self.at.0 != 0 || self.at.1.abs_diff(self.page.grid.first[1] + self.page.grid.first[3]) > 6) {
            return Err(format!("{}: il cursore parte da {:?}, non dalla prima casella", self.page.id, self.at));
        }
        let start = self.console.now();
        let is_poor = |s: &Shot| s.rarity.is_some_and(|r| r < self.page.least_rarity);
        let mut poor = before.iter().rev().take_while(|s| is_poor(s)).count() as u32;
        let (mut n, mut same) = (before.len(), false);
        let mut right = match before {
            [.., a, b] if a.column != b.column => b.column > a.column,
            [.., b] => b.column == 0,
            [] => true,
        };
        let earlier = before.last().map_or(0, |s| s.ms);
        let mut taken = !before.is_empty();
        let total = if self.page.wraps { Some(self.total()?.0.ok_or(format!("{}: non leggo quanti pezzi ci sono", self.page.id))?) } else { None };
        loop {
            if !std::mem::take(&mut taken) {
                let bounds = self.page.panel.bounds();
                let shot = Shot { n, column: self.at.0, rarity: self.rarity(), same, ms: earlier + self.console.since(start).as_millis() as u64 };
                poor = if shot.rarity.is_some_and(|r| r < self.page.least_rarity) { poor + 1 } else { 0 };
                let photo = crop(&self.frame, bounds);
                visit(self, shot, photo)?;
                n += 1;
            }
            if poor >= self.page.grid.columns || total == Some(n) {
                return Ok(n);
            }
            let edge = if right { self.page.grid.columns - 1 } else { 0 };
            let column = self.at.0;
            let side = if right { "RT" } else { "LT" };
            let mut moved = if column == edge { Move::Stuck } else { self.step(side)? };
            // Fuori dai bordi o i pezzi sono finiti, e lo dice il conto del gioco, o il gioco è sordo: i tasti arretrati arriveranno
            // tutti insieme (31/12, reliquia 1400 e cono 22). Si aspettano e si riprova; mai ↓, che porterebbe su una riga ignota.
            let mut waits = 0;
            while moved == Move::Stuck && column != edge {
                let end = self.finished(n);
                if end.is_ok() || waits == DEAF {
                    return end;
                }
                waits += 1;
                let since = self.console.now();
                while self.console.since(since) < self.patience * 3 {
                    self.console.wait(BEAT);
                }
                // Dove oltre il bordo si va a capo, gli arretrati possono aver cambiato riga: ripremendo si salterebbero dei pezzi.
                let now = self.console.pixels(self.whole())?;
                if self.page.grid.cursor(&self.screens.cursor, &now).is_some_and(|at| at.1.abs_diff(self.at.1) > 4) {
                    return Err(format!("{}: dopo {n} pezzi i tasti in ritardo hanno cambiato riga: ne salterei, mi fermo", self.page.id));
                }
                moved = self.step(side)?;
            }
            // In fondo alla riga.
            if moved == Move::Stuck {
                moved = self.step("DN")?;
                if moved == Move::Stuck {
                    return self.finished(n);
                }
                // L'ultima riga può essere più corta: il cursore finisce sul suo ultimo pezzo, e si prosegue verso l'altro lato.
                if self.at.0 != column && right {
                    right = false;
                } else if self.at.0 != column {
                    return Err(format!("{}: scendendo dalla colonna {column} il cursore è alla {}", self.page.id, self.at.0));
                } else {
                    right = !right;
                }
            }
            same = moved == Move::Same;
        }
    }

    fn finished(&mut self, n: usize) -> Result<usize, String> {
        let (total, written) = self.total()?;
        if total == Some(n) { Ok(n) } else { Err(format!("{}: fermo dopo {n} pezzi, il gioco dice «{written}»", self.page.id)) }
    }

    /// Quanti pezzi dice il gioco, e com'è scritto.
    fn total(&mut self) -> Result<(Option<usize>, String), String> {
        let written = text(&self.console.look(&[self.page.count])?.remove(0));
        let total = written.split('/').next().map(|t| t.chars().filter(char::is_ascii_digit).collect::<String>()).and_then(|t| t.parse::<usize>().ok());
        Ok((total, written))
    }

    pub(crate) fn whole(&self) -> Zone {
        [0, 0, self.screens.size[0], self.screens.size[1]]
    }

    fn rarity(&self) -> Option<u8> {
        rarity(&self.page.panel.rarity, &crop(&self.frame, self.page.panel.rarity.zone))
    }

    fn step(&mut self, button: &str) -> Result<Move, String> {
        let before = std::mem::take(&mut self.frame);
        let (area, panel) = (self.page.grid.area(), &self.page.panel);
        let (column, height) = self.at;
        let half = self.page.grid.first[3] / 2;
        // Oltre l'ultima colonna Wuthering Waves va a capo, e Zenless torna in testa alla riga: un → in ritardo arrivato lì porta sulla riga dopo (31/12, 11 pezzi saltati).
        let last = self.page.grid.columns - 1;
        let (edge, opposite) = match button {
            "RT" => (column + 1 == last, 0),
            "LT" => (column == 1, last),
            _ => (false, 0),
        };
        let mut wrapped = false;
        // Di lato conta solo la casella accanto: un riquadro visto altrove è un'animazione, non un arrivo.
        let arrived = |at: (u32, u32), frame: &RgbImage| match button {
            "RT" => at.0 == column + 1 && at.1.abs_diff(height) <= 4,
            "LT" => at.0 + 1 == column && at.1.abs_diff(height) <= 4,
            // Una riga corta porta indietro. In fondo alla finestra scorre la griglia e il cursore resta dov'è, o quasi; fra
            // righe dello stesso oggetto la griglia sembra ferma, e lo scorrimento lo dice il pannello.
            _ => at.0 <= column && (at.1 > height + half || (at.1 + half > height && (scrolled(&before, frame, area) || panel.changed(&before, frame)))),
        };
        // Ripremere ↓ mentre si aspetta ancora la prova dello scorrimento salterebbe una riga.
        let patience = if button == "DN" { self.patience + UNSEEN } else { self.patience };
        // Il gioco può non sentire i tasti per qualche secondo: il 2026-12-30 due ← di fila, poi due ↓.
        const TRIES: usize = 5;
        let mut back = None;
        let mut repeated = false;
        'tries: for _ in 0..TRIES {
            self.console.press(button, "il pezzo accanto")?;
            let mut start = self.console.now();
            let mut moved: Option<Instant> = None;
            let mut held: (Option<(u32, u32)>, Instant) = (None, start);
            let mut glimpsed = start;
            loop {
                let frame = self.console.pixels(self.whole())?;
                let at = self.page.grid.cursor(&self.screens.cursor, &frame);
                // Il riquadro che pulsa cambia altezza di qualche pixel e per qualche fotogramma non si riconosce: è fermo lo stesso. Fra
                // righe dello stesso set, dove deve starci per `UNSEEN`, il conto non finiva mai (Zenless, 1/1: un ↓ su tre).
                let gone = self.console.since(glimpsed) > BLINK;
                if at.is_some_and(|a| gone || held.0.is_none_or(|b| a.0 != b.0 || a.1.abs_diff(b.1) > 4)) {
                    held = (at, self.console.now());
                }
                if at.is_some() {
                    glimpsed = self.console.now();
                }
                // Mentre la griglia scorre un disegno dorato può passare per il cursore: scendendo deve stare fermo, e di più se
                // dice che la riga è corta.
                let rest = match at {
                    Some(at) if button == "DN" && at.0 != column => SCROLL * 4,
                    Some(at) if button == "DN" && at.1 <= height + half && !scrolled(&before, &frame, area) => UNSEEN,
                    Some(_) if button == "DN" => SCROLL,
                    _ => Duration::ZERO,
                };
                // Tornati da un a capo la griglia può essere scorsa: l'altezza non dice più nulla.
                let returned = |at: (u32, u32)| wrapped && at.0 == last - opposite;
                let here = at.filter(|at| self.console.since(held.1) >= rest && (arrived(*at, &frame) || returned(*at)));
                if moved.is_none() && here.is_some() {
                    moved = Some(self.console.now());
                }
                // Dopo uno scorrimento la griglia può somigliare a quella di prima: basta averlo visto una volta.
                if let (Some(since), Some(at)) = (moved, here.or(at.filter(|at| button == "DN" && at.0 == column))) {
                    let changed = self.page.panel.changed(&before, &frame);
                    // Tornati indietro, il pannello può essere ancora quello del pezzo superato: si aspetta sempre.
                    // Sull'ultima colonna, dopo un tasto ripetuto, si lascia arrivare quello che forse era solo in ritardo.
                    let settling = edge && repeated && self.console.since(since) < patience;
                    let long = if self.page.kind == Kind::Gear { PANEL * 3 } else { PANEL };
                    if !settling && ((changed && back.is_none()) || self.console.since(since) > long) {
                        let calm = self.settled(frame)?;
                        // Mentre il pannello si fermava un tasto sentito due volte può aver portato oltre: la foto sarebbe del pezzo dopo.
                        if button != "DN" && self.page.grid.cursor(&self.screens.cursor, &calm).is_some_and(|c| c.0 != at.0) {
                            continue;
                        }
                        // Scendendo la griglia può assestarsi ancora: con l'altezza di prima nessun passo di lato combacerebbe (Zenless, 1/1).
                        let rested = self.page.grid.cursor(&self.screens.cursor, &calm).filter(|c| button == "DN" && c.0 == at.0);
                        (self.at, self.frame) = (rested.unwrap_or(at), calm);
                        if button == "DN" && repeated && at.0 == column && self.back_up(&before)? {
                            repeated = false;
                            continue 'tries;
                        }
                        return Ok(if changed { Move::Done } else { Move::Same });
                    }
                }
                // Tasti creduti persi e solo in ritardo portano oltre: si torna indietro, una casella per volta.
                let beyond = |at: (u32, u32)| at.1.abs_diff(height) <= 4 && match button {
                    "RT" => at.0 > column + 1,
                    "LT" => at.0 + 1 < column,
                    _ => false,
                };
                if back != at && at.is_some_and(beyond) {
                    // Anche dopo averlo visto arrivare: il tasto in ritardo può farsi sentire subito dopo quello ripetuto.
                    (back, moved, start) = (at, None, self.console.now());
                    self.console.press(if button == "RT" { "LT" } else { "RT" }, "il pezzo saltato")?;
                }
                if edge && !wrapped && at.is_some_and(|at| at.0 == opposite) {
                    (wrapped, back, moved, start) = (true, at, None, self.console.now());
                    self.console.press(if button == "RT" { "LT" } else { "RT" }, "la riga di prima")?;
                }
                if (moved.is_none() || here.is_none()) && self.console.since(start) > patience {
                    if wrapped {
                        return Err(format!("{}: andato a capo con {button} e non tornato: salterei dei pezzi, mi fermo", self.page.id));
                    }
                    self.regain()?;
                    repeated = true;
                    break;
                }
                self.console.wait(Duration::from_millis(4));
            }
        }
        self.frame = before;
        Ok(Move::Stuck)
    }

    /// Se il fuoco è finito dove si sfogliano le pagine lo riporta in griglia, sulla casella di prima. Il riquadro là resta acceso
    /// anche senza fuoco: il 31/12 cinque ↓ dati credendosi in griglia hanno sfogliato cinque pagine.
    fn regain(&mut self) -> Result<(), String> {
        let (Some(out), Some(back)) = (self.screens.leave[..self.screens.release].last().and_then(|g| g.shows.as_ref()), self.screens.grasp.first()) else { return Ok(()) };
        if !written(self.console, out)? {
            return Ok(());
        }
        self.console.press(&back.button, "il fuoco torna in griglia")?;
        let start = self.console.now();
        while self.console.since(start) < Duration::from_millis(2500) {
            self.console.wait(Duration::from_millis(60));
            let at = self.page.grid.cursor(&self.screens.cursor, &self.console.pixels(self.whole())?);
            if at.is_some_and(|at| at.0 == self.at.0 && at.1.abs_diff(self.at.1) <= 4) && !written(self.console, out)? {
                return Ok(());
            }
        }
        Err(format!("{}: il fuoco è uscito dalla griglia e non torna sulla stessa casella: mi fermo", self.page.id))
    }

    /// Dopo un ↓ ripetuto: il primo poteva essere solo in ritardo, e allora si è saltata una riga (31/12, col PC carico: sei pezzi).
    /// Sale di una: `true` = è la riga di partenza `start`, e si riscende; `false` = è quella saltata, e si prosegue da lì.
    fn back_up(&mut self, start: &RgbImage) -> Result<bool, String> {
        let below = self.frame.clone();
        for again in [false, true] {
            self.console.press("UP", "la riga sopra")?;
            let since = self.console.now();
            while self.console.since(since) < self.patience * 3 {
                self.console.wait(Duration::from_millis(17));
                let frame = self.console.pixels(self.whole())?;
                let Some(at) = self.page.grid.cursor(&self.screens.cursor, &frame) else { continue };
                if self.page.panel.changed(&below, &frame) || at.1.abs_diff(self.at.1) > 6 {
                    // Dopo due ↑ il primo può arrivare per ultimo: gli si lascia il tempo.
                    self.console.wait(if again { self.patience } else { SCROLL });
                    let frame = if again { self.console.pixels(self.whole())? } else { frame };
                    self.frame = self.settled(frame)?;
                    self.at = self.page.grid.cursor(&self.screens.cursor, &self.frame).unwrap_or(at);
                    let home = !self.page.panel.changed(start, &self.frame);
                    if again && !home {
                        return Err(format!("{}: due ↑ e non è la riga di partenza: non so su che riga sono, mi fermo", self.page.id));
                    }
                    return Ok(home);
                }
            }
        }
        Err(format!("{}: ↓ ripetuto e ↑ senza effetto: non so su che riga sono, mi fermo", self.page.id))
    }

    /// Il pannello quando due fotogrammi di fila sono uguali: lo stream può consegnarlo a metà.
    fn settled(&mut self, mut frame: RgbImage) -> Result<RgbImage, String> {
        // Fra un pezzo e l'altro il pannello può restare nero per un momento: fermo sì, ma vuoto. Il limite è a tempo: contando i
        // giri, un fotogramma consegnato in fretta li finiva prima del nero e se ne teneva la foto (31/12).
        let (start, long) = (self.console.now(), Duration::from_millis(self.page.fade_ms * 12));
        loop {
            self.console.wait(Duration::from_millis(self.page.fade_ms));
            let next = self.console.pixels(self.whole())?;
            let written = !self.page.wraps || self.page.panel.written(&next);
            let still = !self.page.panel.changed(&frame, &next);
            frame = next;
            if written && (still || self.console.since(start) > long) {
                return Ok(frame);
            }
            if self.console.since(start) > EMPTY {
                return Err(format!("{}: il pannello è rimasto vuoto, non ne tengo la foto", self.page.id));
            }
        }
    }
}

/// In una di queste zone è cambiato del testo, e non solo il rumore del video?
pub(crate) fn changed(zones: &[Zone], a: &RgbImage, b: &RgbImage) -> bool {
    zones.iter().any(|z| differing(*z, a, b) > 25)
}

/// Quanti pixel di una zona cambiano fra due fotogrammi più del rumore del video.
pub(crate) fn differing([x, y, w, h]: Zone, a: &RgbImage, b: &RgbImage) -> usize {
    let light = |p: &image::Rgb<u8>| p.0.iter().map(|c| i32::from(*c)).sum::<i32>();
    (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y))).filter(|(x, y)| (light(a.get_pixel(*x, *y)) - light(b.get_pixel(*x, *y))).abs() > 120).count()
}

fn scrolled(a: &RgbImage, b: &RgbImage, [x, y, w, h]: Zone) -> bool {
    let differ = (y..y + h).step_by(5).flat_map(|y| (x..x + w).step_by(5).map(move |x| (x, y))).filter(|(x, y)| a.get_pixel(*x, *y).0[1].abs_diff(b.get_pixel(*x, *y).0[1]) > 40).count();
    differ * 10 > (w / 5 * (h / 5)) as usize
}

/// Le scritte di una zona sono altre? Conta le forme, non la luce: fra un'accensione e l'altra della console cambia la curva dei toni
/// (1/1, Zenless: 162 diventa 327 sui bordi delle lettere), e nessun fattore la riporta. Misurato: al più 20 punti sullo stesso disco, da 689 in su su altri.
fn rewritten(zones: &[Zone], a: &RgbImage, b: &RgbImage) -> bool {
    zones.iter().any(|&[x, y, w, h]| {
        let lit = |i: &RgbImage| {
            let light: Vec<u32> = (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y))).map(|(x, y)| i.get_pixel(x, y).0.iter().map(|c| u32::from(*c)).sum()).collect();
            let top = light.iter().max().copied().unwrap_or(0);
            light.into_iter().map(|l| l * 10 >= top * 6).collect::<Vec<bool>>()
        };
        let (a, b) = (lit(a), lit(b));
        let (w, h) = (w as usize, h as usize);
        let close = |m: &[bool], n: usize| {
            let (x, y) = (n % w, n / w);
            (y.saturating_sub(1)..(y + 2).min(h)).any(|y| (x.saturating_sub(1)..(x + 2).min(w)).any(|x| m[y * w + x]))
        };
        (0..w * h).filter(|n| (a[*n] && !close(&b, *n)) || (b[*n] && !close(&a, *n))).count() > 25
    })
}

pub(crate) fn crop(frame: &RgbImage, [x, y, w, h]: Zone) -> RgbImage {
    image::imageops::crop_imm(frame, x, y, w, h).to_image()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zenless, 1/1: la stessa scritta in un'altra accensione della console, più chiara e coi bordi schiariti il doppio.
    #[test]
    fn the_same_words_in_another_light_are_not_rewritten() {
        let words = |at: u32, edge: u8, full: u8| {
            let mut i = RgbImage::from_pixel(120, 30, image::Rgb([8; 3]));
            for n in 0..8 {
                (8..22).for_each(|y| (0..4).for_each(|x| i.put_pixel(at + n * 12 + x, y, image::Rgb([if x == 0 { edge } else { full }; 3]))));
            }
            i
        };
        assert!(!rewritten(&[[0, 0, 120, 30]], &words(5, 54, 200), &words(5, 109, 250)));
        assert!(rewritten(&[[0, 0, 120, 30]], &words(5, 54, 200), &words(10, 109, 250)));
    }

    /// Il riquadro vero e, 38 pixel sotto, uno a metà fatto dai suoi lati e dai disegni della riga seguente.
    #[test]
    fn a_half_frame_below_is_not_the_cursor() {
        let grid = Grid { first: [20, 20, 60, 80], step: 70.0, columns: 2, height: 200 };
        let color = Frame { color: [235, 225, 185], near: 45, to: None };
        let mut frame = RgbImage::new(200, 260);
        let gold = image::Rgb([235, 225, 185]);
        let mut line = |x0: u32, x1: u32, y0: u32, y1: u32| (y0..=y1).for_each(|y| (x0..=x1).for_each(|x| frame.put_pixel(x, y, gold)));
        line(90, 150, 100, 100);
        line(90, 90, 20, 125);
        line(150, 150, 20, 125);
        line(90, 135, 138, 138);
        assert_eq!(grid.cursor(&color, &frame), Some((1, 100)));
    }

    /// Accanto a «+25» il simbolo sta più a destra che accanto a «+0» (dal vivo, 30/12: 11 pixel).
    #[test]
    fn an_emblem_is_found_wherever_the_level_leaves_it() {
        let icon = |x: u32, y: u32| if (x + y) % 9 < 4 { image::Rgb([40, 200, 120]) } else { image::Rgb([20, 30, 25]) };
        let area = |at: u32| RgbImage::from_fn(50, 24, |x, y| if (at..at + 20).contains(&x) && (2..22).contains(&y) { icon(x - at, y - 2) } else { image::Rgb([60, 40, 40]) });
        let other = print_of(&RgbImage::from_fn(20, 20, |x, _| image::Rgb([(x * 12) as u8, 90, 200])));
        let known = [("Green".to_owned(), print_of(&RgbImage::from_fn(20, 20, icon))), ("Blue".to_owned(), other)].into();
        let emblem = Emblem { zone: [0, 0, 50, 24], side: 20, near: 12.0, known };
        assert_eq!((emblem.read(&area(5)), emblem.read(&area(27))), (Some("Green"), Some("Green")));
        assert_eq!(emblem.read(&RgbImage::from_pixel(50, 24, image::Rgb([60, 40, 40]))), None);
    }

    /// Un altro sfondo allontana il simbolo da tutti; un simbolo a metà fra due noti non è nessuno dei due.
    #[test]
    fn an_emblem_is_told_by_how_much_closer_it_is() {
        let flat = |v: u8| RgbImage::from_pixel(20, 20, image::Rgb([v; 3]));
        let known = [("Dark".to_owned(), print_of(&flat(40))), ("Light".to_owned(), print_of(&flat(70)))].into();
        let emblem = Emblem { zone: [0, 0, 20, 20], side: 20, near: 20.0, known };
        assert_eq!(emblem.read(&flat(30)), Some("Dark"));
        assert_eq!(emblem.read(&flat(54)), None);
        assert_eq!(emblem.read(&flat(15)), None);
    }

    /// L'OCR lento dice dopo i 2,5 s che la schermata nuova c'è: il cursore di quella prima non c'è più, ma non è un errore.
    #[test]
    fn a_screen_seen_late_is_not_a_lost_cursor() {
        struct Slow {
            clock: std::time::Instant,
            pressed: Vec<String>,
            since: Option<std::time::Instant>,
        }
        impl Console for Slow {
            fn press(&mut self, button: &str, _: &str) -> Result<(), String> {
                self.pressed.push(button.to_owned());
                self.since = Some(self.clock);
                Ok(())
            }
            fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
                // Il fotogramma è di prima della lettura.
                let open = self.since.is_some_and(|at| self.clock - at > Duration::from_millis(500));
                self.clock += Duration::from_secs(3);
                Ok(zones.iter().map(|z| vec![Line { text: if z[1] == 0 { if open { "Bank" } else { "Menu" } } else { "" }.into(), rect: [0.0; 4] }]).collect())
            }
            fn pixels(&mut self, [_, _, w, h]: Zone) -> Result<RgbImage, String> {
                let lit = self.pressed.iter().all(|b| b != "X");
                Ok(RgbImage::from_pixel(w, h, image::Rgb(if lit { [235, 225, 185] } else { [0; 3] })))
            }
            fn wait(&mut self, time: Duration) {
                self.clock += time;
            }
            fn now(&self) -> std::time::Instant {
                self.clock
            }
        }
        let path: Vec<Go> = serde_json::from_str(
            r#"[{"button":"RT","expect":"il cursore sulla voce","cursor":[10,10,40,40]},{"button":"X","expect":"si apre","shows":{"zone":[0,0,50,10],"text":"Bank"}}]"#,
        )
        .unwrap();
        let color: Frame = serde_json::from_str(r#"{"color":[235,225,185],"near":45}"#).unwrap();
        let mut console = Slow { clock: std::time::Instant::now(), pressed: Vec::new(), since: None };
        assert_eq!(color.follow([100, 100], &mut console, &path), Ok(()));
        assert_eq!(console.pressed, ["X"]);
    }

    #[test]
    fn rows_read_together_go_back_to_their_zone() {
        let panel = r#"{"head":[[0,0,90,20]],"main":[10,30,80,20],"subs":[10,52,80,60],"worn":[[0,120,90,10],"Worn"],"rarity":{"zone":[0,0,90,20],"hues":{}}}"#;
        let mut panel: Panel = serde_json::from_str(panel).unwrap();
        let zone = panel.stats().unwrap();
        assert_eq!(zone, [10, 30, 80, 82]);
        let line = |text: &str, y: f64| Line { text: text.into(), rect: [60.0, y, 10.0, 16.0] };
        let found = panel.split(&[line("4", 2.0), line("19", 25.0)], zone);
        assert_eq!(found, [vec![], vec![line("4", 2.0)], vec![line("19", 3.0)], vec![]]);

        panel.badges = Some(([70, 52, 20, 60], Frame { color: [80, 165, 130], near: 40, to: None }));
        let mut shot = RgbImage::new(90, 130);
        assert_eq!(panel.fitted([0, 0], &shot).subs, Some([10, 52, 80, 60]));
        (0..100).for_each(|n| shot.put_pixel(72 + n % 10, 60 + n / 10, image::Rgb([80, 160, 125])));
        assert_eq!(panel.fitted([0, 0], &shot).subs, Some([10, 52, 60, 60]), "i bollini restano fuori");

        assert_eq!(panel.skippable(), None);
        (panel.subs_end, panel.pile) = ("Skill".into(), Some(([0, 20, 9, 9], "Owned".into())));
        assert_eq!(panel.skippable().map(|n| panel.zones()[n]), panel.subs);
    }
}
