//! I personaggi in due tempi, come l'inventario: prima si fotografano le schede di ognuno alla velocità della console, poi si
//! leggono le foto. Dove si è lo dicono i colori della voce scelta, non l'OCR; il solo ✕ vuole titolo e voce visti subito prima.

use std::time::{Duration, Instant};

use image::RgbImage;
use serde::{Deserialize, Serialize};

use crate::screens::{around_plus, Sign, Zone};
use crate::shelf::{changed, Frame, Go, Panel};
use crate::tour::{plus, text, Console};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlbumScreens {
    pub size: [u32; 2],
    pub tap_ms: u32,
    /// Il colore del cursore nel menu del gioco e della voce scelta nel menu delle schede.
    pub cursor: Frame,
    /// Dal gioco alla prima scheda del primo personaggio, e ritorno.
    pub enter: Vec<Go>,
    pub leave: Vec<Go>,
    /// Il nome del giocatore, sulla schermata a cui porta il primo tasto di `enter`: è quello che porta il protagonista.
    pub player: Zone,
    /// Come si chiama il protagonista nel catalogo.
    pub protagonist: String,
    /// «Forma / Nome», visibile in ogni scheda: cambia col personaggio.
    pub who: Zone,
    pub next_role: String,
    pub previous_role: String,
    pub tabs: Vec<Tab>,
    /// I tasti che scorrono le schede, avanti e indietro.
    pub turn: [String; 2],
    pub gear: Slots,
    pub read: Read,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tab {
    pub id: String,
    /// La sua voce nel menu, colorata quando è scelta.
    pub menu: Zone,
    /// Ciò che si fotografa.
    pub keep: Vec<Zone>,
}

/// La lista dei pezzi, che si apre sul primo posto col pezzo indossato sotto il cursore.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slots {
    /// La scheda da cui si apre, e il titolo che si deve leggere prima di premere ✕.
    pub tab: String,
    pub from: Sign,
    /// Cosa si legge a lista aperta. Lì ✕ toglie il pezzo: non si preme più.
    pub shows: Sign,
    pub close: String,
    /// Le linguette dei posti, nell'ordine del profilo, col colore di quella scelta.
    pub marks: Vec<Zone>,
    pub color: Frame,
    pub turn: [String; 2],
    /// Il centro del «+» di ogni posto vuoto, nella scheda.
    pub plus: Vec<[u32; 2]>,
    pub panel: Panel,
}

/// Dove si legge cosa, nelle foto delle schede.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Read {
    pub name: At,
    pub weapon: At,
    /// Cosa c'è scritto al posto dell'arma quando manca.
    pub no_weapon: String,
    pub tracks: std::collections::BTreeMap<String, At>,
    /// Gli alberi dei livelli: di un personaggio vale il primo di cui il catalogo conosce tutti i percorsi.
    #[serde(default)]
    pub trees: Vec<Tree>,
}

