//! Gli scambi che migliorano il **totale** di un personaggio, con soli pezzi liberi e già finiti: non si spende niente.
//! Gli obiettivi e i totali letti sono dati ([`Aims`], [`Seen`]); la ricerca dei pezzi insieme è [`crate::total::together`].

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::goal::{Bases, Crit, Stats};
use crate::improve::{Move, Order, Wear};
use crate::model::{Gear, Inventory, RoleGuide};
use crate::profile::GameProfile;
use crate::raise::same;
use crate::total::{together, Bound, Outfit, Rules, Shown, Tie};
use crate::upgrade::Limits;
use crate::cost::Cost;

/// Un totale letto, e i pezzi che il personaggio aveva addosso in quel momento: con altri addosso non vale più.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seen {
    /// Quando è stato letto, in secondi dal 1970.
    pub read: u64,
    pub shown: Shown,
    /// Le statistiche di `shown.total` calcolate e non lette a schermo: dopo uno scambio non si confrontano.
    #[serde(default)]
    pub computed: BTreeSet<String>,
    pub worn: Vec<Gear>,
}

/// Con cosa si confrontano due totali che rispettano gli obiettivi: scala × critico × bonus.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metric {
    pub scale: String,
    /// Quanto del danno critico mostrato è il colpo normale. Assente = il critico non conta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crit_from: Option<f64>,
    /// Statistica → quanta parte del danno ne gode (0-1).
    #[serde(default)]
    pub bonus: Stats,
    /// Il bonus che i set di [`Aim::sets`] danno solo in battaglia, in percento.
    #[serde(default)]
    pub battle: f64,
}

impl Metric {
    /// `None` = manca una statistica o il critico del gioco.
    pub(crate) fn worth(&self, crit: Option<&Crit>, total: &Stats, whole: bool) -> Option<f64> {
        let get = |s: &String| total.get(s).copied();
        let bonus = self.bonus.iter().map(|(s, w)| Some(w * get(s)?)).sum::<Option<f64>>()? + if whole { self.battle } else { 0.0 };
        let crit = match (self.crit_from, crit) {
            (None, _) => 1.0,
            (Some(from), Some(c)) => 1.0 + get(&c.rate)?.min(100.0) * (get(&c.dmg)? - from) / 1e4,
            _ => return None,
        };
        Some(get(&self.scale)? * crit * (1.0 + bonus / 100.0))
    }
}

/// Cosa si vuole da un personaggio.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Aim {
    /// Obbligatori, il più importante per primo.
    pub bounds: Vec<Bound>,
    /// «Se possibile», il più importante per primo: non fermano mai niente.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wishes: Vec<Bound>,
    /// (set, pezzi di nome diverso), fra quelli della guida. Vuoto = i set interi della guida, uno per volta nel suo ordine.
    /// Il pezzo principale e le statistiche principali non stanno qui: sono nella guida, dove l'utente le cambia.
    pub sets: Vec<(String, usize)>,
    pub metric: Metric,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tie: Option<Tie>,
}

/// Gli obiettivi di partenza. Le modifiche dell'utente non stanno qui ma in [`crate::Choices`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Aims {
    /// Quanto deve rendere ogni scambio, in percento: per meno non si cambia niente.
    pub min_gain: f64,
    pub roles: BTreeMap<String, Aim>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Swap {
    pub now: Stats,
    pub then: Stats,
    /// Guadagno in percento secondo [`Metric`].
    pub gain: f64,
    /// Vuoto = non conviene cambiare niente.
    pub moves: Vec<Move>,
    /// Numero di scambi → guadagno della combinazione migliore.
    pub by_count: BTreeMap<usize, f64>,
    /// Ciò che la guida chiede e non si ha: quel posto resta com'è.
    pub missing: Option<String>,
}

