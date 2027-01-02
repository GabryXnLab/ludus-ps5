//! La fortuna: quanto sono uscite bene le secondarie di un pezzo, per chi lo indossa, fra tutti i modi in cui potevano uscire a
//! parità di rarità, livello e principale. Set e principale sono una scelta: pesano sulla qualità ([`crate::score`]), non qui.

use std::collections::BTreeMap;

use crate::draw::{Pool, Rng};
use crate::model::{Gear, RoleGuide};
use crate::profile::{GameProfile, Growth, Rarity};
use crate::score;

/// L'errore della percentuale è sotto 2,3 punti (2σ).
const SAMPLES: usize = 2000;
/// Futuri provati per un pezzo non finito: l'errore è sotto 2,6 punti (2σ).
const FUTURES: usize = 500;

/// Perché una fortuna non si può dire. Nessuna di queste vale zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Untold {
    /// Il profilo non dice con che probabilità escono le secondarie di questa rarità.
    Odds,
    /// La guida non dice quali secondarie servono a questo personaggio.
    Guide,
    /// Non è ancora uscito niente a caso.
    Undrawn,
    /// Le secondarie lette non sono quante ne dà il livello: una non è stata letta, o non è stata sbloccata.
    Subs,
}

/// 0-100: su cento pezzi fatti allo stesso modo, quanti sarebbero usciti peggio.
pub type Luck = Result<f64, Untold>;

#[derive(Clone, Debug, PartialEq)]
pub struct RoleLuck {
    /// Dei pezzi misurabili tutti insieme: su cento volte che si fossero fatti gli stessi, quante sarebbero andate peggio. Se nessuno lo
    /// è, il motivo del primo; `Undrawn` se non indossa niente.
    pub total: Luck,
    /// (id del pezzo, fortuna), nell'ordine dato.
    pub pieces: Vec<(String, Luck)>,
}

/// Di chi, che rarità, che livello e che principale: pezzi così escono allo stesso modo.
type Key = (String, String, u8, u32, String);

/// Tiene le estrazioni già fatte, perché molti pezzi hanno la stessa chiave.
pub struct Fortune<'a> {
    profile: &'a GameProfile,
    /// Punti di ogni prova nell'ordine in cui sono uscite, e gli stessi dal minore.
    known: BTreeMap<Key, (Vec<f64>, Vec<f64>)>,
}

impl<'a> Fortune<'a> {
    pub fn new(profile: &'a GameProfile) -> Self {
        Self { profile, known: BTreeMap::new() }
    }

    pub fn gear(&mut self, guide: &RoleGuide, gear: &Gear) -> Luck {
        let (points, key) = self.measure(guide, gear)?;
        Ok(percentile(points, &self.known[&key].1))
    }

    pub fn role(&mut self, guide: &RoleGuide, worn: &[&Gear]) -> RoleLuck {
        let (mut pieces, mut sum, mut all, mut measured) = (Vec::new(), 0.0, vec![0.0; SAMPLES], 0);
        for gear in worn {
            let found = self.measure(guide, gear);
            pieces.push((gear.id.clone(), found.as_ref().map(|(points, key)| percentile(*points, &self.known[key].1)).map_err(|e| *e)));
            let Ok((points, key)) = found else { continue };
            sum += points;
            // Un passo diverso per pezzo, sempre primo con SAMPLES: due pezzi con la stessa chiave non escono insieme.
            let (drawn, step) = (&self.known[&key].0, 10 * measured + 1);
            for (n, total) in all.iter_mut().enumerate() {
                *total += drawn[(n * step + 97 * measured) % SAMPLES];
            }
            measured += 1;
        }
        all.sort_by(f64::total_cmp);
        let why = pieces.iter().find_map(|p| p.1.err()).unwrap_or(Untold::Undrawn);
        RoleLuck { total: if measured > 0 { Ok(percentile(sum, &all)) } else { Err(why) }, pieces }
    }

    /// 0-100: portato al massimo, quante volte il pezzo uscirebbe meglio di uno nuovo con la stessa principale portato al massimo anche lui.
    /// Di un pezzo già al massimo è la sua fortuna.
    pub fn prospect(&mut self, guide: &RoleGuide, gear: &Gear) -> Luck {
        let (start, key) = self.measure(guide, gear)?;
        let profile = self.profile;
        let rarity = profile.rarity(gear.rarity).ok_or(Untold::Odds)?;
        let events = rarity.events(profile.growth, gear);
        if events == 0 {
            return Ok(percentile(start, &self.known[&key].1));
        }
        let top = rarity.steps.iter().map(|s| s.to).max().unwrap_or(gear.level);
        let key = (key.0, key.1, key.2, top, key.4);
        let sorted = &self.drawn(guide, rarity, key).1;
        let worth: Vec<f64> = profile.subs.iter().map(|d| guide.weight(&d.stat) / d.max()).collect();
        let owned: Vec<usize> = profile.subs.iter().enumerate().filter(|(_, d)| gear.subs.iter().any(|s| s.stat == d.stat)).map(|(i, _)| i).collect();
        let (pool, mut rng, mut subs, mut sum) = (Pool::new(profile, rarity, &gear.main), Rng(0x9E37_79B9_7F4A_7C15), Vec::with_capacity(rarity.max_subs), 0.0);
        for _ in 0..FUTURES {
            subs.clear();
            subs.extend_from_slice(&owned);
            let mut points = start;
            for _ in 0..events {
                let Some((i, more)) = pool.step(&mut rng, &mut subs) else { break };
                points += more * worth[i];
            }
            sum += percentile(points, sorted);
        }
        Ok(sum / FUTURES as f64)
    }

