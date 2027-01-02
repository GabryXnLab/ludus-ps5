//! Il verdetto su una richiesta come «Crit Rate totale almeno 70»: c'è già, si fa coi pezzi che si hanno, potenziando, è quasi
//! impossibile o impossibile, sempre col numero che lo regge. E la regola che sceglie il prossimo pezzo da salire, o dice basta:
//! è la stessa che [`crate::forecast`] simula. Qui si calcola soltanto.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use crate::draw::{Pool, Rng};
use crate::forecast::{forecast, Forecast};
use crate::goal::{Bases, Stats};
use crate::limits::{Bill, Purse, Sum, NO_LIMIT};
use crate::model::{Gear, Sub};
use crate::partial::{alone, given, shift};
use crate::profile::{GameProfile, Growth, Rarity};
use crate::reach::Reach;
use crate::report::moves;
use crate::search::{search, Ask, Found};
use crate::total::{Bound, Outfit, Rules, Shown, Tie};
use crate::upgrade::Limits;

mod conflict;
mod owned;
pub use conflict::{Blocks, Compromise, Conflict};
pub use owned::{Most, Taste};

/// Prove su cui la regola stima ogni probabilità.
const SAMPLES: usize = 256;
/// Pezzi da potenziare guardati per posto: quelli che in media danno di più.
const CHOICES: usize = 8;
/// Pezzi per posto e set fra cui si sceglie la disposizione.
const SHELF: usize = 4;
/// Da questa probabilità in su si potenzia anche se cercando pezzi nuovi andrebbe meglio.
const HALF: f64 = 0.5;
const NEAR: f64 = 1e-6;
const SEED: u64 = 20_270_102;

pub(crate) type Row = Vec<f64>;

/// Una richiesta su un personaggio, con tutto ciò che serve a giudicarla.
#[derive(Clone, Copy)]
pub struct Case<'a> {
    pub profile: &'a GameProfile,
    pub bases: &'a Bases,
    pub shown: &'a Shown,
    /// I totali calcolati e mai confrontati col gioco: una risposta che ne dipende non è certa.
    pub computed: &'a BTreeSet<String>,
    pub worn: &'a [&'a Gear],
    /// I pezzi che può prendere. Quelli di altri e quelli a scarto si ignorano.
    pub free: &'a [&'a Gear],
    /// Da raggiungere, tutti insieme.
    pub asked: &'a [Bound],
    /// Gli altri obbligatori: non devono peggiorare, o vanno raggiunti se sono fermi.
    pub keep: &'a [Bound],
    /// Sceglie fra le build che ci arrivano; non cambia mai il verdetto.
    pub taste: Taste<'a>,
    /// Le scelte di set ammesse, la preferita per prima. Vuoto = nessun set obbligatorio.
    pub sets: &'a [Vec<(String, usize)>],
    /// Slot → principali ammesse. Chi dà una statistica di cui si chiede un minimo è sempre ammessa.
    pub mains: &'a BTreeMap<String, Vec<String>>,
    /// Slot e nomi del pezzo principale.
    pub lead: Option<(&'a str, &'a [String])>,
    pub limits: &'a Limits,
    /// Ciò che si è già speso nelle ultime 24 ore.
    pub today: &'a Bill,
    /// Passi di ogni ricerca ([`crate::search::STEPS`]).
    pub steps: u64,
    pub draws: u32,
    /// La probabilità di riuscire cercando pezzi nuovi, se qualcuno la conosce.
    pub farm: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Unknown { missing: String },
    Already,
    /// Gli scambi: (pezzo lasciato, pezzo preso).
    WithOwned { moves: Vec<(Option<String>, String)>, total: Stats },
    ByUpgrading(Forecast),
    /// `without`: la strada senza cercarne.
    ByFarming { chance: f64, without: Forecast },
    /// Possibile in teoria, ma sotto la soglia entro i limiti. `why`: perché non si è potuto provare.
    AlmostImpossible { forecast: Forecast, why: Option<String> },
    /// `best`: per ogni statistica chiesta, il valore più vicino che si può raggiungere pensando solo a quella.
    /// `compromises`: al più due, prima chi tiene la richiesta più importante. Vuoto = cambiare le richieste non basta.
    Impossible { best: Stats, conflicts: Vec<Conflict>, compromises: Vec<Compromise> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub verdict: Verdict,
    /// La ricerca è finita prima: può esserci una strada migliore di questa.
    pub unfinished: bool,
    /// Il confine cade dentro l'errore di lettura, o un dato è solo supposto.
    pub unsure: bool,
    /// Per ogni «se possibile», se la build di oggi (o quella trovata) lo rispetta. `None` = la build non c'è ancora.
    pub wishes: Option<Vec<bool>>,
}

impl Answer {
    pub fn unknown(missing: String) -> Self {
        Self { verdict: Verdict::Unknown { missing }, unfinished: false, unsure: false, wishes: None }
    }

    /// Solo un verdetto certo permette di potenziare.
    pub fn may_spend(&self) -> bool {
        matches!(self.verdict, Verdict::ByUpgrading(_)) && !self.unfinished && !self.unsure
    }
}

pub fn verdict(case: &Case) -> Answer {
    judge(case).unwrap_or_else(Answer::unknown)
}

fn judge(case: &Case) -> Result<Answer, String> {
    let desk = Desk::new(case)?;
    let guess = desk.axes.iter().any(|a| case.computed.contains(a));
    let answer = |verdict, unfinished, unsure: bool| {
        let build = match &verdict {
            Verdict::Already => Some(&case.shown.total),
            Verdict::WithOwned { total, .. } => Some(total),
            _ => None,
        };
        let wishes = build.map(|t| case.taste.wishes.iter().map(|w| w.reached(t) == Some(true)).collect());
        Ok(Answer { verdict, unfinished, unsure: unsure || guess, wishes })
    };
    let now = desk.now.clone();
    if case.asked.iter().all(|b| b.reached(&case.shown.total) == Some(true)) {
        let only = |n: &usize| case.asked.iter().any(|b| b.stat == desk.axes[*n]);
        let (low, high) = desk.tight(&desk.screen);
        let sure = (0..now.len()).filter(only).all(|n| now[n] >= low[n] && now[n] <= high[n]);
        return answer(Verdict::Already, false, !sure);
    }
    if let Some((best, conflicts, compromises, unsure)) = desk.impossible()? {
        return answer(Verdict::Impossible { best, conflicts, compromises }, false, unsure);
    }
    let (owned, mut unfinished) = desk.owned()?;
    if let Some((outfit, unsure)) = owned {
        let moves = moves(desk.ready.iter().copied(), case.worn, &outfit);
        return answer(Verdict::WithOwned { moves, total: outfit.total }, false, unsure);
    }
    let (state, finished) = desk.state(&Bill::default(), &BTreeSet::new())?;
    let stop = case.limits.min_chance;
    let (forecast, why, unsure) = match state {
        None => (Forecast::default(), Some("coi pezzi che ci sono non si completa nessuno dei set voluti".to_owned()), false),
        Some(state) => {
            let (out, unsure) = forecast(&state, case.draws);
            let unread = desk.raw.iter().filter(|g| g.discarded.is_none()).count();
            let why = match state.items.is_empty() {
                _ if !case.limits.any(case.profile) => Some(NO_LIMIT.to_owned()),
                true if unread > 0 => Some(format!("di {unread} pezzi da potenziare non si è letto se sono a scarto, e così non ci si spende")),
                true => Some("nessun pezzo libero da potenziare sta nei limiti".to_owned()),
                false => None,
            };
            (out, why, unsure)
        }
    };
    let farm = case.farm.unwrap_or(0.0);
    let chance = forecast.chance;
    let verdict = if chance.max(farm) < stop || (chance <= 0.0 && farm <= 0.0) {
        // Un'altra disposizione potrebbe bastare. Dove questa basta, invece, non serve altro.
        unfinished |= !finished;
        Verdict::AlmostImpossible { forecast, why }
    } else if chance >= HALF || farm <= chance {
        Verdict::ByUpgrading(forecast)
    } else {
        Verdict::ByFarming { chance: farm, without: forecast }
    };
    answer(verdict, unfinished, unsure)
}

