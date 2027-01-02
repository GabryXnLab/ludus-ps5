//! A che punto sono i tentativi di un personaggio: se coi pezzi che ha può ancora arrivare ai suoi obiettivi, se è fermo solo per i
//! mezzi, o se non gli resta niente da provare e serve un pezzo nuovo (`handoff/obiettivi/README.md`, §«Tentativi finiti»).

use std::collections::BTreeSet;

use crate::aim::Verdict;
use crate::draw::{Pool, Rng};
use crate::goal::{Bases, Stats};
use crate::limits::Bill;
use crate::model::{Gear, Inventory, RoleGuide};
use crate::need::{Need, Reason, Search};
use crate::odds::{Piece, Tables, Want};
use crate::partial::{given, moved, shift};
use crate::report::{built, judge, level_of, total_of, wants, whole, Data, Judged, Means, Wants};
use crate::total::{Bound, Shown};
use crate::upgrade::Limits;
use crate::words::{decimal, percent};

const SEED: u64 = 20_270_104;
/// Prove per la fortuna media di un pezzo nuovo: serve solo a mettere in ordine i posti.
const SAMPLES: u32 = 512;
/// Più livellamenti di quanti se ne possano fare: senza nessun limite il verdetto non risponde.
const ENDLESS: f64 = 1e9;

#[derive(Clone, Debug, PartialEq)]
pub enum Tries {
    /// Si può provare. `unread`: i materiali di cui non si sa quanti ce ne sono.
    Open { judged: Judged, unread: Vec<String> },
    /// Ci sono ancora `pieces` pezzi da provare, che in media costano `needs`: li ferma un tetto, ciò che c'è, o i due insieme.
    Stopped { pieces: usize, needs: Bill, limits: bool, stock: bool },
    /// Coi pezzi che ci sono non ci arriva. `rows`: dove un pezzo nuovo aiuta di più; vuoto = non si sa.
    Nothing { chance: f64, rows: Vec<Need> },
    /// Nemmeno coi pezzi perfetti: cercarne altri non serve, si cambia la richiesta.
    Impossible(Judged),
    /// Cosa manca per saperlo.
    Unknown(String),
}

/// Il verdetto regge da solo una decisione, o perché no.
fn certain(j: &Judged, stop: f64) -> Result<(), String> {
    if let Verdict::Unknown { missing } = &j.answer.verdict {
        return Err(missing.clone());
    }
    if let Verdict::ByUpgrading(f) | Verdict::AlmostImpossible { forecast: f, .. } = &j.answer.verdict {
        if stop > 0.0 && f.chance - f.margin < stop && stop <= f.chance + f.margin {
            return Err(format!("la probabilità di riuscire, {} ± {}, sta a cavallo della soglia sotto cui si rinuncia", percent(f.chance), decimal(f.margin * 100.0, 1)));
        }
    }
    match j.answer.unsure {
        true if j.reckoned() => Err("il suo totale è calcolato e mai letto nel gioco".into()),
        true => Err("il confine cade dentro l'errore di lettura, o le probabilità sono supposte".into()),
        false if j.answer.unfinished => Err("la ricerca fra i pezzi che ci sono non è finita".into()),
        false => Ok(()),
    }
}

/// `limits` senza superare ciò che si possiede. Un materiale non letto non frena; uno su cui l'utente non ha detto niente resta vietato.
fn stocked(limits: &Limits, inventory: &Inventory) -> Limits {
    let mut out = limits.clone();
    for (k, have) in inventory.resources.iter().filter(|(k, _)| limits.budget.contains_key(*k) || limits.unlimited.contains(*k)) {
        out.budget.entry(k.clone()).and_modify(|cap| *cap = (*cap).min(*have)).or_insert(*have);
    }
    out
}