/// Livelli «letto/massimo» sparsi in una zona, che salgono e scendono col personaggio: si legge la zona intera, li distinguono
/// la colonna e l'ordine dall'alto.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tree {
    pub tab: String,
    pub zone: Zone,
    pub columns: Vec<Column>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Column {
    /// Da quale x a quale x dello schermo sta il centro di un livello.
    pub x: [u32; 2],
    /// I percorsi dall'alto in basso.
    pub tracks: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct At {
    pub tab: String,
    pub zone: Zone,
}

impl AlbumScreens {
    pub fn parse(json: &str) -> Result<Self, String> {
        let s: Self = serde_json::from_str(json).map_err(|e| format!("album: schermate illeggibili: {e}"))?;
        let errors = s.validate();
        if errors.is_empty() { Ok(s) } else { Err(errors.join("\n")) }
    }

    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        let g = &self.gear;
        let places = [&self.read.name, &self.read.weapon].into_iter().chain(self.read.tracks.values()).map(|a| (&a.tab, a.zone));
        let mut zones = vec![self.player, self.who, g.from.zone, g.shows.zone, g.panel.bounds()];
        zones.extend(self.tabs.iter().flat_map(|t| t.keep.iter().chain([&t.menu])).chain(&g.marks));
        zones.extend(self.enter.iter().chain(&self.leave).flat_map(|go| [go.cursor, go.shows.as_ref().map(|s| s.zone)]).flatten());
        zones.extend(g.plus.iter().map(|p| around_plus(*p)));
        for [x, y, w, h] in zones {
            if w == 0 || h == 0 || x + w > self.size[0] || y + h > self.size[1] {
                errors.push(format!("zona [{x}, {y}, {w}, {h}] fuori da {}×{}", self.size[0], self.size[1]));
            }
        }
        for (tab, zone) in places.chain(self.read.trees.iter().map(|t| (&t.tab, t.zone))) {
            let inside = |t: &&Tab| t.id == *tab && t.keep.iter().any(|k| contains(*k, zone));
            if !self.tabs.iter().any(|t| inside(&t)) {
                errors.push(format!("{zone:?} non sta in nessuna foto di «{tab}»"));
            }
        }
        if !self.tabs.iter().any(|t| t.id == g.tab) || g.plus.len() != g.marks.len() {
            errors.push("gear: scheda ignota, o «+» e linguette in numero diverso".into());
        }
        if self.tabs.first().is_none_or(|t| t.id != self.read.name.tab) {
            errors.push("il nome si legge nella prima scheda".into());
        }
        let enter = self.enter.iter().zip(self.enter.iter().skip(1)).filter(|(before, go)| go.button == "X" && before.cursor.is_none());
        errors.extend(enter.map(|(_, go)| format!("✕ («{}») senza un cursore visto subito prima", go.expect)));
        // Fuori da ✕, che ha i suoi controlli, qui ci si sposta soltanto.
        let moves = self.turn.iter().chain(&g.turn).chain([&self.next_role, &self.previous_role]);
        errors.extend(moves.filter(|b| !["UP", "DN", "LT", "RT", "L1", "R1", "L2", "R2"].contains(&b.as_str())).map(|b| format!("{b} non è un tasto che sposta")));
        // Il 2026-12-30 «Relics» si leggeva anche in «Relic Switch»: a lista aperta il controllo prima di ✕ avrebbe detto sì.
        if ludus_gear::read::contains(&g.shows.text, &g.from.text) {
            errors.push(format!("gear: «{}» si legge anche in «{}», dove ✕ toglie il pezzo", g.from.text, g.shows.text));
        }
        if g.close != "O" {
            errors.push("gear.close: dalla lista si esce solo con ◯".into());
        }
        errors
    }
}

/// Lo stesso «Forma / Nome»? La zona può tagliare il nome qualche lettera prima o dopo.
fn alike(a: &str, b: &str) -> bool {
    let key = |t: &str| t.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<Vec<_>>();
    let split = |t: &str| t.split_once('/').map(|(form, name)| (key(form), key(name)));
    let (Some((form, a)), Some((other, b))) = (split(a), split(b)) else { return !key(a).is_empty() && key(a) == key(b) };
    let (short, long) = (a.len().min(b.len()), a.len().max(b.len()));
    let shared = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    form == other && (a == b || short >= 5 && long - short <= 4 && shared + 1 >= short)
}

pub(crate) fn contains([x, y, w, h]: Zone, [a, b, c, d]: Zone) -> bool {
    a >= x && b >= y && a + c <= x + w && b + d <= y + h
}

/// Una foto: di una scheda, o del pannello di un posto.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Photo {
    pub role: usize,
    /// L'id della scheda, o quello dato a [`slot_view`].
    pub view: String,
    pub ms: u64,
}

pub fn slot_view(n: usize) -> String {
    format!("slot{n}")
}

