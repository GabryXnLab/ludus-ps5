//! La probabilità esatta che le secondarie ancora da uscire, su uno o più pezzi portati al massimo, facciano arrivare i totali
//! dentro i limiti chiesti. Le secondarie di un pezzo si tolgono i posti a vicenda: si tiene la distribuzione congiunta, mai il
//! prodotto delle probabilità singole. Si calcola in interi: un confine non si sposta per un arrotondamento.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;

use crate::model::{Gear, Sub};
use crate::profile::{GameProfile, Growth, Rarity};

/// Totali chiesti insieme, e secondarie diverse che li compongono: oltre, le tabelle crescono troppo e si simula.
const WANTS: usize = 3;
const STATS: usize = 6;
/// Combinazioni tenute per un pezzo e per la somma: oltre si raggruppano, e la probabilità diventa un intervallo.
const ROWS: usize = 4096;
/// Caselle della griglia delle somme, 8 MB: oltre si usa una mappa.
const CELLS: usize = 1 << 20;
/// Un tiro in decimillesimi, le cifre più fini dei profili; un totale è tiro × peso, anche lui in decimillesimi.
const ROLL: f64 = 1e4;
const TOTAL: f64 = ROLL * ROLL;

type Raw = [i64; STATS];
type Sums = [i64; WANTS];
type Table = Vec<(Raw, f64)>;
type Rows = Vec<(Sums, f64)>;

/// Miscela veloce per chiavi di soli interi nostri: quella della libreria difende da chiavi ostili, e qui è metà del tempo.
#[derive(Default)]
struct Mix(u64);

impl Hasher for Mix {
    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(word)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
    }

    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }
}

type Merged<const N: usize> = HashMap<[i64; N], f64, BuildHasherDefault<Mix>>;

/// Un totale chiesto. I limiti valgono estremi compresi.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Want {
    /// (secondaria, quanto sposta il totale un suo punto). Chi non può uscire come secondaria non conta.
    pub parts: Vec<(String, f64)>,
    /// Il totale senza i tiri futuri: comprende le secondarie già uscite sui pezzi dati.
    pub held: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl Want {
    /// Una secondaria che si somma com'è.
    pub fn plain(stat: &str, held: f64) -> Self {
        Self { parts: vec![(stat.into(), 1.0)], held, ..Default::default() }
    }

    /// Un totale che prende `percent` della base più `flat`. La base vale ai centesimi.
    pub fn scaled(base: f64, percent: &str, flat: &str, held: f64) -> Self {
        Self { parts: vec![(percent.into(), base / 100.0), (flat.into(), 1.0)], held, ..Default::default() }
    }

    pub fn at_least(self, min: f64) -> Self {
        Self { min: Some(min), ..self }
    }

    pub fn at_most(self, max: f64) -> Self {
        Self { max: Some(max), ..self }
    }
}

/// Un pezzo da portare al livello massimo.
#[derive(Clone, Copy, Debug)]
pub struct Piece<'a> {
    rarity: u8,
    main: &'a str,
    /// Livello e secondarie lette; assente = non ancora trovato.
    begun: Option<(u32, &'a [Sub])>,
}

impl<'a> Piece<'a> {
    pub fn new(rarity: u8, main: &'a str) -> Self {
        Self { rarity, main, begun: None }
    }

    pub fn of(gear: &'a Gear) -> Self {
        Self { rarity: gear.rarity, main: &gear.main, begun: Some((gear.level, &gear.subs)) }
    }
}

/// La probabilità vera sta fra `low` e `high`. Sono uguali quando il calcolo è esatto e la tabella c'è: sempre con uno o due totali
/// semplici; con tre, di cui uno di due secondarie, l'intervallo può essere largo decine di punti, e chi decide simula.
#[derive(Clone, Debug, PartialEq)]
pub struct Chance {
    pub low: f64,
    pub high: f64,
    /// Da dove vengono le probabilità usate.
    pub sources: BTreeSet<String>,
    /// Rarità senza tabella. L'intervallo va allora fra due ipotesi: i pesi scritti nel profilo per le altre rarità, col pezzo che
    /// nasce con più secondarie; oppure tutto alla pari, col pezzo che nasce con meno. È una stima, non un limite.
    pub assumed: BTreeSet<u8>,
}

