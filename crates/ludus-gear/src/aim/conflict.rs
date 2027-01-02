//! Cosa fare di una richiesta impossibile: quali richieste si escludono, e al più due modi di cambiarle perché stiano insieme.
//! Un compromesso si propone e basta: l'obiettivo lo cambia solo chi l'ha scelto.

use std::collections::BTreeMap;

use super::{narrow, step, Desk, Row, NEAR};
use crate::goal::Stats;
use crate::reach::EXACT;
use crate::total::Bound;

/// Statistiche che insieme non si possono avere: lasciandone stare una qualsiasi, le altre si possono.
#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    /// Prima quelle chieste, la più importante davanti; poi quelle degli altri obbligatori.
    pub stats: Vec<String>,
    pub blocks: Blocks,
}

/// Cosa le impedisce.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocks {
    /// Nemmeno i pezzi perfetti bastano.
    Pieces,
    /// Con altri set si potrebbe.
    Sets,
    /// Con altre principali si potrebbe.
    Mains,
    /// Una per volta si può, tutte insieme no. Una sola = un altro obbligatorio chiede il contrario sulla stessa statistica.
    Together,
}

/// Le stesse richieste, nello stesso ordine, coi numeri più vicini che stanno insieme **coi pezzi perfetti**: quanto è probabile
/// arrivarci lo dice il verdetto su `asked`.
#[derive(Clone, Debug, PartialEq)]
pub struct Compromise {
    pub asked: Vec<Bound>,
    /// Falso = il limite qui ammette un po' di più (oltre tre statistiche, o con un massimo): va confermato, non promesso.
    pub sure: bool,
}

/// Il più vicino per ogni statistica, i conflitti, i compromessi, e se il confine cade dentro l'errore di lettura.
type Refusal = (Stats, Vec<Conflict>, Vec<Compromise>, bool);

