//! Esegue un ordine di [`crate::improve`]: un passo, una rilettura, una decisione. Il gioco sta dietro [`Hands`].
//!
//! Ogni tasto che spende parte solo dopo aver letto a schermo cosa costa e con che materiali, aver controllato il tetto e aver
//! scritto l'intenzione nel registro. Ciò che non torna ferma tutto: nessun dubbio si risolve premendo.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::cost::{add, Cost};
use crate::goal::Stats;
use crate::improve::{apply, capped, Judge, Move, Order, Progress, Step};
use crate::limits::{Bill, Paid, NO_LIMIT};
use crate::model::{Gear, Inventory};
use crate::profile::{GameProfile, Growth, Rarity};
use crate::words::grouped;

/// Quante volte si preme lo stesso tasto: la seconda solo dopo aver visto che la prima non ha avuto effetto.
const PRESSES: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    /// Sale fino a questo livello.
    Level(u32),
    /// Scopre una secondaria già pagata col livello.
    Reveal,
}

/// Cosa il gioco consumerebbe, oltre alla moneta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Materials {
    /// Solo oggetti, visti uno per uno.
    Items,
    /// C'è almeno un pezzo di equipaggiamento.
    Gear,
    Unknown,
}

/// La schermata pronta alla conferma.
#[derive(Clone, Debug, PartialEq)]
pub struct Quote {
    pub cost: Cost,
    /// Le scorte scritte a schermo, per le risorse che il gioco mostra lì.
    pub owned: Cost,
    pub materials: Materials,
    /// Il livello che il gioco promette.
    pub to: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Offer {
    Ready(Quote),
    /// Il gioco dice che i materiali non bastano.
    Short,
}

/// Ciò che la macchina chiede al gioco. Ogni metodo torna solo dopo aver visto una schermata ferma, o con un errore.
pub trait Hands {
    /// Rilegge il pezzo. Dopo un tasto aspetta oltre il ritardo peggiore: «uguale a prima» vuol dire che il tasto si è perso.
    fn read(&mut self, gear: &Gear) -> Result<Gear, String>;
    /// Il pezzo uscito da `act`, quando nella lista ce n'è ancora uno uguale a prima (una pila). Un errore se non è uno solo.
    fn grown(&mut self, gear: &Gear, _: Act) -> Result<Gear, String> {
        Err(format!("non distinguo «{}» dai suoi gemelli", gear.name))
    }
    /// Prepara `act` fino alla conferma e legge cosa chiede. Non spende.
    fn offer(&mut self, gear: &Gear, act: Act) -> Result<Offer, String>;
    /// Il tasto che spende, una volta.
    fn commit(&mut self) -> Result<(), String>;
    /// Le scorte scritte nella schermata aperta, dopo un tasto che spende.
    fn owned(&mut self) -> Result<Cost, String>;
    /// Lascia la conferma senza premerla.
    fn back(&mut self) -> Result<(), String>;
    /// Mette il pezzo al suo posto, una volta.
    fn equip(&mut self, m: &Move, gear: &Gear) -> Result<(), String>;
    /// Chi indossa il pezzo adesso, riletto. `None` = nessuno.
    fn wearer(&mut self, m: &Move, gear: &Gear) -> Result<Option<String>, String>;
}

/// Una spesa avvenuta.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spent {
    /// L'ora del tasto, in secondi dal 1970. Assente nei registri di prima.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    pub act: Act,
    pub cost: Cost,
    pub before: Gear,
    pub after: Gear,
}

/// Un pezzo messo al suo posto: com'era quando si è mosso, perché una rilettura gli cambia nome nell'inventario.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moved {
    pub to: Move,
    pub gear: Gear,
    pub instead_of: Option<Gear>,
}

/// Un tasto premuto, o sul punto di esserlo, di cui non si sa ancora l'esito.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pending {
    /// L'ora del tasto, in secondi dal 1970. Assente nei registri di prima e nelle prove.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    pub act: Act,
    pub cost: Cost,
    pub owned: Cost,
    pub before: Gear,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    /// Nessun pezzo ha più una probabilità decente.
    Finished,
    /// Il tetto non lascia finire altri pezzi.
    Limit,
    /// Il gioco non ha più materiali.
    NoMaterials,
    /// Chiesto dal giocatore.
    Stopped,
    /// Qualcosa non torna: cosa.
    Doubt(String),
}

