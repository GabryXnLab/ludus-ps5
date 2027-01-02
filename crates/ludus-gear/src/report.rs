//! Il rapporto di un gioco intero, come dati: per ogni personaggio il totale, gli obiettivi, gli scambi che non costano niente, i
//! pezzi da provare; poi dove cercarne altri. È una funzione dei soli dati salvati: stessi dati, stesso rapporto.

use std::collections::{BTreeMap, BTreeSet};

use crate::aim::{verdict, Answer, Case, Most, Taste, Verdict};
use crate::catalog::Catalog;
use crate::choices::Choices;
use crate::derive::{derive, Derived, Threshold};
use crate::farm::{growth, plans_for};
use crate::forecast::DRAWS;
use crate::build::proposals;
use crate::goal::{Bases, Stats};
use crate::improve::Others;
use crate::limits::Bill;
use crate::model::{Gear, Inventory, Role, RoleGuide};
use crate::partial::computed;
use crate::pins::Pins;
use crate::profile::GameProfile;
use crate::prospects::{spend, Odds, Stage};
use crate::search::{search, Ask, Found, STEPS};
use crate::swaps::{Aim, Metric, Seen};
use crate::total::{Bound, Origin, Outfit, Rules, Shown};
use crate::upgrade::Limits;
use crate::yields::{offers, Drops};

pub struct Data<'a> {
    pub profile: &'a GameProfile,
    pub catalog: &'a Catalog,
    pub inventory: &'a Inventory,
    pub thresholds: &'a [Threshold],
    /// Gli obiettivi di partenza scritti, per personaggio. Chi non c'è parte da quelli ricavati dalla guida.
    pub start: &'a BTreeMap<String, Aim>,
    /// Le scelte dell'utente, già applicate alle guide del catalogo.
    pub choices: &'a Choices,
    /// I totali letti nel gioco. Chi non c'è si calcola.
    pub seen: &'a BTreeMap<String, Seen>,
    pub drops: Option<&'a Drops>,
    /// Chi sceglie i pezzi per primo, per id; poi gli altri, da chi è più cresciuto.
    pub first: &'a [String],
    /// Quanto deve rendere uno scambio, in percento.
    pub min_gain: f64,
    pub draws: u32,
}

/// I set scelti (nome, pezzi) e la dotazione che li realizza.
type Pick = (Vec<(String, usize)>, Outfit);

#[derive(Clone, Debug, PartialEq)]
pub struct Trial {
    pub gear: String,
    pub odds: Odds,
    /// Il totale col pezzo finito con fortuna media, al posto di quello che c'è in [`Row::then`].
    pub then: Option<Stats>,
    pub cost: BTreeMap<String, u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub role: String,
    pub now: Stats,
    /// Letto nel gioco; falso = calcolato e mai confrontato.
    pub read: bool,
    /// Le statistiche di `now` calcolate e mai lette a schermo: tutte se `read` è falso, qualcuna anche quando è vero.
    pub computed: BTreeSet<String>,
    pub doubts: Vec<String>,
    pub aim: Aim,
    /// Chi attacca: solo per loro una parte del valore è danno.
    pub attacks: bool,
    pub element: Option<String>,
    pub battle: Vec<Threshold>,
    /// Gli obiettivi non raggiunti oggi, e quelli non raggiunti dopo gli scambi.
    pub short: Vec<Bound>,
    pub still: Vec<Bound>,
    /// Gli scambi: (pezzo lasciato, pezzo preso).
    pub moves: Vec<(Option<String>, String)>,
    pub then: Stats,
    /// `None` = oggi ha dei posti vuoti, quindi prima e dopo non si confrontano.
    pub gain: Option<f64>,
    /// Ciò che renderebbe di più, ma fa perdere un minimo della guida o ne allontana: non si consiglia, si valuta.
    pub risky: Option<Risky>,
    /// Oggi ha un set della guida intero.
    pub whole: bool,
    /// Falso = la ricerca è finita prima: può esistere di meglio.
    pub finished: bool,
    pub trials: Vec<Trial>,
}

/// Il valore di un totale diviso nei suoi fattori: il prodotto è ciò su cui si misurano i guadagni. È un punteggio di scheda, perché
/// nei bonus entrano coi pesi della guida anche statistiche che non fanno danno.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Count {
    pub scale: f64,
    pub crit: f64,
    pub bonus: f64,
}

impl Count {
    pub fn worth(&self) -> f64 {
        self.scale * self.crit * self.bonus
    }
}

pub fn count(metric: &Metric, bases: &Bases, total: &Stats) -> Option<Count> {
    let bare = Metric { bonus: Stats::new(), battle: 0.0, ..metric.clone() }.worth(bases.crit.as_ref(), total, false)?;
    let scale = *total.get(&metric.scale)?;
    (bare > 0.0).then_some(())?;
    Some(Count { scale, crit: bare / scale, bonus: metric.worth(bases.crit.as_ref(), total, false)? / bare })
}

/// I pezzi non sono riservati: possono stare anche nella proposta di un altro.
#[derive(Clone, Debug, PartialEq)]
pub struct Risky {
    pub moves: Vec<(Option<String>, String)>,
    pub then: Stats,
    pub gain: Option<f64>,
}

/// Un minimo che un cambio fa perdere, o da cui allontana chi era già sotto.
#[derive(Clone, Debug, PartialEq)]
pub struct Crossed {
    pub stat: String,
    pub min: f64,
    /// Un obiettivo che si impone; falso = solo indicativo.
    pub aim: bool,
    /// Prima del cambio c'era.
    pub held: bool,
}