impl Search<'_> {
    /// `None` = non c'è niente da dire: non è in build, non ha obiettivi obbligatori o li ha già tutti. `data` ha lo stesso inventario.
    pub fn tries(&self, data: &Data, role: &str, means: &Means) -> Option<Tries> {
        let owner = self.inventory.roles.iter().find(|r| r.id == role).filter(|r| built(self.catalog, self.inventory, r))?;
        let wants = match wants(data, &owner.id) {
            Ok(w) if w.aim.bounds.is_empty() => return None,
            Ok(w) => w,
            Err(why) => return Some(Tries::Unknown(why)),
        };
        self.state(data, role, means, &wants).unwrap_or_else(|why| Some(Tries::Unknown(why)))
    }

    fn state(&self, data: &Data, role: &str, means: &Means, wants: &Wants) -> Result<Option<Tries>, String> {
        let (stop, nothing) = (means.limits.min_chance, Bill::default());
        let ask = |data: &Data, limits: &Limits, today: &Bill| {
            let judged = judge(data, role, std::slice::from_ref(&wants.aim.bounds), &Means { limits, today, others: means.others })?.pop().ok_or("nessuna risposta")?;
            certain(&judged, limits.min_chance).map(|()| judged)
        };
        let costs: BTreeSet<String> = self.profile.rarities.iter().flat_map(|r| r.cost_from(0).into_keys()).collect();
        let free = Limits { max_pieces: usize::MAX, min_chance: stop, unlimited: costs, levelings: Some(ENDLESS), ..Limits::default() };
        let judged = ask(data, &free, &nothing)?;
        match &judged.answer.verdict {
            Verdict::Already => Ok(None),
            Verdict::WithOwned { .. } => Ok(Some(Tries::Open { judged, unread: Vec::new() })),
            Verdict::ByUpgrading(f) => {
                let open = |limits: &Limits, today: &Bill| ask(data, limits, today).map(|j| !matches!(j.answer.verdict, Verdict::AlmostImpossible { .. }));
                if open(&stocked(means.limits, self.inventory), means.today)? {
                    let unread = f.mean.cost.keys().filter(|k| !self.inventory.resources.contains_key(*k)).cloned().collect();
                    return Ok(Some(Tries::Open { unread, judged }));
                }
                let (limits, stock) = (!open(means.limits, means.today)?, !open(&stocked(&free, self.inventory), &nothing)?);
                // Ognuno da solo basterebbe: li ferma l'insieme.
                let both = !limits && !stock;
                Ok(Some(Tries::Stopped { pieces: f.pieces.len(), needs: f.mean.clone(), limits: limits || both, stock: stock || both }))
            }
            Verdict::AlmostImpossible { .. } | Verdict::ByFarming { .. } => {
                let stubborn = Limits { min_chance: 0.0, ..free.clone() };
                self.nothing(data, role, wants, stop, |data| ask(data, &stubborn, &nothing)).map(Some)
            }
            Verdict::Impossible { .. } => Ok(Some(Tries::Impossible(judged))),
            Verdict::Unknown { missing } => Err(missing.clone()),
        }
    }

    /// Non gli resta niente da provare, se ciò che non si è letto non può smentirlo. `ask` risponde senza mai rinunciare: chi rinuncia
    /// sotto la soglia si ferma al primo passo e dice zero, anche dove la probabilità è appena sotto.
    fn nothing(&self, data: &Data, role: &str, wants: &Wants, stop: f64, ask: impl Fn(&Data) -> Result<Judged, String>) -> Result<Tries, String> {
        let wanted = |g: &Gear| wants.sets.is_empty() || wants.sets.iter().flatten().any(|s| s.0 == g.set);
        let top = |g: &Gear| self.profile.rarity(g.rarity).is_some_and(|r| g.level >= r.max_level());
        let silent = |g: &Gear| g.discarded.is_none() && g.equipped_by.is_none() && !top(g) && wanted(g);
        // Anche se i pezzi di cui non si sa lo scarto fossero tutti da potenziare?
        let mut all = self.inventory.clone();
        let unread = all.gear.iter_mut().filter(|g| silent(g)).map(|g| g.discarded = Some(false)).count();
        let chance = match ask(&Data { inventory: &all, ..*data })?.answer.verdict {
            Verdict::AlmostImpossible { forecast: f, .. } | Verdict::ByUpgrading(f) if f.chance + f.margin < stop || f.chance <= 0.0 => f.chance,
            _ if unread > 0 => return Err(format!("di {unread} pezzi da potenziare non si è letto se sono a scarto, e potrebbero bastare")),
            Verdict::AlmostImpossible { forecast: f, .. } | Verdict::ByUpgrading(f) => return Err(format!("senza mai rinunciare riesce {} ± {}, e la soglia sotto cui si rinuncia è {}", percent(f.chance), decimal(f.margin * 100.0, 1), percent(stop))),
            _ => return Err("la risposta cambia con la soglia sotto cui si rinuncia".into()),
        };
        let rows = self.freshest(data, role, wants)?;
        let all = self.unread.ok_or("l'inventario non è stato letto fino in fondo")?;
        if all.iter().any(|u| rows.iter().any(|row| self.could_be(u, row)) || (rows.is_empty() && (u.sets.is_empty() || wants.sets.iter().flatten().any(|s| u.sets.contains(&s.0))))) {
            return Err("un pezzo non letto per intero potrebbe bastare".into());
        }
        Ok(Tries::Nothing { chance, rows })
    }

    /// I posti in cui un pezzo nuovo alza di più la probabilità di arrivarci; dove resta zero, in cui avvicina di più con fortuna media.
    fn freshest(&self, data: &Data, role: &str, wants: &Wants) -> Result<Vec<Need>, String> {
        let (profile, inventory) = (self.profile, self.inventory);
        let bases = self.catalog.bases.as_ref().ok_or("il catalogo non ha le basi del gioco")?;
        let guide = self.catalog.guides.iter().find(|g| g.role == role).ok_or("il catalogo non ha la sua guida")?;
        let owner = inventory.roles.iter().find(|r| r.id == role).ok_or("non è fra i personaggi letti")?;
        let worn: Vec<&Gear> = inventory.gear.iter().filter(|g| g.equipped_by.as_deref() == Some(role)).collect();
        let crate::report::Today { shown, .. } = total_of(data, bases, owner, level_of(self.catalog, inventory, owner), &worn)?;
        let choice = wants.sets.iter().find(|s| whole(s, &worn)).or(wants.sets.first()).map_or(&[][..], Vec::as_slice);
        let desk = Fresh { search: self, bases, shown: &shown, worn: &worn, bounds: &wants.aim.bounds, old: given(profile, bases, &worn)? };
        let today = desk.left(None, &desk.total(None)?);

        // Ogni posto di oggi, e quelli vuoti dove la guida dice quanti sono.
        let mut seats: Vec<(&str, Option<usize>)> = worn.iter().enumerate().map(|(n, g)| (g.slot.as_str(), Some(n))).collect();
        let layout = self.layout(role).unwrap_or_default();
        for (slot, count) in &layout {
            let empty = count.saturating_sub(worn.iter().filter(|g| g.slot == *slot).count());
            seats.extend((0..empty).map(|_| (slot.as_str(), None)));
        }
        let mut tables = Tables::new(profile);
        let mut found: Vec<(Score, Need)> = Vec::new();
        for (slot, at) in seats {
            let sets = self.sets_for(choice, slot, at.map(|n| worn[n]));
            let Some(set) = sets.first() else { continue };
            let mains = guide.mains.get(slot).filter(|m| !m.is_empty()).or_else(|| profile.slots.iter().find(|s| s.id == slot).map(|s| &s.mains));
            let mut scored: Vec<(Score, &String)> = Vec::new();
            for main in mains.into_iter().flatten() {
                let new = Gear {
                    id: "\u{0}nuovo".into(), name: "\u{0}nuovo".into(), set: set.clone(), slot: slot.into(), rarity: self.rarity(), level: profile.rarity(self.rarity()).map_or(0, |r| r.max_level()),
                    main: main.clone(), subs: Vec::new(), locked: None, discarded: None, equipped_by: None, pile: None,
                };
                // Una principale senza valori nel catalogo non si confronta.
                let Ok(then) = desk.total(Some((at, &new))) else { continue };
                scored.push(((desk.chance(&mut tables, (at, &new), &then), today - desk.left(Some((at, &new)), &then)), main));
            }
            scored.sort_by(|a, b| higher(b.0, a.0));
            let Some(&(best, _)) = scored.first() else { continue };
            let useful = |s: &Score| if best.0 > 0.0 { s.0 > 0.0 } else { s.1 > NEAR };
            scored.retain(|(s, _)| useful(s));
            if scored.is_empty() {
                continue;
            }
            let names = self.names_for(guide, slot, &sets, at.map(|n| worn[n]), &worn);
            let because = format!("coi pezzi che ci sono non ci arriva; oggi manca {}{}", desk.missing(), if best.0 > 0.0 { format!(", con uno nuovo qui riesce {}", percent(best.0)) } else { String::new() });
            let row = self.row(guide, slot, 1, names, &sets, because);
            let chances = scored.iter().filter(|(s, _)| s.0 > 0.0).map(|(s, m)| ((*m).clone(), s.0)).collect();
            found.push((best, Need { chances, mains: scored.into_iter().map(|(_, m)| m.clone()).collect(), reason: Reason::Exhausted, ..row }));
        }
        found.sort_by(|a, b| higher(b.0, a.0));
        let Some(best) = found.first().map(|f| f.0) else { return Ok(Vec::new()) };
        let mut rows: Vec<Need> = Vec::new();
        for (score, row) in found {
            if higher(best, score).is_eq() && !rows.iter().any(|r| r.slot == row.slot) {
                rows.push(row);
            }
        }
        Ok(rows)
    }

    /// I set fra cui può essere il pezzo nuovo: quello che occupa già il posto, se è fra i voluti; altrimenti quelli che lì hanno pezzi.
    fn sets_for(&self, choice: &[(String, usize)], slot: &str, now: Option<&Gear>) -> Vec<String> {
        match now.filter(|g| choice.is_empty() || choice.iter().any(|s| s.0 == g.set)) {
            Some(g) => vec![g.set.clone()],
            None => {
                let fits = |set: &str| { let homes = self.homes(set); homes.is_empty() || homes.contains(slot) };
                choice.iter().map(|s| &s.0).filter(|s| fits(s)).cloned().collect()
            }
        }
    }

    /// Il posto del pezzo principale vuole le sue specie; gli altri una che non ci sia già.
    fn names_for(&self, guide: &RoleGuide, slot: &str, sets: &[String], now: Option<&Gear>, worn: &[&Gear]) -> Vec<String> {
        let plain = |n: &str| self.profile.plain(n).to_owned();
        let leads = |g: &Gear| guide.leads.iter().any(|n| plain(n) == plain(&g.name));
        let others = || worn.iter().filter(|g| now.is_none_or(|n| n.id != g.id));
        if guide.lead(self.profile) == Some(slot) && !guide.leads.is_empty() && !others().any(|g| g.slot == slot && leads(g)) {
            return guide.leads.clone();
        }
        let held: Vec<String> = others().map(|g| plain(&g.name)).collect();
        self.species(slot, sets, &held.iter().map(String::as_str).collect())
    }
}