/// Il registro di un ordine: basta a riprenderlo e a raccontarlo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Journal {
    pub order: Order,
    /// Quanto valeva il personaggio alla partenza.
    pub before: f64,
    #[serde(default)]
    pub after: Option<f64>,
    #[serde(default)]
    pub spent: Cost,
    #[serde(default)]
    pub steps: Vec<Spent>,
    /// Ciò che si sarebbe speso, in una prova.
    #[serde(default)]
    pub would: Vec<Pending>,
    #[serde(default)]
    pub pending: Option<Pending>,
    /// Da equipaggiare, decisi alla fine dei potenziamenti; quelli fatti passano in `moved`.
    #[serde(default)]
    pub moves: Vec<Move>,
    #[serde(default)]
    pub moved: Vec<Moved>,
    /// Il totale che il gioco deve mostrare alla fine, in un ordine su un pezzo solo che è riuscito.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub then: Option<Stats>,
    /// Assente = in corso, o interrotto senza poterlo scrivere.
    #[serde(default)]
    pub end: Option<End>,
    /// Com'è finita la parte dei potenziamenti: da qui in poi si equipaggia e basta.
    #[serde(default)]
    pub raised: Option<End>,
}

impl Journal {
    pub fn new(order: Order, before: f64) -> Self {
        Self { order, before, after: None, spent: Cost::new(), steps: Vec::new(), would: Vec::new(), pending: None, moves: Vec::new(), moved: Vec::new(), then: None, end: None, raised: None }
    }

    /// Resta qualcosa da fare o da capire.
    pub fn open(&self) -> bool {
        self.pending.is_some() || !self.moves.is_empty() || matches!(self.end, None | Some(End::Stopped | End::Doubt(_)))
    }

    /// Ogni spesa dell'ordine, con l'ora. Un tasto senza esito conta come speso: in un ordine chiuso a mano nessuno lo saprà più.
    pub fn paid(&self, profile: &GameProfile) -> Vec<Paid> {
        let paid = |at, act, cost: &Cost, before: &Gear| {
            let levelings = match act {
                Act::Level(to) => profile.rarity(before.rarity).map_or(0.0, |r| r.leveling(before.level, to)),
                Act::Reveal => 0.0,
            };
            Paid { at, bill: Bill { cost: cost.clone(), levelings } }
        };
        let steps = self.steps.iter().map(|s| paid(s.at, s.act, &s.cost, &s.before));
        steps.chain(self.pending.iter().map(|p| paid(p.at, p.act, &p.cost, &p.before))).collect()
    }

    fn touched(&self) -> BTreeSet<String> {
        self.steps.iter().map(|s| s.before.id.clone()).chain(self.pending.iter().map(|p| p.before.id.clone())).collect()
    }
}

/// Chi guarda e chi scrive su disco.
pub trait Desk {
    fn stop(&self) -> bool;
    /// L'ora, in secondi dal 1970.
    fn now(&self) -> u64;
    /// Le spese degli altri ordini di questo gioco, per il limite del giorno. Un errore se non si leggono: non è «nessuna».
    fn earlier(&self) -> Result<Vec<Paid>, String>;
    /// Un errore qui impedisce il tasto che segue: senza registro non si spende.
    fn save(&mut self, journal: &Journal, inventory: &Inventory) -> Result<(), String>;
}

pub struct Run<'a, H, D> {
    pub judge: Judge<'a>,
    pub hands: H,
    pub desk: D,
    pub inventory: Inventory,
    pub journal: Journal,
}

/// Perché ci si ferma: una fine prevista o un dubbio.
type Halt<T> = Result<T, End>;

fn doubt(why: String) -> End {
    End::Doubt(why)
}