pub struct Table<'a> {
    pub profile: &'a GameProfile,
    pub bases: &'a Bases,
    pub guides: &'a [RoleGuide],
    pub inventory: &'a Inventory,
    pub aims: &'a Aims,
    pub seen: &'a BTreeMap<String, Seen>,
    /// Per chi è qui non si cerca: entrano proprio questi pezzi, o niente. Gli obiettivi valgono lo stesso, e agli altri non si propongono.
    pub exact: &'a BTreeMap<String, BTreeSet<String>>,
}

impl Table<'_> {
    /// Gli scambi di ognuno, in ordine di priorità: un pezzo proposto a uno non si propone ai seguenti. Ogni voce resta valida
    /// anche se le altre non si approvano, quindi i pezzi che uno lascerebbe non tornano liberi.
    pub fn all(&self, roles: &[String]) -> Vec<(String, Result<Swap, String>)> {
        let mut used = BTreeSet::new();
        let mut out = Vec::new();
        for role in roles {
            let swap = self.one(role, &used);
            used.extend(swap.iter().flat_map(|s| &s.moves).map(|m| m.gear.clone()));
            out.push((role.clone(), swap));
        }
        out
    }

    fn one(&self, role: &str, used: &BTreeSet<String>) -> Result<Swap, String> {
        let aim = self.aims.roles.get(role).ok_or("non ha obiettivi")?;
        let guide = self.guides.iter().find(|g| g.role == role).ok_or("manca la sua guida")?;
        if let Some((set, _)) = aim.sets.iter().find(|s| !guide.sets.contains(&s.0)) {
            return Err(format!("«{set}» non è fra i set della sua guida ({})", guide.sets.join(", ")));
        }
        if !aim.sets.is_empty() {
            return self.within(role, aim, guide, &aim.sets, used);
        }
        let pieces = self.profile.pieces;
        let mut why = "la guida non dice un set intero".to_owned();
        for set in guide.sets.iter().filter(|s| guide.pieces.get(*s).is_none_or(|n| *n >= pieces)) {
            match self.within(role, aim, guide, &[(set.clone(), pieces)], used) {
                Ok(swap) => return Ok(swap),
                Err(e) => why = e,
            }
        }
        Err(why)
    }

    /// Ciò che indossa, se è ancora ciò che aveva quando si è letto il totale.
    pub(crate) fn worn(&self, role: &str, seen: &Seen) -> Result<Vec<&Gear>, String> {
        let worn: Vec<&Gear> = self.inventory.gear.iter().filter(|g| g.equipped_by.as_deref() == Some(role)).collect();
        if worn.len() != seen.worn.len() || !worn.iter().all(|g| seen.worn.iter().any(|s| same(s, g))) {
            return Err("ha cambiato pezzi da quando si è letto il totale: va riletto".into());
        }
        Ok(worn)
    }

    /// Lo stesso con questi set, tutti: mai pezzi provvisori di altri.
    fn within(&self, role: &str, aim: &Aim, guide: &RoleGuide, sets: &[(String, usize)], used: &BTreeSet<String>) -> Result<Swap, String> {
        let seen = self.seen.get(role).ok_or("il suo totale non è mai stato letto")?;
        let (profile, bases, crit) = (self.profile, self.bases, self.bases.crit.as_ref());
        let worn = self.worn(role, seen)?;
        let names = |gear: &[&Gear], set: &str| gear.iter().filter(|g| g.set == set).map(|g| &g.name).collect::<BTreeSet<_>>().len();
        let whole = sets.iter().all(|(set, n)| names(&worn, set) >= *n);
        let now = aim.metric.worth(crit, &seen.shown.total, whole).ok_or("nel totale letto manca una statistica che conta")?;
        let worth = |t: &Stats| aim.metric.worth(crit, t, true).unwrap_or(f64::NEG_INFINITY);

        let main = |g: &Gear| guide.mains.get(&g.slot).is_none_or(|m| m.is_empty() || m.contains(&g.main)) || guide.floors.contains_key(&g.main);
        let ready = |g: &&Gear| {
            let full = profile.rarity(g.rarity).is_some_and(|r| g.level == r.max_level() && g.subs.len() == r.max_subs);
            full && g.rarity == bases.rarity && g.equipped_by.is_none() && g.discarded != Some(true) && !used.contains(&g.id) && !self.reserved(role, &g.id) && main(g)
        };
        let mut free: Vec<&Gear> = self.inventory.gear.iter().filter(ready).collect();
        if sets.iter().map(|s| s.1).sum::<usize>() >= profile.pieces {
            free.retain(|g| sets.iter().any(|s| s.0 == g.set));
        }
        let all: Vec<&Gear> = worn.iter().chain(&free).copied().collect();
        if let Some((set, n)) = sets.iter().find(|(set, n)| names(&all, set) < *n) {
            return Err(format!("di «{set}» ha {} pezzi finiti di nome diverso e ne servono {n}: prima vanno livellati", names(&all, set)));
        }
        // Il pezzo principale è quello della guida, nel suo ordine: il secondo solo se del primo non c'è niente di pronto.
        let (slot, kind) = (guide.lead(profile).filter(|_| !guide.leads.is_empty()), |g: &Gear| profile.plain(&g.name).to_owned());
        let wanted = slot.and_then(|slot| guide.leads.iter().map(|n| profile.plain(n)).find(|n| all.iter().any(|g| g.slot == slot && kind(g) == *n && sets_hold(sets, g, profile.pieces))));
        let named = |g: &Gear| Some(g.slot.as_str()) == slot && wanted.is_some_and(|n| kind(g) == n);
        let mut missing = None;
        if let (Some(slot), None) = (slot, wanted) {
            let text = format!("manca «{}» di {}", guide.leads.join("» o «"), sets.iter().map(|s| s.0.as_str()).collect::<Vec<_>>().join(" + "));
            if worn.len() < profile.pieces {
                return Err(text);
            }
            free.retain(|g| g.slot != slot);
            missing = Some(text);
        }
        let exact = self.exact.get(role);
        if let Some(only) = exact {
            free.retain(|g| only.contains(&g.id));
            // Quelli che ha già addosso sono a posto.
            if free.len() != only.iter().filter(|id| !worn.iter().any(|g| g.id == **id)).count() {
                return Err("uno dei pezzi chiesti non c'è più, non è finito o non è quello che vuole la guida".into());
            }
        }
        let lead: Option<&dyn Fn(&Gear) -> bool> = if wanted.is_some() { Some(&named) } else { None };
        let rules = Rules { sets, bounds: &aim.bounds, lead, same_slots: worn.len() == profile.pieces, tie: aim.tie.as_ref() };
        let mut found = together(profile, bases, &seen.shown, &worn, &free, &rules, &worth)?;
        if let Some(only) = exact {
            found.retain(|o| only.iter().all(|id| o.gear.contains(id)));
        }
        let pick = self.pick(&found, aim.tie.as_ref()).ok_or("nessuna combinazione rispetta gli obiettivi")?;
        let gain = |o: &Outfit| (o.worth / now - 1.0) * 100.0;
        Ok(Swap {
            now: seen.shown.total.clone(),
            then: pick.total.clone(),
            gain: gain(pick),
            moves: self.moves(role, &worn, pick)?,
            by_count: found.iter().map(|o| (o.swaps, gain(o))).collect(),
            missing,
        })
    }

    /// Il pezzo è imposto a un altro.
    pub(crate) fn reserved(&self, role: &str, gear: &str) -> bool {
        self.exact.iter().any(|(other, only)| other != role && only.contains(gear))
    }

    /// Uno scambio in più solo se ognuno rende almeno il minimo.
    fn pick<'o>(&self, found: &'o [Outfit], tie: Option<&Tie>) -> Option<&'o Outfit> {
        found.iter().reduce(|pick, o| {
            let more = (o.swaps - pick.swaps) as f64;
            let pays = o.worth >= pick.worth * (1.0 + self.aims.min_gain / 100.0 * more);
            if pays && !tie.is_some_and(|t| t.refuses(o, pick)) { o } else { pick }
        })
    }

    fn moves(&self, role: &str, worn: &[&Gear], pick: &Outfit) -> Result<Vec<Move>, String> {
        let mut out: Vec<&Gear> = worn.iter().filter(|g| !pick.gear.contains(&g.id)).copied().collect();
        let mut new: Vec<&Gear> = self.inventory.gear.iter().filter(|g| pick.gear.contains(&g.id) && g.equipped_by.is_none()).collect();
        let weight = |g: &&Gear| self.profile.slots.iter().find(|s| s.id == g.slot).map_or(0, |s| s.weight);
        new.sort_by_key(|g| std::cmp::Reverse(weight(g)));
        let moves = new.into_iter().map(|g| {
            let at = out.iter().position(|o| o.slot == g.slot);
            if at.is_none() && !out.is_empty() {
                return Err("i pezzi nuovi vanno in posti diversi da quelli che lascia".to_owned());
            }
            let replaces = at.map(|at| out.remove(at).id.clone());
            Ok(Move { role: role.into(), gear: g.id.clone(), slot: g.slot.clone(), replaces, from: None })
        });
        moves.collect()
    }

    /// L'ordine che fa proprio questi scambi, senza poter spendere. `None` = non c'è niente da fare.
    pub fn order(&self, role: &str, swap: &Swap) -> Option<Order> {
        let guide = self.guides.iter().find(|g| g.role == role)?;
        // Un numero con tutte le sue cifre, riletto da un file, può cambiare nell'ultima: l'ordine non sarebbe più lo stesso.
        let then = swap.then.iter().map(|(s, v)| (s.clone(), (v * 1e3).round() / 1e3)).collect();
        (!swap.moves.is_empty()).then(|| Order {
            game: self.profile.id.clone(),
            role: role.into(),
            mode: guide.mode.clone(),
            posts: Vec::new(),
            limits: Limits { budget: Cost::new(), max_pieces: 0, min_chance: 1.0, ..Default::default() },
            takes: Vec::new(),
            only: Some(BTreeSet::new()),
            dry: false,
            wear: Some(Wear { moves: swap.moves.clone(), then }),
            lift: None,
        })
    }
}