/// Tutti i posti mostrano il «+»: la lista non si apre e questa foto lo ricorda.
pub const BARE: &str = "bare";

/// Come [`LOST`], ma per il cambio di posto, dove un tasto ripetuto per sbaglio lo scopre il controllo in fondo.
const DEAF: Duration = Duration::from_millis(700);
const LOST: Duration = Duration::from_millis(900);
/// Cambiando personaggio un tasto creduto perso e solo in ritardo ne salterebbe uno.
const LOST_ROLE: Duration = Duration::from_millis(2500);
const FRESH: Duration = Duration::from_millis(1500);
/// Quanto deve restare fermo un testo per crederci.
const STILL: Duration = Duration::from_millis(80);
/// Pixel del colore giusto che dicono «scelta»: misurati 27-47, le altre voci 0.
const LIT: usize = 14;

pub struct Album<'a, C> {
    pub console: &'a mut C,
    pub screens: &'a AlbumScreens,
    /// Quanti personaggi al massimo.
    pub most: usize,
}

type Keep<'k> = dyn FnMut(Photo, RgbImage, &[Zone]) -> Result<(), String> + 'k;

impl<C: Console> Album<'_, C> {
    /// Dalla prima scheda del primo personaggio a tutti gli altri. `keep` riceve il fotogramma intero e le zone che contano.
    /// Rende quanti personaggi ha visto.
    pub fn run(&mut self, keep: &mut Keep) -> Result<usize, String> {
        let s = self.screens;
        let gear = s.tabs.iter().position(|t| t.id == s.gear.tab).unwrap_or(0);
        let start = Instant::now();
        let mut role = 0;
        let mut before = self.frame()?;
        let mut stands = None;
        let mut mine = (before.clone(), self.name()?);
        let first = mine.1.clone();
        loop {
            // A serpentina: chi segue si guarda nell'ordine opposto, dalla scheda dove si è già.
            let mut order: Vec<usize> = (0..s.tabs.len()).collect();
            if role % 2 == 1 {
                order.reverse();
            }
            for (n, tab) in order.into_iter().enumerate() {
                let marks: Vec<Zone> = s.tabs.iter().map(|t| t.menu).collect();
                let mut now = self.reach(&marks, &s.cursor, tab, &s.turn, &s.tabs[tab].keep, (n > 0).then_some(&before), stands.take())?;
                if self.back_to(&mut mine)? {
                    now = self.reach(&marks, &s.cursor, tab, &s.turn, &s.tabs[tab].keep, None, None)?;
                }
                let photo = |view: &str| Photo { role, view: view.to_owned(), ms: start.elapsed().as_millis() as u64 };
                keep(photo(&s.tabs[tab].id), now.clone(), &s.tabs[tab].keep)?;
                if tab == gear {
                    if self.bare()? {
                        keep(photo(BARE), now.clone(), &s.tabs[tab].keep)?;
                    } else {
                        self.slots(role, start, keep)?;
                        stands = Some(gear);
                    }
                }
                before = now;
            }
            if role + 1 >= self.most {
                break;
            }
            self.back_to(&mut mine)?;
            stands = None;
            before = self.frame()?;
            // Il primo nome vuol dire che l'elenco ricomincia.
            let Some(next) = self.next(&before, &mine.1)? else { break };
            let name = self.name()?;
            if alike(&name, &first) {
                break;
            }
            (role, before, mine) = (role + 1, next.clone(), (next, name));
        }
        Ok(role + 1)
    }

    fn frame(&mut self) -> Result<RgbImage, String> {
        self.console.pixels([0, 0, self.screens.size[0], self.screens.size[1]])
    }

    fn at(marks: &[Zone], color: &Frame, frame: &RgbImage) -> Option<usize> {
        let lit: Vec<usize> = marks.iter().map(|m| color.within(*m, frame)).collect();
        let best = (0..lit.len()).max_by_key(|n| lit[*n])?;
        let next = (0..lit.len()).filter(|n| *n != best).map(|n| lit[n]).max().unwrap_or(0);
        (lit[best] >= LIT && next * 3 <= lit[best]).then_some(best)
    }

    /// Porta la scelta su `target` guardando ogni volta dov'è: un tasto perso si ripreme, uno di troppo si annulla. Rende il
    /// fotogramma quando `zones` sono ferme e, se si dà `before`, diverse da lì. `stands` è dove si sta quando nessuna voce è ancora
    /// accesa: il primo tasto non la aspetta, e se si perde si ripreme quando si accende.
    fn reach(&mut self, marks: &[Zone], color: &Frame, target: usize, turn: &[String; 2], zones: &[Zone], before: Option<&RgbImage>, stands: Option<usize>) -> Result<RgbImage, String> {
        let start = Instant::now();
        let mut pressed: Option<(usize, Instant)> = None;
        let mut arrived: Option<(RgbImage, Instant, Instant)> = None;
        while start.elapsed() < Duration::from_secs(12) {
            let frame = self.frame()?;
            match Self::at(marks, color, &frame).or(stands.filter(|s| pressed.is_none() && *s != target)) {
                Some(at) if at == target => {
                    let now = Instant::now();
                    let (since, first) = match &arrived {
                        Some((last, since, first)) if !changed(zones, last, &frame) => (*since, *first),
                        Some((_, _, first)) => (now, *first),
                        None => (now, now),
                    };
                    let fresh = before.is_none_or(|b| changed(zones, b, &frame)) || first.elapsed() > FRESH;
                    if fresh && since.elapsed() >= STILL {
                        return Ok(frame);
                    }
                    arrived = Some((frame, since, first));
                }
                Some(at) => {
                    arrived = None;
                    if pressed.is_none_or(|(from, when)| from != at || when.elapsed() > LOST) {
                        self.console.press(&turn[usize::from(at > target)], "la voce accanto")?;
                        pressed = Some((at, Instant::now()));
                    }
                }
                None => arrived = None,
            }
            self.console.wait(Duration::from_millis(4));
        }
        Err(format!("voce {target}: non ci arrivo in 12 s"))
    }

    /// Il tasto dei posti, sentito a lista appena chiusa, passa al personaggio seguente: si torna indietro. Rende se è successo.
    fn back_to(&mut self, mine: &mut (RgbImage, String)) -> Result<bool, String> {
        if self.still_on(mine)? {
            return Ok(false);
        }
        self.console.press(&self.screens.previous_role, "si torna al personaggio di prima")?;
        let start = Instant::now();
        while start.elapsed() < LOST_ROLE {
            self.console.wait(Duration::from_millis(60));
            if self.still_on(mine)? {
                self.console.wait(FRESH / 3);
                return Ok(true);
            }
        }
        Err(format!("non è più «{}» ma «{}», e non ci torno", mine.1, self.name()?))
    }

    /// Lo stesso nome può essere riscritto più piccolo da una scheda all'altra: se i pixel cambiano decide il testo.
    fn still_on(&mut self, mine: &mut (RgbImage, String)) -> Result<bool, String> {
        let frame = self.frame()?;
        if !changed(&[self.screens.who], &mine.0, &frame) {
            return Ok(true);
        }
        let same = alike(&self.name()?, &mine.1) || alike(&self.name()?, &mine.1);
        if same {
            mine.0 = frame;
        }
        Ok(same)
    }

    fn name(&mut self) -> Result<String, String> {
        Ok(text(&self.console.look(&[self.screens.who])?.remove(0)))
    }

    /// Il personaggio seguente; `None` se non ce n'è.
    fn next(&mut self, before: &RgbImage, name: &str) -> Result<Option<RgbImage>, String> {
        let who = [self.screens.who];
        for _ in 0..3 {
            self.console.press(&self.screens.next_role, "il personaggio seguente")?;
            let start = Instant::now();
            let (mut last, mut since) = (before.clone(), Instant::now());
            while start.elapsed() < LOST_ROLE {
                self.console.wait(Duration::from_millis(4));
                let frame = self.frame()?;
                if changed(&who, &last, &frame) {
                    since = Instant::now();
                }
                last = frame;
                if changed(&who, before, &last) && since.elapsed() >= STILL * 2 {
                    // Lo stesso nome riscritto a un'altra grandezza: il 2026-12-30 il giro si è creduto in fondo al settimo.
                    if alike(&self.name()?, name) {
                        continue;
                    }
                    return Ok(Some(last));
                }
            }
        }
        Ok(None)
    }

    /// Ogni posto mostra il «+», per più di un'animazione.
    fn bare(&mut self) -> Result<bool, String> {
        let start = Instant::now();
        loop {
            let frame = self.frame()?;
            let empty = |c: &[u32; 2]| plus(&crate::shelf::crop(&frame, around_plus(*c)));
            if !self.screens.gear.plus.iter().all(empty) {
                return Ok(false);
            }
            if start.elapsed() > Duration::from_millis(700) {
                return Ok(true);
            }
            self.console.wait(Duration::from_millis(30));
        }
    }

    /// Tutti i posti senza aspettare la linguetta, che si accende 0,2 s dopo il pannello: si preme appena il pannello è nuovo e
    /// scritto e
    /// fermo. Vale solo se alla fine è accesa l'ultima: tanti pannelli diversi quanti posti, andando solo avanti e finendo
    /// sull'ultimo, non lasciano spazio a un posto saltato, comunque siano arrivati i tasti. Altrimenti `None`, e si rifà guardando la linguetta ogni volta.
    fn dash(&mut self, zones: &[Zone]) -> Result<Option<Vec<RgbImage>>, String> {
        let g = &self.screens.gear;
        let mut frames: Vec<RgbImage> = Vec::new();
        for n in 0..g.marks.len() {
            let (mut press, mut found) = (n > 0, None);
            // La lista appena aperta può non sentire il primo tasto, e la linguetta accendersi dopo: finché è spenta si aspetta.
            for _ in 0..4 {
                if press {
                    self.console.press(&g.turn[0], "il posto seguente")?;
                }
                found = self.rested(zones, frames.last(), DEAF)?;
                press = match Self::at(&g.marks, &g.color, &self.frame()?) {
                    _ if found.is_some() => break,
                    None => false,
                    // Si ripreme solo se ci si vede ancora al posto di prima: due posti possono avere lo stesso pannello.
                    Some(at) if at + 1 == n => true,
                    Some(_) => break,
                };
            }
            let Some(frame) = found else { return Ok(None) };
            frames.push(frame);
        }
        let start = Instant::now();
        while start.elapsed() < LOST {
            let frame = self.frame()?;
            if let Some(at) = Self::at(&g.marks, &g.color, &frame) {
                let last = frames.last().is_some_and(|last| !changed(zones, last, &frame));
                if at + 1 == g.marks.len() {
                    return Ok(last.then_some(frames));
                }
            }
            self.console.wait(Duration::from_millis(4));
        }
        Ok(None)
    }

    /// Il fotogramma quando `zones` sono ferme, col pannello scritto e, se si dà `before`, diverse da lì; `None` se non succede entro `patience`.
    fn rested(&mut self, zones: &[Zone], before: Option<&RgbImage>, patience: Duration) -> Result<Option<RgbImage>, String> {
        let (start, mut last) = (Instant::now(), self.frame()?);
        let mut since = start;
        while start.elapsed() < patience {
            self.console.wait(Duration::from_millis(4));
            let frame = self.frame()?;
            if changed(zones, &last, &frame) {
                since = Instant::now();
            }
            last = frame;
            if since.elapsed() >= STILL && self.screens.gear.panel.written(&last) && before.is_none_or(|b| changed(zones, b, &last)) {
                return Ok(Some(last));
            }
        }
        Ok(None)
    }

    fn slots(&mut self, role: usize, start: Instant, keep: &mut Keep) -> Result<(), String> {
        let g = &self.screens.gear;
        self.open()?;
        let zones = g.panel.zones();
        let parts = g.panel.parts();
        let mut frames = self.dash(&zones)?;
        if frames.is_none() {
            eprintln!("personaggio {role}: posti rifatti guardando la linguetta");
            let mut all: Vec<RgbImage> = Vec::new();
            for n in 0..g.marks.len() {
                let now = self.reach(&g.marks, &g.color, n, &g.turn, &zones, all.last(), None)?;
                all.push(now);
            }
            frames = Some(all);
        }
        for (n, frame) in frames.into_iter().flatten().enumerate() {
            keep(Photo { role, view: slot_view(n), ms: start.elapsed().as_millis() as u64 }, frame, &parts)?;
        }
        for _ in 0..4 {
            self.console.press(&g.close, "si torna alla scheda")?;
            let start = Instant::now();
            while start.elapsed() < LOST {
                self.console.wait(Duration::from_millis(20));
                let frame = self.frame()?;
                // La voce del menu si riaccende un quarto di secondo dopo il titolo: chi ne ha bisogno la aspetta da sé.
                if Self::at(&g.marks, &g.color, &frame).is_none() && self.reads(&g.from)? {
                    return Ok(());
                }
            }
            if !self.reads(&g.shows)? {
                return Err("chiusa la lista non vedo la scheda: non premo ancora ◯".into());
            }
        }
        Err("la lista non si chiude".into())
    }

    /// ✕ sulla scheda apre la lista; nella lista toglierebbe il pezzo. Si preme solo leggendo il titolo della scheda.
    fn open(&mut self) -> Result<(), String> {
        let g = &self.screens.gear;
        for again in 0..3 {
            if again > 0 {
                eprintln!("✕ perso: la lista dei pezzi non si è aperta");
            }
            // Una stella dello sfondo sopra una lettera la rende illeggibile per un momento.
            let start = Instant::now();
            let mut sure = self.reads(&g.from)?;
            while !sure && start.elapsed() < FRESH {
                self.console.wait(Duration::from_millis(60));
                sure = self.reads(&g.from)?;
            }
            if !sure {
                return Err(format!("non leggo «{}»: non premo ✕", g.from.text));
            }
            self.console.press("X", "si apre la lista dei pezzi")?;
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(2500) {
                self.console.wait(Duration::from_millis(20));
                if self.reads(&g.shows)? {
                    return Ok(());
                }
            }
        }
        Err("la lista dei pezzi non si apre".into())
    }

    fn reads(&mut self, sign: &Sign) -> Result<bool, String> {
        Ok(ludus_gear::read::contains(&text(&self.console.look(&[sign.zone])?.remove(0)), &sign.text))
    }
}

#[cfg(test)]
mod tests {
    use super::alike;

    #[test]
    fn a_cut_name_is_the_same_and_a_short_one_is_not() {
        assert!(alike("Preservation / Dan Heng · Permansor T", "Preservation / Dan Heng • Permansor Ter"));
        assert!(alike("Remembrance / Castor", "Remembrance / Castorice"));
        assert!(alike("Harmony / Robin", "Harmony/Robin"));
        assert!(!alike("The Hunt / March 7th", "Preservation / March 7th"));
        assert!(!alike("Nihility / Dan Heng", "Nihility / Dan Heng • Imbibitor"));
        assert!(!alike("Harmony / Robin", "Harmony / Ruan Mei"));
        assert!(!alike("Hunt / Yan", "Hunt / Yanqing"));
        assert!(!alike("", "Hunt / Yanqing"));
    }
}
