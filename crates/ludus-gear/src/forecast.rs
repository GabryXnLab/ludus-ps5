//! Cosa aspettarsi dal potenziare: si simula, a seme fisso, la **stessa** regola di [`crate::aim`], passo per passo ed entro i limiti.
//! Accanto, la probabilità di chi porta in fondo i pezzi del piano senza fermarsi: esatta dove [`crate::odds`] la sa dire.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::aim::{Choice, Decks, State};
use crate::draw::{Pool, Rng};
use crate::limits::Bill;
use crate::model::Gear;
use crate::odds::{Gap, Piece, Tables, Want};
use crate::profile::GameProfile;
use crate::prospects::margin;

/// Un intervallo più largo non aiuta a decidere: si simula.
const WIDE: f64 = 0.03;
/// Prove della simulazione, se chi chiama non ne vuole altre.
pub const DRAWS: u32 = 600;
const SEED: u64 = 20_270_103;
/// Situazioni diverse × pezzi × totali guardati: il tempo che costano. Oltre, le prove finiscono prima, con un margine più largo; ma mai meno di `FEWEST`.
const WORK: usize = 300_000;
const FEWEST: u32 = 200;

/// Ciò che ci si aspetta seguendo la regola fino a quando dice basta.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Forecast {
    pub chance: f64,
    /// Quanto può sbagliare la simulazione, in più o in meno, 95 volte su 100.
    pub margin: f64,
    pub mean: Bill,
    /// Una volta su dieci si spende almeno così.
    pub unlucky: Bill,
    /// I pezzi che oggi la regola porterebbe in fondo, dal più conveniente.
    pub pieces: Vec<String>,
    /// La probabilità portandoli in fondo senza fermarsi, uno per posto. `None` = non c'è niente da potenziare.
    pub whole: Option<Joint>,
    /// Da dove vengono le probabilità delle secondarie. Vuoto = non si sanno, e si usano quelle delle altre rarità.
    pub sources: BTreeSet<String>,
}

/// La probabilità che più totali siano raggiunti insieme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    pub chance: f64,
    /// Di quanto può sbagliare. Zero o quasi = calcolo esatto.
    pub margin: f64,
    pub simulated: bool,
}

/// I `pieces` portati al massimo raggiungono tutti i `wants`: col calcolo esatto, o simulando dove quello è un intervallo troppo largo.
pub fn joint(profile: &GameProfile, pieces: &[&Gear], wants: &[Want], draws: u32) -> Result<Joint, Gap> {
    // Una secondaria già pagata e ancora da scoprire è come un passo da fare.
    let back = |g: &&Gear| {
        let rarity = profile.rarity(g.rarity).filter(|r| r.hidden(profile.growth, g) > 0);
        let level = rarity.map(|r| (g.subs.len().checked_sub(r.initial_subs + 1)).and_then(|n| r.steps.get(n)).map_or(0, |s| s.to));
        Gear { level: level.unwrap_or(g.level), ..(*g).clone() }
    };
    let risen: Vec<Gear> = pieces.iter().map(back).collect();
    let starts: Vec<Piece> = risen.iter().map(Piece::of).collect();
    match Tables::new(profile).chance(&starts, wants) {
        Ok(c) if c.high - c.low <= WIDE || !c.assumed.is_empty() => return Ok(Joint { chance: (c.low + c.high) / 2.0, margin: ((c.high - c.low) / 2.0).max(0.0), simulated: false }),
        Ok(_) | Err(Gap::TooMany) => {}
        Err(gap) => return Err(gap),
    }
    let at = |stat: &str| profile.subs.iter().position(|d| d.stat == stat);
    let weights: Vec<Vec<f64>> = wants.iter().map(|w| {
        let mut row = vec![0.0; profile.subs.len()];
        w.parts.iter().filter_map(|(s, v)| Some((at(s)?, v))).for_each(|(i, v)| row[i] += v);
        row
    }).collect();
    let mut all = Vec::new();
    for g in pieces {
        let rarity = profile.rarity(g.rarity).ok_or(Gap::Rarity(g.rarity))?;
        let subs: Vec<usize> = g.subs.iter().map(|s| at(&s.stat).ok_or(Gap::Subs)).collect::<Result<_, _>>()?;
        all.push((Pool::new(profile, rarity, &g.main), subs, rarity.events(profile.growth, g)));
    }
    let (mut rng, mut hits) = (Rng(SEED), 0);
    for _ in 0..draws {
        let mut sums: Vec<f64> = wants.iter().map(|w| w.held).collect();
        for (pool, known, events) in &all {
            let mut subs = known.clone();
            for (i, v) in (0..*events).filter_map(|_| pool.step(&mut rng, &mut subs)).collect::<Vec<_>>() {
                sums.iter_mut().zip(&weights).for_each(|(s, w)| *s += w[i] * v);
            }
        }
        hits += u32::from(sums.iter().zip(wants).all(|(s, w)| w.min.is_none_or(|m| *s >= m - 1e-9) && w.max.is_none_or(|m| *s <= m + 1e-9)));
    }
    Ok(Joint { chance: f64::from(hits) / f64::from(draws.max(1)), margin: margin(hits, draws.max(1)), simulated: true })
}