/// Ciò che un cambio di pezzi toglie, tutto: anche le statistiche che la guida non pesa e gli effetti dei set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Losses {
    /// Le statistiche del totale che scendono: (statistica, prima, dopo).
    pub stats: Vec<(String, f64, f64)>,
    /// Statistiche che i pezzi cambiano e il totale non ha: di quanto cambiano non si sa.
    pub unknown: Vec<String>,
    /// I bonus di set che non si attivano più.
    pub sets: Vec<LostStep>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LostStep {
    pub set: String,
    pub pieces: usize,
    /// Ciò che dava alla scheda: è già contato nel totale.
    pub gave: Stats,
    /// Può dare anche un effetto di battaglia, che la scheda non mostra. Solo il primo gradino di un set che ne ha altri dà statistiche e basta:
    /// gli altri, e quello di un set a gradino unico, hanno un effetto anche quando alla scheda danno qualcosa.
    pub hidden: bool,
}

impl Losses {
    /// Nessuna statistica scende e nessun effetto che la scheda non mostra va perso.
    pub fn none(&self) -> bool {
        self.stats.is_empty() && self.unknown.is_empty() && self.sets.iter().all(|s| !s.hidden)
    }
}

pub fn losses(profile: &GameProfile, bases: &Bases, (now, before): (&Stats, &[&Gear]), (then, after): (&Stats, &[&Gear])) -> Result<Losses, String> {
    let names = |worn: &[&Gear], set: &str| worn.iter().filter(|g| g.set == set).map(|g| &g.name).collect::<BTreeSet<_>>().len();
    let (old, new) = (crate::partial::given(profile, bases, before)?, crate::partial::given(profile, bases, after)?);
    let flat = |s: &String| bases.scaled.iter().find(|(_, pct)| *pct == s).map_or(s, |(flat, _)| flat).clone();
    let changed = old.keys().chain(new.keys()).filter(|s| (old.get(*s).unwrap_or(&0.0) - new.get(*s).unwrap_or(&0.0)).abs() > 1e-9);
    let unknown: BTreeSet<String> = changed.map(flat).filter(|s| !now.contains_key(s) || !then.contains_key(s)).collect();
    let mut sets = Vec::new();
    for (name, set) in &bases.sets {
        let (had, has) = (names(before, name), names(after, name));
        let first = set.steps.iter().map(|s| s.pieces).min().filter(|_| set.steps.len() > 1);
        for s in set.steps.iter().filter(|s| s.pieces <= had && s.pieces > has) {
            sets.push(LostStep { set: name.clone(), pieces: s.pieces, gave: s.bonus.clone(), hidden: s.bonus.is_empty() || first != Some(s.pieces) });
        }
        // Un set di cui il catalogo non sa leggere gli effetti: con meno pezzi può averne perso uno.
        if !set.unknown.is_empty() && had > has {
            sets.push(LostStep { set: name.clone(), pieces: had, gave: Stats::new(), hidden: true });
        }
    }
    Ok(Losses {
        stats: now.iter().filter_map(|(s, a)| then.get(s).filter(|b| **b < a - 1e-6).map(|b| (s.clone(), *a, *b))).collect(),
        unknown: unknown.into_iter().collect(),
        sets,
    })
}

/// I pezzi indossati dopo gli scambi.
pub fn after<'g>(inventory: &'g Inventory, worn: &[&'g Gear], moves: &[(Option<String>, String)]) -> Vec<&'g Gear> {
    let stays = worn.iter().filter(|g| !moves.iter().any(|m| m.0.as_ref() == Some(&g.id))).copied();
    stays.chain(inventory.gear.iter().filter(|g| moves.iter().any(|m| m.1 == g.id))).collect()
}

/// Da quanto in su un calo si vede: la scheda mostra un decimale.
pub const SEEN: f64 = 0.05;

impl Row {
    /// I pezzi di oggi.
    pub fn worn<'g>(&self, inventory: &'g Inventory) -> Vec<&'g Gear> {
        inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&self.role)).collect()
    }

    pub fn crossed(&self, now: &Stats, then: &Stats) -> Vec<Crossed> {
        let aims = self.aim.bounds.iter().map(|b| (&b.stat, b.min, true));
        let all = aims.chain(self.battle.iter().map(|t| (&t.stat, t.min, false)));
        all.filter_map(|(stat, min, aim)| {
            let (min, a, b) = (min?, *now.get(stat)?, *then.get(stat)?);
            (b < a - SEEN && b < min).then(|| Crossed { stat: stat.clone(), min, aim, held: a >= min })
        })
        .collect()
    }

    /// Scala × critico × bonus del proprio elemento: di quanto cambia un colpo, in percento. `None` = non è uno che attacca.
    pub fn hit(&self, bases: &Bases, now: &Stats, then: &Stats) -> Option<f64> {
        let element = self.element.iter().filter(|_| self.attacks).map(|e| (e.clone(), 1.0)).collect();
        let metric = Metric { bonus: element, battle: 0.0, ..self.aim.metric.clone() };
        let worth = |t| metric.worth(bases.crit.as_ref(), t, false);
        self.attacks.then(|| Some((worth(then)? / worth(now)? - 1.0) * 100.0))?
    }
}

