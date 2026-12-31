//! Le squadre migliori coi personaggi posseduti, a partire da quelle consigliate: un calcolo sui dati salvati. La squadra
//! sceglie anche la modalità di ognuno, se l'utente non l'ha scelta a mano.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::build::{proposals, Proposal};
use crate::catalog::Catalog;
use crate::farm::{growth, Duty, SquadRules};
use crate::model::{Inventory, RoleGuide};
use crate::profile::GameProfile;

/// Una squadra consigliata, da `teams.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Team {
    pub source: String,
    /// Per posto, gli id dei personaggi: il consigliato, poi i sostituti dal migliore.
    pub seats: Vec<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Member {
    pub role: String,
    pub mode: String,
    /// Il consigliato per quel posto, se non è lui.
    pub instead_of: Option<String>,
    /// 0-100: la build proposta, pesata per quanto è cresciuto.
    pub strength: f64,
    /// Cosa sa fare in questa modalità.
    pub does: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Squad {
    pub source: String,
    pub members: Vec<Member>,
    /// Media dei membri, 0-100.
    pub strength: f64,
    /// Gli elementi di chi attacca: contro chi ne è debole la squadra va bene.
    pub hits: Vec<String>,
}

/// Quanto perde un sostituto per ogni posto dopo il consigliato: una stima, nessuna fonte lo misura.
const SUBSTITUTE: f64 = 0.1;
/// Chi non ha ancora niente resta scelto fra i posseduti, dopo tutti gli altri.
const BARE: f64 = 1.0;
/// Candidati guardati per posto: con questi c'è sempre qualcuno libero anche se gli altri posti prendono i primi.
const TRIED: usize = 5;

struct Pool<'a> {
    rules: &'a SquadRules,
    catalog: &'a Catalog,
    /// Posseduti → (modalità, forza), quella in uso per prima.
    modes: BTreeMap<&'a str, Vec<(&'a str, f64)>>,
}

/// La forza e la persona che occupa il posto: le forme di un personaggio non stanno insieme.
type Candidate<'a> = (f64, &'a str, &'a str);

impl<'a> Pool<'a> {
    fn new(profile: &GameProfile, rules: &'a SquadRules, catalog: &'a Catalog, inventory: &'a Inventory, all: &'a [Proposal], by_hand: &BTreeSet<String>) -> Self {
        let modes = inventory.roles.iter().map(|role| {
            let growth = growth(profile, catalog, role);
            // L'ordine è quello delle guide: la prima è la modalità in uso.
            let order = catalog.guides.iter().filter(|g| g.role == role.id);
            let strength = |g: &RoleGuide| all.iter().find(|p| p.role == g.role && p.mode == g.mode).map_or(0.0, |p| p.then * growth);
            let mut modes: Vec<(&str, f64)> = order.map(|g| (g.mode.as_str(), strength(g))).collect();
            if by_hand.contains(&role.id) {
                modes.truncate(1);
            }
            if modes.is_empty() {
                modes.push(("", 0.0));
            }
            (role.id.as_str(), modes)
        });
        Self { rules, catalog, modes: modes.collect() }
    }

