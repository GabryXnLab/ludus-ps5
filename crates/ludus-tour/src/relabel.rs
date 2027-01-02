//! Le etichette dalla pagina dell'inventario: un giro solo. I pezzi sono già stati letti dalle foto di un giro prima, quindi qui
//! si riconoscono dai pixel, si preme solo dove l'etichetta cambia e la si rilegge dalle icone.
//!
//! I due tasti sono interruttori: ogni dubbio dopo una pressione ferma tutto.

use std::collections::{BTreeMap, BTreeSet};

use image::RgbImage;
use ludus_gear::labels::{Label, Wanted};
use ludus_gear::{GameProfile, Gear, Inventory};

use crate::kept::Kept;
use crate::screens::Zone;
use crate::shelf::{crop, differing, Shot, Walk};
use crate::tag::{verdict, Outcome, Tagged, LATE, SAME};
use crate::tour::{lamp, Console, BEAT};

/// Un pezzo già letto.
pub struct Known {
    /// `equipped_by` c'è anche quando si sa solo che qualcuno lo indossa.
    pub gear: Gear,
    /// Letto senza dubbi.
    pub clear: bool,
}

pub struct Lap<'a> {
    pub profile: &'a GameProfile,
    pub wanted: &'a Wanted,
    pub roles_complete: bool,
    /// Nell'ordine del giro in cui sono stati fotografati.
    pub known: &'a [Known],
    /// La foto del pannello di ognuno.
    pub photo: &'a dyn Fn(usize) -> Result<RgbImage, String>,
    pub apply: bool,
    pub most: u32,
    /// Toglie lo scarto ai pezzi liberi e mai potenziati di cui non si sa se servono: riciclati, non tornano.
    pub undoubt: bool,
    /// Restano senza etichetta: lo scarto si toglie, e niente altro.
    pub kept: &'a [Kept],
    /// Solo i tenuti: le altre caselle si leggono e basta.
    pub only_kept: bool,
    /// Si guarda prima di ogni casella: vero = ci si ferma lì. Rilanciando si riparte dall'inizio, e ciò che è già giusto non si tocca.
    pub stop: &'a dyn Fn() -> bool,
}

/// Una casella del giro: quale dei pezzi noti è, e cosa se ne è fatto.
#[derive(Clone, Debug, PartialEq)]
pub struct Visit {
    pub n: usize,
    /// `None` = nessuna foto gli somiglia: è nuovo o cambiato, e non si tocca.
    pub known: Option<usize>,
    pub tagged: Option<Tagged>,
}

/// Di quanti pixel il riquadro del cursore pulsa sulla stessa casella: 6 dal vivo il 31/12. La riga accanto sta a 141.
const SWAY: u32 = 12;
/// L'errore di un giro fermato a richiesta.
pub const STOPPED: &str = "fermato su richiesta: rilanciando si finisce ciò che manca";
/// Attese prima di dire che sotto il cursore non c'è più il pezzo riconosciuto.
const SETTLE: usize = 10;
/// Somma dei canali sopra cui un pixel è scritta o icona, non sfondo.
const INK: i32 = 420;

type Lights = [Option<bool>; 2];