/// Cosa dice la regola: il prossimo passo, o perché ci si ferma.
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    /// La richiesta è raggiunta coi pezzi finiti.
    Done,
    /// `chance`: la probabilità di arrivarci da qui portando in fondo tutto ciò che conviene.
    Raise { gear: String, to: u32, chance: f64 },
    Stop { chance: f64 },
}

/// Il prossimo passo per chi ha già speso `spent` e toccato `touched`. `today` di `case` comprende anche `spent`.
pub fn next(case: &Case, spent: &Bill, touched: &BTreeSet<String>) -> Result<Next, String> {
    let (state, _) = Desk::new(case)?.state(spent, touched)?;
    let Some(state) = state else { return Ok(Next::Stop { chance: 0.0 }) };
    Ok(match state.next(&mut Decks::default()) {
        Choice::Done => Next::Done,
        Choice::Stop(chance) => Next::Stop { chance },
        Choice::Raise(i, chance) => Next::Raise { gear: state.items[i].fixed.gear.id.clone(), to: state.items[i].fixed.events[state.items[i].at].0, chance },
    })
}

/// Un errore di lettura: di quanto il valore vero può essere sotto e sopra.
type Error = (Row, Row);

/// La richiesta tradotta in limiti sui totali che conta guardare.
struct Desk<'a> {
    case: &'a Case<'a>,
    axes: Vec<String>,
    now: Row,
    /// Il totale senza pezzi.
    bare: Row,
    low: Row,
    high: Row,
    /// Limiti che valgono «non peggiorare»: l'errore di lettura del totale non li sposta.
    relative: Vec<bool>,
    screen: Error,
    mains: BTreeMap<String, Vec<String>>,
    /// Liberi, di principale ammessa: finiti, e da finire.
    ready: Vec<&'a Gear>,
    raw: Vec<&'a Gear>,
    ways: Vec<&'a [(String, usize)]>,
}

impl<'a> Desk<'a> {
    fn new(case: &'a Case<'a>) -> Result<Self, String> {
        let (profile, bases) = (case.profile, case.bases);
        let axes: BTreeSet<String> = case.asked.iter().chain(case.keep).map(|b| b.stat.clone()).collect();
        let axes: Vec<String> = axes.into_iter().collect();
        let now: Row = axes.iter().map(|a| case.shown.total.get(a).copied().ok_or_else(|| format!("nel totale manca {}", profile.stat(a)))).collect::<Result<_, _>>()?;
        let (mut low, mut high, mut relative) = (vec![f64::NEG_INFINITY; axes.len()], vec![f64::INFINITY; axes.len()], vec![false; axes.len()]);
        for (b, firm) in case.asked.iter().map(|b| (b, true)).chain(case.keep.iter().map(|b| (b, b.firm))) {
            let n = axes.iter().position(|a| *a == b.stat).unwrap_or(0);
            if let Some(loose) = narrow(b, firm, now[n], &mut low[n], &mut high[n]) {
                relative[n] = loose;
            }
        }
        let row = |stats: &Stats| axes.iter().map(|a| shift(profile, bases, case.shown, stats, a)).collect::<Result<Row, _>>();
        let bare = now.iter().zip(row(&given(profile, bases, case.worn)?)?).map(|(t, g)| t - g).collect();
        let screen: Vec<(f64, f64)> = axes.iter().map(|a| blur(profile, a)).collect();
        // Di una statistica con un minimo servono anche le principali che la guida non nomina.
        let helps = |main: &String| case.asked.iter().any(|b| b.min.is_some() && (b.stat == *main || bases.scaled.get(&b.stat) == Some(main)));
        let mains = case.mains.iter().filter(|(_, m)| !m.is_empty()).map(|(slot, m)| {
            let all = profile.slots.iter().filter(|s| s.id == *slot).flat_map(|s| &s.mains).filter(|x| helps(x) && !m.contains(x));
            (slot.clone(), m.iter().chain(all).cloned().collect::<Vec<_>>())
        });
        let mains: BTreeMap<_, _> = mains.collect();
        let held: BTreeSet<&str> = case.worn.iter().map(|g| g.id.as_str()).collect();
        let usable = |g: &&Gear| {
            let known = bases.sets.contains_key(&g.set) && bases.mains.get(&g.slot).is_some_and(|m| m.contains_key(&g.main));
            let mine = g.equipped_by.is_none() && g.discarded != Some(true) && !held.contains(g.id.as_str());
            mine && known && g.rarity == bases.rarity && mains.get(&g.slot).is_none_or(|m| m.contains(&g.main))
        };
        let full = |g: &&Gear| profile.rarity(g.rarity).is_some_and(|r| g.level >= r.max_level() && g.subs.len() >= r.max_subs);
        let (ready, raw) = case.free.iter().copied().filter(usable).partition(full);
        let ways = if case.sets.is_empty() { vec![&[][..]] } else { case.sets.iter().map(Vec::as_slice).collect() };
        Ok(Self { case, now, bare, low, high, relative, screen: screen.into_iter().unzip(), mains, ready, raw, ways, axes })
    }

    fn row(&self, stats: &Stats) -> Result<Row, String> {
        self.axes.iter().map(|a| shift(self.case.profile, self.case.bases, self.case.shown, stats, a)).collect()
    }

    /// I limiti di chi rispetta la richiesta qualunque sia l'errore.
    fn tight(&self, (down, up): &Error) -> (Row, Row) {
        let by = |n: usize, e: &Row| if self.relative[n] { 0.0 } else { e[n] };
        ((0..self.low.len()).map(|n| self.low[n] + by(n, down)).collect(), (0..self.low.len()).map(|n| self.high[n] - by(n, up)).collect())
    }

