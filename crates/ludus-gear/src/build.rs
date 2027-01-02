//! L'equipaggiamento migliore per ogni personaggio coi pezzi che ci sono già: solo una proposta. Un pezzo non va a due
//! personaggi, e uno in uso non si toglie a nessuno.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::model::{Gear, Inventory, Role, RoleGuide, Weapon};
use crate::goal::Held;
use crate::floors::{Check, Needs};
use crate::pins::Pins;
use crate::profile::{GameProfile, Growth, Rarity, SubDef};
use crate::score;

/// Come si compone un equipaggiamento completo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Builds {
    /// Gli slot indossati insieme, ripetuti se il gioco ne ammette più d'uno. Più d'uno se si può scegliere.
    pub frames: Vec<Vec<String>>,
    /// Slot che formano set fra loro. Ognuno sta in un gruppo solo.
    pub groups: Vec<Group>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub slots: Vec<String>,
    pub plans: Vec<Plan>,
}

/// Quanti pezzi per ogni set attivo («4», «2+2»).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub pieces: Vec<usize>,
    /// Quanto conta un pezzo di questi set rispetto al piano migliore, fra quello di un set sbagliato e 1.
    pub worth: f64,
}

impl Builds {
    pub(crate) fn validate(&self, profile: &GameProfile) -> Vec<String> {
        let (mut errors, least) = (Vec::new(), profile.tuning.wrong_set);
        for frame in &self.frames {
            if frame.len() != profile.pieces {
                errors.push(format!("builds: {} slot invece di {}", frame.len(), profile.pieces));
            }
            for slot in frame {
                if self.groups.iter().filter(|g| g.slots.contains(slot)).count() != 1 {
                    errors.push(format!("builds: «{slot}» deve stare in un gruppo solo"));
                }
            }
            let weight: u32 = frame.iter().filter_map(|s| profile.slots.iter().find(|d| d.id == *s)).map(|d| d.weight).sum();
            if profile.weight_cap.is_some_and(|cap| weight > cap) {
                errors.push(format!("builds: {} supera il peso massimo", frame.join("+")));
            }
        }
        let slots = self.frames.iter().flatten().chain(self.groups.iter().flat_map(|g| &g.slots));
        errors.extend(slots.filter(|s| profile.slots.iter().all(|d| d.id != **s)).map(|s| format!("builds: slot ignoto «{s}»")));
        for plan in self.groups.iter().flat_map(|g| &g.plans) {
            if plan.pieces.is_empty() || plan.pieces.contains(&0) || !(least..=1.0).contains(&plan.worth) {
                errors.push(format!("builds: piano {:?} con valore {} fuori da {least}-1", plan.pieces, plan.worth));
            }
        }
        errors
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pick {
    pub slot: String,
    /// Id del pezzo; `None` = nessun pezzo adatto.
    pub gear: Option<String>,
    pub score: f64,
    /// Lo indossa già.
    pub kept: bool,
    /// È il posto principale: vero se il pezzo è uno di quelli voluti, falso se è scoperto o ha un ripiego. `None` = un altro
    /// posto, o la guida non dice quale serve.
    pub lead: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Proposal {
    pub role: String,
    /// La modalità del personaggio ([`RoleGuide::mode`]).
    pub mode: String,
    /// Media dei posti oggi e con la proposta, 0-100, coi pezzi al livello massimo.
    pub now: f64,
    pub then: f64,
    pub picks: Vec<Pick>,
    /// Pezzi che indossa e che non si sono letti: `now` li conta zero.
    pub unread: usize,
    /// La migliore delle armi volute che può avere. `None` = la guida tace, o non ne ha nessuna libera.
    pub arm: Option<Arm>,
    /// Le soglie della guida, con ciò che la proposta raggiunge.
    pub floors: Vec<Check>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Arm {
    /// Id nel catalogo.
    pub weapon: String,
    /// Id della copia posseduta; `None` = quella che impugna, non letta nell'elenco delle armi.
    pub copy: Option<String>,
    /// La impugna già.
    pub kept: bool,
}

/// Quanto varrà in media il pezzo portato al massimo, 0-100, senza guardare il set. `None` se la guida tace sul suo slot.
/// Esatto quando manca una secondaria sola o escono tutte con lo stesso peso.
pub fn grown(profile: &GameProfile, guide: &RoleGuide, gear: &Gear) -> Option<f64> {
    guide.mains.get(&gear.slot)?;
    let rarity = profile.rarity(gear.rarity)?;
    let ideal = score::ideal(profile, guide, rarity, &gear.main);
    if ideal <= 0.0 {
        return None;
    }
    let points = expected(profile, rarity, gear, |d| guide.weight(&d.stat) / d.max());
    Some(100.0 * score::main_fit(profile, guide, gear) * points / ideal)
}

/// Quanto daranno in media le secondarie del pezzo portato al massimo, contando ogni unità di una statistica `worth`.
pub(crate) fn expected(profile: &GameProfile, rarity: &Rarity, gear: &Gear, worth: impl Fn(&SubDef) -> f64) -> f64 {
    let events = rarity.events(profile.growth, gear);
    let missing = rarity.max_subs.saturating_sub(gear.subs.len()).min(events);
    // Un tiro medio di ogni secondaria, già in punti.
    let roll = |d: &SubDef| {
        let weight: f64 = d.tiers.iter().map(|t| t.1).sum();
        worth(d) * d.tiers.iter().map(|t| t.0 * t.1).sum::<f64>() / weight
    };
    let (mut open, mut total, mut present) = (0.0, 0.0, 0.0);
    for d in &profile.subs {
        if gear.subs.iter().any(|s| s.stat == d.stat) {
            present += roll(d);
        } else if !(profile.main_excludes_sub && d.stat == gear.main) {
            open += d.weight;
            total += d.weight * roll(d);
        }
    }
    let revealed = if open > 0.0 { missing as f64 * total / open } else { 0.0 };
    let count = gear.subs.len() + missing;
    let boosts = if profile.growth == Growth::RevealThenBoost && count > 0 { (events - missing) as f64 * (present + revealed) / count as f64 } else { 0.0 };
    let own = gear.subs.iter().filter_map(|s| profile.sub(&s.stat).map(|d| worth(d) * s.value)).fold(0.0, |sum, x| sum + x);
    own + revealed + boosts
}

/// I pezzi di uno slot che un personaggio può mettersi, il migliore per primo.
type Ranked<'a> = BTreeMap<&'a str, Vec<(f64, &'a Gear)>>;

/// L'arma col suo grado, e l'aiuto di ogni pezzo con quella.
type Known<'a> = (Option<(String, u32)>, BTreeMap<&'a str, f64>);
/// Un posto, e il pezzo scelto coi suoi punti.
type Choice<'a> = (&'a str, Option<(f64, &'a Gear)>);

struct Solver<'a> {
    builds: &'a Builds,
    guide: &'a RoleGuide,
    role: &'a Role,
    ranked: Ranked<'a>,
    worn: Vec<&'a Gear>,
    needs: Needs<'a>,
    /// Pezzo → punti in più per ciò che dà verso le soglie. Vuoto = si guarda solo il punteggio.
    help: BTreeMap<&'a str, f64>,
    /// I pezzi imposti: se un posto può averne uno, è suo.
    pinned: BTreeSet<&'a str>,
    /// L'aiuto di ogni pezzo con un'arma: costa molto più di tutto il resto, e chi viene ricalcolato lo ritrova.
    known: Option<Known<'a>>,
    weapons: &'a [Weapon],
}

/// Id → chi se l'è preso. Pezzi e armi hanno id loro, che possono coincidere.
#[derive(Default)]
struct Taken<'a> {
    gear: BTreeMap<&'a str, &'a str>,
    arms: BTreeMap<&'a str, &'a str>,
}

type Scored<'a> = (f64, &'a Gear);

/// I pezzi liberi di uno slot, il migliore per primo: tutti, poi quelli di ogni set della guida.
struct Shelf<'a> {
    all: Vec<Vec<Scored<'a>>>,
    /// Come `all`, solo quelli giusti per il posto principale.
    leads: Vec<Vec<Scored<'a>>>,
}

/// I set (indici in [`RoleGuide::sets`]) che un piano tiene attivi insieme.
struct Active {
    sets: Vec<usize>,
    worth: f64,
    /// Il massimo che danno i posti da questo in poi.
    rest: Vec<f64>,
}

struct Search<'s, 'a> {
    group: &'s Group,
    slots: &'s [&'a str],
    shelves: &'s BTreeMap<&'a str, Shelf<'a>>,
    bound: Vec<Active>,
}