impl<C: Console> Walk<'_, C> {
    /// Tutta la pagina, dal primo pezzo. `seen` riceve ogni casella appena finita, anche quella su cui ci si ferma.
    pub fn relabel(&mut self, lap: &Lap, seen: &mut dyn FnMut(Visit)) -> Result<usize, String> {
        if lap.apply && !lap.roles_complete {
            return Err("l'elenco dei personaggi non è completo: nessuna etichetta".into());
        }
        let buttons = self.screens.labels.as_ref().ok_or("in questo inventario non si sa quali tasti mettono le etichette")?;
        let zones = self.identity();
        let zones: Vec<Zone> = zones.iter().map(|z| self.inside(*z)).collect();
        let (mut left, mut next, mut names) = (lap.most, 0, Vec::new());
        self.each(&[], &mut |walk, shot: Shot, photo| {
            if (lap.stop)() {
                return Err(STOPPED.into());
            }
            let Some(at) = find(lap, &zones, next, &photo, &mut names)? else {
                seen(Visit { n: shot.n, known: None, tagged: None });
                return Ok(());
            };
            next = at + 1;
            let known = &lap.known[at];
            let mut gear = known.gear.clone();
            let now = walk.lights(&walk.frame);
            [gear.locked, gear.discarded] = now;
            // Un pezzo potenziato non sta in una pila, e dove il gioco non ne fa nessuno.
            if gear.level > 0 || walk.page.panel.pile.is_none() {
                gear.pile = Some(1);
            }
            let kept = lap.kept.iter().any(|k| k.is(&gear));
            let label = if kept { Label::Leave } else { lap.wanted.fresh(lap.profile, &gear) };
            let mut outcome = if lap.only_kept && !kept { Outcome::Nothing } else { verdict(&label, &gear, known.clear) };
            let doubtful = lap.undoubt && !lap.only_kept && gear.level == 0 && lap.wanted.doubt(&gear).is_some();
            // Di uno indossato si toglie lo scarto solo se è nominato: resta di chi lo indossa.
            let undo = (kept || doubtful && gear.equipped_by.is_none()) && label == Label::Leave && now == [Some(false), Some(true)];
            if undo && outcome == Outcome::Nothing && known.clear {
                outcome = Outcome::Would;
            }
            if outcome == Outcome::Would {
                match left.checked_sub(gear.pile.unwrap_or(u32::MAX)) {
                    Some(rest) => left = rest,
                    None => outcome = Outcome::Skipped("oltre il tetto".into()),
                }
            }
            let mut end = Ok(());
            if outcome == Outcome::Would && lap.apply {
                let (button, want) = match label {
                    Label::Lock => (&buttons.lock, [Some(true), Some(false)]),
                    _ if undo => (&buttons.discard, [Some(false); 2]),
                    _ => (&buttons.discard, [Some(false), Some(true)]),
                };
                end = walk.mark(button, now, want);
                [gear.locked, gear.discarded] = if end.is_ok() { want } else { [None; 2] };
                outcome = if end.is_ok() { Outcome::Done } else { Outcome::Skipped("premuto, ma non si sa com'è finita".into()) };
            }
            let what = format!("«{}» {}", gear.name, gear.main);
            seen(Visit { n: shot.n, known: Some(at), tagged: Some(Tagged { gear, label, outcome }) });
            end.map_err(|e| format!("casella {}, {what}: {e}", shot.n + 1))
        })
    }

    /// Le zone che dicono quale pezzo è. La pila no: cambia da un giro all'altro.
    fn identity(&self) -> Vec<Zone> {
        let panel = &self.page.panel;
        let pile = panel.pile.as_ref().map(|p| p.0);
        panel.zones().into_iter().filter(|z| Some(*z) != pile).chain(panel.emblem.as_ref().map(|e| e.zone)).collect()
    }

    /// Una zona dello schermo nella foto del pannello.
    fn inside(&self, [x, y, w, h]: Zone) -> Zone {
        let [ox, oy] = self.page.panel.origin();
        [x - ox, y - oy, w, h]
    }

    /// Blocco e scarto in questo fotogramma.
    fn lights(&self, frame: &RgbImage) -> Lights {
        [&self.page.panel.locked, &self.page.panel.discarded].map(|l| l.as_ref().and_then(|l| lamp(l, &crop(frame, l.zone))))
    }

    /// Stesso posto, stesso pezzo, stessa pila.
    fn unmoved(&self, before: &RgbImage, now: &RgbImage) -> bool {
        // Solo il nome può illuminarsi: nelle foto vere (30/12, 498 coppie) lo stesso Echo di due set cambia 48 pixel nel simbolo e
        // zero nel nome, quindi il resto si confronta stretto.
        let mut rest = self.identity();
        let name = differing(rest.remove(0), before, now);
        rest.extend(self.page.panel.pile.as_ref().map(|p| p.0));
        let at = self.page.grid.cursor(&self.screens.cursor, now);
        name <= SAME && alike(&rest, before, now) && at.is_some_and(|at| at.0 == self.at.0 && at.1.abs_diff(self.at.1) <= SWAY)
    }

    /// Preme e aspetta che le icone passino da `was` a `want`, con tutto il resto fermo in due fotogrammi di fila.
    fn mark(&mut self, button: &str, was: Lights, want: Lights) -> Result<(), String> {
        let before = self.frame.clone();
        for again in [false, true] {
            // Appena arrivato il cursore si ingrandisce per un attimo (31/12, dal vivo): si aspetta che torni com'era, senza premere.
            let mut left = SETTLE;
            loop {
                let now = self.console.pixels(self.whole())?;
                if self.lights(&now) == was && self.unmoved(&before, &now) {
                    break;
                }
                left -= 1;
                if left == 0 {
                    return Err("il pannello non mostra più il pezzo riconosciuto: non premo".into());
                }
                self.console.wait(BEAT);
            }
            self.console.press(button, "mette l'etichetta")?;
            // Dopo la seconda si aspetta il doppio e fino in fondo: se la prima era solo in ritardo arrivano tutte e due.
            let mut left = if again { LATE * 2 } else { LATE };
            loop {
                left -= 1;
                self.console.wait(BEAT);
                if again && left > 0 {
                    continue;
                }
                let one = self.console.pixels(self.whole())?;
                if left > 0 && self.lights(&one) != want {
                    continue;
                }
                self.console.wait(BEAT);
                let two = self.console.pixels(self.whole())?;
                let still = self.unmoved(&before, &one) && self.unmoved(&before, &two);
                let lights = [self.lights(&one), self.lights(&two)];
                if still && lights == [want; 2] {
                    self.frame = two;
                    return Ok(());
                }
                if left == 0 {
                    if still && lights == [was; 2] {
                        break;
                    }
                    return Err("dopo l'etichetta il pannello, la pila o il cursore non sono quelli attesi: mi fermo".into());
                }
            }
        }
        Err("due pressioni e le icone sono quelle di prima: mi fermo".into())
    }
}