    /// I limiti di chi potrebbe rispettarla. Il bordo dell'errore è escluso: 69,9 tagliato non è mai 70.
    fn loose(&self, (down, up): &Error) -> (Row, Row) {
        let by = |n: usize, e: &Row| if self.relative[n] || e[n] <= 0.0 { 0.0 } else { e[n] - 2.0 * NEAR };
        ((0..self.low.len()).map(|n| self.low[n] - by(n, up)).collect(), (0..self.low.len()).map(|n| self.high[n] + by(n, down)).collect())
    }

    /// Quanto possono sbagliare le secondarie lette di un pezzo.
    fn error(&self, g: &Gear) -> Result<Error, String> {
        let profile = self.case.profile;
        // Dove una secondaria non sale, un valore uguale a un tiro è proprio quel tiro.
        let exact = |s: &Sub| {
            let tiers = profile.rarity(g.rarity).and_then(|r| r.tiers.get(&s.stat)).or(profile.sub(&s.stat).map(|d| &d.tiers));
            profile.growth == Growth::Reveal && tiers.is_some_and(|t| t.iter().any(|t| (t.0 - s.value).abs() < NEAR))
        };
        let side = |pick: fn((f64, f64)) -> f64| {
            let mut sum = Stats::new();
            g.subs.iter().filter(|s| !exact(s)).for_each(|s| *sum.entry(s.stat.clone()).or_default() += pick(blur(profile, &s.stat)));
            self.row(&sum)
        };
        Ok((side(|e| e.0)?, side(|e| e.1)?))
    }