/// Uno scambio fra due personaggi: fuori dalla proposta, perché a uno può togliere.
#[derive(Clone, Debug, PartialEq)]
pub struct Trade {
    pub role: String,
    pub gear: String,
    pub gain: f64,
    pub from: String,
    pub gives: String,
    pub loss: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub energy: u32,
    /// (personaggio, probabilità a battaglia di almeno un pezzo che lo migliora una volta finito, guadagno medio).
    pub roles: Vec<(String, f64, f64)>,
    /// Somma di probabilità × guadagno: serve solo a confrontare i domini.
    pub value: f64,
    /// Una squadra pronta c'è, o perché no.
    pub squad: Result<Vec<String>, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub rows: Vec<Row>,
    /// Di chi non si dice niente, e perché.
    pub skipped: Vec<(String, String)>,
    pub trades: Vec<Trade>,
    /// `None` = non si conoscono i domini o le loro rese. Vuoto non è mai.
    pub places: Option<Vec<Place>>,
}

/// Quanti pezzi si simulano a fondo per personaggio, e quanti se ne mostrano.
const DEEP: usize = 12;
const SHOWN: usize = 3;
const TRADES: usize = 10;

pub fn report(data: &Data) -> Result<Report, String> {
    let (profile, catalog, inventory) = (data.profile, data.catalog, data.inventory);
    let bases = catalog.bases.as_ref().ok_or("il catalogo non ha le basi del gioco")?;
    let all = proposals(profile, catalog, inventory);
    let strength = |r: &Role| all.iter().find(|p| p.role == r.id).map_or(0.0, |p| p.now) * growth(profile, catalog, r);
    let ready = |r: &Role| profile.squad.as_ref().is_none_or(|s| s.ready.iter().all(|(track, min)| r.tracks.get(track).is_some_and(|n| n >= min)));
    let mut roles: Vec<&Role> = inventory.roles.iter().collect();
    let first = |r: &Role| data.first.iter().position(|f| *f == r.id).unwrap_or(usize::MAX);
    roles.sort_by(|a, b| first(a).cmp(&first(b)).then(ready(b).cmp(&ready(a))).then(strength(b).total_cmp(&strength(a))).then_with(|| a.id.cmp(&b.id)));

    let (mut rows, mut skipped, mut used) = (Vec::new(), Vec::new(), BTreeSet::new());
    for role in &roles {
        match one(data, bases, role, &mut used) {
            Ok(row) => rows.push(row),
            Err(why) => skipped.push((role.id.clone(), why)),
        }
    }
    let gear: BTreeMap<&str, &Gear> = inventory.gear.iter().map(|g| (g.id.as_str(), g)).collect();
    let mut bare: Vec<Bare> = rows.iter().filter_map(|r| Bare::of(data, bases, r, &gear)).collect();
    for b in &mut bare {
        // Servono anche qui: i domini si confrontano coi pezzi che ci sono già.
        b.row.trials = b.trials(data, &used);
        let at = b.at(&rows);
        rows[at].trials.clone_from(&b.row.trials);
    }
    let trades = trades(&bare, &roles, &Pins::new(&catalog.guides, &inventory.gear));
    let squads: BTreeMap<String, _> = plans_for(profile, catalog, inventory, &all).into_iter().map(|p| (p.domain, p.squad)).collect();
    let places = data.drops.map(|drops| places(data, drops, &bare, &squads)).filter(|p| !p.is_empty());
    Ok(Report { rows, skipped, trades, places })
}

fn worth<'b>(aim: &'b Aim, bases: &'b Bases) -> impl Fn(&Stats) -> f64 + 'b {
    |t| aim.metric.worth(bases.crit.as_ref(), t, false).unwrap_or(f64::NEG_INFINITY)
}

fn short(bounds: &[Bound], total: &Stats) -> Vec<Bound> {
    bounds.iter().filter(|b| b.reached(total) != Some(true)).cloned().collect()
}

pub(crate) fn whole(sets: &[(String, usize)], worn: &[&Gear]) -> bool {
    sets.iter().all(|(set, n)| worn.iter().filter(|g| g.set == *set).map(|g| &g.name).collect::<BTreeSet<_>>().len() >= *n)
}

fn axes(aim: &Aim, bases: &Bases) -> Vec<String> {
    let crit = bases.crit.iter().filter(|_| aim.metric.crit_from.is_some()).flat_map(|c| [c.rate.clone(), c.dmg.clone()]);
    crit.chain(aim.metric.bonus.keys().cloned()).chain([aim.metric.scale.clone()]).collect()
}

fn guide_of<'c>(catalog: &'c Catalog, role: &str) -> Option<&'c RoleGuide> {
    catalog.guides.iter().find(|g| g.role == role)
}

/// Gli obiettivi voluti per uno, gli stessi per il rapporto e per il verdetto. In `sets` ci sono le scelte possibili: una sola se è
/// decisa, e `aim.sets` resta vuoto.
fn wanted(data: &Data, guide: &RoleGuide) -> Result<Derived, String> {
    let mut out = derive(data.profile, data.catalog, data.inventory, guide, data.thresholds)?;
    out.aim = data.choices.aim(data.start.get(&guide.role), &out.aim, guide, data.profile.pieces);
    data.choices.forget(&mut out.battle, guide);
    if !out.aim.sets.is_empty() {
        out.sets = vec![std::mem::take(&mut out.aim.sets)];
    }
    Ok(out)
}