/// Perché una probabilità non si può dire. Nessuna di queste vale zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gap {
    Rarity(u8),
    /// Statistica che il profilo non conosce.
    Stat(String),
    /// Le secondarie lette non sono quante ne dà il livello.
    Subs,
    /// Più totali o più secondarie insieme di quante se ne calcolano.
    TooMany,
}

/// Da dove parte un pezzo. Le secondarie sono indici del profilo, un bit l'una.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Start {
    rarity: u8,
    /// La principale, dove non può ripetersi fra le secondarie.
    banned: u64,
    owned: u64,
    steps: usize,
    fresh: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Belief {
    Profile,
    Even,
}

/// Tiene le tabelle già fatte. Dentro ci sono i tiri grezzi: base del personaggio e totale di oggi si applicano dopo.
pub struct Tables<'a> {
    profile: &'a GameProfile,
    known: HashMap<(Start, Belief, Vec<usize>), Rc<Table>>,
}

impl<'a> Tables<'a> {
    pub fn new(profile: &'a GameProfile) -> Self {
        Self { profile, known: HashMap::new() }
    }

    /// La probabilità che tutti i `wants` siano rispettati insieme, con tutti i `pieces` portati al massimo.
    pub fn chance(&mut self, pieces: &[Piece], wants: &[Want]) -> Result<Chance, Gap> {
        let stats = self.stats(wants)?;
        let limits: Vec<Limit> = wants.iter().map(|w| Limit::new(self.profile, &stats, w)).collect();
        let starts = pieces.iter().map(|p| self.start(p)).collect::<Result<Vec<_>, _>>()?;
        let (mut sources, mut assumed) = (BTreeSet::new(), BTreeSet::new());
        for start in starts.iter().filter(|s| self.draws(s)) {
            match &self.rarity(start.rarity).odds {
                Some(odds) => _ = sources.insert(odds.source.clone()),
                None => _ = assumed.insert(start.rarity),
            }
        }
        let mut run = |belief| {
            let rows = starts.iter().map(|s| project(&self.table(*s, belief, &stats), &limits)).collect();
            total(rows, &limits, ROWS)
        };
        let (mut low, mut high) = run(Belief::Profile);
        if !assumed.is_empty() {
            let even = run(Belief::Even);
            (low, high) = (low.min(even.0), high.max(even.1));
        }
        Ok(Chance { low, high, sources, assumed })
    }

    /// Le secondarie che compongono i totali, in ordine di profilo.
    fn stats(&self, wants: &[Want]) -> Result<Vec<usize>, Gap> {
        let mut stats = BTreeSet::new();
        for (stat, _) in wants.iter().flat_map(|w| &w.parts) {
            if self.profile.stats.iter().all(|s| s.id != *stat) {
                return Err(Gap::Stat(stat.clone()));
            }
            stats.extend(self.profile.subs.iter().position(|d| d.stat == *stat));
        }
        if wants.len() > WANTS || stats.len() > STATS { Err(Gap::TooMany) } else { Ok(stats.into_iter().collect()) }
    }

