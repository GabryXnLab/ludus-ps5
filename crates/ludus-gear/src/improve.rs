//! Migliorare l'equipaggiamento di un personaggio entro un tetto: cosa si propone prima di partire, cosa si fa a ogni passo e cosa
//! si equipaggia alla fine. Solo calcoli; chi guida il gioco è [`crate::raise`].

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::cost::Cost;
use crate::goal::Stats;
use crate::lift::Single;
use crate::limits::Bill;
use crate::model::{Gear, Inventory, RoleGuide};
use crate::pins::Pins;
use crate::profile::GameProfile;
use crate::score;
use crate::upgrade::{fits_lead, outlook, Limits};
use crate::build;

/// Sotto questo scarto due pezzi valgono uguale e non si cambia niente.
const SAME: f64 = 0.05;

/// Uno dei posti del personaggio, col set che la build gli vuole.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Post {
    pub slot: String,
    pub set: String,
    /// Il posto principale ([`GameProfile::lead`]).
    pub lead: bool,
    /// Il pezzo che ci sta quando si parte.
    pub worn: Option<String>,
}

/// I pezzi degli altri: di norma non si toccano.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Others {
    pub take: bool,
    /// Personaggi a cui non si toglie niente in ogni caso.
    #[serde(default)]
    pub spare: BTreeSet<String>,
}

impl Others {
    /// `gear` è di un altro, e a `role` si può prestare.
    pub fn lends(&self, role: &str, gear: &Gear) -> bool {
        self.take && gear.equipped_by.as_ref().is_some_and(|by| by != role && !self.spare.contains(by))
    }
}

/// Un pezzo da potenziare.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Try {
    pub gear: String,
    /// Indice in `posts`.
    pub post: usize,
    /// Probabilità che, finito, sia meglio di ciò che c'è adesso.
    pub chance: f64,
    /// Punti in più in media, contando zero le volte che va male.
    pub gain: f64,
    /// Ciò che costa finirlo.
    pub cost: Cost,
    /// Lo stesso, in livellamenti interi da 0 al massimo.
    pub levelings: f64,
}

impl Try {
    pub fn bill(&self) -> Bill {
        Bill { cost: self.cost.clone(), levelings: self.levelings }
    }
}

/// Un pezzo tolto a un altro personaggio, già buono così com'è.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Take {
    pub gear: String,
    pub from: String,
    pub post: usize,
    /// Punti che guadagna chi riceve, sul posto.
    pub gains: f64,
    /// Punti che perde chi cede, già contato il ricambio. `None` = manca la sua guida.
    pub loses: Option<f64>,
    /// Il ricambio per chi cede. `None` = non ce n'è: resta col posto vuoto.
    pub instead: Option<String>,
}

/// Ciò che si vede prima di partire.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Plan {
    pub posts: Vec<Post>,
    /// Dal più conveniente.
    pub tries: Vec<Try>,
    pub takes: Vec<Take>,
    /// Quanto vale ora ciò che indossa, 0-100.
    pub now: f64,
    /// Quanto varrebbe senza spendere, solo scambiando.
    pub free: f64,
    /// Il massimo che si può spendere: il tetto, o meno se i pezzi da provare costano meno.
    pub most: Cost,
    /// Pezzi adatti lasciati fuori perché non letti per intero.
    pub unread: usize,
}

/// L'ordine confermato. I posti e gli scambi sono quelli mostrati: durante il lavoro non se ne aggiungono.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub game: String,
    pub role: String,
    #[serde(default)]
    pub mode: String,
    pub posts: Vec<Post>,
    pub limits: Limits,
    #[serde(default)]
    pub takes: Vec<Take>,
    /// I soli pezzi che si possono potenziare: quelli mostrati. `None` = senza elenco (ordini scritti prima che ci fosse).
    #[serde(default)]
    pub only: Option<BTreeSet<String>>,
    /// Arriva alla conferma di ogni potenziamento e torna indietro.
    #[serde(default)]
    pub dry: bool,
    /// Solo questi scambi, già decisi sul totale del personaggio: non si potenzia niente e non si sceglie altro.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wear: Option<Wear>,
    /// Si potenzia solo questo pezzo, giudicato sul totale del personaggio a ogni passo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lift: Option<Single>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wear {
    pub moves: Vec<Move>,
    /// Il totale che il gioco deve mostrare alla fine.
    pub then: Stats,
}