    /// L'errore di un totale ottenuto togliendo e mettendo pezzi: togliere gira il segno.
    fn blurred<'g>(&self, out: impl Iterator<Item = &'g Gear>, new: impl Iterator<Item = &'g Gear>) -> Result<Error, String> {
        let (mut down, mut up) = self.screen.clone();
        let mut add = |d: Row, u: Row| {
            down.iter_mut().zip(d).for_each(|(a, b)| *a += b);
            up.iter_mut().zip(u).for_each(|(a, b)| *a += b);
        };
        for g in out {
            let (d, u) = self.error(g)?;
            add(u, d);
        }
        for g in new {
            let (d, u) = self.error(g)?;
            add(d, u);
        }
        Ok((down, up))
    }

    fn reach<'b>(&'b self, sets: &'b [(String, usize)], mains: &'b BTreeMap<String, Vec<String>>) -> Reach<'b> {
        let case = self.case;
        Reach { profile: case.profile, bases: case.bases, shown: case.shown, axes: &self.axes, bare: &self.bare, worn: case.worn, mains, sets }
    }

    fn is_lead(&self, g: &Gear) -> bool {
        let plain = |n| self.case.profile.plain(n);
        self.case.lead.is_some_and(|(slot, names)| g.slot == slot && names.iter().any(|n| plain(n) == plain(&g.name)))
    }

    /// La ricerca dei pezzi insieme coi set `sets`. Se il pezzo principale non c'è proprio, quel posto resta com'è.
    fn find(&self, sets: &[(String, usize)], free: &[&Gear], bounds: &[Bound], stats: &[String], worth: &dyn Fn(&Stats) -> f64, tie: Option<&Tie>) -> Result<Found, String> {
        let case = self.case;
        let whole = sets.iter().map(|s| s.1).sum::<usize>() >= case.profile.pieces;
        let mut free: Vec<&Gear> = free.iter().filter(|g| !whole || sets.iter().any(|s| s.0 == g.set)).copied().collect();
        let named = |g: &Gear| self.is_lead(g);
        let owned = case.worn.iter().chain(&free).any(|g| named(g));
        if let Some((slot, _)) = case.lead.filter(|_| !owned && case.worn.len() == case.profile.pieces) {
            free.retain(|g| g.slot != slot);
        }
        let lead: Option<&dyn Fn(&Gear) -> bool> = if owned { Some(&named) } else { None };
        let rules = Rules { sets, bounds, lead, same_slots: false, tie };
        search(&Ask { profile: case.profile, bases: case.bases, shown: case.shown, worn: case.worn, free: &free, rules: &rules, stats, worth, steps: case.steps })
    }

    fn bounds(&self, low: &Row, high: &Row) -> Vec<Bound> {
        let one = |n: usize| {
            // La ricerca concede da sé l'arrotondamento.
            let (min, max) = (Some(low[n] + NEAR).filter(|v| v.is_finite()), Some(high[n] - NEAR).filter(|v| v.is_finite()));
            Bound { stat: self.axes[n].clone(), min, max, origin: crate::total::Origin::User, source: String::new(), firm: true }
        };
        (0..self.axes.len()).map(one).collect()
    }

    /// Da dove parte la regola: la disposizione di posti e set che promette di più. `None` = nessuna completa i set.
    fn state(&self, spent: &Bill, touched: &BTreeSet<String>) -> Result<(Option<State<'a>>, bool), String> {
        let (case, profile) = (self.case, self.case.profile);
        let rarity = profile.rarity(case.bases.rarity).ok_or("il profilo non ha la rarità del catalogo")?;
        // Quanto sposta ogni totale un punto di ogni secondaria, e il tiro più alto, che fa da metro.
        let coef: Vec<Row> = profile.subs.iter().map(|d| self.row(&Stats::from([(d.stat.clone(), 1.0)])).map(|r| [r, vec![0.0]].concat())).collect::<Result<_, _>>()?;
        let top = |n: usize| profile.subs.iter().zip(&coef).map(|(d, c)| c[n] * rarity.tiers.get(&d.stat).unwrap_or(&d.tiers).iter().fold(0.0, |m: f64, t| m.max(t.0))).fold(0.0, f64::max);
        let scale: Row = (0..self.axes.len()).map(top).map(|t| if t > 0.0 { t } else { 1.0 }).chain([1.0]).collect();
        let names: BTreeSet<String> = rarity.steps.iter().flat_map(|s| s.cost.keys()).chain(rarity.reveal.keys()).cloned().collect();
        let purse = Purse::new(case.limits, spent, case.today, names.into_iter().collect());
        let mut bench = Bench { rarity, coef: Rc::new(coef), scale, purse, pieces: case.limits.max_pieces.saturating_sub(touched.len()), lead: false, shelves: BTreeMap::new() };

        let value = |gives: &Row| (0..self.axes.len()).filter(|n| self.low[*n].is_finite()).map(|n| gives[n] / bench.scale[n]).sum::<f64>();
        let own = |g: &Gear| alone(profile, case.bases, g).and_then(|s| self.row(&s)).map(|r| [r, vec![1.0]].concat());
        let mut shelves: BTreeMap<Post, Vec<Seat>> = BTreeMap::new();
        for g in case.worn.iter().chain(&self.ready) {
            let gives = own(g)?;
            let seat = Seat { value: value(&gives), name: &g.name, lead: self.is_lead(g), error: self.error(g)?, what: What::Ready(gives), gear: (*g).clone() };
            shelves.entry((&g.slot, &g.set)).or_default().push(seat);
        }
        let worn_raw = case.worn.iter().copied().filter(|g| g.rarity == case.bases.rarity && (g.level < rarity.max_level() || g.subs.len() < rarity.max_subs));
        // Di un pezzo di cui non si è letto lo scarto non si sa se si può spendere.
        let fine = |g: &&Gear| case.limits.covers(&rarity.cost_from(0)) && g.discarded == Some(false) && g.subs.iter().all(|s| profile.sub(&s.stat).is_some());
        let mut means: HashMap<Vec<u64>, Stats> = HashMap::new();
        for g in self.raw.iter().copied().chain(worn_raw).filter(fine) {
            let item = self.item(g, rarity, &bench.coef, &bench.purse, touched)?;
            // Un pezzo che non si può pagare fino in fondo non entra in nessun piano.
            if !bench.purse.fits(&[&item.rest(0)]) {
                continue;
            }
            let mean = means.entry(item.key(profile, rarity)).or_insert_with(|| mean(profile, rarity, &item)).clone();
            let subs = g.subs.iter().cloned().chain(mean.into_iter().map(|(stat, value)| Sub { stat, value })).collect();
            // Chi indossa un pezzo da finire può anche tenerlo com'è: nella ricerca il pezzo finito ha un altro nome.
            let done = Gear { id: format!("{}\u{0}", g.id), level: rarity.max_level(), equipped_by: None, subs, ..g.clone() };
            let seat = Seat { value: value(&own(&done)?), name: &g.name, lead: self.is_lead(g), error: self.error(g)?, what: What::Raw(item), gear: done };
            shelves.entry((&g.slot, &g.set)).or_default().push(seat);
        }
        shelves.values_mut().for_each(|s| s.sort_by(|a, b| b.value.total_cmp(&a.value).then_with(|| a.gear.id.cmp(&b.gear.id))));
        bench.lead = shelves.values().flatten().any(|s| s.lead);
        // Il pezzo principale voluto non c'è: quel posto resta com'è.
        if let Some((slot, _)) = case.lead.filter(|_| !bench.lead && case.worn.len() == profile.pieces) {
            shelves.iter_mut().filter(|(post, _)| post.0 == slot).for_each(|(_, all)| all.retain(|s| matches!(s.what, What::Ready(_)) && case.worn.iter().any(|w| w.id == s.gear.id)));
        }
        shelves.retain(|_, all| !all.is_empty());
        bench.shelves = shelves;

        let free: Vec<&Gear> = bench.shelves.values().flat_map(|all| all.iter().take(SHELF)).map(|s| &s.gear).filter(|g| !case.worn.iter().any(|w| w.id == g.id)).collect();
        let worth = |t: &Stats| {
            let one = |(n, a): (usize, &String)| {
                let over = (t[a] - self.low[n]) / bench.scale[n];
                if self.low[n].is_finite() { over.min(0.0) + over.max(0.0) / 20.0 } else { 0.0 }
            };
            self.axes.iter().enumerate().map(one).sum::<f64>()
        };
        let most = self.bounds(&vec![f64::NEG_INFINITY; self.axes.len()], &self.high);
        let (mut best, mut finished): (Option<(Score, State)>, bool) = (None, true);
        let mut decks = Decks::default();
        for sets in &self.ways {
            let mut found = self.find(sets, &free, &most, &self.axes, &worth, None)?;
            if found.best.is_empty() && self.high.iter().any(|h| h.is_finite()) {
                finished &= found.finished;
                found = self.find(sets, &free, &[], &self.axes, &worth, None)?;
            }
            finished &= found.finished;
            let gear: BTreeMap<&str, &Gear> = case.worn.iter().chain(&free).map(|g| (g.id.as_str(), *g)).collect();
            let mut top: Option<(Score, Layout, State)> = None;
            let mut tried: BTreeSet<Layout> = BTreeSet::new();
            let posts = |o: &Outfit| o.gear.iter().map(|id| (gear[id.as_str()].slot.as_str(), gear[id.as_str()].set.as_str())).collect();
            let mut next: Vec<Layout> = found.best.iter().map(|o| (posts(o), BTreeMap::new())).collect();
            // Poi si cambia un posto, o due fra loro, finché la probabilità sale.
            while !next.is_empty() {
                let before = top.as_ref().map(|t| t.0);
                for mut layout in std::mem::take(&mut next) {
                    layout.0.sort_unstable();
                    if !tried.insert(layout.clone()) {
                        continue;
                    }
                    let Some(state) = self.lay(&layout, &bench)? else { continue };
                    let score = state.hope(&mut decks);
                    if top.as_ref().is_none_or(|t| better(score, t.0)) {
                        top = Some((score, layout, state));
                    }
                }
                if let Some((_, layout, _)) = top.as_ref().filter(|t| t.0.0 < 1.0 && before.is_none_or(|b| better(t.0, b))) {
                    next = self.nearby(layout, sets, &bench);
                }
            }
            if let Some((score, _, state)) = top.filter(|t| best.as_ref().is_none_or(|b| better(t.0, b.0))) {
                best = Some((score, state));
            }
        }
        Ok((best.map(|b| b.1), finished))
    }

    /// Le disposizioni a un passo da questa che tengono i set e il peso.
    fn nearby<'b>(&self, (posts, homes): &Layout<'b>, sets: &[(String, usize)], bench: &Bench<'_, 'b>) -> Vec<Layout<'b>> {
        let profile = self.case.profile;
        let weight = |p: &Post| profile.slots.iter().find(|s| s.id == p.0).map_or(0, |s| s.weight);
        let mut out = Vec::new();
        for n in 0..posts.len() {
            for kind in bench.shelves.keys().filter(|k| **k != posts[n] && (profile.weight_cap.is_some() || k.0 == posts[n].0)) {
                let mut more = posts.clone();
                more[n] = *kind;
                out.push(more);
            }
            for m in n + 1..posts.len() {
                let mut more = posts.clone();
                (more[n].1, more[m].1) = (posts[m].1, posts[n].1);
                out.push(more);
            }
        }
        out.retain(|p: &Vec<Post>| {
            let whole = sets.iter().all(|(set, n)| p.iter().filter(|k| k.1 == set).count() >= *n);
            whole && profile.weight_cap.is_none_or(|cap| p.iter().map(weight).sum::<u32>() <= cap)
        });
        let mut out: Vec<Layout> = out.into_iter().map(|p| (p, homes.clone())).collect();
        // Dove due posti sono uguali conta anche quali nomi vanno nell'uno e quali nell'altro.
        for kind in posts.iter().collect::<BTreeSet<_>>() {
            let many = posts.iter().filter(|p| *p == kind).count();
            for name in bench.shelves.get(kind).into_iter().flatten().map(|s| s.name).collect::<BTreeSet<_>>() {
                out.extend((0..many).filter(|_| many > 1).map(|n| (posts.clone(), homes.iter().map(|(k, v)| (*k, *v)).chain([((*kind, name), n)]).collect())));
            }
        }
        out
    }

    fn item(&self, g: &Gear, rarity: &Rarity, coef: &[Row], purse: &Purse, touched: &BTreeSet<String>) -> Result<Item, String> {
        let (case, profile) = (self.case, self.case.profile);
        let mut gives = self.row(&alone(profile, case.bases, &Gear { level: rarity.max_level().max(g.level), ..g.clone() })?)?;
        gives.push(1.0);
        let at = |stat: &str| profile.subs.iter().position(|d| d.stat == stat);
        let subs: Vec<usize> = g.subs.iter().filter_map(|s| at(&s.stat)).collect();
        let hidden = (0..rarity.hidden(profile.growth, g)).map(|_| (g.level, Bill { cost: rarity.reveal.clone(), levelings: 0.0 }));
        let mut from = g.level;
        let steps = rarity.steps.iter().filter(|s| s.to > g.level).map(|s| {
            let bill = Bill { cost: s.cost.clone(), levelings: rarity.leveling(from, s.to) };
            from = s.to;
            (s.to, bill)
        });
        let bills: Vec<(u32, Bill)> = hidden.chain(steps).collect();
        let shares = (0..bills.len()).map(|n| case.limits.share(&Bill::sum(bills[n..].iter().map(|b| &b.1)))).collect();
        let events = bills.iter().map(|(to, b)| (*to, purse.sum(b))).collect();
        let wanted = coef.iter().map(|c| c.iter().any(|v| *v != 0.0)).collect();
        let banned = at(&g.main).filter(|_| profile.main_excludes_sub);
        Ok(Item { banned, post: 0, gives, subs, at: 0, touched: touched.contains(&g.id), fixed: Rc::new(Fixed { gear: g.clone(), events, shares, wanted }) })
    }

    /// I pezzi che possono stare in ogni posto. `None` = manca il posto del pezzo principale.
    fn lay(&self, (posts, homes): &Layout, bench: &Bench<'a, '_>) -> Result<Option<State<'a>>, String> {
        let case = self.case;
        let mut given = Stats::new();
        for set in posts.iter().map(|p| p.1).collect::<BTreeSet<_>>() {
            let count = posts.iter().filter(|p| p.1 == set).count();
            let steps = case.bases.sets.get(set).into_iter().flat_map(|s| &s.steps).filter(|s| s.pieces <= count);
            steps.flat_map(|s| &s.bonus).for_each(|(s, v)| *given.entry(s.clone()).or_default() += v);
        }
        let base: Row = self.bare.iter().zip(self.row(&given)?).map(|(a, b)| a + b).chain([0.0]).collect();
        let named = |p: &&Post| bench.shelves.get(*p).is_some_and(|all| all.iter().any(|s| s.lead));
        let lead = if bench.lead { posts.iter().position(|p| named(&p)) } else { None };
        if bench.lead && lead.is_none() {
            return Ok(None);
        }
        let (mut options, mut items): (Vec<Vec<Row>>, Vec<Item>) = (vec![Vec::new(); posts.len()], Vec::new());
        // Di ogni posto l'errore del pezzo peggiore, e di quelli che indossa: largo, ma vale qualunque pezzo si tenga.
        let mut error = self.blurred(case.worn.iter().copied(), std::iter::empty())?;
        for kind in posts.iter().collect::<BTreeSet<_>>() {
            let here: Vec<usize> = (0..posts.len()).filter(|n| posts[*n] == *kind).collect();
            let others: Vec<usize> = here.iter().copied().filter(|n| Some(*n) != lead).collect();
            // Due pezzi con lo stesso nome contano uno per il set: ogni nome sta in un posto solo, a turno dal migliore.
            let mut known: HashMap<&str, Option<usize>> = HashMap::new();
            let mut turn = 0;
            let mut worst: BTreeMap<usize, Error> = BTreeMap::new();
            let mut room = vec![CHOICES; posts.len()];
            for seat in bench.shelves.get(kind).into_iter().flatten() {
                let home = known.entry(seat.name).or_insert_with(|| {
                    if let Some(lead) = lead.filter(|n| seat.lead && here.contains(n)) {
                        return Some(lead);
                    }
                    turn += 1;
                    (!others.is_empty()).then(|| others[homes.get(&(*kind, seat.name)).map_or(turn - 1, |n| *n) % others.len()])
                });
                let Some(post) = *home else { continue };
                match &seat.what {
                    What::Ready(gives) => options[post].push(gives.clone()),
                    What::Raw(_) if room[post] == 0 => continue,
                    What::Raw(item) => {
                        room[post] -= 1;
                        items.push(Item { post, ..item.clone() });
                    }
                }
                let most = worst.entry(post).or_insert_with(|| (vec![0.0; self.axes.len()], vec![0.0; self.axes.len()]));
                most.0.iter_mut().zip(&seat.error.0).for_each(|(a, b)| *a = a.max(*b));
                most.1.iter_mut().zip(&seat.error.1).for_each(|(a, b)| *a = a.max(*b));
            }
            for (down, up) in worst.into_values() {
                error.0.iter_mut().zip(down).for_each(|(a, b)| *a += b);
                error.1.iter_mut().zip(up).for_each(|(a, b)| *a += b);
            }
        }
        items.sort_by_key(|i| i.post);
        // In fondo a ogni riga, quanti posti sono pieni: un posto vuoto è una mancanza come le altre.
        let filled = |(mut low, mut high): (Row, Row)| {
            low.push(posts.len() as f64 - 0.5);
            high.push(f64::INFINITY);
            (low, high)
        };
        let goal = Goal {
            profile: case.profile,
            rarity: bench.rarity,
            limits: case.limits,
            base,
            coef: bench.coef.clone(),
            scale: bench.scale.clone(),
            sure: filled(self.tight(&error)),
            maybe: filled(self.loose(&error)),
            plain: filled((self.low.clone(), self.high.clone())),
        };
        options.iter_mut().for_each(|o| goal.thin(o));
        let spent = bench.purse.sum(&Bill::default());
        Ok(Some(State { goal: Rc::new(goal), options, items, purse: bench.purse.clone(), spent, pieces: bench.pieces }))
    }
}

