//! Le righe degli obiettivi e il verdetto, in frasi: i testi di riferimento stanno in `handoff/obiettivi/FINESTRA.md`.

use std::collections::BTreeSet;

use ludus_gear::aim::{Blocks, Compromise, Conflict, Verdict};
use ludus_gear::aims::AimField;
use ludus_gear::choices::{Field, Mode};
use ludus_gear::derive::Threshold;
use ludus_gear::forecast::Forecast;
use ludus_gear::goal::Stats;
use ludus_gear::report::Judged;
use ludus_gear::swaps::Aim;
use ludus_gear::total::{Bound, Origin};
use ludus_gear::words::decimal;

use super::{AimRow, CostRow, End, ForecastView, Kind, OfferRow, SwapRow, VerdictView, Whose};
use crate::limits::Cap;
use crate::state::{Game, PieceRow};

/// Una richiesta per statistica, coi limiti più stretti, nell'ordine d'importanza.
pub(super) fn together(bounds: &[Bound]) -> Vec<Bound> {
    let mut out: Vec<Bound> = Vec::new();
    for b in bounds {
        match out.iter_mut().find(|o| o.stat == b.stat) {
            Some(o) => {
                o.min = o.min.into_iter().chain(b.min).reduce(f64::max);
                o.max = o.max.into_iter().chain(b.max).reduce(f64::min);
            }
            None => out.push(b.clone()),
        }
    }
    out
}

/// Ciò che manca o avanza rispetto a `b`. `None` = è dentro.
pub(super) fn gap(b: &Bound, now: f64) -> Option<f64> {
    b.min.map(|min| now - min).filter(|d| *d < 0.0).or_else(|| b.max.map(|max| now - max).filter(|d| *d > 0.0))
}

/// «circa 6 volte su 10». Mai «0» né «10 su 10»: una simulazione non li può promettere.
pub fn odds(chance: f64) -> String {
    match chance * 100.0 {
        p if p < 1.0 => "meno di 1 volta su 100".into(),
        p if p < 1.5 => "circa 1 volta su 100".into(),
        p if p < 9.5 => format!("circa {p:.0} volte su 100"),
        p if p < 15.0 => "circa 1 volta su 10".into(),
        p if p < 95.0 => format!("circa {} volte su 10", ((p / 10.0).round() as u32).min(9)),
        p if p < 99.0 => format!("circa {p:.0} volte su 100"),
        _ => "almeno 99 volte su 100".into(),
    }
}

/// Nomi e numeri di un gioco, in frasi.
pub(super) struct Names<'a> {
    pub game: &'a Game,
    pub role: &'a str,
}

