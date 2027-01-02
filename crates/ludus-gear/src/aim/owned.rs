//! Coi pezzi finiti che ha: fra le build che rispettano la richiesta, quella che piace di più. I «se possibile» e ciò che si vuole alto
//! nel resto scelgono soltanto: se una build c'è, c'è anche senza di loro.

use std::collections::BTreeMap;

use super::{Desk, Error, Row};
use crate::goal::Stats;
use crate::model::Gear;
use crate::report::choose;
use crate::total::{Bound, Outfit, Tie};

/// Cosa si preferisce fra le build che rispettano la richiesta. Vuoto = il minor numero di scambi.
#[derive(Clone, Copy, Default)]
pub struct Taste<'a> {
    /// «Se possibile», il più importante per primo: uno che viene prima vale più di tutti quelli dopo.
    pub wishes: &'a [Bound],
    pub most: Option<Most<'a>>,
}

/// Cosa alzare nel resto.
#[derive(Clone, Copy)]
pub struct Most<'a> {
    /// I totali da cui dipende `worth`, che non cala mai quando uno di loro cresce.
    pub stats: &'a [String],
    pub worth: &'a dyn Fn(&Stats) -> f64,
    pub tie: Option<&'a Tie>,
    /// Quanto deve rendere almeno uno scambio in più, in percento.
    pub min_gain: f64,
}

/// Una build, e se non è certo che rispetti la richiesta.
type Pick = (Outfit, bool);

impl Desk<'_> {
    /// La build da proporre, e se una ricerca è finita prima. Senza nessuna build i «se possibile» non si guardano nemmeno.
    pub(super) fn owned(&self) -> Result<(Option<Pick>, bool), String> {
        let (taste, total) = (self.case.taste, &self.case.shown.total);
        let mut unfinished = false;
        let Some(mut pick) = self.pick(&[], None, &mut unfinished)? else { return Ok((None, unfinished)) };
        let mut kept: Vec<Bound> = Vec::new();
        for wish in taste.wishes.iter().filter(|w| total.contains_key(&w.stat)) {
            kept.push(Bound { firm: true, ..wish.clone() });
            if wish.reached(&pick.0.total) == Some(true) {
                continue;
            }
            match self.pick(&kept, None, &mut unfinished)?.filter(|new| new.1 <= pick.1) {
                Some(new) => pick = new,
                None => _ = kept.pop(),
            }
        }
        let most = taste.most.filter(|m| m.stats.iter().all(|s| total.contains_key(s)) && (m.worth)(total).is_finite());
        if most.is_some() {
            pick = self.pick(&kept, most, &mut unfinished)?.filter(|new| new.1 <= pick.1).unwrap_or(pick);
        }
        Ok((Some(pick), unfinished))
    }

    /// La migliore fra i set ammessi che rispetta anche `more`: prima chi è certo, poi chi rende di più o, senza `most`, chi scambia meno.
    fn pick(&self, more: &[Bound], most: Option<Most>, unfinished: &mut bool) -> Result<Option<Pick>, String> {
        let case = self.case;
        let gear: BTreeMap<&str, &Gear> = case.worn.iter().chain(&self.ready).map(|g| (g.id.as_str(), *g)).collect();
        let mut best: Option<Pick> = None;
        for sets in &self.ways {
            let mut find = |low: &Row, high: &Row| -> Result<Option<(Outfit, Error)>, String> {
                let bounds = [self.bounds(low, high).as_slice(), more].concat();
                let (stats, worth, tie) = most.map_or((self.axes.as_slice(), &(|_: &Stats| 1.0) as &dyn Fn(&Stats) -> f64, None), |m| (m.stats, m.worth, m.tie));
                let found = self.find(sets, &self.ready, &bounds, stats, worth, tie)?;
                *unfinished |= !found.finished;
                let Some(outfit) = choose(&found.best, tie, most.map_or(0.0, |m| m.min_gain)).filter(|_| most.is_some()).or(found.best.first()) else { return Ok(None) };
                let out = case.worn.iter().copied().filter(|g| !outfit.gear.contains(&g.id));
                let new = outfit.gear.iter().map(|id| gear[id.as_str()]).filter(|g| !case.worn.iter().any(|w| w.id == g.id));
                let error = self.blurred(out, new)?;
                Ok(Some((outfit.clone(), error)))
            };
            let sure = |o: &Outfit, e: &Error| {
                let (low, high) = self.tight(e);
                self.axes.iter().enumerate().all(|(n, a)| o.total.get(a).is_some_and(|v| *v >= low[n] && *v <= high[n]))
            };
            let Some((outfit, error)) = find(&self.low, &self.high)? else { continue };
            let mut pick = (outfit, false);
            if !sure(&pick.0, &error) {
                let (low, high) = self.tight(&error);
                pick = match find(&low, &high)?.filter(|(o, e)| sure(o, e)) {
                    Some((o, _)) => (o, false),
                    None => (pick.0, true),
                };
            }
            let wins = |b: &Pick| match most {
                Some(_) => (!pick.1 && b.1) || (pick.1 == b.1 && pick.0.worth > b.0.worth),
                None => (pick.1, pick.0.swaps) < (b.1, b.0.swaps),
            };
            if best.as_ref().is_none_or(wins) {
                best = Some(pick);
            }
        }
        Ok(best)
    }
}