/// Slot e set.
type Post<'b> = (&'b str, &'b str);

/// I posti, e per i nomi che non si danno a turno quale dei posti uguali.
type Layout<'b> = (Vec<Post<'b>>, BTreeMap<(Post<'b>, &'b str), usize>);

/// Ciò che serve a provare una disposizione dopo l'altra.
struct Bench<'a, 'b> {
    rarity: &'a Rarity,
    coef: Rc<Vec<Row>>,
    scale: Row,
    purse: Purse,
    pieces: usize,
    /// Il pezzo principale voluto c'è.
    lead: bool,
    /// Dal pezzo che promette di più.
    shelves: BTreeMap<Post<'b>, Vec<Seat<'b>>>,
}

struct Seat<'b> {
    value: f64,
    name: &'b str,
    lead: bool,
    error: Error,
    what: What,
    /// Com'è, o come sarebbe finito con fortuna media.
    gear: Gear,
}

enum What {
    Ready(Row),
    Raw(Item),
}

fn better(a: Score, b: Score) -> bool {
    (a.0, -a.1) > (b.0, -b.1 + 1e-9)
}

/// Aggiunge ai limiti di un totale quelli di `b`. Chi non è `firm` ed è già fuori deve solo non peggiorare. `None` = non stringe niente;
/// se stringe, se ciò che vale è «non peggiorare».
fn narrow(b: &Bound, firm: bool, now: f64, low: &mut f64, high: &mut f64) -> Option<bool> {
    let (min, max) = (b.min.map(|m| if firm { m } else { m.min(now) }), b.max.map(|m| if firm { m } else { m.max(now) }));
    let tighter = min.is_some_and(|m| m - NEAR > *low) || max.is_some_and(|m| m + NEAR < *high);
    *low = min.map_or(*low, |m| low.max(m - NEAR));
    *high = max.map_or(*high, |m| high.min(m + NEAR));
    tighter.then(|| min.is_some_and(|m| Some(m) != b.min) || max.is_some_and(|m| Some(m) != b.max))
}