/// Le scelte di `take` numeri sotto `n`; tutti, se sono meno.
fn subsets(n: usize, take: usize) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new()];
    for _ in 0..take.min(n) {
        out = out.iter().flat_map(|s: &Vec<usize>| (s.last().map_or(0, |l| l + 1)..n).map(move |x| [s.as_slice(), &[x]].concat())).collect();
    }
    out
}

type Found<'a> = (f64, Vec<(&'a str, Option<(f64, &'a Gear)>)>);

/// Il valore di ogni set portato con `counts` pezzi: il piano migliore che i conteggi riempiono, anche a metà («2» di «2+2»).
/// `counts` non supera [`RoleGuide::pieces`].
fn worth(least: f64, group: &Group, counts: &BTreeMap<&str, usize>) -> BTreeMap<String, f64> {
    let mut best: BTreeMap<String, f64> = BTreeMap::new();
    let mut best_total = -1.0;
    for plan in &group.plans {
        let (mut left, mut now, mut total) = (counts.clone(), BTreeMap::new(), 0.0);
        let mut wanted = plan.pieces.clone();
        wanted.sort_unstable_by(|a, b| b.cmp(a));
        for n in wanted {
            // Il set più piccolo che basta: quelli grandi servono ad altre parti del piano.
            if let Some((set, count)) = left.iter().filter(|(_, c)| **c >= n).min_by_key(|(_, c)| **c).map(|(s, c)| (*s, *c)) {
                left.remove(set);
                now.insert(set.to_owned(), plan.worth);
                total += (count as f64) * (plan.worth - least);
            }
        }
        if total > best_total {
            (best, best_total) = (now, total);
        }
    }
    best
}

impl<'a> Solver<'a> {
    fn new(profile: &'a GameProfile, builds: &'a Builds, catalog: &'a Catalog, guide: &'a RoleGuide, role: &'a Role, inventory: &'a Inventory) -> Self {
        let all = &inventory.gear;
        let mut ranked: Ranked = BTreeMap::new();
        let pins = Pins::new(&catalog.guides, all);
        let mine = |g: &&Gear| g.equipped_by.as_deref().is_none_or(|by| by == role.id) && !pins.reserved(&role.id, g);
        for g in all.iter().filter(mine) {
            if let Some(score) = grown(profile, guide, g) {
                ranked.entry(&g.slot).or_default().push((score, g));
            }
        }
        // A pari valore resta quello che ha già.
        ranked.values_mut().for_each(|v| v.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.equipped_by.is_some().cmp(&a.1.equipped_by.is_some()))));
        let worn = all.iter().filter(|g| g.equipped_by.as_deref() == Some(role.id.as_str())).collect();
        let own = Pins::new([guide], all);
        let pinned = all.iter().filter(|g| own.has(g)).map(|g| g.id.as_str()).collect();
        let needs = Needs { profile, bases: catalog.bases.as_ref(), guide };
        Self { builds, guide, role, ranked, worn, pinned, needs, help: BTreeMap::new(), known: None, weapons: &inventory.weapons }
    }

    /// Preso da un altro: due modalità dello stesso personaggio non giocano mai insieme e si scambiano i pezzi.
    fn lost(&self, taken: &BTreeMap<&str, &str>, id: &str) -> bool {
        taken.get(id).is_some_and(|by| *by != self.role.id)
    }

    /// Il valore di ciò che indossa, con le stesse regole della proposta.
    fn now(&self) -> f64 {
        let score = |g: &Gear| self.ranked.get(g.slot.as_str()).and_then(|r| r.iter().find(|r| r.1.id == g.id)).map_or(0.0, |r| r.0);
        let of = |group: &Group| {
            let own: Vec<&&Gear> = self.worn.iter().filter(|g| group.slots.contains(&g.slot)).collect();
            self.value(group, &own.iter().map(|g| (score(g), **g)).collect::<Vec<_>>())
        };
        // `sum` di niente è -0,0, e a schermo «-0».
        self.builds.groups.iter().map(of).fold(0.0, |sum, x| sum + x)
    }

    /// La prima arma voluta che impugna già o di cui c'è una copia libera. Una copia di cui non si è letto se è libera non lo è.
    fn arm(&self, taken: &Taken) -> Option<Arm> {
        self.guide.weapons.iter().find_map(|id| {
            if self.role.weapon.as_ref() == Some(id) {
                return Some(Arm { weapon: id.clone(), copy: None, kept: true });
            }
            let free = |w: &&Weapon| w.weapon == *id && w.worn == Some(false) && !self.lost(&taken.arms, &w.id);
            // La copia più cresciuta.
            let best = self.weapons.iter().filter(free).max_by_key(|w| (w.level, w.rank))?;
            Some(Arm { weapon: id.clone(), copy: Some(best.id.clone()), kept: false })
        })
    }

    /// Il grado della copia proposta, o di quella impugnata. Di più copie impugnate non si sa quale sia la sua: vale la meno cresciuta.
    fn rank(&self, weapon: &str, copy: Option<&str>) -> u32 {
        let own = |w: &&Weapon| copy.map_or(w.weapon == weapon && w.worn != Some(false), |id| w.id == id);
        self.weapons.iter().filter(own).map(|w| w.rank.unwrap_or(1)).min().unwrap_or(1)
    }

    /// La proposta migliore fra quelle che raggiungono le soglie; se nessuna ci arriva, la migliore senza guardarle.
    fn reach(&mut self, taken: &Taken, arm: Option<Held>) -> (Found<'a>, Vec<Check>) {
        let check = |own: &Self, found: &Found<'a>| own.needs.check(&own.role.id, arm, &found.1.iter().filter_map(|p| p.1).map(|p| p.1).collect::<Vec<_>>());
        let plain = self.best(taken);
        let checks = check(self, &plain);
        let short = |checks: &[Check]| checks.iter().any(Check::short);
        if !short(&checks) {
            return (plain, checks);
        }
        let ranked = self.ranked.clone();
        let alone = match self.known.take().filter(|k| k.0.as_ref().map(|k| (k.0.as_str(), k.1)) == arm) {
            Some((_, alone)) => alone,
            None => ranked.values().flatten().map(|r| (r.1.id.as_str(), self.needs.help(&self.role.id, arm, r.1))).collect(),
        };
        let mut out = (plain, checks);
        // Si dà sempre più peso alle soglie e ci si ferma appena bastano: così si perde meno punteggio possibile.
        for push in [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0] {
            self.help = alone.iter().map(|(id, help)| (*id, push * help)).collect();
            let worth = |r: &(f64, &Gear)| r.0 + self.help[r.1.id.as_str()];
            self.ranked.values_mut().for_each(|v| v.sort_by(|a, b| worth(b).total_cmp(&worth(a))));
            let found = self.best(taken);
            self.help.clear();
            let found = (self.total(&found.1), found.1);
            let checks = check(self, &found);
            if !short(&checks) {
                out = self.ease((found, checks), &out.0, |found| Some(check(self, found)).filter(|c| !short(c)));
                break;
            }
        }
        self.ranked = ranked;
        self.known = Some((arm.map(|(w, rank)| (w.to_owned(), rank)), alone));
        out
    }

    /// Il peso delle soglie sposta insieme tutti i pezzi simili, anche più di quanti ne servono: si rimettono, uno alla volta, quelli
    /// della build senza soglie finché le soglie tengono.
    fn ease(&self, mut now: (Found<'a>, Vec<Check>), plain: &Found<'a>, holds: impl Fn(&Found<'a>) -> Option<Vec<Check>>) -> (Found<'a>, Vec<Check>) {
        loop {
            let back = |at: usize, pick: &(&'a str, Option<(f64, &'a Gear)>)| {
                let (_, gear) = pick.1?;
                let taken = now.0.1.iter().filter_map(|p| p.1).any(|p| p.1.id == gear.id || p.1.name == gear.name);
                let imposed = now.0.1[at].1.is_some_and(|p| self.pinned.contains(p.1.id.as_str()));
                if imposed || taken || now.0.1[at].0 != pick.0 {
                    return None;
                }
                let mut picks = now.0.1.clone();
                picks[at] = *pick;
                let found = (self.total(&picks), picks);
                let checks = (found.0 > now.0.0).then(|| holds(&found))??;
                Some((found, checks))
            };
            let tries = plain.1.iter().flat_map(|pick| (0..now.0.1.len()).map(move |at| (at, pick)));
            let best = tries.filter_map(|(at, pick)| back(at, pick)).max_by(|a, b| a.0.0.total_cmp(&b.0.0));
            let Some(best) = best else { return now };
            now = best;
        }
    }

    fn total(&self, picks: &[(&'a str, Option<(f64, &'a Gear)>)]) -> f64 {
        let own = |group: &Group| picks.iter().filter(|p| group.slots.iter().any(|s| s == p.0)).filter_map(|p| p.1).collect::<Vec<_>>();
        self.builds.groups.iter().map(|g| self.value(g, &own(g))).fold(0.0, |sum, x| sum + x)
    }

    fn value(&self, group: &Group, picks: &[(f64, &Gear)]) -> f64 {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut names: BTreeSet<&str> = BTreeSet::new();
        // Oltre quanti ne servono un pezzo vale come di un altro set: contano i migliori.
        let mut spare: BTreeSet<&str> = BTreeSet::new();
        let mut order: Vec<&(f64, &Gear)> = picks.iter().collect();
        if !self.guide.pieces.is_empty() {
            order.sort_by(|a, b| b.0.total_cmp(&a.0));
        }
        for (_, g) in order {
            // Due pezzi con lo stesso nome contano una volta sola per il set.
            if self.guide.sets.contains(&g.set) && names.insert(&g.name) {
                let count = counts.entry(&g.set).or_default();
                if self.guide.pieces.get(&g.set).is_some_and(|most| *count >= *most) {
                    spare.insert(&g.id);
                } else {
                    *count += 1;
                }
            }
        }
        let worth = worth(self.needs.profile.tuning.wrong_set, group, &counts);
        let help = |g: &Gear| self.help.get(g.id.as_str()).copied().unwrap_or(0.0);
        let own = |(score, g): &(f64, &Gear)| {
            let set = if spare.contains(g.id.as_str()) { None } else { worth.get(&g.set) };
            score * set.copied().unwrap_or(self.needs.profile.tuning.wrong_set)
        };
        let lost = score::lead_loss(self.needs.profile, self.guide, picks.iter().map(|p| (own(p), p.1)));
        picks.iter().map(|p| own(p) + help(p.1)).fold(0.0, |sum, x| sum + x) - lost
    }

    fn best(&self, taken: &Taken) -> Found<'a> {
        let shelves: BTreeMap<&str, Shelf> = self.ranked.iter().map(|(slot, ranked)| (*slot, self.shelf(ranked, taken))).collect();
        let mut best: Found = (-1.0, Vec::new());
        for frame in &self.builds.frames {
            let (mut total, mut picks) = (0.0, Vec::new());
            for group in &self.builds.groups {
                let slots: Vec<&'a str> = frame.iter().filter(|s| group.slots.contains(s)).map(String::as_str).collect();
                let mut found = (-1.0, Vec::new());
                let search = Search { group, slots: &slots, shelves: &shelves, bound: self.bound(group, &slots, &shelves) };
                self.fill(&search, &mut Vec::new(), &mut found);
                total += found.0;
                picks.extend(slots.into_iter().zip(found.1));
            }
            if total > best.0 {
                best = (total, picks);
            }
        }
        best
    }

    fn helped(&self, gear: &Gear) -> f64 {
        self.help.get(gear.id.as_str()).copied().unwrap_or(0.0)
    }

    fn shelf(&self, ranked: &[Scored<'a>], taken: &Taken) -> Shelf<'a> {
        let free: Vec<Scored> = ranked.iter().filter(|r| !self.lost(&taken.gear, &r.1.id)).copied().collect();
        let of = |lead: bool| {
            let fits = |r: &&Scored| !lead || score::leads(self.needs.profile, self.guide, r.1) == Some(true);
            let set = |s: &String| free.iter().filter(|r| r.1.set == *s).filter(fits).copied().collect();
            [free.iter().filter(fits).copied().collect()].into_iter().chain(self.guide.sets.iter().map(set)).collect()
        };
        Shelf { all: of(false), leads: of(true) }
    }

    /// Il massimo che ogni posto può dare, per ogni scelta dei set che un piano lascia attivi insieme.
    fn bound(&self, group: &Group, slots: &[&str], shelves: &BTreeMap<&str, Shelf>) -> Vec<Active> {
        let top = |shelf: &Shelf, list: usize, worth: f64| shelf.all[list].iter().map(|r| r.0 * worth + self.helped(r.1)).fold(0.0, f64::max);
        let mut out = Vec::new();
        for plan in &group.plans {
            for sets in subsets(self.guide.sets.len(), plan.pieces.len()) {
                let most = |slot: &&str| shelves.get(slot).map_or(0.0, |shelf| sets.iter().map(|s| top(shelf, s + 1, plan.worth)).fold(top(shelf, 0, self.needs.profile.tuning.wrong_set), f64::max));
                let mut rest = vec![0.0; slots.len() + 1];
                for (at, slot) in slots.iter().enumerate().rev() {
                    rest[at] = rest[at + 1] + most(slot);
                }
                out.push(Active { sets, worth: plan.worth, rest });
            }
        }
        out
    }

    /// Nessun modo di riempire i posti rimasti supera questo valore.
    fn most(&self, bound: &[Active], picks: &[Option<Scored<'a>>]) -> f64 {
        let base = picks.iter().flatten().map(|p| p.0 * self.needs.profile.tuning.wrong_set + self.helped(p.1)).sum::<f64>();
        let own = |set: &String| {
            let mut scores: Vec<f64> = picks.iter().flatten().filter(|p| p.1.set == *set).map(|p| p.0).collect();
            scores.sort_by(|a, b| b.total_cmp(a));
            scores.iter().take(self.guide.pieces.get(set).copied().unwrap_or(usize::MAX)).sum::<f64>()
        };
        let gains: Vec<f64> = self.guide.sets.iter().map(own).collect();
        let of = |a: &Active| base + (a.worth - self.needs.profile.tuning.wrong_set) * a.sets.iter().map(|s| gains[*s]).sum::<f64>() + a.rest[picks.len()];
        bound.iter().map(of).fold(f64::MIN, f64::max)
    }

    /// Prova per ogni posto il miglior pezzo di ogni set della guida e il migliore di tutti; dove può stare il principale, anche
    /// il migliore fra quelli giusti.
    fn fill(&self, search: &Search<'_, 'a>, picks: &mut Vec<Option<Scored<'a>>>, best: &mut (f64, Vec<Option<Scored<'a>>>)) {
        let Some(slot) = search.slots.get(picks.len()) else {
            let value = self.value(search.group, &picks.iter().flatten().copied().collect::<Vec<_>>());
            if value > best.0 {
                *best = (value, picks.clone());
            }
            return;
        };
        let leads = |g: &Gear| score::leads(self.needs.profile, self.guide, g) == Some(true);
        let mut tries: Vec<Option<Scored<'a>>> = Vec::new();
        if let Some(shelf) = search.shelves.get(slot) {
            let first = |list: &Vec<Scored<'a>>| list.iter().find(|r| picks.iter().flatten().all(|p| p.1.id != r.1.id && p.1.name != r.1.name)).copied();
            tries.extend(shelf.all.iter().filter_map(first).map(Some));
            // Uno solo è il principale: trovato quello, gli altri posti dello slot sono liberi.
            if self.guide.lead(self.needs.profile) == Some(*slot) && !picks.iter().flatten().any(|p| leads(p.1)) {
                tries.extend(shelf.leads.iter().filter_map(first).map(Some));
            }
        }
        if let Some(shelf) = search.shelves.get(slot).filter(|_| !self.pinned.is_empty()) {
            let open = |r: &&Scored<'a>| self.pinned.contains(r.1.id.as_str()) && picks.iter().flatten().all(|p| p.1.id != r.1.id && p.1.name != r.1.name);
            if let Some(own) = shelf.all[0].iter().find(open) {
                tries = vec![Some(*own)];
            }
        }
        if tries.is_empty() {
            tries.push(None);
        }
        // Il migliore di tutti è anche il migliore del suo set.
        let mut seen: BTreeSet<Option<&str>> = BTreeSet::new();
        tries.retain(|t| seen.insert(t.map(|t| t.1.id.as_str())));
        for pick in tries {
            picks.push(pick);
            if self.most(&search.bound, picks) + 1e-6 >= best.0 {
                self.fill(search, picks, best);
            }
            picks.pop();
        }
    }

    fn proposal(&mut self, pieces: usize, taken: &Taken) -> Proposal {
        let now = self.now();
        let arm = self.arm(taken);
        let held = arm.as_ref().map(|a| a.weapon.clone()).or_else(|| self.role.weapon.clone());
        let copy = arm.as_ref().and_then(|a| a.copy.as_deref());
        let held = held.as_deref().map(|w| (w, self.rank(w, copy)));
        let ((mut total, mut picks), mut floors) = self.reach(taken, held);
        // Una combinazione che `frames` non prevede può valere di più: non si propone mai di peggiorare.
        let own = self.needs.check(&self.role.id, held, &self.worn);
        let worse = own.iter().any(Check::short) && !floors.iter().any(Check::short);
        if total < now && !worse {
            floors = own;
            let own = |g: &&'a Gear| (g.slot.as_str(), self.ranked.get(g.slot.as_str()).and_then(|r| r.iter().find(|r| r.1.id == g.id)).copied());
            (total, picks) = (now, self.worn.iter().map(own).collect());
        }
        let unread = self.role.filled.map_or(0, |n| n.saturating_sub(self.worn.len()));
        let kept = |g: &Gear| self.worn.iter().any(|w| w.id == g.id);
        let profile = self.needs.profile;
        let place = |p: &(&str, Option<(f64, &Gear)>)| self.guide.lead(profile) == Some(p.0) && !self.guide.leads.is_empty();
        let named = picks.iter().position(|p| place(p) && p.1.is_some_and(|p| score::leads(profile, self.guide, p.1) == Some(true)));
        let lead = named.or_else(|| picks.iter().position(place));
        let pick = |(at, (slot, p)): (usize, Choice)| Pick {
            slot: slot.to_owned(),
            gear: p.map(|p| p.1.id.clone()),
            score: p.map_or(0.0, |p| p.0),
            kept: p.is_some_and(|p| kept(p.1)),
            lead: (lead == Some(at)).then_some(named.is_some()),
        };
        Proposal { role: self.role.id.clone(), mode: self.guide.mode.clone(), now: now / pieces as f64, then: total / pieces as f64, picks: picks.into_iter().enumerate().map(pick).collect(), unread, arm, floors }
    }
}

/// Una proposta per ogni modalità di ogni personaggio con una guida: prima quelle in uso, poi le altre coi pezzi rimasti. Da chi ci guadagna di più: chi viene dopo sceglie fra i pezzi rimasti. Il
/// guadagno conta quanto il personaggio è cresciuto, altrimenti chi è a livello 1 e senza niente prenderebbe i pezzi migliori.
/// Vuoto se il profilo non dice come si compone un equipaggiamento.
pub fn proposals(profile: &GameProfile, catalog: &Catalog, inventory: &Inventory) -> Vec<Proposal> {
    let Some(builds) = &profile.builds else { return Vec::new() };
    let growth = |role: &Role| {
        let max = catalog.roles.iter().find(|r| r.id == role.id).map(crate::catalog::CatalogRole::max).unwrap_or_default();
        let guide = catalog.guides.iter().find(|g| g.role == role.id)?;
        score::role(profile, guide, role, &max, &[]).growth
    };
    let (mut first, mut spare) = (Vec::new(), Vec::new());
    for role in &inventory.roles {
        let growth = growth(role).unwrap_or(0.0);
        for (n, guide) in catalog.guides.iter().filter(|g| g.role == role.id).enumerate() {
            let open = (Solver::new(profile, builds, catalog, guide, role, inventory), growth, None);
            if n == 0 { &mut first } else { &mut spare }.push(open);
        }
    }
    let (mut taken, mut out) = (Taken::default(), Vec::new());
    share(profile.pieces, first, &mut taken, &mut out);
    share(profile.pieces, spare, &mut taken, &mut out);
    out
}

/// La proposta per un personaggio solo, come se nessun altro volesse i pezzi liberi. `None` = senza guida o senza regole di composizione.
pub fn alone(profile: &GameProfile, catalog: &Catalog, inventory: &Inventory, guide: &RoleGuide) -> Option<Proposal> {
    let role = inventory.roles.iter().find(|r| r.id == guide.role)?;
    Some(Solver::new(profile, profile.builds.as_ref()?, catalog, guide, role, inventory).proposal(profile.pieces, &Taken::default()))
}

/// Quanto vale ciò che il personaggio indossa così com'è adesso, 0-100, con le regole della proposta: un pezzo non finito vale le
/// secondarie che ha.
pub fn worn(profile: &GameProfile, catalog: &Catalog, inventory: &Inventory, guide: &RoleGuide) -> Option<f64> {
    let role = inventory.roles.iter().find(|r| r.id == guide.role)?;
    let mut solver = Solver::new(profile, profile.builds.as_ref()?, catalog, guide, role, inventory);
    for (score, gear) in solver.ranked.values_mut().flatten() {
        *score = score::bare(profile, guide, gear).unwrap_or(0.0);
    }
    Some(solver.now() / profile.pieces as f64)
}

/// Fa scegliere tutti, da chi ci guadagna di più.
fn share<'a>(pieces: usize, mut open: Vec<(Solver<'a>, f64, Option<Proposal>)>, taken: &mut Taken<'a>, out: &mut Vec<Proposal>) {
    while !open.is_empty() {
        for (solver, _, proposal) in &mut open {
            // Si ricalcola solo chi ha perso un pezzo.
            let lost = proposal.as_ref().is_none_or(|p| {
                let arm = p.arm.as_ref().and_then(|a| a.copy.as_deref());
                arm.is_some_and(|a| solver.lost(&taken.arms, a)) || p.picks.iter().filter_map(|p| p.gear.as_deref()).any(|g| solver.lost(&taken.gear, g))
            });
            if lost {
                *proposal = Some(solver.proposal(pieces, taken));
            }
        }
        let gain = |o: &(Solver, f64, Option<Proposal>)| o.2.as_ref().map_or(0.0, |p| (p.then - p.now) * o.1);
        let Some(at) = (0..open.len()).max_by(|a, b| gain(&open[*a]).total_cmp(&gain(&open[*b])).then(b.cmp(a))) else { break };
        let (solver, _, Some(chosen)) = open.remove(at) else { break };
        let ids = solver.ranked.values().flatten().map(|r| r.1).chain(solver.worn.iter().copied());
        taken.gear.extend(ids.filter(|g| chosen.picks.iter().any(|p| p.gear.as_ref() == Some(&g.id))).map(|g| (g.id.as_str(), solver.role.id.as_str())));
        if let Some(copy) = chosen.arm.as_ref().and_then(|a| a.copy.as_ref()).and_then(|id| solver.weapons.iter().find(|w| w.id == *id)) {
            taken.arms.insert(&copy.id, &solver.role.id);
        }
        out.push(chosen);
    }
}