/// La probabilità di arrivarci, poi di quanto si avvicina.
type Score = (f64, f64);
const NEAR: f64 = 1e-9;

fn higher(a: Score, b: Score) -> std::cmp::Ordering {
    let near = |a: f64, b: f64| if (a - b).abs() < NEAR { std::cmp::Ordering::Equal } else { a.total_cmp(&b) };
    near(a.0, b.0).then(near(a.1, b.1))
}

/// Un personaggio con un posto da rifare.
struct Fresh<'a> {
    search: &'a Search<'a>,
    bases: &'a Bases,
    shown: &'a Shown,
    worn: &'a [&'a Gear],
    bounds: &'a [Bound],
    /// Ciò che danno i pezzi di oggi.
    old: Stats,
}

/// Il posto che si rifà (`None` = era vuoto) e il pezzo nuovo, finito e senza secondarie.
type Change<'g> = (Option<usize>, &'g Gear);

impl Fresh<'_> {
    /// Gli altri pezzi, quello che si cambia escluso.
    fn others(&self, at: Option<usize>) -> impl Iterator<Item = &Gear> {
        self.worn.iter().enumerate().filter(move |(n, _)| Some(*n) != at).map(|(_, g)| *g)
    }

    /// Il totale coi pezzi portati al massimo, prima dei tiri che mancano.
    fn total(&self, change: Option<Change>) -> Result<Stats, String> {
        let profile = self.search.profile;
        let risen = |g: &Gear| Gear { level: profile.rarity(g.rarity).map_or(g.level, |r| r.max_level().max(g.level)), ..g.clone() };
        let all: Vec<Gear> = self.others(change.and_then(|c| c.0)).map(risen).chain(change.map(|c| c.1.clone())).collect();
        moved(self.search.profile, self.bases, self.shown, &self.old, &given(profile, self.bases, &all.iter().collect::<Vec<_>>())?)
    }

    /// Quanto manca a `held` ([`Self::total`]) quando i tiri che mancano escono con fortuna media.
    fn left(&self, change: Option<Change>, held: &Stats) -> f64 {
        let mut sum = Stats::new();
        let mut add = |g: &Gear, known: Vec<usize>, steps: usize| {
            let Some(rarity) = self.search.profile.rarity(g.rarity).filter(|_| steps > 0) else { return };
            let (pool, mut rng) = (Pool::new(self.search.profile, rarity, &g.main), Rng(SEED));
            for _ in 0..SAMPLES {
                let mut subs = known.clone();
                for (i, v) in (0..steps).filter_map(|_| pool.step(&mut rng, &mut subs)).collect::<Vec<_>>() {
                    *sum.entry(self.search.profile.subs[i].stat.clone()).or_default() += v / f64::from(SAMPLES);
                }
            }
        };
        for g in self.others(change.and_then(|c| c.0)) {
            let known = g.subs.iter().filter_map(|s| self.search.profile.subs.iter().position(|d| d.stat == s.stat)).collect();
            add(g, known, self.events(g));
        }
        if let Some((rarity, new)) = change.and_then(|c| Some((self.search.profile.rarity(c.1.rarity)?, c.1))) {
            add(new, Vec::new(), rarity.initial_subs + rarity.steps.len());
        }
        let then = held.iter().map(|(stat, v)| (stat.clone(), v + shift(self.search.profile, self.bases, self.shown, &sum, stat).unwrap_or(0.0))).collect();
        self.short(&then)
    }

    fn events(&self, g: &Gear) -> usize {
        let profile = self.search.profile;
        profile.rarity(g.rarity).map_or(0, |r| r.events(profile.growth, g))
    }

    /// La probabilità di tutti gli obiettivi insieme col pezzo nuovo e gli altri di oggi portati al massimo. Zero anche dove non si sa dire.
    fn chance(&self, tables: &mut Tables, (at, new): Change, held: &Stats) -> f64 {
        let subs = &self.search.profile.subs;
        let parts = |stat: &str| subs.iter().filter_map(|d| {
            let by = shift(self.search.profile, self.bases, self.shown, &Stats::from([(d.stat.clone(), 1.0)]), stat).ok()?;
            (by != 0.0).then(|| (d.stat.clone(), by))
        }).collect::<Vec<_>>();
        let mut wants = Vec::new();
        for b in self.bounds {
            let want = Want { parts: parts(&b.stat), held: held.get(&b.stat).copied().unwrap_or(0.0), min: b.min, max: b.max };
            if !want.parts.is_empty() {
                wants.push(want);
            } else if b.reached(held) != Some(true) {
                return 0.0;
            }
        }
        let pieces: Vec<Piece> = self.others(at).filter(|g| self.events(g) > 0).map(Piece::of).chain([Piece::new(new.rarity, &new.main)]).collect();
        tables.chance(&pieces, &wants).map_or(0.0, |c| (c.low + c.high) / 2.0)
    }

    /// Gli obiettivi che oggi non ci sono, e di quanto.
    fn missing(&self) -> String {
        let gap = |b: &&Bound| {
            let v = *self.shown.total.get(&b.stat)?;
            let off = b.min.map_or(0.0, |m| m - v).max(b.max.map_or(0.0, |m| v - m));
            Some(self.search.profile.gap(&b.stat, off))
        };
        self.bounds.iter().filter(|b| b.reached(&self.shown.total) != Some(true)).filter_map(|b| gap(&b)).collect::<Vec<_>>().join(" e ")
    }

    /// Quanto manca in tutto, ogni obiettivo in parti del suo limite.
    fn short(&self, total: &Stats) -> f64 {
        let part = |over: f64, limit: f64| over.max(0.0) / limit.abs().max(1.0);
        let one = |b: &Bound| total.get(&b.stat).map_or(0.0, |v| b.min.map_or(0.0, |m| part(m - v, m)) + b.max.map_or(0.0, |m| part(v - m, m)));
        self.bounds.iter().map(one).sum()
    }
}