impl<H: Hands, D: Desk> Run<'_, H, D> {
    /// Porta avanti l'ordine da dov'è fino a una fine, che resta nel registro.
    pub fn run(&mut self) -> End {
        self.journal.end = None;
        let mut end = self.work().unwrap_or_else(|end| end);
        // Chi guida il gioco interrompe anche una ricerca lunga: se nessun tasto è in sospeso è uno stop, non un dubbio.
        if matches!(end, End::Doubt(_)) && self.desk.stop() && self.journal.pending.is_none() {
            end = End::Stopped;
        }
        self.journal.after = crate::build::worn(self.judge.profile, self.judge.catalog, &self.inventory, self.judge.guide);
        self.journal.end = Some(end.clone());
        match self.desk.save(&self.journal, &self.inventory) {
            Ok(()) => end,
            Err(e) => End::Doubt(format!("registro non scritto: {e}")),
        }
    }

    fn work(&mut self) -> Halt<End> {
        self.settle()?;
        if let Some(wear) = self.journal.order.wear.clone() {
            if self.journal.raised.is_none() {
                self.journal.moves = wear.moves;
                self.journal.raised = Some(End::Finished);
                self.save()?;
            }
            self.wear()?;
            return Ok(End::Finished);
        }
        let raised = match self.journal.raised.clone() {
            Some(end) => end,
            None => {
                // Il tetto e le scorte finite, letti a schermo, chiudono i potenziamenti ma non fermano l'equipaggiamento.
                let end = self.raise().or_else(|end| if matches!(end, End::Limit | End::NoMaterials) { Ok(end) } else { Err(end) })?;
                if !self.journal.order.dry {
                    self.journal.moves = match &self.journal.order.lift {
                        None => self.judge.outfit(&self.journal.order, &self.inventory),
                        Some(lift) => {
                            let (to, then) = lift.outfit(&self.judge, &self.inventory).map_err(doubt)?.unzip();
                            self.journal.then = then;
                            to.into_iter().collect()
                        }
                    };
                    self.journal.raised = Some(end.clone());
                    self.save()?;
                }
                end
            }
        };
        self.wear()?;
        Ok(raised)
    }

    fn save(&mut self) -> Halt<()> {
        self.desk.save(&self.journal, &self.inventory).map_err(|e| doubt(format!("registro non scritto: {e}")))
    }

    /// Ciò che si è speso in questo ordine, e nelle ultime 24 ore con gli altri.
    fn spent(&self) -> Halt<(Bill, Bill)> {
        let own = self.journal.paid(self.judge.profile);
        // Le altre spese servono solo a un limite del giorno: senza, un registro vecchio illeggibile non ferma niente.
        let earlier = if self.journal.order.limits.day.is_some() { self.desk.earlier().map_err(doubt)? } else { Vec::new() };
        Ok((Bill::sum(own.iter().map(|p| &p.bill)), Bill::of_the_day(own.iter().chain(&earlier), self.desk.now())))
    }

    fn halted(&self) -> Halt<()> {
        if self.desk.stop() { Err(End::Stopped) } else { Ok(()) }
    }

    /// Un tasto rimasto senza esito la volta prima: si guarda cosa ha fatto davvero, prima di ogni altra cosa.
    fn settle(&mut self) -> Halt<()> {
        let Some(p) = self.journal.pending.clone() else { return Ok(()) };
        self.halted()?;
        let now = self.hands.read(&p.before).map_err(doubt)?;
        if same(&now, &p.before) {
            // Il pezzo è fermo: se anche le scorte lo sono, non si è speso niente.
            let Offer::Ready(quote) = self.hands.offer(&p.before, p.act).map_err(doubt)? else {
                return Err(doubt(format!("«{}» è come prima ma i materiali non bastano più: non so se il tasto ha speso", now.name)));
            };
            self.hands.back().map_err(doubt)?;
            // Le scorte sono scese proprio di quel costo: il tasto è arrivato, e questo è un gemello del pezzo potenziato.
            let paid = |(k, had): (&String, &u64)| had.checked_sub(p.cost.get(k).copied().unwrap_or(0)) == quote.owned.get(k).copied();
            if quote.owned != p.owned && p.owned.iter().all(paid) {
                let now = self.hands.grown(&p.before, p.act).map_err(doubt)?;
                self.grew(&p, &now)?;
                return self.book(p, now, Some(quote.owned));
            }
            if quote.owned != p.owned {
                return Err(doubt(format!("«{}» è come prima ma le scorte sono cambiate: {} invece di {}", now.name, self.judge.profile.bill(&quote.owned), self.judge.profile.bill(&p.owned))));
            }
            self.journal.pending = None;
            return self.save();
        }
        self.grew(&p, &now)?;
        self.book(p, now, None)
    }

    fn raise(&mut self) -> Halt<End> {
        if !self.journal.order.limits.any(self.judge.profile) {
            return Err(doubt(NO_LIMIT.into()));
        }
        // In una prova niente cambia: si guarda ogni pezzo una volta sola.
        let mut tried: BTreeSet<String> = BTreeSet::new();
        loop {
            self.halted()?;
            let touched = &self.journal.touched() | &tried;
            let limits = &self.journal.order.limits;
            let (spent, today) = self.spent()?;
            let gear: Vec<Gear> = self.inventory.gear.iter().filter(|g| !tried.contains(&g.id)).cloned().collect();
            let step = match &self.journal.order.lift {
                Some(lift) if tried.contains(&lift.gear) => Step::Enough { blocked: false },
                Some(lift) => lift.next(&self.judge, &self.inventory, limits.min_chance).map_err(doubt)?,
                None => self.judge.next(&self.journal.order, &gear, Progress { limits, spent: &spent, today: &today, touched: &touched }),
            };
            let Step::Raise { gear: id, to, .. } = step else {
                return Ok(if step == (Step::Enough { blocked: true }) { End::Limit } else { End::Finished });
            };
            let known = self.inventory.gear.iter().find(|g| g.id == id).cloned().ok_or_else(|| doubt("un pezzo del piano non è nell'inventario".into()))?;
            let now = self.hands.read(&known).map_err(doubt)?;
            if !same(&now, &known) || now.equipped_by != known.equipped_by {
                return Err(doubt(format!("«{}» nel gioco non è come l'ultima lettura: va riletto", known.name)));
            }
            let act = if self.rarity(&known)?.hidden(self.judge.profile.growth, &known) > 0 { Act::Reveal } else { Act::Level(to) };
            if self.journal.order.dry {
                tried.insert(id);
                let Offer::Ready(quote) = self.hands.offer(&known, act).map_err(doubt)? else { return Ok(End::NoMaterials) };
                let checked = self.check(&known, act, &quote);
                self.hands.back().map_err(doubt)?;
                checked?;
                self.journal.would.push(Pending { at: None, act, cost: quote.cost, owned: quote.owned, before: known });
                self.save()?;
            } else if let Some(end) = self.spend(known, act)? {
                return Ok(end);
            }
        }
    }

    /// Un passo che spende. `Some` = il gioco non ha più materiali.
    fn spend(&mut self, before: Gear, act: Act) -> Halt<Option<End>> {
        let mut first: Option<Cost> = None;
        for _ in 0..PRESSES {
            self.halted()?;
            let quote = match self.hands.offer(&before, act).map_err(doubt)? {
                Offer::Ready(quote) => quote,
                Offer::Short if first.is_none() => return Ok(Some(End::NoMaterials)),
                Offer::Short => return Err(doubt(format!("dopo un tasto senza effetto su «{}» i materiali non bastano più", before.name))),
            };
            if first.as_ref().is_some_and(|owned| *owned != quote.owned) {
                self.hands.back().map_err(doubt)?;
                return Err(doubt(format!("le scorte sono cambiate ma «{}» no: {} invece di {}", before.name, self.judge.profile.bill(&quote.owned), self.judge.profile.bill(first.as_ref().unwrap_or(&quote.owned)))));
            }
            // Pezzo e scorte fermi, e un preventivo riuscito: il tentativo prima non ha speso, e non deve contare due volte nei limiti.
            self.journal.pending = None;
            let checked = self.check(&before, act, &quote);
            if checked.is_err() || self.desk.stop() {
                self.hands.back().map_err(doubt)?;
                checked?;
                return Err(End::Stopped);
            }
            let pending = Pending { at: Some(self.desk.now()), act, cost: quote.cost, owned: quote.owned.clone(), before: before.clone() };
            self.split(&before);
            self.journal.pending = Some(pending.clone());
            self.save()?;
            // Da qui il registro dice «forse speso»: ogni errore lascia l'intenzione scritta, e la ripresa guarda il gioco.
            self.hands.commit().map_err(doubt)?;
            let now = self.hands.read(&before).map_err(doubt)?;
            if !same(&now, &before) {
                self.grew(&pending, &now)?;
                let owned = self.hands.owned().map_err(doubt)?;
                if owned.keys().all(|k| !pending.owned.contains_key(k)) {
                    return Err(doubt(format!("dopo «{}» le scorte non si leggono", before.name)));
                }
                return self.book(pending, now, Some(owned)).map(|()| None);
            }
            first = Some(quote.owned);
        }
        Err(doubt(format!("due pressioni e «{}» non cambia", before.name)))
    }

    /// Tutto ciò che deve essere vero prima di premere.
    fn check(&self, gear: &Gear, act: Act, quote: &Quote) -> Halt<()> {
        let (name, limits) = (&gear.name, &self.journal.order.limits);
        let label = |k: &String| self.judge.profile.label(k).to_owned();
        match quote.materials {
            Materials::Items => {}
            Materials::Gear => return Err(doubt(format!("fra i materiali per «{name}» c'è un pezzo di equipaggiamento"))),
            Materials::Unknown => return Err(doubt(format!("non so cosa sono i materiali inseriti per «{name}»"))),
        }
        if gear.equipped_by.as_ref().is_some_and(|by| *by != self.judge.guide.role) {
            return Err(doubt(format!("«{name}» lo indossa un altro personaggio")));
        }
        let to = if let Act::Level(to) = act { to } else { gear.level };
        if quote.to != to {
            return Err(doubt(format!("il gioco porta «{name}» a +{} invece di +{to}", quote.to)));
        }
        let usual = self.usual(gear, act)?;
        if let Some(missing) = usual.keys().find(|k| quote.cost.get(*k).is_none_or(|v| *v == 0)) {
            return Err(doubt(format!("il costo di «{name}» in {} non si legge", label(missing))));
        }
        // Un pezzo solo si decide coi suoi numeri davanti: lì «senza limite» non vale.
        let named = if self.journal.order.lift.is_some() { capped(&quote.cost, &limits.budget) } else { limits.names(&quote.cost) };
        if !named {
            return Err(doubt(format!("«{name}» chiede una risorsa senza tetto: {}", self.judge.profile.bill(&quote.cost))));
        }
        let rarity = self.rarity(gear)?;
        if !limits.covers(&rarity.cost_from(0)) {
            return Err(doubt(format!("nessun limite frena la spesa su «{name}»")));
        }
        for (k, cost) in &quote.cost {
            // Una cifra persa o di troppo cambia il costo di dieci volte; i materiali interi lo cambiano di poco.
            if usual.get(k).is_some_and(|u| cost * 2 < *u || cost * 2 > u * 3) {
                return Err(doubt(format!("«{name}» chiede {cost} di {}, me ne aspettavo {}", label(k), usual[k])));
            }
        }
        let (spent, today) = self.spent()?;
        let levelings = if let Act::Level(to) = act { rarity.leveling(gear.level, to) } else { 0.0 };
        if !limits.allows(&spent, &today, &Bill { cost: quote.cost.clone(), levelings }) {
            return Err(End::Limit);
        }
        if quote.cost.iter().any(|(k, cost)| quote.owned.get(k).is_some_and(|o| o < cost)) {
            return Err(End::NoMaterials);
        }
        Ok(())
    }

    /// Ciò che il passo costa secondo il profilo.
    fn usual(&self, gear: &Gear, act: Act) -> Halt<Cost> {
        let rarity = self.rarity(gear)?;
        Ok(match act {
            Act::Reveal => rarity.reveal.clone(),
            Act::Level(to) => {
                let mut cost = crate::cost::between(&rarity.steps, gear.level, to);
                let steps = rarity.steps.iter().filter(|s| s.to > gear.level && s.to <= to).count() as u64;
                for (k, v) in &rarity.reveal {
                    cost.entry(k.clone()).and_modify(|c| *c = c.saturating_sub(v * steps));
                }
                cost.retain(|_, v| *v > 0);
                cost
            }
        })
    }

    fn rarity(&self, gear: &Gear) -> Halt<&Rarity> {
        self.judge.profile.rarity(gear.rarity).ok_or_else(|| doubt(format!("rarità {} sconosciuta", gear.rarity)))
    }

    /// Il pezzo riletto è quello di prima, cresciuto proprio come chiesto.
    fn grew(&self, p: &Pending, now: &Gear) -> Halt<()> {
        let growth = self.judge.profile.growth;
        let (before, rarity) = (&p.before, self.rarity(&p.before)?);
        let level = if let Act::Level(to) = p.act { to } else { before.level };
        let kept = |more: bool| before.subs.iter().all(|s| now.subs.iter().any(|n| n.stat == s.stat && if more { n.value >= s.value } else { n.value == s.value }));
        let subs = match (growth, p.act) {
            (Growth::Reveal, Act::Level(_)) => kept(false) && now.subs.len() == before.subs.len(),
            (Growth::Reveal, Act::Reveal) => kept(false) && now.subs.len() == before.subs.len() + 1,
            (Growth::RevealThenBoost, _) => {
                let steps = rarity.steps.iter().filter(|s| s.to > before.level && s.to <= level).count();
                kept(true) && now.subs.len() == (before.subs.len() + steps).min(rarity.max_subs).max(before.subs.len())
            }
        };
        if traits(now) != traits(before) || now.level != level || !subs {
            return Err(doubt(format!("dopo il tasto «{}» non è cresciuto come previsto: +{} ({}), prima +{} ({})", before.name, now.level, self.judge.profile.lines(&now.subs), before.level, self.judge.profile.lines(&before.subs))));
        }
        Ok(())
    }

    /// Registra la spesa: la differenza fra le scorte dove si leggono, altrimenti il costo scritto alla conferma.
    /// `owned` assente = lo si è scoperto riprendendo, e vale il costo scritto.
    fn book(&mut self, p: Pending, after: Gear, owned: Option<Cost>) -> Halt<()> {
        let (mut cost, mut odd) = (p.cost.clone(), None);
        let left = owned.unwrap_or_default();
        // Una risorsa che la schermata non mostra più vale il costo scritto.
        for (k, had, left) in p.owned.iter().filter_map(|(k, had)| Some((k, had, left.get(k)?))) {
            let paid = had.checked_sub(*left);
            let written = p.cost.get(k).copied().unwrap_or(0);
            if paid != Some(written) {
                odd = Some(format!("{}: il gioco chiedeva {}, le scorte dicono {}", self.judge.profile.label(k), grouped(written), paid.map_or_else(|| "che sono cresciute".into(), grouped)));
                cost.insert(k.clone(), paid.unwrap_or(0).max(written));
            }
        }
        add(&mut self.journal.spent, &cost);
        let mut gear = after;
        gear.id.clone_from(&p.before.id);
        gear.pile = None;
        if let Some(g) = self.inventory.gear.iter_mut().find(|g| g.id == gear.id) {
            *g = gear.clone();
        }
        self.journal.steps.push(Spent { at: p.at, act: p.act, cost, before: p.before, after: gear });
        self.journal.pending = None;
        self.save()?;
        odd.map_or(Ok(()), |why| Err(doubt(format!("la spesa non torna, {why}"))))
    }

    /// Da una pila di pezzi uguali se ne potenzia uno: gli altri restano nell'inventario come pezzo a parte.
    fn split(&mut self, gear: &Gear) {
        let Some(at) = self.inventory.gear.iter().position(|g| g.id == gear.id) else { return };
        let Some(rest) = self.inventory.gear[at].pile.filter(|n| *n > 1) else { return };
        let mut others = self.inventory.gear[at].clone();
        self.inventory.gear[at].pile = Some(1);
        others.pile = Some(rest - 1);
        others.id = (2..).map(|n| format!("{}~{n}", gear.id)).find(|id| self.inventory.gear.iter().all(|g| g.id != *id)).unwrap_or_default();
        self.inventory.gear.push(others);
    }

    fn named(&self, role: &Option<String>) -> String {
        let name = |id: &String| self.judge.catalog.roles.iter().find(|r| r.id == *id).map_or_else(|| "un personaggio sconosciuto".into(), |r| r.name.clone());
        role.as_ref().map_or_else(|| "nessuno".into(), name)
    }

    /// Equipaggia ciò che resta in `moves`, rileggendo dopo ogni pezzo chi lo indossa.
    fn wear(&mut self) -> Halt<()> {
        while let Some(m) = self.journal.moves.first().cloned() {
            let gear = self.inventory.gear.iter().find(|g| g.id == m.gear).cloned().ok_or_else(|| doubt("un pezzo del piano non è nell'inventario".into()))?;
            let mut worn = false;
            for n in 0..=PRESSES {
                self.halted()?;
                let by = self.hands.wearer(&m, &gear).map_err(doubt)?;
                worn = by.as_ref() == Some(&m.role);
                if worn {
                    break;
                }
                if by != m.from {
                    return Err(doubt(format!("«{}» lo indossa {}, mi aspettavo {}", gear.name, self.named(&by), self.named(&m.from))));
                }
                if n < PRESSES {
                    self.hands.equip(&m, &gear).map_err(doubt)?;
                }
            }
            if !worn {
                return Err(doubt(format!("due pressioni e «{}» non è equipaggiato", gear.name)));
            }
            let instead_of = m.replaces.as_ref().and_then(|id| self.inventory.gear.iter().find(|g| g.id == *id)).cloned();
            apply(&mut self.inventory, &m);
            self.journal.moves.remove(0);
            self.journal.moved.push(Moved { to: m, gear, instead_of });
            self.save()?;
        }
        Ok(())
    }
}

fn traits(g: &Gear) -> (&str, &str, &str, &str, u8) {
    (&g.name, &g.set, &g.slot, &g.main, g.rarity)
}

/// Lo stesso pezzo, nello stesso stato.
pub fn same(a: &Gear, b: &Gear) -> bool {
    traits(a) == traits(b) && a.level == b.level && a.subs == b.subs
}