/// Una principale fuori dalla guida non si propone. Chi ha già quella della guida, e il valore non la conta, se la tiene.
fn suits(guide: &RoleGuide, axes: &[String], bases: &Bases, worn: &[&Gear], g: &Gear) -> bool {
    let Some(mains) = guide.mains.get(&g.slot) else { return true };
    let rank = |main: &String| mains.iter().position(|m| m == main);
    let pair = |main: &String| bases.crit.as_ref().is_some_and(|c| *main == c.rate || *main == c.dmg);
    let counts = |main: &String| axes.contains(main) || bases.scaled.iter().any(|(flat, pct)| pct == main && axes.contains(flat));
    // Da una principale a una che la guida mette dopo non si scende: cosa si perde la scheda non lo dice. I due critici sono alla pari.
    let down = worn.iter().filter(|w| w.slot == g.slot).any(|w| rank(&w.main).is_some_and(|r| rank(&g.main).is_some_and(|n| n > r)) && !(pair(&w.main) && pair(&g.main)));
    let kept = worn.iter().find(|w| w.slot == g.slot && mains.contains(&w.main) && !counts(&w.main) && mains.len() > 1);
    mains.contains(&g.main) && !down && kept.is_none_or(|w| w.main == g.main)
}

/// Il livello letto, o quello dello stesso personaggio nell'altra forma.
pub(crate) fn level_of(catalog: &Catalog, inventory: &Inventory, role: &Role) -> Option<u32> {
    let person = |id: &str| catalog.farm.traits.get(id).map(|t| &t.person);
    let twin = inventory.roles.iter().filter(|r| r.id != role.id && person(&role.id).is_some() && person(&r.id) == person(&role.id)).find_map(|r| r.tracks.get("level"));
    role.tracks.get("level").or(twin).copied()
}

/// Chi ha una build da guardare: indossa qualcosa, o è al livello massimo.
pub fn built(catalog: &Catalog, inventory: &Inventory, role: &Role) -> bool {
    let top = || catalog.bases.as_ref().zip(level_of(catalog, inventory, role)).is_some_and(|(b, level)| level >= b.level);
    inventory.gear.iter().any(|g| g.equipped_by.as_ref() == Some(&role.id)) || top()
}

/// Il totale di oggi e da dove viene.
pub(crate) struct Today {
    pub shown: Shown,
    /// Cosa si è dato per buono nel calcolarlo.
    pub doubts: Vec<String>,
    pub read: bool,
    /// Le statistiche calcolate e mai lette a schermo.
    pub computed: BTreeSet<String>,
}

/// Il totale letto, se ha ancora addosso quei pezzi; altrimenti calcolato, coi dubbi.
pub(crate) fn total_of(data: &Data, bases: &Bases, role: &Role, level: Option<u32>, worn: &[&Gear]) -> Result<Today, String> {
    let seen = data.seen.get(&role.id).filter(|s| s.worn.len() == worn.len() && worn.iter().all(|g| s.worn.iter().any(|w| crate::raise::same(w, g))));
    Ok(match seen {
        Some(s) => Today { shown: s.shown.clone(), doubts: Vec::new(), read: true, computed: s.computed.clone() },
        None => {
            let c = computed(data.profile, bases, data.inventory, role, level, worn)?;
            Today { computed: c.shown.total.keys().cloned().collect(), shown: c.shown, doubts: c.doubts, read: false }
        }
    })
}

/// Ciò che il verdetto deve sapere oltre ai dati del rapporto.
pub struct Means<'a> {
    pub limits: &'a Limits,
    /// Ciò che si è già speso nelle ultime 24 ore.
    pub today: &'a Bill,
    /// Chi può cedere i pezzi finiti che indossa. Si guardano solo se coi pezzi liberi non ci si arriva già.
    pub others: &'a Others,
}

/// Gli obiettivi voluti per uno e il suo totale di oggi.
#[derive(Clone, Debug)]
pub struct Wants {
    pub aim: Aim,
    /// Le scelte di set ammesse, la preferita per prima.
    pub sets: Vec<Vec<(String, usize)>>,
    /// Le soglie che valgono solo in battaglia: si dicono e non si impongono.
    pub battle: Vec<Threshold>,
    /// `Err` = cosa manca per saperlo.
    pub now: Result<Stats, String>,
    /// Il totale è letto nel gioco, e non calcolato.
    pub read: bool,
    /// Le statistiche di `now` calcolate e mai lette a schermo: tutte se `read` è falso, qualcuna anche quando è vero.
    pub computed: BTreeSet<String>,
}

/// Gli stessi obiettivi del verdetto, senza calcolarlo.
pub fn wants(data: &Data, role: &str) -> Result<Wants, String> {
    let bases = data.catalog.bases.as_ref().ok_or("il catalogo non ha le basi del gioco")?;
    let role = data.inventory.roles.iter().find(|r| r.id == role).ok_or("non è fra i personaggi letti")?;
    let Derived { aim, sets, battle, .. } = wanted(data, guide_of(data.catalog, &role.id).ok_or("il catalogo non ha la sua guida")?)?;
    let worn: Vec<&Gear> = data.inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&role.id)).collect();
    let (now, read, computed) = match total_of(data, bases, role, level_of(data.catalog, data.inventory, role), &worn) {
        Ok(t) => (Ok(t.shown.total), t.read, t.computed),
        Err(missing) => (Err(missing), false, BTreeSet::new()),
    };
    Ok(Wants { aim, sets, battle, now, read, computed })
}

/// Una richiesta e la sua risposta.
#[derive(Clone, Debug, PartialEq)]
pub struct Judged {
    pub asked: Vec<Bound>,
    /// I suoi «se possibile», nell'ordine di [`Answer::wishes`].
    pub wishes: Vec<Bound>,
    /// Il totale di oggi, e se è letto nel gioco. Vuoto = non si sa.
    pub now: Stats,
    pub read: bool,
    /// Le statistiche di `now` calcolate e mai lette a schermo: tutte se `read` è falso, qualcuna anche quando è vero.
    pub computed: BTreeSet<String>,
    pub answer: Answer,
}