impl Desk<'_> {
    pub(super) fn impossible(&self) -> Result<Option<Refusal>, String> {
        if self.can(&self.low, &self.high)? {
            return Ok(None);
        }
        let (low, high) = self.loose(&self.blurred(self.case.worn.iter().copied(), std::iter::empty())?);
        let unsure = self.can(&low, &high)?;
        let conflicts = self.conflicts()?;
        let compromises = self.compromises(&conflicts)?;
        Ok(Some((self.best()?, conflicts, compromises, unsure)))
    }

    /// Nessuna prova che non si può, con le principali e uno dei set ammessi.
    fn can(&self, low: &Row, high: &Row) -> Result<bool, String> {
        self.can_with(&self.ways, &self.mains, low, high)
    }

    fn can_with(&self, ways: &[&[(String, usize)]], mains: &BTreeMap<String, Vec<String>>, low: &Row, high: &Row) -> Result<bool, String> {
        for sets in ways {
            if self.reach(sets, mains).possible(low, high)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn axis(&self, stat: &str) -> usize {
        self.axes.iter().position(|a| a == stat).unwrap_or(0)
    }

    /// Un conflitto per volta: trovato uno, le sue statistiche si lasciano stare e si riguarda il resto.
    fn conflicts(&self) -> Result<Vec<Conflict>, String> {
        let mut order: Vec<usize> = Vec::new();
        for n in self.case.asked.iter().chain(self.case.keep).map(|b| self.axis(&b.stat)) {
            if !order.contains(&n) {
                order.push(n);
            }
        }
        let (mut low, mut high, mut out) = (self.low.clone(), self.high.clone(), Vec::new());
        while !self.can(&low, &high)? {
            let core = self.core(&order, &low, &high)?;
            let only = |all: &Row, none: f64| (0..all.len()).map(|n| if core.contains(&n) { all[n] } else { none }).collect::<Row>();
            let (l, h) = (only(&low, f64::NEG_INFINITY), only(&high, f64::INFINITY));
            let blocks = if core.len() > 1 || core.iter().any(|n| l[*n] > h[*n]) {
                Blocks::Together
            } else if self.can_with(&[&[]], &self.mains, &l, &h)? {
                Blocks::Sets
            } else if self.can_with(&self.ways, &BTreeMap::new(), &l, &h)? {
                Blocks::Mains
            } else {
                Blocks::Pieces
            };
            out.push(Conflict { stats: core.iter().map(|n| self.axes[*n].clone()).collect(), blocks });
            order.retain(|n| !core.contains(n));
            core.iter().for_each(|n| (low[*n], high[*n]) = (f64::NEG_INFINITY, f64::INFINITY));
            // Non si può nemmeno senza chiedere niente: non c'è altro da togliere.
            if core.is_empty() {
                break;
            }
        }
        Ok(out)
    }

    /// Si tolgono una per volta, dalla meno importante, finché ognuna di quelle rimaste serve a bloccare.
    fn core(&self, order: &[usize], low: &Row, high: &Row) -> Result<Vec<usize>, String> {
        let (mut low, mut high, mut core) = (low.clone(), high.clone(), order.to_vec());
        loop {
            let before = core.len();
            for n in core.clone().into_iter().rev() {
                let was = (std::mem::replace(&mut low[n], f64::NEG_INFINITY), std::mem::replace(&mut high[n], f64::INFINITY));
                if self.can(&low, &high)? {
                    (low[n], high[n]) = was;
                } else {
                    core.retain(|x| *x != n);
                }
            }
            // Oltre tre statistiche il limite ammette di più: con meno richieste attorno, una che serviva può non servire.
            if core.len() == before || core.len() <= EXACT {
                return Ok(core);
            }
        }
    }

    /// Una volta nell'ordine di importanza, una girando l'ordine di chi si esclude. Gli altri obbligatori non si toccano mai.
    fn compromises(&self, conflicts: &[Conflict]) -> Result<Vec<Compromise>, String> {
        let asked = self.case.asked;
        let first: Vec<usize> = (0..asked.len()).collect();
        let mut second = first.clone();
        for c in conflicts {
            let at: Vec<usize> = first.iter().copied().filter(|i| c.stats.contains(&asked[*i].stat)).collect();
            at.iter().zip(at.iter().rev()).for_each(|(to, from)| second[*to] = *from);
        }
        let mut out: Vec<Compromise> = Vec::new();
        for order in [first, second] {
            out.extend(self.compromise(&order)?.filter(|new| out.iter().all(|old| old.asked != new.asked)));
        }
        Ok(out)
    }

    /// Ogni richiesta, in `order`, resta com'è se sta con quelle prima; se no prende il valore più vicino che ci sta.
    /// `None` = a impedirlo sono già gli altri obbligatori.
    fn compromise(&self, order: &[usize]) -> Result<Option<Compromise>, String> {
        let len = self.axes.len();
        let (mut low, mut high) = (vec![f64::NEG_INFINITY; len], vec![f64::INFINITY; len]);
        for b in self.case.keep {
            let n = self.axis(&b.stat);
            narrow(b, b.firm, self.now[n], &mut low[n], &mut high[n]);
        }
        if !self.can(&low, &high)? {
            return Ok(None);
        }
        let mut asked = self.case.asked.to_vec();
        for i in order {
            let b = &mut asked[*i];
            let n = self.axis(&b.stat);
            let (kept, per) = ((low[n], high[n]), 1.0 / step(self.case.profile, &b.stat));
            narrow(b, true, self.now[n], &mut low[n], &mut high[n]);
            if self.can(&low, &high)? {
                continue;
            }
            // Prima il massimo da solo, poi il minimo sotto quel massimo. Si arrotonda dalla parte che si può avere.
            let min = std::mem::replace(&mut low[n], kept.0);
            if b.max.is_some() && !self.can(&low, &high)? {
                high[n] = kept.1;
                let Some(v) = self.nearest(n, true, &low, &high)? else { return Ok(None) };
                let (mut digits, mut back) = ((v * per - NEAR).ceil(), 1.0);
                // Oltre tre statistiche la prova può cambiare idea per un arrotondamento: ci si allontana a passi sempre più lunghi.
                while { high[n] = kept.1.min(digits / per + NEAR); !self.can(&low, &high)? } {
                    (digits, back) = (digits + back, back * 2.0);
                }
                b.max = b.max.map(|m| m.max(digits / per));
            }
            low[n] = min;
            if b.min.is_some() && !self.can(&low, &high)? {
                low[n] = kept.0;
                let Some(v) = self.nearest(n, false, &low, &high)? else { return Ok(None) };
                let (mut digits, mut back) = ((v * per + NEAR).floor(), 1.0);
                while { low[n] = kept.0.max(digits / per - NEAR); !self.can(&low, &high)? } {
                    (digits, back) = (digits - back, back * 2.0);
                }
                b.min = b.min.map(|m| m.min(digits / per));
            }
        }
        let used = (0..len).filter(|n| low[*n].is_finite() || high[*n].is_finite()).count();
        Ok(Some(Compromise { asked, sure: used <= EXACT && high.iter().all(|h| *h == f64::INFINITY) }))
    }

    /// Il valore più alto (più basso se `down`) di un totale che sta con gli altri limiti, e coi suoi.
    fn nearest(&self, axis: usize, down: bool, low: &Row, high: &Row) -> Result<Option<f64>, String> {
        let step = step(self.case.profile, &self.axes[axis]);
        let all = self.ways.iter().map(|sets| self.reach(sets, &self.mains).nearest(axis, down, low, high, step)).collect::<Result<Vec<_>, _>>()?;
        Ok(all.into_iter().flatten().reduce(if down { f64::min } else { f64::max }).map(|v| v.clamp(low[axis], high[axis])))
    }

    /// Per ogni statistica chiesta, il valore più vicino pensando solo a quella.
    fn best(&self) -> Result<Stats, String> {
        let (low, high) = (vec![f64::NEG_INFINITY; self.axes.len()], vec![f64::INFINITY; self.axes.len()]);
        let mut best = Stats::new();
        for b in self.case.asked {
            let n = self.axis(&b.stat);
            let down = self.high[n] < f64::INFINITY && (b.min.is_none() || self.now[n] > self.high[n]);
            best.extend(self.nearest(n, down, &low, &high)?.map(|v| (b.stat.clone(), v)));
        }
        Ok(best)
    }
}