    /// Una rarità già controllata da [`Self::start`].
    fn rarity(&self, id: u8) -> &'a Rarity {
        self.profile.rarity(id).expect("rarità controllata")
    }

    fn start(&self, piece: &Piece) -> Result<Start, Gap> {
        let (profile, rarity) = (self.profile, self.profile.rarity(piece.rarity).ok_or(Gap::Rarity(piece.rarity))?);
        let bit = |stat: &str| profile.subs.iter().position(|d| d.stat == stat).map(|i| 1u64 << i);
        let banned = if profile.main_excludes_sub { bit(piece.main).unwrap_or(0) } else { 0 };
        let Some((level, subs)) = piece.begun else {
            return Ok(Start { rarity: piece.rarity, banned, owned: 0, steps: rarity.steps.len(), fresh: true });
        };
        let owned = subs.iter().try_fold(0, |all, s| bit(&s.stat).filter(|b| all & b == 0).map(|b| all | b)).ok_or(Gap::Subs)?;
        let passed = rarity.steps.iter().filter(|s| s.to <= level).count();
        let expected = (least(profile, rarity) + passed).min(rarity.max_subs)..=(rarity.initial_subs + passed).min(rarity.max_subs);
        if !expected.contains(&subs.len()) {
            return Err(Gap::Subs);
        }
        Ok(Start { rarity: piece.rarity, banned, owned, steps: rarity.steps.len() - passed, fresh: false })
    }

    /// Falso se non esce più niente a caso: la tabella non serve.
    fn draws(&self, start: &Start) -> bool {
        let rarity = self.rarity(start.rarity);
        rarity.max_subs > 0 && (start.steps > 0 || (start.fresh && rarity.initial_subs > 0))
    }

    /// La distribuzione congiunta di quanto `stats` crescono ancora su un pezzo.
    fn table(&mut self, start: Start, belief: Belief, stats: &[usize]) -> Rc<Table> {
        let key = (start, belief, stats.to_vec());
        if let Some(table) = self.known.get(&key) {
            return table.clone();
        }
        let table = Rc::new(self.build(&start, belief, stats));
        self.known.insert(key, table.clone());
        table
    }

    fn build(&self, start: &Start, belief: Belief, stats: &[usize]) -> Table {
        let (profile, rarity) = (self.profile, self.rarity(start.rarity));
        let least = least(profile, rarity);
        // Con quante secondarie nasce, e con che probabilità.
        let born = match (&rarity.odds, belief) {
            _ if !start.fresh => vec![(0, 1.0)],
            (Some(odds), _) => odds.full_start.map_or(vec![(rarity.initial_subs, 1.0)], |p| vec![(rarity.initial_subs, p), (least, 1.0 - p)]),
            (None, Belief::Profile) => vec![(rarity.initial_subs, 1.0)],
            (None, Belief::Even) => vec![(least, 1.0)],
        };
        // Alla pari solo dove la tabella manca: un pezzo che ce l'ha non cambia da un'ipotesi all'altra.
        let even = rarity.odds.is_none() && belief == Belief::Even;
        let weigh = |w: f64| if even { 1.0 } else { w };
        let weights: Vec<f64> = profile.subs.iter().map(|d| weigh(d.weight)).collect();
        let rolls: Vec<Vec<(i64, f64)>> = stats
            .iter()
            .map(|i| {
                let def = &profile.subs[*i];
                let tiers = rarity.tiers.get(&def.stat).unwrap_or(&def.tiers);
                let sum: f64 = tiers.iter().map(|t| weigh(t.1)).sum();
                tiers.iter().map(|t| ((t.0 * ROLL).round() as i64, weigh(t.1) / sum)).collect()
            })
            .collect();
        let mut out = Merged::default();
        for (born, p) in born {
            let draws = born + start.steps;
            let reveals = draws.min(rarity.max_subs - start.owned.count_ones() as usize);
            let boosts = if profile.growth == Growth::RevealThenBoost { draws - reveals } else { 0 };
            // Da qui conta solo quali delle richieste ci sono: le altre si sommano.
            let mut shown: BTreeMap<u64, f64> = BTreeMap::new();
            for (subs, q) in reveal(&weights, start, reveals) {
                let wanted = stats.iter().fold(0, |m, i| m | (subs & (1 << i)));
                *shown.entry(wanted).or_default() += p * q;
            }
            for (subs, q) in shown {
                let present: Vec<usize> = (0..stats.len()).filter(|n| subs & (1 << stats[*n]) != 0).collect();
                let mut rows = vec![([0; STATS], q)];
                for n in present.iter().filter(|n| start.owned & (1 << stats[**n]) == 0) {
                    rows = merge(rows.iter().flat_map(|row| rolled(row, *n, &rolls[*n], 1.0)));
                }
                let each = 1.0 / rarity.max_subs as f64;
                let missed = 1.0 - each * present.len() as f64;
                for _ in 0..boosts {
                    let stay = rows.iter().filter(|_| missed > 1e-12).map(|(v, p)| (*v, p * missed));
                    rows = merge(stay.chain(rows.iter().flat_map(|row| present.iter().flat_map(|n| rolled(row, *n, &rolls[*n], each)))));
                }
                for (v, p) in rows {
                    *out.entry(v).or_default() += p;
                }
            }
        }
        sorted(out)
    }
}