impl Judged {
    /// Su una delle statistiche chieste il numero di oggi è calcolato, non letto.
    pub fn reckoned(&self) -> bool {
        self.asked.iter().any(|b| self.computed.contains(&b.stat))
    }
}

/// Il verdetto su ognuna di `asks`, ognuna per conto suo. Degli obiettivi voluti contano gli obbligatori che la richiesta non tocca,
/// e i set; i «se possibile» e ciò che si vuole alto scelgono fra le build che ci arrivano.
pub fn judge(data: &Data, role: &str, asks: &[Vec<Bound>], means: &Means) -> Result<Vec<Judged>, String> {
    let (profile, inventory) = (data.profile, data.inventory);
    let bases = data.catalog.bases.as_ref().ok_or("il catalogo non ha le basi del gioco")?;
    let role = inventory.roles.iter().find(|r| r.id == role).ok_or("non è fra i personaggi letti")?;
    let guide = guide_of(data.catalog, &role.id).ok_or("il catalogo non ha la sua guida")?;
    let wanted = wanted(data, guide)?;
    let worn: Vec<&Gear> = inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&role.id)).collect();
    let Today { shown, read, computed: guessed, .. } = match total_of(data, bases, role, level_of(data.catalog, data.inventory, role), &worn) {
        Ok(total) => total,
        Err(missing) => {
            let unknown = |a: &Vec<Bound>| Judged { asked: a.clone(), wishes: wanted.aim.wishes.clone(), now: Stats::new(), read: false, computed: BTreeSet::new(), answer: Answer::unknown(missing.clone()) };
            return Ok(asks.iter().map(unknown).collect());
        }
    };
    // Come nel rapporto: il set intero che ha già non si cambia.
    let sets = match wanted.sets.iter().find(|s| whole(s, &worn)) {
        Some(mine) => vec![mine.clone()],
        None => wanted.sets.clone(),
    };
    let pins = Pins::new(&data.catalog.guides, &inventory.gear);
    let free: Vec<&Gear> = inventory.gear.iter().filter(|g| g.equipped_by.is_none() && !pins.reserved(&role.id, g)).collect();
    // Solo finiti: sui pezzi di un altro non si spende.
    let full = |g: &&Gear| profile.rarity(g.rarity).is_some_and(|r| g.level >= r.max_level() && g.subs.len() >= r.max_subs);
    let lent = inventory.gear.iter().filter(|g| means.others.lends(&role.id, g) && !pins.reserved(&role.id, g)).filter(full);
    let lent: Vec<Gear> = lent.map(|g| Gear { equipped_by: None, ..g.clone() }).collect();
    let more: Vec<&Gear> = free.iter().copied().chain(&lent).collect();
    let lead = guide.lead(profile).filter(|_| !guide.leads.is_empty()).map(|slot| (slot, guide.leads.as_slice()));
    let (stats, value) = (axes(&wanted.aim, bases), worth(&wanted.aim, bases));
    let most = Most { stats: &stats, worth: &value, tie: wanted.aim.tie.as_ref(), min_gain: data.min_gain };
    let one = |asked: &Vec<Bound>| {
        let same = |b: &Bound, end: fn(&Bound) -> Option<f64>| asked.iter().any(|a| a.stat == b.stat && end(a).is_some());
        let rest = |b: &Bound| Bound { min: b.min.filter(|_| !same(b, |a| a.min)), max: b.max.filter(|_| !same(b, |a| a.max)), ..b.clone() };
        let keep: Vec<Bound> = wanted.aim.bounds.iter().map(rest).filter(|b| b.min.is_some() || b.max.is_some()).collect();
        let ask = |free: &[&Gear]| verdict(&Case {
            profile,
            bases,
            shown: &shown,
            computed: &guessed,
            worn: &worn,
            free,
            asked,
            keep: &keep,
            taste: Taste { wishes: &wanted.aim.wishes, most: Some(most) },
            sets: &sets,
            mains: &guide.mains,
            lead,
            limits: means.limits,
            today: means.today,
            steps: STEPS,
            draws: DRAWS,
            farm: None,
        });
        let mut answer = ask(&free);
        let short = matches!(answer.verdict, Verdict::ByUpgrading(_) | Verdict::ByFarming { .. } | Verdict::AlmostImpossible { .. });
        if short && !lent.is_empty() {
            let with = ask(&more);
            // Togliere un pezzo a un altro serve solo se basta.
            if matches!(with.verdict, Verdict::WithOwned { .. }) {
                answer = with;
            }
        }
        Judged { asked: asked.clone(), wishes: wanted.aim.wishes.clone(), now: shown.total.clone(), read, computed: guessed.clone(), answer }
    };
    Ok(asks.iter().map(one).collect())
}