/// Il prossimo pezzo da far salire.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Raise { gear: String, post: usize, to: u32, chance: f64 },
    /// Niente più da fare. `blocked` = un pezzo buono c'era, ma il tetto non lo lascia finire.
    Enough { blocked: bool },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Move {
    pub role: String,
    pub gear: String,
    pub slot: String,
    /// Il pezzo che oggi sta lì. `None` = posto vuoto.
    pub replaces: Option<String>,
    /// A chi si toglie. `None` = era libero.
    pub from: Option<String>,
}

/// Ciò che serve a giudicare i pezzi di un personaggio.
#[derive(Clone, Copy)]
pub struct Judge<'a> {
    pub profile: &'a GameProfile,
    pub catalog: &'a Catalog,
    pub guide: &'a RoleGuide,
}

/// Cosa si è già fatto in questo ordine.
#[derive(Clone, Copy)]
pub struct Progress<'a> {
    pub limits: &'a Limits,
    pub spent: &'a Bill,
    /// Nelle ultime 24 ore, con gli altri ordini dello stesso gioco.
    pub today: &'a Bill,
    pub touched: &'a BTreeSet<String>,
}

impl<'a> Judge<'a> {
    /// I pezzi imposti a lui, nella modalità di questa guida: dove sono addosso restano.
    fn own(&self, gear: &[Gear]) -> Pins {
        Pins::new([self.guide], gear)
    }

    /// I pezzi imposti a tutti: quelli degli altri non si toccano, nemmeno se sono liberi.
    fn pins(&self, gear: &[Gear]) -> Pins {
        Pins::new(&self.catalog.guides, gear)
    }

    /// Quanto vale un pezzo in un posto, così com'è.
    fn at(&self, post: &Post, gear: &Gear) -> f64 {
        let set = if gear.set != post.set && self.guide.sets.contains(&gear.set) { self.profile.tuning.wrong_set } else { 1.0 };
        let lead = if post.lead && score::leads(self.profile, self.guide, gear) == Some(false) { self.profile.tuning.wrong_lead } else { 1.0 };
        score::gear(self.profile, self.guide, gear).unwrap_or(0.0) * set * lead
    }

    fn suits(&self, post: &Post, gear: &Gear) -> bool {
        let lead = if post.lead { score::leads(self.profile, self.guide, gear) != Some(false) } else { self.guide.lead_doubled || fits_lead(self.profile, self.guide, gear) };
        gear.slot == post.slot && gear.set == post.set && lead
    }

