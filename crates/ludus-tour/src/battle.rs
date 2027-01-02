//! Le battaglie di un dominio col combattimento automatico del gioco. Spende energia vera: ogni tasto che la spende viene dopo
//! aver letto quanta ce n'è, quanto costa e quanta se ne è già spesa nelle ultime 24 ore; ciò che non si legge ferma tutto.

use std::time::Duration;

use ludus_gear::read::contains;
use serde::{Deserialize, Serialize};

use crate::screens::{Sign, Zone};
use crate::shelf::{Frame, Go, Grid};
use crate::tour::{text, Console};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BattleScreens {
    pub size: [u32; 2],
    pub tap_ms: u32,
    pub cursor: Frame,
    /// Dal gioco alla lista delle categorie.
    pub enter: Vec<Go>,
    /// Il nome di un dominio è «categoria: voce»: la categoria si sceglie nella prima lista, la voce nella seconda.
    pub category: List,
    pub entry: List,
    /// Dalla voce scelta alla scheda del dominio, dove il nome intero si rilegge.
    pub title: Zone,
    pub sheet: Offer,
    /// Quante battaglie farebbe partire il tasto: deve dire una.
    pub single: Sign,
    /// La squadra scelta, prima di partire.
    pub team: Offer,
    /// Le due scritte di fine battaglia; quella di sconfitta non è ancora stata vista, e senza ci si ferma per tempo scaduto.
    pub won: Sign,
    #[serde(default)]
    pub lost: Option<Sign>,
    /// Ripete la stessa battaglia dalla schermata di vittoria.
    pub again: Offer,
    /// Il gioco aspetta un comando, e quanti punti del colore dell'automatico acceso si vedono.
    pub waiting: Sign,
    pub auto: Lit,
    /// Il tasto che torna indietro di una schermata, e cosa si vede nel gioco.
    pub leave: Go,
}

/// Una lista verticale: si scende finché la riga col cursore dice il nome.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct List {
    pub rows: Grid,
    /// Il nome dentro la riga, dal suo angolo.
    pub name: Zone,
}

/// Un pulsante che costa energia, e dove si leggono quella che c'è, la riserva e il prezzo. Senza prezzo il tasto non spende ancora
/// o l'ha già detto la schermata prima.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Offer {
    pub button: String,
    pub shows: Sign,
    #[serde(default)]
    pub price: Option<Price>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Price {
    pub energy: Zone,
    pub reserve: Zone,
    pub cost: Zone,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lit {
    pub button: String,
    pub zone: Zone,
    pub color: Frame,
    pub pixels: usize,
}

/// Una battaglia pagata. Si scrive prima di premere, così anche una corsa interrotta conta nel tetto.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fight {
    /// Secondi dal 1970.
    pub at: u64,
    pub domain: String,
    pub cost: u32,
    pub energy: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u64>,
}

const DAY: u64 = 24 * 3600;
/// Una battaglia dura circa un minuto.
const LONGEST: Duration = Duration::from_secs(900);
/// Senza un segno del combattimento né la fine: le animazioni nascondono i comandi per pochi secondi.
const LOST_SIGHT: Duration = Duration::from_secs(60);
/// Un punto di energia torna ogni 6 minuti: durante una battaglia ne possono tornare pochi.
const REGROWN: u32 = 3;

/// L'energia spesa nelle 24 ore prima di `now`.
pub fn spent(book: &[Fight], now: u64) -> u32 {
    book.iter().filter(|f| f.at + DAY > now).map(|f| f.cost).sum()
}

struct Offered {
    energy: u32,
    reserve: String,
    cost: u32,
}

pub struct Battle<'a, C> {
    pub console: &'a mut C,
    pub screens: &'a BattleScreens,
    /// Quanta energia al massimo nelle ultime 24 ore; `None` = finché ne resta per una battaglia.
    pub limit: Option<u32>,
    /// L'ora, in secondi dal 1970.
    pub now: &'a dyn Fn() -> u64,
}