/// Con quante secondarie nasce come minimo. Dove il profilo non lo dice può averne anche nessuna.
fn least(profile: &GameProfile, rarity: &Rarity) -> usize {
    rarity.least_subs.unwrap_or(if profile.growth == Growth::Reveal { rarity.initial_subs } else { 0 })
}

/// Quali secondarie ci sono dopo `reveals` uscite, senza ripetizioni.
fn reveal(weights: &[f64], start: &Start, reveals: usize) -> BTreeMap<u64, f64> {
    let mut sets = BTreeMap::from([(start.owned, 1.0)]);
    for _ in 0..reveals {
        let mut next = BTreeMap::new();
        for (subs, p) in sets {
            let free = || (0..weights.len()).filter(|i| (subs | start.banned) & (1 << i) == 0);
            let sum: f64 = free().map(|i| weights[i]).sum();
            for i in free() {
                *next.entry(subs | (1 << i)).or_default() += p * weights[i] / sum;
            }
        }
        sets = next;
    }
    sets
}

fn rolled<'t>(row: &(Raw, f64), stat: usize, rolls: &'t [(i64, f64)], share: f64) -> impl Iterator<Item = (Raw, f64)> + 't {
    let (values, p) = *row;
    rolls.iter().map(move |(more, q)| {
        let mut values = values;
        values[stat] += more;
        (values, p * q * share)
    })
}

fn merge<const N: usize>(rows: impl Iterator<Item = ([i64; N], f64)>) -> Vec<([i64; N], f64)> {
    let mut out = Merged::default();
    for (v, p) in rows {
        *out.entry(v).or_default() += p;
    }
    sorted(out)
}

/// In ordine fisso: la somma dei decimali dipende dall'ordine, e la stessa domanda deve avere la stessa risposta.
fn sorted<const N: usize>(rows: Merged<N>) -> Vec<([i64; N], f64)> {
    let mut rows: Vec<_> = rows.into_iter().collect();
    rows.sort_unstable_by_key(|r| r.0);
    rows
}

/// Un totale chiesto, tradotto in quanto deve e può ancora crescere.
struct Limit {
    /// Peso di ogni secondaria della tabella.
    weights: Raw,
    need: i64,
    room: Option<i64>,
}

impl Limit {
    fn new(profile: &GameProfile, stats: &[usize], want: &Want) -> Self {
        let mut weights = [0; STATS];
        for (slot, i) in stats.iter().enumerate() {
            let sum: f64 = want.parts.iter().filter(|p| p.0 == profile.subs[*i].stat).map(|p| p.1).sum();
            weights[slot] = (sum * ROLL).round() as i64;
        }
        let units = |x: f64| ((x - want.held) * TOTAL).round() as i64;
        Self { weights, need: want.min.map_or(0, units).max(0), room: want.max.map(units) }
    }

    /// Ciò che conta di una crescita: oltre il massimo non va bene niente; senza massimo, oltre il minimo è tutto uguale.
    fn keep(&self, grown: i64) -> Option<i64> {
        match self.room {
            Some(room) => (grown <= room).then_some(grown),
            None => Some(grown.min(self.need)),
        }
    }
}