/// La cifra più piccola che lo schermo mostra.
fn step(profile: &GameProfile, stat: &str) -> f64 {
    if profile.stats.iter().any(|s| s.id == stat && s.percent) { 0.1 } else { 1.0 }
}

/// Di quanto può sbagliare un valore letto: il gioco mostra un decimale delle percentuali e nessuno degli altri.
fn blur(profile: &GameProfile, stat: &str) -> (f64, f64) {
    let step = step(profile, stat);
    if profile.truncated { (0.0, step) } else { (step / 2.0, step / 2.0) }
}

/// Quanto cresce in media ogni secondaria che conta, da qui al massimo.
fn mean(profile: &GameProfile, rarity: &Rarity, item: &Item) -> Stats {
    let (pool, mut rng, mut sum) = (Pool::new(profile, rarity, &item.fixed.gear.main), Rng(SEED), vec![0.0; profile.subs.len()]);
    for _ in 0..SAMPLES {
        let mut subs = item.subs.clone();
        (0..item.fixed.events.len()).filter_map(|_| pool.step(&mut rng, &mut subs)).for_each(|(i, v)| sum[i] += v);
    }
    let some = sum.into_iter().enumerate().filter(|(i, v)| *v > 0.0 && item.fixed.wanted[*i]);
    some.map(|(i, v)| (profile.subs[i].stat.clone(), v / SAMPLES as f64)).collect()
}

/// Ciò che non cambia mentre si potenzia. L'ultima colonna di ogni riga conta i posti pieni.
pub(crate) struct Goal<'a> {
    pub profile: &'a GameProfile,
    pub rarity: &'a Rarity,
    pub limits: &'a Limits,
    /// Personaggio, arma e set.
    pub base: Row,
    pub coef: Rc<Vec<Row>>,
    scale: Row,
    /// I limiti: come sono letti, e al netto dell'errore nei due versi.
    pub plain: (Row, Row),
    pub sure: (Row, Row),
    pub maybe: (Row, Row),
}

impl Goal<'_> {
    fn short(&self, total: impl Iterator<Item = f64>) -> f64 {
        let (low, high) = &self.plain;
        total.enumerate().map(|(n, v)| ((low[n] - v).max(0.0) + (v - high[n]).max(0.0)) / self.scale[n]).sum()
    }

    /// Via le righe battute da un'altra: dove c'è un massimo solo le uguali.
    fn thin(&self, rows: &mut Vec<Row>) {
        let (low, high) = &self.plain;
        let beats = |a: &Row, b: &Row| (0..a.len()).all(|n| (high[n].is_infinite() || a[n] == b[n]) && (low[n].is_infinite() || a[n] >= b[n]));
        let mut out: Vec<Row> = Vec::new();
        for r in rows.drain(..) {
            if !out.iter().any(|o| beats(o, &r)) {
                out.retain(|o| !beats(&r, o));
                out.push(r);
            }
        }
        *rows = out;
    }
}

/// Un pezzo da portare in fondo.
#[derive(Clone)]
pub(crate) struct Item {
    banned: Option<usize>,
    pub post: usize,
    /// Ciò che dà finito, con le secondarie uscite finora.
    pub gives: Row,
    pub subs: Vec<usize>,
    pub at: usize,
    touched: bool,
    pub fixed: Rc<Fixed>,
}

/// Ciò che di un pezzo non cambia mentre lo si potenzia.
pub(crate) struct Fixed {
    /// Com'era all'inizio.
    pub gear: Gear,
    /// I passi fino al massimo: livello a cui si arriva e costo.
    pub events: Vec<(u32, Sum)>,
    /// La quota dei limiti che prende da ogni passo in poi.
    shares: Vec<f64>,
    wanted: Vec<bool>,
}

impl Item {
    pub fn open(&self) -> bool {
        self.at < self.fixed.events.len()
    }

    fn rest(&self, from: usize) -> Sum {
        let mut sum = vec![0.0; self.fixed.events.first().map_or(0, |e| e.1.len())];
        self.fixed.events[from..].iter().for_each(|e| sum.iter_mut().zip(&e.1).for_each(|(a, b)| *a += b));
        sum
    }

    /// Ciò da cui dipende quanto crescerà: di una secondaria che non si chiede conta solo il peso, e coi posti pieni nemmeno quello.
    fn key(&self, profile: &GameProfile, rarity: &Rarity) -> Vec<u64> {
        let (mut wanted, other): (Vec<usize>, Vec<usize>) = self.subs.iter().partition(|i| self.fixed.wanted[**i]);
        wanted.sort_unstable();
        let mut key = vec![self.banned.map_or(0, |b| b as u64 + 1), (self.fixed.events.len() - self.at) as u64, self.subs.len() as u64];
        key.extend(wanted.into_iter().map(|i| i as u64));
        if self.subs.len() < rarity.max_subs {
            let mut weights: Vec<u64> = other.into_iter().map(|i| profile.subs[i].weight.to_bits()).collect();
            weights.sort_unstable();
            key.extend(weights);
        }
        key
    }
}

/// A che punto si è: ciò che la regola guarda.
#[derive(Clone)]
pub(crate) struct State<'a> {
    pub goal: Rc<Goal<'a>>,
    /// Per ogni posto, i pezzi che si possono indossare adesso.
    pub options: Vec<Vec<Row>>,
    pub items: Vec<Item>,
    pub purse: Purse,
    pub spent: Sum,
    /// Quanti altri pezzi si possono toccare.
    pieces: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Choice {
    Done,
    Raise(usize, f64),
    Stop(f64),
}