fn one(data: &Data, bases: &Bases, role: &Role, used: &mut BTreeSet<String>) -> Result<Row, String> {
    let (profile, inventory) = (data.profile, data.inventory);
    let guide = guide_of(data.catalog, &role.id).ok_or("il catalogo non ha la sua guida")?;
    let worn: Vec<&Gear> = inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&role.id)).collect();
    let level = level_of(data.catalog, data.inventory, role);
    if !built(data.catalog, inventory, role) {
        return Err("non indossa niente e non è al livello massimo".into());
    }
    let derived = wanted(data, guide)?;
    let Today { shown, mut doubts, read, computed } = total_of(data, bases, role, level, &worn)?;
    let mut aim = derived.aim;
    let (own, pins) = (Pins::new([guide], &inventory.gear), Pins::new(&data.catalog.guides, &inventory.gear));
    let imposed: Vec<&str> = worn.iter().filter(|g| own.has(g)).map(|g| g.id.as_str()).collect();
    let stats = axes(&aim, bases);
    let free: Vec<&Gear> = inventory
        .gear
        .iter()
        .filter(|g| g.equipped_by.is_none() && g.discarded != Some(true) && g.rarity == bases.rarity && !used.contains(&g.id) && !pins.reserved(&role.id, g) && suits(guide, &stats, bases, &worn, g))
        .collect();
    let value = aim.clone();
    let value = worth(&value, bases);
    let now = value(&shown.total);
    if !now.is_finite() {
        return Err("nel totale manca una statistica che conta".into());
    }
    let run = |sets: &[(String, usize)], bounds: &[Bound]| -> Result<Found, String> {
        // Chi ha tutti i posti presi da un set non guarda gli altri.
        let full = sets.iter().map(|s| s.1).sum::<usize>() >= profile.pieces;
        let free: Vec<&Gear> = free.iter().filter(|g| !full || sets.iter().any(|s| s.0 == g.set)).copied().collect();
        let rules = Rules { sets, bounds, lead: None, same_slots: false, tie: aim.tie.as_ref() };
        search(&Ask { profile, bases, shown: &shown, worn: &worn, free: &free, rules: &rules, stats: &stats, worth: &value, steps: STEPS })
    };
    let soft: Vec<Bound> = aim.bounds.iter().cloned().map(|b| Bound { firm: false, ..b }).collect();
    let mine = derived.sets.iter().find(|s| whole(s, &worn));
    let mut finished = true;
    let mut find = |more: &[Bound]| -> Result<Option<Pick>, String> {
        let mut pick: Option<Pick> = None;
        // Il set che ha già non si cambia: quanto vale in battaglia un altro set la scheda non lo dice.
        for sets in mine.map_or_else(|| derived.sets.iter().collect::<Vec<_>>(), |m| vec![m]) {
            for bounds in [&aim.bounds, &soft] {
                let mut found = run(sets, &[bounds.as_slice(), more].concat())?;
                found.best.retain(|o| imposed.iter().all(|id| o.gear.iter().any(|g| g == id)));
                finished &= found.finished;
                // Chi ha tutti i posti pieni non scende per completare un set.
                let best = choose(&found.best, aim.tie.as_ref(), data.min_gain).filter(|o| mine.is_some() || o.worth >= now);
                if let Some(best) = best {
                    // Fra più set interi possibili vince il totale, e a parità il primo della guida.
                    if pick.as_ref().is_none_or(|p| best.worth > p.1.worth) {
                        pick = Some((sets.clone(), best.clone()));
                    }
                    break;
                }
            }
        }
        Ok(pick)
    };
    // I minimi indicativi non si impongono, ma la proposta non li fa perdere e non ne allontana chi è già sotto.
    let minima: Vec<Bound> = derived
        .battle
        .iter()
        .filter(|t| t.min.is_some() && shown.total.contains_key(&t.stat))
        .map(|t| Bound { stat: t.stat.clone(), min: t.min, max: None, origin: Origin::Guide, source: t.source.clone(), firm: false })
        .collect();
    let pick = find(&minima)?;
    let richer = if minima.is_empty() { None } else { find(&[])? };
    let (sets, outfit) = pick.unwrap_or_else(|| (Vec::new(), Outfit { gear: worn.iter().map(|g| g.id.clone()).collect(), swaps: 0, total: shown.total.clone(), worth: now }));
    if sets.is_empty() {
        doubts.push("coi pezzi liberi non si completa nessun set intero della guida senza perdere qualcosa che conta: i pezzi restano questi".into());
    }
    let moves = moves(inventory.gear.iter(), &worn, &outfit);
    used.extend(moves.iter().map(|m| m.1.clone()));
    let gain = |o: &Outfit| (mine.is_some() || worn.len() == profile.pieces).then(|| (o.worth / now - 1.0) * 100.0);
    let risky = richer.filter(|(_, o)| o.worth > outfit.worth * (1.0 + data.min_gain / 100.0)).map(|(_, o)| Risky { moves: self::moves(inventory.gear.iter(), &worn, &o), gain: gain(&o), then: o.total });
    aim.sets = sets;
    Ok(Row {
        role: role.id.clone(),
        read,
        computed,
        doubts,
        attacks: derived.attacks,
        element: data.catalog.farm.traits.get(&role.id).map(|t| t.element.clone()),
        battle: derived.battle,
        short: short(&aim.bounds, &shown.total),
        still: short(&aim.bounds, &outfit.total),
        moves,
        gain: gain(&outfit),
        risky,
        whole: mine.is_some(),
        finished,
        then: outfit.total,
        now: shown.total,
        aim,
        trials: Vec::new(),
    })
}

/// Gli scambi che portano a `outfit`: (pezzo lasciato, pezzo preso).
pub(crate) fn moves<'g>(gear: impl Iterator<Item = &'g Gear>, worn: &[&Gear], outfit: &Outfit) -> Vec<(Option<String>, String)> {
    let mut left: Vec<&&Gear> = worn.iter().filter(|g| !outfit.gear.contains(&g.id)).collect();
    let taken = gear.filter(|g| outfit.gear.contains(&g.id) && g.equipped_by.is_none());
    taken.map(|g| (left.iter().position(|o| o.slot == g.slot).map(|at| left.remove(at).id.clone()), g.id.clone())).collect()
}