    fn does(&self, role: &str, mode: &str) -> Vec<&'a str> {
        let guide = self.catalog.guides.iter().find(|g| g.role == role && g.mode == mode);
        // Una cura è una principale e mai una secondaria: qui contano tutte e due.
        let wants = |stat: &String| guide.is_some_and(|g| g.weight(stat) > 0.0 || g.mains.values().any(|m| m.first() == Some(stat)));
        let fits = |d: &&Duty| d.wants.as_ref().is_none_or(wants) && d.lacks.as_ref().is_none_or(|s| !wants(s));
        let kind = self.catalog.farm.traits.get(role).and_then(|t| self.rules.duties.get(&t.kind));
        kind.into_iter().flatten().filter(fits).map(|d| d.does.as_str()).collect()
    }

    /// I posseduti che possono stare nel posto, il migliore per primo.
    fn candidates(&self, seat: &'a [String]) -> Vec<Candidate<'a>> {
        let person = |id: &'a str| self.catalog.farm.traits.get(id).map_or(id, |t| t.person.as_str());
        let value = |(n, id): (usize, &'a String)| {
            let best = self.modes.get(id.as_str())?.iter().map(|m| m.1).fold(0.0, f64::max);
            Some(((best + BARE) / (1.0 + SUBSTITUTE * n as f64), id.as_str(), person(id)))
        };
        let mut found: Vec<Candidate> = seat.iter().enumerate().filter_map(value).collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found.truncate(TRIED);
        found
    }

    /// Quanti compiti dei posti del gioco restano coperti, ognuno da una persona diversa.
    fn covered(&self, members: &[Vec<&str>]) -> usize {
        fn best(seats: &[crate::farm::Seat], free: &mut Vec<&[&str]>) -> usize {
            let Some((seat, rest)) = seats.split_first() else { return 0 };
            let mut most = best(rest, free);
            for n in 0..free.len() {
                if free[n].iter().any(|d| seat.duties.iter().any(|s| s == d)) {
                    let taken = free.remove(n);
                    most = most.max(1 + best(rest, free));
                    free.insert(n, taken);
                }
            }
            most
        }
        best(&self.rules.seats, &mut members.iter().map(Vec::as_slice).collect())
    }

    /// Le modalità che coprono più compiti; a pari compiti le più forti, a pari forza quelle in uso.
    fn choose_modes(&self, roles: &[&'a str]) -> Vec<(&'a str, f64, Vec<&'a str>)> {
        let options: Vec<Vec<_>> = roles.iter().map(|r| self.modes[r].iter().map(|(mode, strength)| (*mode, *strength, self.does(r, mode))).collect()).collect();
        let worth = |picked: &Vec<&(&str, f64, Vec<&str>)>| {
            let does: Vec<Vec<&str>> = picked.iter().map(|p| p.2.clone()).collect();
            (self.covered(&does), picked.iter().map(|p| p.1).sum::<f64>())
        };
        let mut best: Option<((usize, f64), Vec<_>)> = None;
        for picked in combinations(&options) {
            let now = worth(&picked);
            if best.as_ref().is_none_or(|(b, _)| now.0 > b.0 || (now.0 == b.0 && now.1 > b.1 + 1e-9)) {
                best = Some((now, picked));
            }
        }
        best.map(|b| b.1.into_iter().cloned().collect()).unwrap_or_default()
    }

    /// La formazione più forte della squadra, o niente se a un posto non c'è nessuno.
    fn line_up(&self, team: &'a Team) -> Option<Squad> {
        let options: Vec<Vec<Candidate>> = team.seats.iter().map(|s| self.candidates(s)).collect();
        let alone = |picked: &Vec<&Candidate>| picked.iter().map(|c| c.2).collect::<BTreeSet<_>>().len() == picked.len();
        let total = |picked: &Vec<&Candidate>| picked.iter().map(|c| c.0).sum::<f64>();
        let picked = combinations(&options).into_iter().filter(alone).reduce(|a, b| if total(&b) > total(&a) { b } else { a })?;
        let roles: Vec<&str> = picked.iter().map(|c| c.1).collect();
        if roles.is_empty() {
            return None;
        }
        let modes = self.choose_modes(&roles);
        let members: Vec<Member> = roles
            .iter()
            .zip(modes)
            .zip(&team.seats)
            .map(|((role, (mode, strength, does)), seat)| Member {
                role: role.to_string(),
                mode: mode.to_owned(),
                instead_of: seat.first().filter(|first| first != role).cloned(),
                strength,
                does: does.into_iter().map(Into::into).collect(),
            })
            .collect();
        // Chi attacca è chi può stare nei posti che devono colpire la debolezza.
        let strikes = |d: &String| self.rules.seats.iter().any(|s| s.hits.is_some() && s.duties.contains(d));
        let hits: BTreeSet<&String> = members.iter().filter(|m| m.does.iter().any(strikes)).filter_map(|m| Some(&self.catalog.farm.traits.get(&m.role)?.element)).collect();
        let hits = hits.into_iter().cloned().collect();
        Some(Squad { source: team.source.clone(), strength: members.iter().map(|m| m.strength).sum::<f64>() / members.len() as f64, members, hits })
    }
}

fn combinations<T>(options: &[Vec<T>]) -> Vec<Vec<&T>> {
    options.iter().fold(vec![Vec::new()], |all, seat| all.iter().flat_map(|had| seat.iter().map(|x| had.iter().copied().chain([x]).collect())).collect())
}

/// La squadra più forte, poi solo quelle che colpiscono una debolezza ancora scoperta, dalla più forte.
/// Vuoto se il profilo non dice chi sa fare cosa.
pub fn squads(profile: &GameProfile, catalog: &Catalog, inventory: &Inventory, teams: &[Team], all: &[Proposal], by_hand: &BTreeSet<String>) -> Vec<Squad> {
    let Some(rules) = &profile.squad else { return Vec::new() };
    let pool = Pool::new(profile, rules, catalog, inventory, all, by_hand);
    let mut found: Vec<Squad> = teams.iter().filter_map(|t| pool.line_up(t)).filter(|s| !s.hits.is_empty()).collect();
    found.sort_by(|a, b| b.strength.total_cmp(&a.strength));
    let mut covered = BTreeSet::new();
    found.retain(|s| s.hits.iter().filter(|e| covered.insert((*e).clone())).count() > 0);
    found
}

/// Le proposte e le squadre insieme. Dove una squadra chiede un'altra modalità, quella passa in uso (la sua guida va per
/// prima nel catalogo) e le proposte si rifanno: chi è in uso sceglie i pezzi prima.
pub fn settle(profile: &GameProfile, catalog: &mut Catalog, inventory: &Inventory, teams: &[Team], by_hand: &BTreeSet<String>) -> (Vec<Proposal>, Vec<Squad>) {
    let all = proposals(profile, catalog, inventory);
    let found = squads(profile, catalog, inventory, teams, &all, by_hand);
    // Chi sta in più squadre segue la più forte.
    let mut wanted: BTreeMap<&str, &str> = BTreeMap::new();
    for member in found.iter().flat_map(|s| &s.members) {
        wanted.entry(&member.role).or_insert(&member.mode);
    }
    let mut moved = false;
    for (role, mode) in wanted {
        let first = catalog.guides.iter().position(|g| g.role == role);
        let asked = catalog.guides.iter().position(|g| g.role == role && g.mode == mode);
        if let (Some(first), Some(asked)) = (first, asked) {
            if first != asked {
                catalog.guides[first..=asked].rotate_right(1);
                moved = true;
            }
        }
    }
    if !moved {
        return (all, found);
    }
    // Una volta sola: la forza cambia di poco, e rifare la scelta potrebbe non fermarsi mai.
    let again = proposals(profile, catalog, inventory);
    let strength: BTreeMap<(&str, &str), f64> = again.iter().map(|p| ((p.role.as_str(), p.mode.as_str()), p.then)).collect();
    let mut found = found;
    for squad in &mut found {
        for m in &mut squad.members {
            let Some(role) = inventory.roles.iter().find(|r| r.id == m.role) else { continue };
            m.strength = strength.get(&(m.role.as_str(), m.mode.as_str())).copied().unwrap_or(0.0) * growth(profile, catalog, role);
        }
        squad.strength = squad.members.iter().map(|m| m.strength).sum::<f64>() / squad.members.len() as f64;
    }
    (again, found)
}
