//! Le squadre migliori coi personaggi posseduti, a partire da quelle consigliate: un calcolo sui dati salvati. La squadra
//! sceglie anche la modalità di ognuno, se l'utente non l'ha scelta a mano.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::build::{proposals, Proposal};
use crate::catalog::Catalog;
use crate::choices::{Choices, TeamStrength};
use crate::farm::{growth, Duty, SquadRules};
use crate::model::{Inventory, RoleGuide};
use crate::profile::GameProfile;
use crate::tuning::Tuning;

/// Una squadra consigliata, da `teams.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Team {
    pub source: String,
    /// Per posto, gli id dei personaggi: il consigliato, poi i sostituti dal migliore.
    pub seats: Vec<Vec<String>>,
}

/// La fonte di una squadra scritta o cambiata dall'utente.
pub const BY_HAND: &str = "scelta tua";

/// Riconosce una squadra consigliata anche dopo un aggiornamento che ne cambia i sostituti: i consigliati di ogni posto.
pub fn key(seats: &[Vec<String>]) -> String {
    seats.iter().filter_map(|s| s.first()).map(String::as_str).collect::<Vec<_>>().join("+")
}

/// Le squadre fra cui scegliere: le consigliate come l'utente le ha cambiate, poi le sue.
pub fn chosen(told: &[Team], choices: &Choices) -> Vec<Team> {
    let mine = |seats: &Vec<Vec<String>>| Team { source: BY_HAND.into(), seats: seats.clone() };
    let keys: BTreeSet<String> = told.iter().map(|t| key(&t.seats)).collect();
    let told = told.iter().map(|t| choices.teams.get(&key(&t.seats)).map_or_else(|| t.clone(), mine));
    let own = choices.teams.iter().filter(|(k, _)| !keys.contains(*k)).map(|(_, seats)| mine(seats));
    told.chain(own).filter(|t| !t.seats.is_empty()).collect()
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
    /// 0-100, dai membri come dice [`TeamStrength`].
    pub strength: f64,
    /// Il posto dell'attaccante principale: il primo, nell'ordine dei posti, fra chi attacca.
    pub main: Option<usize>,
    /// Gli elementi di chi attacca: contro chi ne è debole la squadra va bene.
    pub hits: Vec<String>,
}

/// Candidati guardati per posto: con questi c'è sempre qualcuno libero anche se gli altri posti prendono i primi.
const TRIED: usize = 5;

struct Pool<'a> {
    rules: &'a SquadRules,
    catalog: &'a Catalog,
    /// Posseduti → (modalità, forza), quella in uso per prima.
    modes: BTreeMap<&'a str, Vec<(&'a str, f64)>>,
    weighing: TeamStrength,
    tuning: &'a Tuning,
}

/// La forza e la persona che occupa il posto: le forme di un personaggio non stanno insieme.
type Candidate<'a> = (f64, &'a str, &'a str);

impl<'a> Pool<'a> {
    fn new(profile: &'a GameProfile, rules: &'a SquadRules, catalog: &'a Catalog, inventory: &'a Inventory, all: &'a [Proposal], choices: &Choices) -> Self {
        let by_hand = choices.by_hand();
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
        Self { rules, catalog, modes: modes.collect(), weighing: choices.team_strength, tuning: &profile.tuning }
    }

