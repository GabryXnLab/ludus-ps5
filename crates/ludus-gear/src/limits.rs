//! I conti dei limiti del potenziamento ([`Limits`]): per risorsa, per livellamenti interi e per le ultime 24 ore. Una risorsa
//! senza tetto non si spende, a meno che l'utente non l'abbia scritta fra quelle senza limite; e senza nessun limite non si parte.

use serde::{Deserialize, Serialize};

use crate::cost::{add, fits, Cost};
use crate::profile::{GameProfile, Rarity};
use crate::upgrade::Limits;

/// Perché un ordine senza limiti non parte.
pub const NO_LIMIT: &str = "nessun limite di spesa: per potenziare ne serve almeno uno";

const DAY: u64 = 24 * 3600;
/// Le frazioni di livellamento si sommano in virgola mobile: tre pezzi interi fanno 3, non 3,0000000001.
const ROUNDING: f64 = 1e-9;

/// I limiti delle ultime 24 ore, sommando tutti gli ordini dello stesso gioco.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Day {
    #[serde(default, skip_serializing_if = "Cost::is_empty")]
    pub budget: Cost,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub levelings: Option<f64>,
}

/// Una spesa, fatta o da fare. Un pezzo portato da 0 al massimo è un livellamento, uno fermato prima la sua parte.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bill {
    pub cost: Cost,
    pub levelings: f64,
}

/// Una spesa già fatta, con l'ora.
#[derive(Clone, Debug, PartialEq)]
pub struct Paid {
    /// Secondi dal 1970. Assente = non si sa, e conta sempre fra le ultime 24 ore.
    pub at: Option<u64>,
    pub bill: Bill,
}

impl Bill {
    pub fn add(&mut self, other: &Self) {
        add(&mut self.cost, &other.cost);
        self.levelings += other.levelings;
    }

    pub fn sum<'a>(all: impl Iterator<Item = &'a Self>) -> Self {
        let mut out = Self::default();
        all.for_each(|b| out.add(b));
        out
    }

    /// Ciò che si è speso nelle 24 ore prima di `now`.
    pub fn of_the_day<'a>(all: impl Iterator<Item = &'a Paid>, now: u64) -> Self {
        Self::sum(all.filter(|p| p.at.is_none_or(|at| at + DAY > now)).map(|p| &p.bill))
    }
}

impl Limits {
    /// `next` sta in tutti i limiti, dopo ciò che si è già speso nell'ordine e nelle ultime 24 ore.
    pub fn allows(&self, spent: &Bill, today: &Bill, next: &Bill) -> bool {
        let whole = |most: Option<f64>, done: &Bill| most.is_none_or(|m| next.levelings <= 0.0 || done.levelings + next.levelings <= m + ROUNDING);
        let day = self.day.as_ref();
        self.names(&next.cost) && fits(&next.cost, &self.budget, &spent.cost) && whole(self.levelings, spent) && day.is_none_or(|d| fits(&next.cost, &d.budget, &today.cost) && whole(d.levelings, today))
    }

    /// Su ogni risorsa del costo l'utente ha detto qualcosa: un tetto, o che non ne vuole. Una risorsa nuova o letta male ferma.
    pub fn names(&self, cost: &Cost) -> bool {
        cost.keys().all(|k| self.budget.contains_key(k) || self.unlimited.contains(k))
    }

    /// Almeno un limite frena un pezzo che intero costa `whole`: senza, non ci si spende.
    pub fn covers(&self, whole: &Cost) -> bool {
        let day = self.day.as_ref();
        let capped = |k: &String| self.budget.contains_key(k) || day.is_some_and(|d| d.budget.contains_key(k));
        self.levelings.is_some() || day.is_some_and(|d| d.levelings.is_some()) || whole.keys().any(capped)
    }

    /// C'è almeno un limite su ciò che costa potenziare in questo gioco.
    pub fn any(&self, profile: &GameProfile) -> bool {
        profile.rarities.iter().any(|r| self.covers(&r.cost_from(0)))
    }

    /// Quanta parte dei limiti prende `next`: rende confrontabili risorse diverse. Ciò che non ha limite non pesa.
    pub fn share(&self, next: &Bill) -> f64 {
        let day = self.day.as_ref();
        let least = |a: Option<f64>, b: Option<f64>| a.into_iter().chain(b).reduce(f64::min);
        let cap = |k: &String| least(self.budget.get(k).map(|v| *v as f64), day.and_then(|d| d.budget.get(k)).map(|v| *v as f64));
        let costs: f64 = next.cost.iter().filter_map(|(k, v)| cap(k).map(|max| *v as f64 / max.max(1.0))).sum();
        let whole = least(self.levelings, day.and_then(|d| d.levelings)).map_or(0.0, |max| next.levelings / max.max(0.01));
        if costs + whole > 0.0 { costs + whole } else { 1.0 }
    }
}

/// Ciò che resta dei limiti, in numeri: chi simula li guarda milioni di volte. Stessa risposta di [`Limits::allows`].
#[derive(Clone, Debug)]
pub(crate) struct Purse {
    names: Vec<String>,
    /// Quanto si può ancora spendere di ogni risorsa.
    room: Vec<f64>,
    levelings: f64,
}

/// Una spesa nelle unità di una [`Purse`]: le risorse nel suo ordine, poi i livellamenti.
pub(crate) type Sum = Vec<f64>;