/// Il secondo valore: il verdetto cambierebbe dentro l'errore di lettura, o le probabilità sono supposte.
pub(crate) fn forecast(state: &State, draws: u32) -> (Forecast, bool) {
    let goal = state.goal.clone();
    let mut decks = Decks::default();
    let plan = state.planned(&mut decks);
    let stop = goal.limits.min_chance;
    let mut known: HashMap<Vec<u64>, Choice> = HashMap::new();
    let draws = draws.max(1);
    let (mut hits, mut sure, mut maybe, mut bills) = (0, 0, 0, Vec::new());
    let first = state.next(&mut decks);
    // Chi si ferma subito si ferma ogni volta.
    let mut runs = if matches!(first, Choice::Raise(..)) { draws } else { 1 };
    for run in 0..runs {
        // Ogni prova ha il suo seme: quante ne consuma una non sposta le altre.
        let (mut now, mut rng) = (state.clone(), Rng(SEED ^ (u64::from(run) << 32)));
        loop {
            match *known.entry(now.key()).or_insert_with(|| now.next(&mut decks)) {
                Choice::Raise(i, _) => now.raise(i, &mut rng),
                Choice::Done => break hits += 1,
                Choice::Stop(_) => break,
            }
        }
        sure += u32::from(now.met(&goal.sure));
        maybe += u32::from(now.met(&goal.maybe));
        bills.push(now.purse.bill(&now.spent));
        if run + 1 >= FEWEST && known.len() * state.items.len() * goal.base.len() > WORK {
            runs = run + 1;
            break;
        }
    }
    let part = |n: u32| f64::from(n) / f64::from(runs);
    let assumed = !plan.is_empty() && goal.rarity.odds.is_none();
    let unsure = assumed || state.met(&goal.maybe) != state.met(&goal.plain) || (part(sure) >= stop) != (part(maybe) >= stop);
    let mut mean = Bill::sum(bills.iter());
    mean.cost.values_mut().for_each(|v| *v = (*v as f64 / f64::from(runs)).round() as u64);
    mean.levelings /= f64::from(runs);
    bills.sort_by(|a, b| weight(goal.limits, a).total_cmp(&weight(goal.limits, b)));
    let whole = whole(state, &plan, draws);
    let out = Forecast {
        chance: part(hits),
        margin: if runs > 1 { margin(hits, runs) } else { 0.0 },
        mean,
        unlucky: bills.swap_remove((bills.len() * 9 / 10).min(bills.len() - 1)),
        pieces: plan.iter().map(|i| state.items[*i].fixed.gear.id.clone()).collect(),
        whole,
        sources: goal.rarity.odds.iter().filter(|_| !plan.is_empty()).map(|o| o.source.clone()).collect(),
    };
    (out, unsure)
}

/// Quanto pesa una spesa già fatta: zero se non si è speso niente.
fn weight(limits: &crate::upgrade::Limits, bill: &Bill) -> f64 {
    if bill.cost.is_empty() && bill.levelings <= 0.0 { 0.0 } else { limits.share(bill) }
}

fn whole(state: &State, plan: &[usize], draws: u32) -> Option<Joint> {
    let goal = &state.goal;
    let mut posts: BTreeMap<usize, &crate::aim::Item> = BTreeMap::new();
    plan.iter().map(|i| &state.items[*i]).for_each(|item| _ = posts.entry(item.post).or_insert(item));
    if posts.is_empty() {
        return None;
    }
    let mut held = goal.base.clone();
    for (post, row) in state.dressed().iter().enumerate() {
        held.iter_mut().zip(posts.get(&post).map_or(row, |item| &item.gives)).for_each(|(a, b)| *a += b);
    }
    let (low, high) = &goal.plain;
    let parts = |n: usize| goal.profile.subs.iter().zip(goal.coef.iter()).filter(|(_, c)| c[n] != 0.0).map(|(d, c)| (d.stat.clone(), c[n])).collect();
    let want = |n: usize| Want { parts: parts(n), held: held[n], min: Some(low[n]).filter(|v| v.is_finite()), max: Some(high[n]).filter(|v| v.is_finite()) };
    let wants: Vec<Want> = (0..held.len()).map(want).filter(|w| !w.parts.is_empty()).collect();
    let fixed = (0..held.len()).filter(|n| goal.coef.iter().all(|c| c[*n] == 0.0)).all(|n| held[n] >= low[n] && held[n] <= high[n]);
    if !fixed {
        return Some(Joint { chance: 0.0, margin: 0.0, simulated: false });
    }
    let gear: Vec<&Gear> = posts.values().map(|i| &i.fixed.gear).collect();
    joint(goal.profile, &gear, &wants, draws).ok()
}