    /// I posti della build migliore coi pezzi liberi, con ciò che ci sta adesso. `None` = manca una guida o il modo di comporla.
    pub fn posts(&self, inventory: &Inventory) -> Option<Vec<Post>> {
        let proposal = build::alone(self.profile, self.catalog, inventory, self.guide)?;
        let by_id = |id: &String| inventory.gear.iter().find(|g| g.id == *id);
        let mut worn: Vec<&Gear> = inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&self.guide.role)).collect();
        let first = self.guide.sets.first()?;
        // Un set completo resta quello che è, anche se la guida ne vuole un altro: cambiato un pezzo per volta si romperebbe.
        let whole = worn.first().filter(|f| worn.len() == self.profile.pieces && worn.iter().all(|g| g.set == f.set)).map(|f| f.set.clone());
        let mut posts: Vec<Post> = proposal
            .picks
            .iter()
            .map(|p| Post { slot: p.slot.clone(), set: p.gear.as_ref().and_then(by_id).map(|g| &g.set).filter(|s| self.guide.sets.contains(s)).unwrap_or(first).clone(), lead: p.lead.is_some(), worn: None })
            .collect();
        // Prima i posti che tengono proprio il loro pezzo, poi quelli dello stesso set, poi i rimasti.
        let same = |n: usize, post: &Post, g: &Gear| match n {
            0 => false,
            1 => g.slot == post.slot && g.set == post.set,
            _ => g.slot == post.slot,
        };
        for n in 0..3 {
            for (post, pick) in posts.iter_mut().zip(&proposal.picks).filter(|(p, _)| p.worn.is_none()) {
                let at = worn.iter().position(|g| if n == 0 { pick.gear.as_ref() == Some(&g.id) } else { same(n, post, g) });
                post.worn = at.map(|at| worn.remove(at).id.clone());
            }
        }
        // La build migliore vorrebbe altri slot: cambiare disposizione non si fa da soli, si migliora quella che c'è se è completa.
        let kept = worn.is_empty() && whole.as_ref().is_none_or(|w| posts.iter().all(|p| p.set == *w));
        if kept { Some(posts) } else { self.dressed(inventory, whole.as_ref().unwrap_or(first)) }
    }

    /// I posti così come sono occupati adesso. `None` = qualcuno è vuoto.
    fn dressed(&self, inventory: &Inventory, set: &String) -> Option<Vec<Post>> {
        let worn: Vec<&Gear> = inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&self.guide.role)).collect();
        let place = |g: &&Gear| self.guide.lead(self.profile) == Some(g.slot.as_str()) && !self.guide.leads.is_empty();
        let named = worn.iter().position(|g| score::leads(self.profile, self.guide, g) == Some(true));
        let lead = named.or_else(|| worn.iter().position(place));
        let post = |(n, g): (usize, &&Gear)| Post {
            slot: g.slot.clone(),
            set: if self.guide.sets.contains(&g.set) { &g.set } else { set }.clone(),
            lead: lead == Some(n),
            worn: Some(g.id.clone()),
        };
        (worn.len() == self.profile.pieces).then(|| worn.iter().enumerate().map(post).collect())
    }

    /// Il pezzo è finito, o almeno non perde livelli rispetto a quello che sostituisce.
    fn done(&self, gear: &Gear, instead: Option<&Gear>) -> bool {
        self.profile.rarity(gear.rarity).is_some_and(|r| gear.level >= r.max_level()) || instead.is_some_and(|i| gear.level >= i.level && i.level > 0)
    }

    /// Chi starebbe meglio in ogni posto coi pezzi così come sono: i suoi, i liberi e quelli in `takes`. Un pezzo che basta resta dov'è.
    fn best<'g>(&self, posts: &[Post], gear: &'g [Gear], takes: &BTreeSet<&str>, enough: Option<f64>) -> Vec<Option<&'g Gear>> {
        let mut out: Vec<Option<&Gear>> = posts.iter().map(|p| p.worn.as_ref().and_then(|id| gear.iter().find(|g| g.id == *id))).collect();
        let (own, pins) = (self.own(gear), self.pins(gear));
        let free = |g: &&Gear| match &g.equipped_by {
            None => g.discarded != Some(true) && !pins.reserved(&self.guide.role, g),
            Some(by) => *by == self.guide.role || takes.contains(g.id.as_str()),
        };
        let fixed: Vec<bool> = posts.iter().zip(&out).map(|(p, g)| g.is_some_and(|g| own.has(g) || enough.is_some_and(|e| self.at(p, g) >= e))).collect();
        loop {
            let mut best: Option<(f64, bool, usize, &Gear)> = None;
            for (at, post) in posts.iter().enumerate().filter(|(at, _)| !fixed[*at]) {
                let (here, now) = (out[at], out[at].map_or(0.0, |g| self.at(post, g)));
                for g in gear.iter().filter(free).filter(|g| self.suits(post, g) && self.done(g, here)) {
                    let used = out.iter().enumerate().any(|(n, o)| n != at && o.is_some_and(|o| o.id == g.id || o.name == g.name));
                    let gain = self.at(post, g) - now;
                    // A pari valore si preferisce un pezzo che non si toglie a nessuno.
                    let own = g.equipped_by.is_none();
                    if !used && gain > SAME && best.is_none_or(|b| (gain, own) > (b.0, b.1)) {
                        best = Some((gain, own, at, g));
                    }
                }
            }
            let Some((_, _, at, g)) = best else { return out };
            out[at] = Some(g);
        }
    }

    /// I pezzi che vale la pena far salire, dal più conveniente, senza guardare il tetto.
    fn tries(&self, posts: &[Post], gear: &[Gear], limits: &Limits, takes: &BTreeSet<&str>) -> (Vec<Try>, usize) {
        let best = self.best(posts, gear, takes, limits.enough);
        let (imposed, pins) = (self.own(gear), self.pins(gear));
        let (mut out, mut unread): (Vec<Try>, BTreeSet<&str>) = (Vec::new(), BTreeSet::new());
        for (at, post) in posts.iter().enumerate() {
            let now = best[at].map_or(0.0, |g| self.at(post, g));
            if limits.enough.is_some_and(|e| now >= e) {
                continue;
            }
            for g in gear.iter().filter(|g| self.suits(post, g)) {
                let own = best[at].is_some_and(|b| b.id == g.id);
                let closed = !own && (pins.reserved(&self.guide.role, g) || best[at].is_some_and(|b| imposed.has(b)));
                if closed || !(own || g.equipped_by.is_none()) || g.discarded == Some(true) {
                    continue;
                }
                let Some(rarity) = self.profile.rarity(g.rarity) else { continue };
                let left = rarity.bill_left(self.profile.growth, g);
                if left.cost.is_empty() || best.iter().enumerate().any(|(n, o)| n != at && o.is_some_and(|o| o.id == g.id || o.name == g.name)) {
                    continue;
                }
                let seen = outlook(self.profile, self.guide, g, now + if own { 0.0 } else { SAME });
                if seen.chance < limits.min_chance || seen.gain <= 0.0 {
                    continue;
                }
                if g.discarded.is_none() || g.locked.is_none() {
                    unread.insert(&g.id);
                    continue;
                }
                out.push(Try { gear: g.id.clone(), post: at, chance: seen.chance, gain: seen.gain, cost: left.cost, levelings: left.levelings });
            }
        }
        // Un pezzo buono per due posti si prova dove rende di più.
        let value = |t: &Try| t.gain / limits.share(&t.bill());
        out.sort_by(|a, b| value(b).total_cmp(&value(a)).then_with(|| a.gear.cmp(&b.gear)));
        let mut seen = BTreeSet::new();
        out.retain(|t| seen.insert(t.gear.clone()));
        (out, unread.len())
    }

    /// Il passo seguente, dai pezzi appena riletti.
    pub fn next(&self, order: &Order, gear: &[Gear], progress: Progress) -> Step {
        let takes = order.takes.iter().map(|t| t.gear.as_str()).collect();
        let mut blocked = false;
        for t in self.tries(&order.posts, gear, progress.limits, &takes).0 {
            if order.only.as_ref().is_some_and(|o| !o.contains(&t.gear)) {
                continue;
            }
            let new = !progress.touched.contains(&t.gear);
            let Some((g, rarity)) = gear.iter().find(|g| g.id == t.gear).and_then(|g| Some((g, self.profile.rarity(g.rarity)?))) else { continue };
            let limits = progress.limits;
            if !limits.covers(&rarity.cost_from(0)) || !limits.allows(progress.spent, progress.today, &t.bill()) || (new && progress.touched.len() >= limits.max_pieces) {
                blocked = true;
                continue;
            }
            let to = rarity.next_step(g.level).map_or(g.level, |s| s.to);
            return Step::Raise { gear: t.gear, post: t.post, to, chance: t.chance };
        }
        Step::Enough { blocked }
    }

    pub fn plan(&self, inventory: &Inventory, limits: &Limits, others: &Others) -> Option<Plan> {
        let posts = self.posts(inventory)?;
        let gear = &inventory.gear;
        let pins = self.pins(gear);
        let can = |g: &&Gear| !pins.reserved(&self.guide.role, g) && others.lends(&self.guide.role, g);
        let all: BTreeSet<&str> = gear.iter().filter(can).map(|g| g.id.as_str()).collect();
        let alone = self.best(&posts, gear, &BTreeSet::new(), limits.enough);
        let best = self.best(&posts, gear, &all, limits.enough);
        let mut used: BTreeSet<&str> = best.iter().flatten().map(|g| g.id.as_str()).collect();
        let mut takes = Vec::new();
        for (at, g) in best.iter().enumerate() {
            let Some((g, from)) = g.and_then(|g| Some((g, g.equipped_by.as_ref().filter(|by| **by != self.guide.role)?))) else { continue };
            let instead = self.spare(g, from, gear, &used);
            used.extend(instead.map(|i| i.id.as_str()));
            let worth = |g: &Gear| self.catalog.guides.iter().find(|x| x.role == *from).map(|x| score::gear(self.profile, x, g).unwrap_or(0.0));
            let now = alone[at].map_or(0.0, |a| self.at(&posts[at], a));
            takes.push(Take {
                gear: g.id.clone(),
                from: from.clone(),
                post: at,
                gains: self.at(&posts[at], g) - now,
                loses: worth(g).map(|w| w - instead.and_then(worth).unwrap_or(0.0)),
                instead: instead.map(|i| i.id.clone()),
            });
        }
        let (tries, unread) = self.tries(&posts, gear, limits, &takes.iter().map(|t| t.gear.as_str()).collect());
        let most = most(&tries, limits).cost;
        let now = build::worn(self.profile, self.catalog, inventory, self.guide)?;
        let order = Order { game: self.profile.id.clone(), role: self.guide.role.clone(), mode: self.guide.mode.clone(), posts: posts.clone(), limits: limits.clone(), takes: takes.clone(), only: None, dry: false, wear: None, lift: None };
        let free = self.after(inventory, &self.outfit(&order, inventory)).unwrap_or(now);
        Some(Plan { posts, tries, takes, now, free, most, unread })
    }

    /// Il ricambio per chi cede `gear`: il pezzo migliore per lui fra i liberi e quelli che il personaggio scelto lascia.
    fn spare<'g>(&self, gear: &Gear, from: &str, all: &'g [Gear], used: &BTreeSet<&str>) -> Option<&'g Gear> {
        let guide = self.catalog.guides.iter().find(|g| g.role == from);
        let pins = self.pins(all);
        let left = |g: &&Gear| g.slot == gear.slot && !pins.reserved(from, g) && !used.contains(g.id.as_str()) && g.discarded != Some(true) && g.equipped_by.as_ref().is_none_or(|by| *by == self.guide.role);
        let worth = |g: &Gear| guide.and_then(|x| score::gear(self.profile, x, g)).unwrap_or(0.0);
        all.iter().filter(left).max_by(|a, b| worth(a).total_cmp(&worth(b)).then(a.level.cmp(&b.level)).then_with(|| b.id.cmp(&a.id)))
    }

    /// Quanto vale il personaggio dopo `moves`.
    pub fn after(&self, inventory: &Inventory, moves: &[Move]) -> Option<f64> {
        let mut next = inventory.clone();
        moves.iter().for_each(|m| apply(&mut next, m));
        build::worn(self.profile, self.catalog, &next, self.guide)
    }

    /// Cosa equipaggiare coi pezzi così come sono: prima il personaggio, poi il ricambio a chi ha ceduto. Vuoto se non ci guadagna.
    pub fn outfit(&self, order: &Order, inventory: &Inventory) -> Vec<Move> {
        let gear = &inventory.gear;
        let best = self.best(&order.posts, gear, &order.takes.iter().map(|t| t.gear.as_str()).collect(), order.limits.enough);
        let weight = |slot: &str| self.profile.slots.iter().find(|s| s.id == slot).map_or(0, |s| s.weight);
        let mut moves: Vec<Move> = Vec::new();
        for (post, g) in order.posts.iter().zip(&best) {
            let Some(g) = g.filter(|g| post.worn.as_ref() != Some(&g.id)) else { continue };
            moves.push(Move { role: self.guide.role.clone(), gear: g.id.clone(), slot: post.slot.clone(), replaces: post.worn.clone(), from: g.equipped_by.clone() });
        }
        // Prima si riempiono i posti pesanti già occupati, poi i vuoti: il peso massimo non si supera a metà.
        moves.sort_by_key(|m| (m.replaces.is_none(), std::cmp::Reverse(weight(&m.slot))));
        let now = build::worn(self.profile, self.catalog, inventory, self.guide).unwrap_or(0.0);
        if moves.is_empty() || self.after(inventory, &moves).is_none_or(|then| then <= now + SAME / self.profile.pieces as f64) {
            return Vec::new();
        }
        let mut used: BTreeSet<&str> = best.iter().flatten().map(|g| g.id.as_str()).collect();
        let taken: Vec<(String, String)> = moves.iter().filter_map(|m| Some((m.gear.clone(), m.from.clone()?))).collect();
        for (id, from) in taken {
            let Some(g) = gear.iter().find(|g| g.id == id) else { continue };
            if let Some(instead) = self.spare(g, &from, gear, &used) {
                used.insert(&instead.id);
                moves.push(Move { role: from, gear: instead.id.clone(), slot: g.slot.clone(), replaces: None, from: None });
            }
        }
        moves
    }
}