impl Purse {
    pub fn new(limits: &Limits, spent: &Bill, today: &Bill, names: Vec<String>) -> Self {
        let day = limits.day.as_ref();
        let gone = |b: &Bill, k: &String| b.cost.get(k).copied().unwrap_or(0) as f64;
        let least = |caps: [Option<f64>; 2]| caps.into_iter().flatten().reduce(f64::min);
        let room = |k: &String| {
            let caps = [limits.budget.get(k).map(|v| *v as f64 - gone(spent, k)), day.and_then(|d| d.budget.get(k)).map(|v| *v as f64 - gone(today, k))];
            // Di una risorsa su cui non si è detto niente non si spende.
            if limits.budget.contains_key(k) || limits.unlimited.contains(k) { least(caps).unwrap_or(f64::INFINITY) } else { 0.0 }
        };
        let levelings = least([limits.levelings.map(|l| l - spent.levelings), day.and_then(|d| d.levelings).map(|l| l - today.levelings)]);
        Self { room: names.iter().map(room).collect(), names, levelings: levelings.unwrap_or(f64::INFINITY) }
    }

    pub fn sum(&self, bill: &Bill) -> Sum {
        self.names.iter().map(|k| bill.cost.get(k).copied().unwrap_or(0) as f64).chain([bill.levelings]).collect()
    }

    pub fn bill(&self, sum: &[f64]) -> Bill {
        let cost = self.names.iter().zip(sum).filter(|(_, v)| **v > 0.0).map(|(k, v)| (k.clone(), v.round() as u64)).collect();
        Bill { cost, levelings: sum[self.names.len()] }
    }

    /// La somma di queste spese sta ancora nei limiti.
    pub fn fits(&self, sums: &[&[f64]]) -> bool {
        let total = |n: usize| sums.iter().map(|s| s[n]).sum::<f64>();
        let whole = total(self.names.len());
        self.room.iter().enumerate().all(|(n, room)| total(n) <= *room) && (whole <= 0.0 || whole <= self.levelings + ROUNDING)
    }
}

impl Rarity {
    /// Ciò che si paga solo salendo di livello, e non anche per scoprire una secondaria: l'esperienza.
    fn is_experience(&self, resource: &String) -> bool {
        !self.reveal.contains_key(resource)
    }

    /// Che parte di un livellamento intero è salire da `from` a `to`, coi costi del profilo: quelli a schermo hanno i materiali
    /// interi, e il terzo livellamento su tre si fermerebbe all'ultimo passo. L'eccesso lo frena il limite per risorsa.
    pub fn leveling(&self, from: u32, to: u32) -> f64 {
        let (part, whole) = (crate::cost::between(&self.steps, from, to), self.cost_from(0));
        let share = |(k, all): (&String, &u64)| part.get(k).copied().unwrap_or(0) as f64 / (*all).max(1) as f64;
        whole.iter().filter(|(k, _)| self.is_experience(k)).map(share).fold(0.0, f64::max)
    }

    /// Ciò che manca a un pezzo per arrivare al massimo.
    pub fn bill_left(&self, growth: crate::profile::Growth, gear: &crate::Gear) -> Bill {
        Bill { cost: self.cost_left(growth, gear), levelings: self.leveling(gear.level, self.max_level()) }
    }
}

/// Quanto costano `levelings` pezzi della rarità più alta da 0 al massimo. È un minimo: i materiali sono interi.
pub fn convert(profile: &GameProfile, levelings: f64) -> Cost {
    let piece = profile.rarities.iter().max_by_key(|r| r.id).map(|r| r.cost_from(0)).unwrap_or_default();
    piece.into_iter().map(|(k, v)| (k, (v as f64 * levelings - ROUNDING).ceil() as u64)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::Rng;

    /// I conti in numeri danno la stessa risposta di quelli sui limiti veri, su casi a caso vicini al confine.
    #[test]
    fn the_purse_answers_like_the_limits() {
        let mut rng = Rng(3);
        let mut below = |n: u64| (rng.unit() * n as f64) as u64;
        let mut yes = 0;
        for case in 0..4_000 {
            let mut cost = |most: u64| ["a", "b", "c"].iter().filter_map(|k| Some((k.to_string(), below(most))).filter(|c| c.1 > 0)).collect::<Cost>();
            let (budget, daily, spent, today, next) = (cost(12), cost(12), cost(4), cost(4), cost(6));
            let bill = |cost: Cost, n: u64| Bill { cost, levelings: n as f64 / 3.0 };
            let limits = Limits {
                budget,
                unlimited: ["a", "b"].iter().filter(|_| below(2) == 0).map(|k| k.to_string()).collect(),
                levelings: (below(2) == 0).then(|| below(4) as f64),
                day: (below(2) == 0).then(|| Day { budget: daily, levelings: (below(2) == 0).then(|| below(4) as f64) }),
                ..Default::default()
            };
            let (spent, today, next) = (bill(spent, below(4)), bill(today, below(4)), bill(next, below(6)));
            let purse = Purse::new(&limits, &spent, &today, ["a", "b", "c"].map(String::from).into());
            let sum = purse.sum(&next);
            // Chi è già oltre un limite non aggiunge niente di quella risorsa: lì i due conti parlano di cose diverse.
            let over = limits.budget.iter().any(|(k, v)| spent.cost.get(k) > Some(v)) || limits.day.iter().flat_map(|d| &d.budget).any(|(k, v)| today.cost.get(k) > Some(v));
            if !over {
                assert_eq!(purse.fits(&[&sum]), limits.allows(&spent, &today, &next), "{case}: {limits:?} {spent:?} {today:?} {next:?}");
                assert_eq!(purse.bill(&sum), next);
                yes += u32::from(purse.fits(&[&sum]));
            }
        }
        assert!(yes > 300, "{yes}");
    }
}