    /// Le prove di questa chiave, fatte una volta sola.
    fn drawn(&mut self, guide: &RoleGuide, rarity: &Rarity, key: Key) -> &(Vec<f64>, Vec<f64>) {
        let profile = self.profile;
        self.known.entry(key).or_insert_with_key(|(_, _, _, level, main)| {
            let passed = rarity.steps.iter().filter(|s| s.to <= *level).count();
            let full_start = rarity.odds.as_ref().and_then(|o| o.full_start);
            let least = full_start.map_or(rarity.initial_subs, |_| rarity.least_subs.unwrap_or(rarity.initial_subs));
            let drawn = draws(profile, guide, rarity, main, passed, least, full_start);
            let mut sorted = drawn.clone();
            sorted.sort_by(f64::total_cmp);
            (drawn, sorted)
        })
    }

    /// I punti del pezzo; le prove con cui confrontarli restano in `known`.
    fn measure(&mut self, guide: &RoleGuide, gear: &Gear) -> Result<(f64, Key), Untold> {
        let profile = self.profile;
        let (rarity, odds) = profile.rarity(gear.rarity).and_then(|r| Some((r, r.odds.as_ref()?))).ok_or(Untold::Odds)?;
        if score::ideal(profile, guide, rarity, &gear.main) <= 0.0 {
            return Err(Untold::Guide);
        }
        let passed = rarity.steps.iter().filter(|s| s.to <= gear.level).count();
        let least = odds.full_start.map_or(rarity.initial_subs, |_| rarity.least_subs.unwrap_or(rarity.initial_subs));
        let most = (rarity.initial_subs + passed).min(rarity.max_subs);
        if most == 0 {
            return Err(Untold::Undrawn);
        }
        let known = gear.subs.iter().all(|s| profile.sub(&s.stat).is_some());
        if !known || gear.subs.len() > most || gear.subs.len() < (least + passed).min(rarity.max_subs) {
            return Err(Untold::Subs);
        }
        let key = (guide.role.clone(), guide.mode.clone(), gear.rarity, gear.level, gear.main.clone());
        self.drawn(guide, rarity, key.clone());
        Ok((score::raw(profile, guide, &gear.subs), key))
    }
}

/// A pari punti conta metà: chi ha il caso più comune sta a metà, non in cima.
fn percentile(points: f64, sorted: &[f64]) -> f64 {
    let below = sorted.partition_point(|x| *x < points - 1e-9);
    let up_to = sorted.partition_point(|x| *x <= points + 1e-9);
    100.0 * (below + up_to) as f64 / (2 * sorted.len()) as f64
}

/// I punti di `SAMPLES` pezzi nati e cresciuti a caso, coi valori come il gioco li mostra: quelli letti sono già tagliati.
fn draws(profile: &GameProfile, guide: &RoleGuide, rarity: &Rarity, main: &str, passed: usize, least: usize, full_start: Option<f64>) -> Vec<f64> {
    let pool = Pool::new(profile, rarity, main);
    let worth: Vec<f64> = profile.subs.iter().map(|d| guide.weight(&d.stat) / d.max()).collect();
    let unit: Vec<f64> = profile.subs.iter().map(|d| if profile.stats.iter().any(|s| s.id == d.stat && s.percent) { 10.0 } else { 1.0 }).collect();
    let shown = |i: usize, value: f64| if profile.truncated { (value * unit[i] + 1e-6).floor() / unit[i] } else { (value * unit[i]).round() / unit[i] };
    let (mut rng, mut subs, mut values) = (Rng(0x6A09_E667_F3BC_C908), Vec::with_capacity(rarity.max_subs), vec![0.0; profile.subs.len()]);
    (0..SAMPLES)
        .map(|_| {
            subs.clear();
            values.fill(0.0);
            let start = if full_start.is_some_and(|p| rng.unit() >= p) { least } else { rarity.initial_subs };
            for _ in 0..start + passed {
                let Some((i, more)) = pool.step(&mut rng, &mut subs) else { break };
                values[i] += more;
            }
            subs.iter().map(|i| worth[*i] * shown(*i, values[*i])).fold(0.0, |sum, x| sum + x)
        })
        .collect()
}

impl crate::profile::Odds {
    pub(crate) fn validate(&self, rarity: &Rarity, growth: Growth) -> Option<String> {
        let varies = rarity.least_subs.is_some_and(|l| l < rarity.initial_subs) || (growth == Growth::RevealThenBoost && rarity.least_subs.is_none());
        let fine = match self.full_start {
            Some(p) => varies && p > 0.0 && p < 1.0 && rarity.least_subs.is_some(),
            None => !varies,
        };
        (!fine || self.source.is_empty()).then(|| format!("rarities: {} vuole la fonte delle probabilità e, se nasce con più o meno secondarie, `full_start` fra 0 e 1", rarity.id))
    }
}