    fn does(&self, role: &str, mode: &str) -> Vec<&'a str> {
        let guide = self.catalog.guides.iter().find(|g| g.role == role && g.mode == mode);
        // Una cura è una principale e mai una secondaria: qui contano tutte e due.
        let wants = |stat: &String| guide.is_some_and(|g| g.weight(stat) > 0.0 || g.mains.values().any(|m| m.first() == Some(stat)));
        let fits = |d: &&Duty| d.wants.as_ref().is_none_or(wants) && d.lacks.as_ref().is_none_or(|s| !wants(s));
        let kind = self.catalog.farm.traits.get(role).and_then(|t| self.rules.duties.get(&t.kind));
        kind.into_iter().flatten().filter(fits).map(|d| d.does.as_str()).collect()
    }

    /// Chi attacca è chi può stare nei posti che devono colpire la debolezza.
    fn strikes(&self, does: &[impl AsRef<str>]) -> bool {
        let duty = |d: &str| self.rules.seats.iter().any(|s| s.hits.is_some() && s.duties.iter().any(|s| s == d));
        does.iter().any(|d| duty(d.as_ref()))
    }

    /// I posseduti che possono stare nel posto, il migliore per primo.
    fn candidates(&self, seat: &'a [String]) -> Vec<Candidate<'a>> {
        let person = |id: &'a str| self.catalog.farm.traits.get(id).map_or(id, |t| t.person.as_str());
        let value = |(n, id): (usize, &'a String)| {
            let best = self.modes.get(id.as_str())?.iter().map(|m| m.1).fold(0.0, f64::max);
            Some(((best + self.tuning.bare) / (1.0 + self.tuning.substitute * n as f64), id.as_str(), person(id)))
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
        // La modalità si sceglie dopo: qui attacca chi può farlo in una delle sue.
        let attacks = |role: &str| self.modes[role].iter().any(|(mode, _)| self.strikes(&self.does(role, mode)));
        let attackers: BTreeSet<&str> = options.iter().flatten().map(|c| c.1).filter(|r| attacks(r)).collect();
        let total = |picked: &Vec<&Candidate>| {
            let values: Vec<f64> = picked.iter().map(|c| c.0).collect();
            self.weighing.of(&values, picked.iter().position(|c| attackers.contains(c.1)))
        };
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
        let hits: BTreeSet<&String> = members.iter().filter(|m| self.strikes(&m.does)).filter_map(|m| Some(&self.catalog.farm.traits.get(&m.role)?.element)).collect();
        let hits = hits.into_iter().cloned().collect();
        let main = members.iter().position(|m| self.strikes(&m.does));
        Some(Squad { source: team.source.clone(), strength: 0.0, main, members, hits }.weighed(self.weighing))
    }
}

impl Squad {
    fn weighed(mut self, by: TeamStrength) -> Self {
        let members: Vec<f64> = self.members.iter().map(|m| m.strength).collect();
        self.strength = by.of(&members, self.main);
        self
    }
}

fn combinations<T>(options: &[Vec<T>]) -> Vec<Vec<&T>> {
    options.iter().fold(vec![Vec::new()], |all, seat| all.iter().flat_map(|had| seat.iter().map(|x| had.iter().copied().chain([x]).collect())).collect())
}

/// La squadra più forte, poi solo quelle che colpiscono una debolezza ancora scoperta, dalla più forte.
/// Vuoto se il profilo non dice chi sa fare cosa.
pub fn squads(profile: &GameProfile, catalog: &Catalog, inventory: &Inventory, teams: &[Team], all: &[Proposal], choices: &Choices) -> Vec<Squad> {
    let Some(rules) = &profile.squad else { return Vec::new() };
    let pool = Pool::new(profile, rules, catalog, inventory, all, choices);
    let mut found: Vec<Squad> = chosen(teams, choices).iter().filter_map(|t| pool.line_up(t)).filter(|s| !s.hits.is_empty()).collect();
    found.sort_by(|a, b| b.strength.total_cmp(&a.strength));
    let mut covered = BTreeSet::new();
    found.retain(|s| s.hits.iter().filter(|e| covered.insert((*e).clone())).count() > 0);
    found
}

/// Le proposte e le squadre insieme. Dove una squadra chiede un'altra modalità, quella passa in uso (la sua guida va per
/// prima nel catalogo) e le proposte si rifanno: chi è in uso sceglie i pezzi prima.
pub fn settle(profile: &GameProfile, catalog: &mut Catalog, inventory: &Inventory, teams: &[Team], choices: &Choices) -> (Vec<Proposal>, Vec<Squad>) {
    let all = proposals(profile, catalog, inventory);
    let found = squads(profile, catalog, inventory, teams, &all, choices);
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
    let weigh = |mut squad: Squad| {
        for m in &mut squad.members {
            let Some(role) = inventory.roles.iter().find(|r| r.id == m.role) else { continue };
            m.strength = strength.get(&(m.role.as_str(), m.mode.as_str())).copied().unwrap_or(0.0) * growth(profile, catalog, role);
        }
        squad.weighed(choices.team_strength)
    };
    let found = found.into_iter().map(weigh).collect();
    (again, found)
}