/// Le stesse scritte e icone, su qualunque sfondo. Il pannello è trasparente e dietro c'è il mondo, che cambia con l'ora del gioco: il
/// 31/12, tutto verde, nessun pezzo su 897 somigliava alla sua foto (176 pixel del nome; contando solo i chiari, zero). Sulle 6087 coppie di
/// pezzi diversi con lo stesso nome i pixel chiari diversi sono almeno 37.
fn alike(zones: &[Zone], old: &RgbImage, new: &RgbImage) -> bool {
    let light = |p: &image::Rgb<u8>| p.0.iter().map(|c| i32::from(*c)).sum::<i32>();
    zones.iter().all(|&[x, y, w, h]| {
        let both = (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y))).map(|(x, y)| (light(old.get_pixel(x, y)), light(new.get_pixel(x, y))));
        both.filter(|(a, b)| (a - b).abs() > 120 && *a.max(b) > INK).count() <= 25
    })
}

/// Il pezzo noto con questa foto. Di solito l'ordine è quello di allora, e basta guardare il seguente; altrimenti si cercano tutti,
/// aprendo solo le foto con lo stesso nome. `names`: il ritaglio del nome di ognuno, riempito la prima volta che serve.
fn find(lap: &Lap, zones: &[Zone], from: usize, photo: &RgbImage, names: &mut Vec<RgbImage>) -> Result<Option<usize>, String> {
    let same = |at: usize| (lap.photo)(at).map(|old| old.dimensions() == photo.dimensions() && alike(zones, &old, photo));
    let n = lap.known.len();
    if from < n && same(from)? {
        return Ok(Some(from));
    }
    if names.is_empty() {
        *names = (0..n).map(|at| (lap.photo)(at).map(|old| crop(&old, zones[0]))).collect::<Result<_, _>>()?;
    }
    let (name, whole) = (crop(photo, zones[0]), [0, 0, zones[0][2], zones[0][3]]);
    for at in (0..n).map(|k| (from + k) % n).filter(|at| names[*at].dimensions() == name.dimensions() && alike(&[whole], &names[*at], &name)).collect::<Vec<_>>() {
        if same(at)? {
            return Ok(Some(at));
        }
    }
    Ok(None)
}

/// Il giro può finire prima del fondo: le etichette chieste sono messe, o i tenuti si sono visti tutti.
pub fn enough(visits: &[Visit], most: u32, kept: &[Kept], only_kept: bool) -> bool {
    let seen = || visits.iter().filter_map(|v| v.tagged.as_ref());
    let put: u32 = seen().filter(|t| t.outcome == Outcome::Done).map(|t| t.gear.pile.unwrap_or(1)).sum();
    put >= most || only_kept && kept.iter().all(|k| seen().any(|t| k.is(&t.gear)))
}

/// Porta nell'inventario ciò che si è riletto. Più caselle possono avere gli stessi pezzi: ognuna ne aggiorna uno diverso, per
/// primo quello che aveva già quello stato.
pub fn absorb(inventory: &mut Inventory, visits: &[Visit]) {
    let mut taken = BTreeSet::new();
    for gear in visits.iter().filter_map(|v| v.tagged.as_ref()).map(|t| &t.gear) {
        let free = |n: usize, g: &Gear| !taken.contains(&n) && g.equipped_by.is_some() == gear.equipped_by.is_some() && crate::roster::alike(g, gear);
        let all: Vec<usize> = inventory.gear.iter().enumerate().filter(|(n, g)| free(*n, g)).map(|(n, _)| n).collect();
        let kept = all.iter().find(|n| (inventory.gear[**n].locked, inventory.gear[**n].discarded) == (gear.locked, gear.discarded));
        if let Some(n) = kept.or(all.first()).copied() {
            taken.insert(n);
            (inventory.gear[n].locked, inventory.gear[n].discarded) = (gear.locked, gear.discarded);
        }
    }
}

/// Perché ogni pezzo libero resta senza etichetta: motivo → caselle. Nessuno resta fuori in silenzio (proprietario, 2026-12-30).
pub fn unlabeled(wanted: &Wanted, visits: &[Visit]) -> BTreeMap<String, usize> {
    let mut all = BTreeMap::new();
    for visit in visits {
        let why = match &visit.tagged {
            None => "non riconosciuto: da fotografare di nuovo".to_owned(),
            Some(t) if t.gear.equipped_by.is_some() || t.outcome == Outcome::Done && t.label != Label::Leave => continue,
            Some(Tagged { outcome: Outcome::Skipped(why), .. }) => why.clone(),
            Some(t) if t.label == Label::Leave && t.gear.level > 0 => "già potenziato: lo giudica chi guarda le secondarie".into(),
            Some(t) if t.label == Label::Leave => {
                let doubt = wanted.doubt(&t.gear).map_or("rarità o secondarie inattese".into(), |d| format!("{d:?}"));
                if t.gear.discarded == Some(true) { format!("già scarto, e non è sicuro che lo sia: {doubt}") } else { doubt }
            }
            Some(t) if t.outcome == Outcome::Would => "da etichettare: era una prova".into(),
            Some(_) => continue,
        };
        *all.entry(why).or_default() += 1;
    }
    all
}