impl Names<'_> {
    pub fn stat(&self, id: &str) -> String {
        self.game.stat_name(id)
    }

    pub fn percent(&self, stat: &str) -> bool {
        self.game.data.profile.stats.iter().any(|s| s.id == stat && s.percent)
    }

    /// Un totale, come lo mostra il gioco.
    pub fn total(&self, stat: &str, v: f64) -> String {
        self.game.data.profile.amount(stat, v)
    }

    /// Un valore chiesto, con tutte le cifre che ha.
    fn asked(&self, stat: &str, v: f64) -> String {
        if self.percent(stat) { format!("{} %", decimal(v, 2)) } else { decimal(v, 2) }
    }

    fn range(&self, b: &Bound) -> String {
        let ends = [("almeno", b.min), ("al più", b.max)];
        ends.into_iter().filter_map(|(w, v)| Some(format!("{w} {}", self.asked(&b.stat, v?)))).collect::<Vec<_>>().join(" e ")
    }

    pub fn request(&self, b: &Bound) -> String {
        format!("{} {}", self.stat(&b.stat), self.range(b))
    }

    fn requests(&self, all: &[Bound], with: &str) -> String {
        all.iter().map(|b| self.request(b)).collect::<Vec<_>>().join(with)
    }

    pub fn rows(&self, aim: &Aim, start: Option<&Aim>, edits: Option<&Mode>, (now, computed): (&Stats, &BTreeSet<String>), then: Option<&[bool]>) -> Vec<AimRow> {
        let of = |list: &[Bound], must: bool| {
            let first = start.map_or(&[][..], |a| if must { &a.bounds } else { &a.wishes });
            let first = together(first);
            let build = |n: usize, b: Bound| {
                let touched = |cap: bool| {
                    edits.is_some_and(|m| match (must, cap) {
                        (true, false) => m.touched(&Field::Floor(b.stat.clone())),
                        (true, true) => m.aim.touched(&AimField::Cap(b.stat.clone())),
                        (false, _) => m.aim.touched(&AimField::Wish(b.stat.clone())),
                    })
                };
                let end = |value: Option<f64>, get: fn(&Bound) -> Option<f64>, cap: bool| {
                    let value = value?;
                    let by = list.iter().find(|x| x.stat == b.stat && get(x) == Some(value))?;
                    let whose = match by.origin {
                        _ if touched(cap) => Whose::Yours,
                        Origin::Guide => Whose::Guide(by.source.clone()),
                        Origin::User => Whose::Rule(by.source.clone()),
                    };
                    Some(End { value, text: self.asked(&b.stat, value), whose })
                };
                AimRow {
                    name: self.stat(&b.stat),
                    percent: self.percent(&b.stat),
                    now: now.get(&b.stat).map(|v| self.total(&b.stat, *v)),
                    read: !computed.contains(&b.stat),
                    least: end(b.min, |x| x.min, false),
                    most: end(b.max, |x| x.max, true),
                    must,
                    met: b.reached(now),
                    then: if must { None } else { then.and_then(|t| t.get(n)).copied() },
                    start: first.iter().find(|x| x.stat == b.stat).map(|x| self.range(x)),
                    stat: b.stat,
                }
            };
            // I «se possibile» hanno una riga per uno, nell'ordine delle risposte.
            let list = if must { together(list) } else { list.to_vec() };
            list.into_iter().enumerate().map(|(n, b)| build(n, b)).collect::<Vec<_>>()
        };
        [of(&aim.bounds, true), of(&aim.wishes, false)].concat()
    }

    pub fn grow(&self, aim: &Aim) -> String {
        let crit = self.game.data.catalog.ready().and_then(|c| c.bases.as_ref()?.crit.as_ref()).filter(|_| aim.metric.crit_from.is_some());
        let crit = crit.into_iter().flat_map(|c| [&c.rate, &c.dmg]);
        let bonus = aim.metric.bonus.iter().filter(|(_, share)| **share > 0.0).map(|(s, _)| s);
        [&aim.metric.scale].into_iter().chain(crit).chain(bonus).map(|s| self.stat(s)).collect::<Vec<_>>().join(", ")
    }

    pub fn battle(&self, t: &Threshold) -> String {
        let b = Bound { stat: t.stat.clone(), min: t.min, max: t.max, origin: Origin::Guide, source: t.source.clone(), firm: false };
        format!("In battaglia: {}. Coi bonus che la scheda non mostra, quindi qui non conta (fonte: {}).", self.request(&b), t.source)
    }

    fn piece(&self, id: &str) -> Option<PieceRow> {
        let guide = self.game.guides().iter().find(|g| g.role == self.role);
        Some(self.game.piece(guide, self.game.gear(id)?))
    }

    pub fn verdict(&self, j: &Judged, near: &[Compromise], each: &[Judged]) -> VerdictView {
        let answer = &j.answer;
        let (kind, mut text) = self.sentence(j);
        let offer = |(c, judged): (&Compromise, &Judged)| OfferRow {
            text: self.requests(&c.asked, ", ") + if c.sure { "" } else { " (da confermare)" },
            verdict: self.sentence(judged).1,
            asked: c.asked.clone(),
        };
        let offers: Vec<OfferRow> = near.iter().zip(each).map(offer).collect();
        if !offers.is_empty() {
            text += &format!(" Il più vicino: {}.", offers.iter().map(|o| o.text.as_str()).collect::<Vec<_>>().join("; oppure "));
        }
        let (mut swaps, mut forecast, mut notes) = (Vec::new(), None, Vec::new());
        match &answer.verdict {
            Verdict::WithOwned { moves, .. } => swaps.extend(moves.iter().filter_map(|(out, into)| {
                let from = self.game.gear(into)?.equipped_by.clone();
                Some(SwapRow { out: out.as_ref().and_then(|id| self.piece(id)), into: self.piece(into)?, from: from.map(|id| (id.clone(), self.game.role_name(&id))) })
            })),
            Verdict::ByUpgrading(f) | Verdict::ByFarming { without: f, .. } | Verdict::AlmostImpossible { forecast: f, .. } if !f.pieces.is_empty() => {
                if f.sources.is_empty() {
                    notes.push("È una stima più debole: in questo gioco le probabilità delle secondarie non sono note, le suppongo.".into());
                }
                if let Some(w) = f.whole.filter(|w| w.chance > f.chance + f.margin + w.margin) {
                    notes.push(format!("Mi fermo quando riuscire diventa troppo improbabile. Spendendo fino in fondo: {}.", odds(w.chance)));
                }
                forecast = Some(self.forecast(f));
            }
            _ => {}
        }
        if answer.unfinished {
            notes.push("Non ho finito di cercare: può esistere una strada migliore, e così non spendo.".into());
        }
        if answer.unsure {
            notes.push(if !j.reckoned() { "Non è certo: il confine cade dentro l'errore di lettura, e così non spendo." } else { "Non è certo: il totale è calcolato e mai letto nel gioco, e così non spendo." }.into());
        }
        VerdictView { kind, text, notes, may_spend: answer.may_spend(), swaps, forecast, offers }
    }

    fn sentence(&self, j: &Judged) -> (Kind, String) {
        let totals = |from: &Stats| j.asked.iter().filter_map(|b| Some(format!("{} {}", self.stat(&b.stat), self.total(&b.stat, *from.get(&b.stat)?)))).collect::<Vec<_>>().join(", ");
        let percent = |p: f64| if p < 0.01 { "meno dell'1 %".into() } else { format!("{:.0} %", p * 100.0) };
        match &j.answer.verdict {
            Verdict::Unknown { missing } => (Kind::Unknown, format!("Non lo so ancora: {missing}. Serve il suo totale letto nel gioco.")),
            Verdict::Already => (Kind::Already, format!("{}: {}.", if j.reckoned() { "Secondo i conti ce l'hai già, ma nel gioco non l'ho letto" } else { "Ce l'hai già" }, totals(&j.now))),
            Verdict::WithOwned { moves, total } => {
                let n = if moves.len() == 1 { "1 scambio".to_owned() } else { format!("{} scambi", moves.len()) };
                let change = |b: &Bound| Some(format!("{} da {} a {}", self.stat(&b.stat), self.total(&b.stat, *j.now.get(&b.stat)?), self.total(&b.stat, *total.get(&b.stat)?)));
                (Kind::Owned, format!("Si può fare coi pezzi che hai: {n}. {}.", j.asked.iter().filter_map(change).collect::<Vec<_>>().join(", ")))
            }
            Verdict::ByUpgrading(f) => {
                let many = |n: f64| decimal(n, 1);
                let (mean, bad) = (f.mean.levelings, f.unlucky.levelings);
                (Kind::Upgrading, format!("Potenziando: {} ci arrivi con questi materiali ({}). Di solito servono {} livellamenti; se va male, {}.", odds(f.chance), percent(f.chance), many(mean), many(bad)))
            }
            Verdict::ByFarming { chance, .. } => (Kind::Farming, format!("Coi pezzi che hai non basta. Cercandone di nuovi: {} ({}).", odds(*chance), percent(*chance))),
            Verdict::AlmostImpossible { why: Some(why), .. } => (Kind::Unlikely, format!("Quasi impossibile: si può solo in teoria, {why}.")),
            Verdict::AlmostImpossible { forecast, .. } => (Kind::Unlikely, format!("Quasi impossibile: {} entro questi tetti.", odds(forecast.chance))),
            Verdict::Impossible { best, conflicts, .. } => {
                let each: Vec<String> = conflicts.iter().map(|c| self.conflict(c, j, best)).collect();
                (Kind::Impossible, format!("Non si può: {}.", each.join("; ")))
            }
        }
    }

    fn conflict(&self, c: &Conflict, j: &Judged, best: &Stats) -> String {
        let asked: Vec<Bound> = c.stats.iter().filter_map(|s| j.asked.iter().find(|b| b.stat == *s)).cloned().collect();
        if c.blocks == Blocks::Together {
            return match &asked[..] {
                [one] if c.stats.len() == 1 => format!("un altro obiettivo obbligatorio chiede il contrario di {}", self.request(one)),
                _ => format!("{} insieme non stanno", self.requests(&asked, " e ")),
            };
        }
        let limit = |b: &Bound| {
            let low = b.min.is_none() || b.max.is_some_and(|max| j.now.get(&b.stat).is_some_and(|v| *v > max));
            Some(format!("{} di {} è {}", if low { "il minimo" } else { "il massimo" }, self.stat(&b.stat), self.total(&b.stat, *best.get(&b.stat)?)))
        };
        let limits = asked.iter().filter_map(limit).collect::<Vec<_>>().join(", ");
        let why = match c.blocks {
            Blocks::Sets => "ti bloccano i set scelti",
            Blocks::Mains => "ti bloccano le principali della guida",
            _ => "non bastano nemmeno i pezzi perfetti",
        };
        if limits.is_empty() { why.into() } else { format!("{limits}, {why}") }
    }

    fn forecast(&self, f: &Forecast) -> ForecastView {
        let owned = self.game.data.inventory.ready().map(|i| &i.resources);
        let ids: BTreeSet<&String> = f.mean.cost.keys().chain(f.unlucky.cost.keys()).collect();
        let of = |cost: &ludus_gear::cost::Cost, id: &String| cost.get(id).copied().unwrap_or(0);
        let cost = |id: &String| CostRow {
            id: id.clone(),
            name: self.game.resource_name(id),
            mean: of(&f.mean.cost, id),
            unlucky: of(&f.unlucky.cost, id),
            cap: Cap::of(&self.game.limits, id),
            owned: owned.and_then(|o| o.get(id)).copied(),
        };
        ForecastView {
            chance: f.chance,
            margin: f.margin,
            pieces: f.pieces.iter().filter_map(|id| self.piece(id)).collect(),
            costs: ids.into_iter().map(cost).collect(),
            levelings: (f.mean.levelings, f.unlucky.levelings),
        }
    }
}