fn keep(limits: &[Limit], mut sums: Sums) -> Option<Sums> {
    for (sum, limit) in sums.iter_mut().zip(limits) {
        *sum = limit.keep(*sum)?;
    }
    Some(sums)
}

/// Dai tiri grezzi ai totali chiesti.
fn project(table: &Table, limits: &[Limit]) -> Rows {
    merge(table.iter().filter_map(|(raw, p)| {
        let mut sums = [0; WANTS];
        for (sum, limit) in sums.iter_mut().zip(limits) {
            *sum = raw.iter().zip(&limit.weights).map(|(v, w)| v * w).sum();
        }
        Some((keep(limits, sums)?, *p))
    }))
}

/// La probabilità che la somma dei pezzi stia nei limiti, dal basso e dall'alto.
fn total(pieces: Vec<Rows>, limits: &[Limit], cap: usize) -> (f64, f64) {
    // Di quanto una somma vera può superare quella tenuta: cresce a ogni raggruppamento.
    let mut slack = [0; WANTS];
    if limits.iter().any(|l| l.room.is_some_and(|r| r < 0)) {
        return (0.0, 0.0);
    }
    // Due metà, e alla fine ogni coppia si conta soltanto: le somme di tutti i pezzi, che sono le più numerose, non si tengono mai.
    let mut halves = [vec![([0; WANTS], 1.0)], vec![([0; WANTS], 1.0)]];
    for (n, rows) in pieces.into_iter().enumerate() {
        let (piece, half) = (squash(rows, limits, &mut slack, cap / 4), &mut halves[n % 2]);
        *half = squash(added(&piece, half, limits), limits, &mut slack, cap);
    }
    let [all, last] = halves;
    let Some(k) = limits.len().checked_sub(1) else { return (1.0, 1.0) };
    // Le righe sono in ordine: a parità dei primi totali l'ultimo cresce, e quante stanno in un intervallo si legge dalle somme progressive.
    let mut groups: Vec<(Sums, Vec<i64>, Vec<f64>)> = Vec::new();
    for (sums, p) in &last {
        if groups.last().is_none_or(|g| g.0[..k] != sums[..k]) {
            groups.push((*sums, Vec::new(), vec![0.0]));
        }
        let Some((_, values, upto)) = groups.last_mut() else { continue };
        values.push(sums[k]);
        upto.push(upto[upto.len() - 1] + p);
    }
    let count = |wide: bool| -> f64 {
        let ends: Vec<(i64, i64)> = limits.iter().zip(slack).map(|(l, s)| {
            let (under, over) = if wide { (s, 0) } else { (0, s) };
            (l.need - under, l.room.map_or(i64::MAX, |r| r - over))
        }).collect();
        let one = |a: &Sums| -> f64 {
            let near = groups.iter().filter(|g| (0..k).all(|n| (ends[n].0..=ends[n].1).contains(&(a[n] + g.0[n]))));
            near.map(|(_, values, upto)| {
                let from = values.partition_point(|v| *v < ends[k].0 - a[k]);
                upto[values.partition_point(|v| *v <= ends[k].1 - a[k]).max(from)] - upto[from]
            }).sum()
        };
        all.iter().map(|(a, p)| p * one(a)).sum()
    };
    let high = count(true).min(1.0);
    (if slack == [0; WANTS] { high } else { count(false).min(high) }, high)
}