impl Plan {
    /// L'ordine che esegue proprio questa proposta.
    pub fn order(&self, game: &str, guide: &RoleGuide, limits: &Limits, dry: bool) -> Order {
        Order {
            game: game.into(),
            role: guide.role.clone(),
            mode: guide.mode.clone(),
            posts: self.posts.clone(),
            limits: limits.clone(),
            takes: self.takes.clone(),
            only: Some(self.tries.iter().map(|t| t.gear.clone()).collect()),
            dry,
            wear: None,
            lift: None,
        }
    }
}

/// Indossa pezzi che non sono stati letti, o non si sa: un posto occupato sembrerebbe vuoto.
pub fn unread(profile: &GameProfile, inventory: &Inventory, role: &str) -> bool {
    let worn = inventory.gear.iter().filter(|g| g.equipped_by.as_deref() == Some(role)).count();
    inventory.roles.iter().find(|r| r.id == role).is_none_or(|r| r.filled.map_or(worn < profile.pieces, |f| f > worn))
}

/// Il pezzo cambia proprietario e quello che c'era torna libero.
pub fn apply(inventory: &mut Inventory, m: &Move) {
    for g in &mut inventory.gear {
        if g.id == m.gear {
            g.equipped_by = Some(m.role.clone());
        } else if Some(&g.id) == m.replaces.as_ref() && g.equipped_by.as_ref() == Some(&m.role) {
            g.equipped_by = None;
        }
    }
}

/// Il massimo che si può spendere su `tries`: il tetto, o meno se costano meno.
pub(crate) fn most(tries: &[Try], limits: &Limits) -> Bill {
    let none = Bill::default();
    let bills: Vec<Bill> = tries.iter().map(Try::bill).filter(|b| limits.allows(&none, &none, b)).take(limits.max_pieces).collect();
    let mut most = Bill::sum(bills.iter());
    for (k, v) in &mut most.cost {
        *v = limits.budget.get(k).map_or(*v, |cap| (*v).min(*cap));
    }
    most.levelings = limits.levelings.map_or(most.levelings, |cap| most.levelings.min(cap));
    most
}

/// Ogni risorsa del costo ha un tetto: senza, non si spende.
pub fn capped(cost: &Cost, budget: &Cost) -> bool {
    cost.keys().all(|k| budget.contains_key(k))
}