/// Coi set che prendono tutti i posti, un pezzo di un altro set non può essere il principale.
fn sets_hold(sets: &[(String, usize)], g: &Gear, pieces: usize) -> bool {
    sets.iter().map(|s| s.1).sum::<usize>() < pieces || sets.iter().any(|s| s.0 == g.set)
}

/// Dove il totale letto non è quello calcolato, nelle statistiche che la schermata mostra (`shows`). Vuoto = coincidono.
/// Il gioco mostra una cifra decimale delle percentuali e nessuna dei valori piatti, su cui pesano gli arrotondamenti delle secondarie.
pub fn differences(profile: &GameProfile, want: &Stats, got: &Stats, shows: &[String]) -> Vec<String> {
    let wrong = |stat: &String| {
        let percent = profile.stats.iter().any(|s| s.id == *stat && s.percent);
        let Some(want) = want.get(stat) else { return Some(format!("{}: non calcolato", profile.stat(stat))) };
        let Some(got) = got.get(stat) else { return Some(format!("{}: atteso {}, non letto", profile.stat(stat), profile.amount(stat, *want))) };
        let near = if percent { 0.15 } else { 1.0 + want.abs() * 0.001 };
        ((want - got).abs() > near).then(|| format!("{}: atteso {}, letto {}", profile.stat(stat), profile.amount(stat, *want), profile.amount(stat, *got)))
    };
    shows.iter().filter_map(wrong).collect()
}