/// Ogni riga di `a` con ogni riga di `b`. I valori diversi di un totale sono pochi: se la griglia di tutti ci sta, ogni coppia è una somma sola.
fn added(a: &Rows, b: &Rows, limits: &[Limit]) -> Rows {
    let values = |rows: &Rows, n: usize| -> Vec<i64> { rows.iter().map(|r| r.0[n]).collect::<BTreeSet<_>>().into_iter().collect() };
    let places = |rows: &Rows, n: usize, all: &[i64]| -> Vec<usize> { rows.iter().map(|r| all.partition_point(|v| *v < r.0[n])).collect() };
    // Per ogni totale: i valori delle somme, e dove cade quella di ogni coppia.
    let axes: Vec<_> = limits.iter().enumerate().map(|(n, limit)| {
        let (left, right) = (values(a, n), values(b, n));
        let pairs: Vec<Option<i64>> = left.iter().flat_map(|x| right.iter().map(move |y| limit.keep(x + y))).collect();
        let sums: Vec<i64> = pairs.iter().flatten().copied().collect::<BTreeSet<_>>().into_iter().collect();
        let at: Vec<usize> = pairs.iter().map(|v| v.map_or(usize::MAX, |v| sums.partition_point(|s| *s < v))).collect();
        (places(a, n, &left), places(b, n, &right), right.len(), at, sums)
    }).collect();
    let cells = axes.iter().try_fold(1usize, |all, x| all.checked_mul(x.4.len())).filter(|c| *c <= CELLS);
    let Some(cells) = cells else {
        return merge(a.iter().flat_map(|(x, p)| b.iter().filter_map(move |(y, q)| Some((keep(limits, std::array::from_fn(|i| x[i] + y[i]))?, p * q)))));
    };
    let mut grid = vec![0.0; cells];
    for (i, (_, p)) in a.iter().enumerate() {
        'pair: for (j, (_, q)) in b.iter().enumerate() {
            let mut cell = 0;
            for (left, right, wide, at, sums) in &axes {
                let place = at[left[i] * wide + right[j]];
                if place == usize::MAX {
                    continue 'pair;
                }
                cell = cell * sums.len() + place;
            }
            grid[cell] += p * q;
        }
    }
    let row = |(mut cell, p): (usize, f64)| {
        let mut out = [0; WANTS];
        for (n, (.., sums)) in axes.iter().enumerate().rev() {
            out[n] = sums[cell % sums.len()];
            cell /= sums.len();
        }
        (out, p)
    };
    grid.into_iter().enumerate().filter(|(_, p)| *p > 0.0).map(row).collect()
}

/// Al più `cap` combinazioni: i valori vicini diventano il minore di loro, e `slack` si prende lo scarto.
fn squash(rows: Rows, limits: &[Limit], slack: &mut Sums, cap: usize) -> Rows {
    let mut bins = cap;
    let (mut out, mut lost) = (None, [0; WANTS]);
    while out.as_ref().unwrap_or(&rows).len() > cap {
        let maps: Vec<HashMap<i64, i64>> = (0..limits.len()).map(|w| groups(&rows, w, &limits[w], bins)).collect();
        lost = [0; WANTS];
        out = Some(merge(rows.iter().map(|(sums, p)| {
            let mut sums = *sums;
            for (w, map) in maps.iter().enumerate() {
                let group = map[&sums[w]];
                lost[w] = lost[w].max(sums[w] - group);
                sums[w] = group;
            }
            (sums, *p)
        })));
        bins /= 2;
    }
    for (slack, lost) in slack.iter_mut().zip(lost) {
        *slack += lost;
    }
    out.unwrap_or(rows)
}

/// Ogni valore di un totale col minore del suo gruppo. Chi ha già raggiunto il minimo resta esatto.
fn groups(rows: &Rows, want: usize, limit: &Limit, bins: usize) -> HashMap<i64, i64> {
    let values: BTreeSet<i64> = rows.iter().map(|r| r.0[want]).collect();
    let span = values.last().unwrap_or(&0) - values.first().unwrap_or(&0);
    let width = if values.len() > bins { span / bins.max(1) as i64 } else { 0 };
    let mut group = i64::MIN / 2;
    let near = |v: i64| {
        if v - group > width || (limit.room.is_none() && v == limit.need) {
            group = v;
        }
        (v, group)
    };
    values.into_iter().map(near).collect()
}

#[cfg(test)]
mod tests;