impl BattleScreens {
    pub fn parse(json: &str) -> Result<Self, String> {
        let s: Self = serde_json::from_str(json).map_err(|e| format!("battaglia: schermate illeggibili: {e}"))?;
        for go in s.enter.iter().chain([&s.leave]) {
            if go.cursor.is_none() && go.arrow.is_none() && go.shows.is_none() {
                return Err(format!("battaglia: «{}» non dice cosa si vede dopo", go.expect));
            }
        }
        if let Some(error) = crate::shelf::unguarded(&s.enter) {
            return Err(format!("battaglia: {error}"));
        }
        if s.sheet.price.is_none() || s.again.price.is_none() {
            return Err("battaglia: `sheet` e `again` devono dire dove si legge il prezzo".into());
        }
        Ok(s)
    }
}

impl<C: Console> Battle<'_, C> {
    /// Fino a `most` battaglie, finché bastano energia e tetto, e mai più di quante ne paga l'energia letta all'inizio: una lettura
    /// sbagliata dopo non allunga il giro. `keep` riceve il registro prima e dopo ognuna. Rende perché ha smesso.
    pub fn run(&mut self, domain: &str, most: usize, book: &mut Vec<Fight>, keep: &mut dyn FnMut(&[Fight]) -> Result<(), String>) -> Result<String, String> {
        let s = self.screens;
        let (category, entry) = domain.split_once(": ").ok_or_else(|| format!("«{domain}»: serve «categoria: voce»"))?;
        // Su un'altra schermata i tasti dell'ingresso fanno altro: sulla scheda OPT accende la ricarica dell'energia.
        self.home()?;
        s.cursor.follow(s.size, self.console, &s.enter)?;
        // Tornando da una scheda la guida riapre col cursore già fra i domini.
        if self.chosen(&s.category)?.is_none() && self.chosen(&s.entry)?.is_some() {
            self.console.press("LT", "la lista delle categorie")?;
        }
        self.choose(&s.category, category)?;
        for _ in 0..3 {
            self.console.press("RT", "la lista dei domini")?;
            let start = self.console.now();
            while self.chosen(&s.entry)?.is_none() && self.console.since(start) < Duration::from_millis(1500) {
                self.console.wait(Duration::from_millis(80));
            }
            if self.chosen(&s.entry)?.is_some() {
                break;
            }
        }
        self.choose(&s.entry, entry)?;
        self.console.press("X", &format!("si apre la scheda di {domain}"))?;
        self.appears(&s.sheet.shows, Duration::from_secs(20))?;
        let title = self.read(s.title)?;
        if !contains(&title, domain) {
            return Err(format!("la scheda dice «{title}», non «{domain}»"));
        }
        let single = self.read(s.single.zone)?;
        if !same(&single, &s.single.text) {
            return Err(format!("«{single}» invece di «{}»: non parto", s.single.text));
        }
        let mut reserve = None;
        let (mut n, mut left, mut pays) = (0, 0, most);
        while n < pays {
            let offer = if n == 0 { &s.sheet } else { &s.again };
            let offered = self.offered(offer)?;
            if *reserve.get_or_insert_with(|| offered.reserve.clone()) != offered.reserve {
                return Err(format!("la riserva è cambiata: «{}»", offered.reserve));
            }
            if offered.energy < offered.cost {
                return self.leave(n, format!("restano {} di energia, ne servono {}", offered.energy, offered.cost));
            }
            let used = spent(book, (self.now)());
            if let Some(limit) = self.limit.filter(|limit| used + offered.cost > *limit) {
                return self.leave(n, format!("tetto: {used} su {limit} nelle ultime 24 ore"));
            }
            if n == 0 {
                pays = most.min((offered.energy / offered.cost) as usize);
                self.leaves(offer)?;
                self.appears(&s.team.shows, Duration::from_secs(20))?;
            }
            book.push(Fight { at: (self.now)(), domain: domain.to_owned(), cost: offered.cost, energy: offered.energy, left: None, seconds: None });
            keep(book)?;
            self.leaves(if n == 0 { &s.team } else { offer })?;
            let seconds = self.fight()?;
            left = self.offered(&s.again)?.energy;
            let last = book.last_mut().expect("appena scritta");
            (last.left, last.seconds) = (Some(left), Some(seconds));
            keep(book)?;
            let due = offered.energy - offered.cost;
            if !(due..=due + REGROWN).contains(&left) {
                return Err(format!("energia {} → {left}, prevista {due}: mi fermo", offered.energy));
            }
            n += 1;
        }
        self.leave(n, if n < most { format!("restano {left} di energia, pagate tutte quelle che l'energia iniziale bastava a pagare") } else { format!("{most} richieste") })
    }

    fn leave(&mut self, n: usize, why: String) -> Result<String, String> {
        self.home().map_err(|e| format!("{n} battaglie; {why}; {e}"))?;
        Ok(format!("{n} battaglie; {why}"))
    }

    /// Al gioco, da qualunque schermata: dalla scheda sono quattro da chiudere, dopo una vittoria due.
    fn home(&mut self) -> Result<(), String> {
        let s = self.screens;
        for _ in 0..8 {
            if s.cursor.seen(s.size, self.console, &s.leave)? {
                return Ok(());
            }
            self.console.press(&s.leave.button, &s.leave.expect)?;
            let start = self.console.now();
            while self.console.since(start) < Duration::from_millis(2500) && !s.cursor.seen(s.size, self.console, &s.leave)? {
                self.console.wait(Duration::from_millis(200));
            }
        }
        Err("non torno al gioco".into())
    }

    fn read(&mut self, zone: Zone) -> Result<String, String> {
        Ok(text(&self.console.look(&[zone])?.remove(0)))
    }

    /// Il testo intero: «Challenge» sta anche dentro «Start Challenge», che la schermata dopo scrive nello stesso punto, e
    /// ripremere lì pagherebbe una battaglia mai registrata.
    fn sees(&mut self, sign: &Sign) -> Result<bool, String> {
        Ok(same(&self.read(sign.zone)?, &sign.text))
    }

    fn appears(&mut self, sign: &Sign, most: Duration) -> Result<(), String> {
        let start = self.console.now();
        while !self.sees(sign)? {
            if self.console.since(start) > most {
                return Err(format!("«{}» non compare, mi fermo", sign.text));
            }
            self.console.wait(Duration::from_millis(200));
        }
        Ok(())
    }

    /// Preme il pulsante e aspetta che la sua schermata se ne vada; se resta, il tasto si è perso.
    fn leaves(&mut self, offer: &Offer) -> Result<(), String> {
        for _ in 0..3 {
            self.appears(&offer.shows, Duration::from_secs(5))?;
            self.console.press(&offer.button, &offer.shows.text)?;
            let start = self.console.now();
            while self.console.since(start) < Duration::from_secs(4) {
                self.console.wait(Duration::from_millis(200));
                if !self.sees(&offer.shows)? {
                    return Ok(());
                }
            }
        }
        Err(format!("«{}» resta a schermo dopo tre pressioni", offer.shows.text))
    }

    /// Due letture uguali: i numeri compaiono contando.
    fn offered(&mut self, offer: &Offer) -> Result<Offered, String> {
        self.appears(&offer.shows, Duration::from_secs(10))?;
        let price = offer.price.as_ref().ok_or("questa schermata non dice il prezzo")?;
        let mut before = None;
        for _ in 0..10 {
            let now = [self.read(price.energy)?, self.read(price.reserve)?, self.read(price.cost)?];
            if before.as_ref() == Some(&now) {
                let [energy, reserve, cost] = &now;
                let number = |t: &str| digits(t).parse::<u32>().ok().filter(|n| *n > 0 || digits(t) == "0");
                let left = energy.split_once('/').and_then(|(left, whole)| Some((number(left)?, number(whole)?)));
                // Più del massimo è una cifra letta in più.
                let left = left.filter(|(left, whole)| left <= whole).map(|(left, _)| left);
                return match (left, number(cost).filter(|c| *c > 0)) {
                    (Some(energy), Some(cost)) if !digits(reserve).is_empty() => Ok(Offered { energy, reserve: digits(reserve), cost }),
                    _ => Err(format!("energia «{energy}», riserva «{reserve}», costo «{cost}»: non si leggono, non spendo")),
                };
            }
            before = Some(now);
            self.console.wait(Duration::from_millis(250));
        }
        Err(format!("i numeri dell'energia non stanno fermi: {before:?}"))
    }

    /// Scende, e poi risale, finché la riga col cursore dice `name`.
    fn choose(&mut self, list: &List, name: &str) -> Result<(), String> {
        const ROWS: usize = 90;
        let mut button = "DN";
        let (mut last, mut idle, mut seen) = (String::new(), 0, Vec::new());
        for _ in 0..ROWS {
            let start = self.console.now();
            let mut found = self.chosen(list)?;
            while found.as_ref().is_none_or(|n| n.is_empty() || *n == last) && self.console.since(start) < Duration::from_millis(1500) {
                self.console.wait(Duration::from_millis(80));
                found = self.chosen(list)?;
            }
            // Senza cursore il tasto muoverebbe un'altra lista.
            let now = found.ok_or_else(|| format!("cerco «{name}» ma non vedo il cursore"))?;
            if contains(&now, name) {
                // Un tasto creduto perso può arrivare adesso (30/12: scelta la categoria, il cursore è sceso ancora di una).
                self.console.wait(Duration::from_millis(900));
                if self.chosen(list)?.is_some_and(|n| contains(&n, name)) {
                    return Ok(());
                }
            }
            idle = if now == last { idle + 1 } else { 0 };
            if idle == 3 && button == "UP" {
                break;
            } else if idle == 3 {
                (button, idle) = ("UP", 0);
            }
            last.clone_from(&now);
            seen.push(now);
            self.console.press(button, "la voce accanto")?;
        }
        seen.dedup();
        Err(format!("«{name}» non è nella lista: {}", seen.join(", ")))
    }

    /// Il nome sulla riga col cursore; niente cursore, niente riga.
    fn chosen(&mut self, list: &List) -> Result<Option<String>, String> {
        let frame = self.console.pixels([0, 0, self.screens.size[0], self.screens.size[1]])?;
        let Some((_, bottom)) = list.rows.cursor(&self.screens.cursor, &frame) else { return Ok(None) };
        let ([x, _, _, h], [dx, dy, w, high]) = (list.rows.first, list.name);
        self.read([x + dx, (bottom + dy).saturating_sub(h), w, high]).map(Some)
    }

    /// Fino alla vittoria, tenendo acceso l'automatico. Rende i secondi.
    fn fight(&mut self) -> Result<u64, String> {
        let s = self.screens;
        let start = self.console.now();
        let (mut alive, mut idle, mut pressed) = (self.console.now(), 0, 0);
        loop {
            self.console.wait(Duration::from_millis(500));
            // Due segni: il 30/12 il titolo, letto male una volta, è rimasto letto male, perché un'immagine ferma non si rilegge.
            if contains(&self.read(s.won.zone)?, &s.won.text) || self.sees(&s.again.shows)? {
                return Ok(self.console.since(start).as_secs());
            }
            if s.lost.as_ref().map_or(Ok(false), |l| self.read(l.zone).map(|t| contains(&t, &l.text)))? {
                return Err("battaglia persa, mi fermo".into());
            }
            let auto = s.auto.color.within([0, 0, s.auto.zone[2], s.auto.zone[3]], &self.console.pixels(s.auto.zone)?) >= s.auto.pixels;
            let waiting = self.sees(&s.waiting)?;
            if auto || waiting {
                alive = self.console.now();
            }
            // Un'animazione copre il pulsante per un attimo: spento vuol dire spento per qualche giro di fila.
            idle = if waiting && !auto { idle + 1 } else { 0 };
            if idle == 4 {
                if pressed == 3 {
                    return Err("il combattimento automatico non si accende: serve una persona".into());
                }
                self.console.press(&s.auto.button, "combattimento automatico")?;
                (idle, pressed) = (0, pressed + 1);
            }
            if self.console.since(alive) > LOST_SIGHT || self.console.since(start) > LONGEST {
                return Err(format!("dopo {} s né la vittoria né il combattimento: mi fermo", self.console.since(start).as_secs()));
            }
        }
    }
}

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// Uguali a meno degli spazi: «Attempts: 1» non è «Attempts: 12».
fn same(a: &str, b: &str) -> bool {
    let plain = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    plain(a) == plain(b)
}