/// Le crescite già estratte: sono le stesse per ogni pezzo nella stessa situazione, in un ordine diverso per ognuno.
#[derive(Default)]
pub(crate) struct Decks {
    /// Una colonna di prove per statistica.
    known: HashMap<Vec<u64>, Rc<Vec<f64>>>,
    orders: Vec<Vec<usize>>,
}

impl Decks {
    fn shuffle(&mut self, items: usize) {
        for i in self.orders.len()..items {
            let (mut rng, mut all) = (Rng(SEED ^ (i as u64 + 1) << 20), (0..SAMPLES).collect::<Vec<_>>());
            (1..SAMPLES).rev().for_each(|n| all.swap(n, rng.pick(n + 1, |_| 1.0)));
            self.orders.push(all);
        }
    }

    fn of(&mut self, goal: &Goal, item: &Item) -> Rc<Vec<f64>> {
        let key = item.key(goal.profile, goal.rarity);
        if let Some(deck) = self.known.get(&key) {
            return deck.clone();
        }
        let (pool, wide) = (Pool::new(goal.profile, goal.rarity, &item.fixed.gear.main), goal.base.len());
        let mut rng = Rng(key.iter().fold(SEED, |h, k| (h ^ k).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23)));
        let mut deck = vec![0.0; SAMPLES * wide];
        for k in 0..SAMPLES {
            let mut subs = item.subs.clone();
            for _ in item.at..item.fixed.events.len() {
                let Some((i, v)) = pool.step(&mut rng, &mut subs) else { break };
                goal.coef[i].iter().enumerate().for_each(|(n, c)| deck[n * SAMPLES + k] += c * v);
            }
        }
        let deck = Rc::new(deck);
        self.known.insert(key, deck.clone());
        deck
    }
}

/// I totali in ogni prova, coi pezzi scelti fin qui: una colonna di prove per statistica, che il processore somma a gruppi.
#[derive(Clone)]
struct Trials {
    total: Vec<f64>,
    worn: Vec<Vec<f64>>,
    short: Vec<f64>,
}

/// Quante volte riesce, e quanto manca in media: in quote del tiro più alto.
type Score = (f64, f64);

impl Trials {
    fn score(&self) -> Score {
        score(&self.short)
    }

    /// Quanto manca in ogni prova col pezzo al suo posto, che entra solo se avvicina.
    fn with(&self, goal: &Goal, post: usize, hand: &[f64]) -> Vec<f64> {
        let (low, high) = &goal.plain;
        let mut out = vec![0.0; SAMPLES];
        for n in 0..low.len() {
            let here = n * SAMPLES..(n + 1) * SAMPLES;
            let now = self.total[here.clone()].iter().zip(&self.worn[post][here.clone()]).zip(&hand[here]).map(|((t, w), h)| t - w + h);
            let (least, most, unit) = (low[n], high[n], 1.0 / goal.scale[n]);
            if most.is_finite() {
                out.iter_mut().zip(now).for_each(|(o, v)| *o += (positive(least - v) + positive(v - most)) * unit);
            } else {
                out.iter_mut().zip(now).for_each(|(o, v)| *o += positive(least - v) * unit);
            }
        }
        out.iter_mut().zip(&self.short).for_each(|(o, s)| *o = if *s < *o { *s } else { *o });
        out
    }

    fn take(&mut self, goal: &Goal, post: usize, hand: &[f64]) {
        for (k, short) in self.with(goal, post, hand).into_iter().enumerate() {
            if short < self.short[k] {
                self.short[k] = short;
                for at in (0..goal.base.len()).map(|n| n * SAMPLES + k) {
                    self.total[at] += hand[at] - self.worn[post][at];
                    self.worn[post][at] = hand[at];
                }
            }
        }
    }
}

fn positive(v: f64) -> f64 {
    if v > 0.0 { v } else { 0.0 }
}

fn score(short: &[f64]) -> Score {
    let (hits, sum) = short.iter().fold((0u32, 0.0), |(h, s), v| (h + u32::from(*v <= 0.0), s + v));
    (f64::from(hits) / SAMPLES as f64, sum / SAMPLES as f64)
}

/// Di quanto `new` è meglio di `old`: in probabilità, o se non cambia in quanto manca.
fn gain(old: Score, new: Score, share: f64) -> (f64, f64) {
    ((new.0 - old.0) / share, (old.1 - new.1) / share)
}