/// Uno scambio in più solo se ognuno rende almeno il minimo.
pub(crate) fn choose<'o>(found: &'o [Outfit], tie: Option<&crate::total::Tie>, min_gain: f64) -> Option<&'o Outfit> {
    found.iter().reduce(|pick, o| {
        let pays = o.worth >= pick.worth * (1.0 + min_gain / 100.0 * (o.swaps - pick.swaps) as f64);
        if pays && !tie.is_some_and(|t| t.refuses(o, pick)) { o } else { pick }
    })
}

/// Un personaggio coi pezzi della proposta, pronto per giudicare altri pezzi.
struct Bare<'a> {
    row: Row,
    shown: Shown,
    outfit: Vec<&'a Gear>,
    data: &'a Data<'a>,
    bases: &'a Bases,
}

struct Ahead {
    total: Stats,
    gear: Vec<Gear>,
}

impl<'a> Bare<'a> {
    fn of(data: &'a Data, bases: &'a Bases, row: &Row, gear: &BTreeMap<&str, &'a Gear>) -> Option<Self> {
        let taken: BTreeSet<&str> = row.moves.iter().map(|m| m.1.as_str()).collect();
        let gone: BTreeSet<&str> = row.moves.iter().filter_map(|m| m.0.as_deref()).collect();
        let own = data.inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&row.role) && !gone.contains(g.id.as_str()));
        let outfit: Vec<&Gear> = own.chain(taken.iter().map(|id| gear[id])).collect();
        // Senza un set intero un pezzo solo non dice se la combinazione migliora.
        if row.aim.sets.is_empty() {
            return None;
        }
        let held = data.inventory.roles.iter().find(|r| r.id == row.role)?;
        let worn: Vec<&Gear> = data.inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&row.role)).collect();
        let base = match data.seen.get(&row.role).filter(|_| row.read) {
            Some(s) => s.shown.base.clone(),
            None => {
                let level = held.tracks.get("level").copied().or(Some(bases.level));
                computed(data.profile, bases, data.inventory, held, level, &worn).ok()?.shown.base
            }
        };
        Some(Self { row: row.clone(), shown: Shown { total: row.then.clone(), base }, outfit, data, bases })
    }

    /// Lo stesso personaggio coi pezzi finiti: i suoi, e per ogni posto il migliore da provare, con fortuna media.
    fn finished(&self, data: &Data) -> Ahead {
        let mut gear: Vec<Gear> = self.stage(|s| self.outfit.iter().map(|g| s.typical(g)).collect());
        for trial in &self.row.trials {
            let Some(new) = data.inventory.gear.iter().find(|g| g.id == trial.gear) else { continue };
            let new = self.stage(|s| s.typical(new));
            let Some(at) = gear.iter().position(|g| g.slot == new.slot) else { continue };
            let with: Vec<&Gear> = gear.iter().enumerate().map(|(n, g)| if n == at { &new } else { g }).collect();
            let worth = |worn: &[&Gear]| self.total(worn).map_or(f64::NEG_INFINITY, |t| worth(&self.row.aim, self.bases)(&t));
            if whole(&self.row.aim.sets, &with) && self.total(&with).is_some_and(|t| self.keeps(&t)) && worth(&with) > worth(&gear.iter().collect::<Vec<_>>()) {
                gear[at] = new;
            }
        }
        let total = self.total(&gear.iter().collect::<Vec<_>>()).unwrap_or_else(|| self.shown.total.clone());
        Ahead { total, gear }
    }

    fn total(&self, worn: &[&Gear]) -> Option<Stats> {
        let given = |worn: &[&Gear]| crate::partial::given(self.data.profile, self.bases, worn).ok();
        crate::partial::moved(self.data.profile, self.bases, &self.shown, &given(&self.outfit)?, &given(worn)?).ok()
    }

    /// Nessun obiettivo raggiunto oggi va perso.
    fn keeps(&self, then: &Stats) -> bool {
        short(&self.row.aim.bounds, then).iter().all(|x| self.row.still.iter().any(|y| y.stat == x.stat))
    }

    fn at(&self, rows: &[Row]) -> usize {
        rows.iter().position(|r| r.role == self.row.role).unwrap_or(0)
    }

    fn stage<T>(&self, run: impl FnOnce(&Stage) -> T) -> T {
        let worth = worth(&self.row.aim, self.bases);
        run(&Stage {
            profile: self.data.profile,
            bases: self.bases,
            shown: self.shown.clone(),
            outfit: self.outfit.clone(),
            sets: &self.row.aim.sets,
            bounds: &self.row.aim.bounds,
            worth: &worth,
            least: self.data.min_gain,
        })
    }

    fn suits(&self, g: &Gear) -> bool {
        guide_of(self.data.catalog, &self.row.role).is_some_and(|guide| suits(guide, &axes(&self.row.aim, self.bases), self.bases, &self.outfit, g))
    }

    fn trials(&self, data: &Data, used: &BTreeSet<String>) -> Vec<Trial> {
        let top = data.profile.rarity(self.bases.rarity).map_or(0, |r| r.max_level());
        let held: BTreeSet<&str> = self.outfit.iter().map(|g| g.id.as_str()).collect();
        let pins = Pins::new(&data.catalog.guides, &data.inventory.gear);
        let open = |g: &&Gear| {
            let own = held.contains(g.id.as_str());
            g.level < top && g.rarity == self.bases.rarity && g.discarded != Some(true) && (own || (g.equipped_by.is_none() && !used.contains(&g.id) && !pins.reserved(&self.row.role, g) && self.suits(g)))
        };
        self.stage(|stage| {
            let value = |o: &Odds| o.chance * o.gain;
            let mut all: Vec<(Odds, &Gear)> = data.inventory.gear.iter().filter(open).map(|g| (stage.odds(g, data.draws / 20), g)).filter(|o| o.0.chance > 0.0).collect();
            let order = |a: &(Odds, &Gear), b: &(Odds, &Gear)| value(&b.0).total_cmp(&value(&a.0)).then_with(|| a.1.id.cmp(&b.1.id));
            all.sort_by(order);
            all.truncate(DEEP);
            all.iter_mut().for_each(|(odds, g)| *odds = stage.odds(g, data.draws));
            all.sort_by(order);
            let mut slots = BTreeSet::new();
            all.retain(|o| slots.insert(&o.1.slot));
            all.into_iter().take(SHOWN).map(|(odds, g)| {
                let done = stage.typical(g);
                let worn: Vec<&Gear> = self.outfit.iter().map(|o| if o.slot == g.slot { &done } else { *o }).collect();
                Trial { gear: g.id.clone(), odds, then: self.total(&worn), cost: spend(data.profile, data.drops, g) }
            }).collect()
        })
    }
}