impl State<'_> {
    /// Ciò che la regola farebbe adesso: un passo del pezzo che, portato in fondo **insieme agli altri ancora da fare**, alza di più
    /// la probabilità per la quota dei limiti che prende; se nessuno la alza, quello che riduce di più ciò che manca. Sotto la soglia
    /// dei limiti si ferma. Dipende solo dallo stato: un pezzo che esce male vale meno, e perde il turno da solo.
    pub fn next(&self, decks: &mut Decks) -> Choice {
        if self.met(&self.goal.plain) {
            return Choice::Done;
        }
        let (hands, start) = self.hands(decks);
        let (plan, whole) = self.plan(&hands, &start);
        if plan.is_empty() || whole.0 <= 0.0 || whole.0 < self.goal.limits.min_chance {
            return Choice::Stop(whole.0);
        }
        let without = |skip: usize| {
            let mut trials = start.clone();
            plan.iter().filter(|i| **i != skip).for_each(|i| trials.take(&self.goal, self.items[*i].post, &hands[i]));
            trials.score()
        };
        let worth = plan.iter().map(|i| (*i, gain(without(*i), whole, self.share(*i))));
        let pick = worth.reduce(|a, b| if b.1 > a.1 { b } else { a });
        pick.map_or(Choice::Stop(whole.0), |(i, _)| Choice::Raise(i, whole.0))
    }

    /// La probabilità portando in fondo ciò che conviene, e quanto manca in media.
    fn hope(&self, decks: &mut Decks) -> Score {
        let (hands, start) = self.hands(decks);
        if self.met(&self.goal.plain) { (1.0, 0.0) } else { self.plan(&hands, &start).1 }
    }

    /// I pezzi che la regola porterebbe in fondo, dal più conveniente.
    pub fn planned(&self, decks: &mut Decks) -> Vec<usize> {
        let (hands, start) = self.hands(decks);
        self.plan(&hands, &start).0
    }

    fn share(&self, i: usize) -> f64 {
        self.items[i].fixed.shares[self.items[i].at]
    }

    fn hands(&self, decks: &mut Decks) -> (HashMap<usize, Vec<f64>>, Trials) {
        let wide = self.goal.base.len();
        decks.shuffle(self.items.len());
        let hand = |(i, item): (usize, &Item)| {
            let deck = decks.of(&self.goal, item);
            let order = &decks.orders[i];
            let mut hand = Vec::with_capacity(wide * SAMPLES);
            deck.as_chunks::<SAMPLES>().0.iter().zip(&item.gives).for_each(|(column, v)| hand.extend(order.iter().map(|k| column[*k] + v)));
            (i, hand)
        };
        let hands = self.items.iter().enumerate().filter(|(_, item)| item.open()).map(hand).collect();
        let worn = self.dressed();
        let total: Row = (0..wide).map(|n| self.goal.base[n] + worn.iter().map(|w| w[n]).sum::<f64>()).collect();
        let short = self.goal.short(total.iter().copied());
        let same = |row: &Row| row.iter().flat_map(|v| [*v; SAMPLES]).collect();
        (hands, Trials { total: same(&total), worn: worn.iter().map(same).collect(), short: vec![short; SAMPLES] })
    }

    /// I pezzi che ci sono già, scelti un posto per volta finché cambiarne uno avvicina.
    pub fn dressed(&self) -> Vec<Row> {
        let goal = &self.goal;
        let mut worn: Vec<Row> = self.options.iter().map(|o| o.first().cloned().unwrap_or_else(|| vec![0.0; goal.base.len()])).collect();
        loop {
            let short = |worn: &[Row]| goal.short((0..goal.base.len()).map(|n| goal.base[n] + worn.iter().map(|w| w[n]).sum::<f64>()));
            let mut best = (short(&worn), None);
            for (post, rows) in self.options.iter().enumerate() {
                for row in rows {
                    let old = std::mem::replace(&mut worn[post], row.clone());
                    let now = short(&worn);
                    worn[post] = old;
                    if now < best.0 - 1e-12 {
                        best = (now, Some((post, row)));
                    }
                }
            }
            let Some((post, row)) = best.1 else { return worn };
            worn[post] = row.clone();
        }
    }

    fn plan(&self, hands: &HashMap<usize, Vec<f64>>, start: &Trials) -> (Vec<usize>, Score) {
        let (mut plan, mut trials, mut now): (Vec<usize>, _, _) = (Vec::new(), start.clone(), start.score());
        let (mut spent, mut fresh) = (self.spent.clone(), 0);
        while now.0 < 1.0 {
            let mut best: Option<(usize, (f64, f64))> = None;
            for (i, item) in self.items.iter().enumerate().filter(|(i, item)| item.open() && !plan.contains(i)) {
                if (!item.touched && fresh >= self.pieces) || !self.purse.fits(&[&spent, &item.rest(item.at)]) {
                    continue;
                }
                let more = gain(now, score(&trials.with(&self.goal, item.post, &hands[&i])), self.share(i));
                if more > (0.0, 1e-12) && best.is_none_or(|b| more > b.1) {
                    best = Some((i, more));
                }
            }
            let Some((i, _)) = best else { break };
            let item = &self.items[i];
            trials.take(&self.goal, item.post, &hands[&i]);
            now = trials.score();
            spent.iter_mut().zip(item.rest(item.at)).for_each(|(a, b)| *a += b);
            fresh += usize::from(!item.touched);
            plan.push(i);
        }
        (plan, now)
    }

    /// Con un pezzo per posto fra quelli che ci sono, i totali stanno in `limits`.
    pub fn met(&self, limits: &(Row, Row)) -> bool {
        // Chi rispetta ogni minimo ne rispetta anche la somma, e un pezzo che dà molto dell'uno dà poco dell'altro: la somma, in coda a
        // ogni riga, taglia i rami in cui ogni minimo da solo sembra a portata.
        let mins: Vec<usize> = (0..limits.0.len()).filter(|n| limits.0[*n].is_finite()).collect();
        let mixed = |row: &Row| -> Row { row.iter().copied().chain([mins.iter().map(|n| row[*n] / self.goal.scale[*n]).sum()]).collect() };
        let (low, mut high) = (mixed(&limits.0), limits.1.clone());
        high.push(f64::INFINITY);
        let options: Vec<Vec<Row>> = self.options.iter().map(|rows| rows.iter().map(mixed).collect()).collect();
        // Il meglio e il peggio che i posti da qui in poi possono ancora dare.
        let mut rest = vec![(vec![0.0; low.len()], vec![0.0; low.len()])];
        for rows in options.iter().rev() {
            let (top, bottom) = rest.last().cloned().unwrap_or_default();
            let edge = |n: usize, pick: fn(f64, f64) -> f64| rows.iter().map(|r| r[n]).reduce(pick).unwrap_or(0.0);
            rest.push(((0..low.len()).map(|n| top[n] + edge(n, f64::max)).collect(), (0..low.len()).map(|n| bottom[n] + edge(n, f64::min)).collect()));
        }
        /// `totals`: una riga per posto, la prima è il totale di adesso.
        fn walk(options: &[Vec<Row>], rest: &[(Row, Row)], totals: &mut [f64], low: &Row, high: &Row) -> bool {
            let ((top, bottom), (now, after)) = (&rest[options.len()], totals.split_at_mut(low.len()));
            // I decimali si sommano in un ordine diverso da quello del totale: un miliardesimo non è una differenza.
            if (0..low.len()).any(|n| now[n] + top[n] < low[n] - 1e-9 || now[n] + bottom[n] > high[n] + 1e-9) {
                return false;
            }
            let Some((rows, more)) = options.split_first() else { return true };
            rows.iter().any(|row| {
                after.iter_mut().zip(now.iter().zip(row)).for_each(|(t, (a, b))| *t = a + b);
                walk(more, rest, after, low, high)
            })
        }
        let mut totals = mixed(&self.goal.base);
        totals.resize(low.len() * (options.len() + 1), 0.0);
        walk(&options, &rest, &mut totals, &low, &high)
    }

    /// Un passo del pezzo `i`, con ciò che esce a caso. Solo finito si può indossare.
    pub fn raise(&mut self, i: usize, rng: &mut Rng) {
        let goal = self.goal.clone();
        let item = &mut self.items[i];
        self.pieces -= usize::from(!std::mem::replace(&mut item.touched, true));
        self.spent.iter_mut().zip(&item.fixed.events[item.at].1).for_each(|(a, b)| *a += b);
        if let Some((n, v)) = Pool::new(goal.profile, goal.rarity, &item.fixed.gear.main).step(rng, &mut item.subs) {
            item.gives.iter_mut().zip(&goal.coef[n]).for_each(|(a, c)| *a += c * v);
        }
        item.at += 1;
        if !item.open() {
            let rows = &mut self.options[item.post];
            rows.push(item.gives.clone());
            goal.thin(rows);
        }
    }

    /// Due stati con la stessa chiave ricevono la stessa risposta.
    pub fn key(&self) -> Vec<u64> {
        let one = |item: &Item| {
            let mut key = item.key(self.goal.profile, self.goal.rarity);
            key.push(u64::from(item.touched));
            key.extend(item.gives.iter().map(|v| (v * 1e6).round() as i64 as u64));
            key
        };
        self.items.iter().flat_map(one).collect()
    }
}