/// Pezzi finiti che due personaggi possono scambiarsi: chi è più avanti guadagna più, in percento, di quanto l'altro perde.
fn trades(bare: &[Bare], roles: &[&Role], pins: &Pins) -> Vec<Trade> {
    let place = |id: &str| roles.iter().position(|r| r.id == id);
    let swap = |b: &Bare, out: &Gear, new: &Gear| {
        let worn: Vec<&Gear> = b.outfit.iter().map(|g| if g.id == out.id { new } else { *g }).collect();
        if !whole(&b.row.aim.sets, &worn) || !b.suits(new) {
            return None;
        }
        b.stage(|s| {
            let given = |worn: &[&Gear]| crate::partial::given(s.profile, s.bases, worn).ok();
            let then = crate::partial::moved(s.profile, s.bases, &s.shown, &given(&b.outfit)?, &given(&worn)?).ok()?;
            b.keeps(&then).then(|| ((s.worth)(&then) / (s.worth)(&s.shown.total) - 1.0) * 100.0)
        })
    };
    let mut out = Vec::new();
    for a in bare {
        for b in bare.iter().filter(|b| place(&b.row.role) > place(&a.row.role)) {
            for (mine, theirs) in a.outfit.iter().flat_map(|m| b.outfit.iter().filter(|t| t.slot == m.slot).map(move |t| (*m, *t))) {
                if pins.has(mine) || pins.has(theirs) {
                    continue;
                }
                let Some(gain) = swap(a, mine, theirs).filter(|g| *g >= a.data.min_gain * 2.0) else { continue };
                let Some(loss) = swap(b, theirs, mine).filter(|l| gain + l > 0.0) else { continue };
                out.push(Trade { role: a.row.role.clone(), gear: theirs.id.clone(), gain, from: b.row.role.clone(), gives: mine.id.clone(), loss });
            }
        }
    }
    out.sort_by(|a, b| (b.gain + b.loss).total_cmp(&(a.gain + a.loss)).then_with(|| (&a.role, &a.gear).cmp(&(&b.role, &b.gear))));
    out.truncate(TRADES);
    out
}

fn places(data: &Data, drops: &Drops, bare: &[Bare], squads: &BTreeMap<String, Result<Vec<String>, String>>) -> Vec<Place> {
    // Un pezzo nuovo deve battere ciò che si ottiene finendo quelli che ci sono già.
    let done: Vec<Ahead> = bare.iter().map(|b| b.finished(data)).collect();
    let ahead: Vec<Bare> = bare
        .iter()
        .zip(&done)
        .map(|(b, d)| Bare { row: b.row.clone(), shown: Shown { total: d.total.clone(), base: b.shown.base.clone() }, outfit: d.gear.iter().collect(), data: b.data, bases: b.bases })
        .collect();
    let mut out = Vec::new();
    for domain in &data.catalog.farm.domains {
        let Some((farm, offers)) = offers(data.profile, drops, domain) else { continue };
        let mut roles = Vec::new();
        for b in &ahead {
            let (mut each, mut gain) = (0.0, 0.0);
            b.stage(|stage| {
                for o in &offers {
                    let like = Gear {
                        id: "nuovo".into(), name: format!("nuovo {} {}", o.set, o.slot), set: o.set.into(), slot: o.slot.into(), rarity: drops.rarity, level: 0,
                        main: o.main.into(), subs: Vec::new(), locked: None, discarded: None, equipped_by: None, pile: None,
                    };
                    if b.suits(&like) {
                        let odds = stage.unborn(&like, data.draws);
                        each += o.p * odds.chance;
                        gain += o.p * odds.chance * odds.gain;
                    }
                }
            });
            if each > 0.0 {
                roles.push((b.row.role.clone(), farm.at_least_one(each), gain / each));
            }
        }
        roles.sort_by(|a, b| (b.1 * b.2).total_cmp(&(a.1 * a.2)).then_with(|| a.0.cmp(&b.0)));
        let value = roles.iter().map(|r| r.1 * r.2).sum();
        let squad = squads.get(&domain.id).cloned().unwrap_or_else(|| Err("nessuna squadra calcolata".into()));
        out.push(Place { name: domain.name.clone(), energy: domain.energy, roles, value, squad });
    }
    out.sort_by(|a, b| b.value.total_cmp(&a.value).then_with(|| a.name.cmp(&b.name)));
    out
}
