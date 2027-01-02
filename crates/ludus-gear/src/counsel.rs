//! Quale set farmare: le righe di «Da farmare» raccolte per luogo, o per set dove il luogo non si sa. Contano i personaggi in build e i
//! loro team; chi non è in build non pesa (`handoff/obiettivi/README.md`, §«Tentativi finiti»).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use crate::need::{Need, Place, Search};
use crate::queue::place_of;
use crate::report::built;
use crate::teams::Team;
use crate::yields::cheapest_first;

#[derive(Clone, Debug, PartialEq)]
pub struct Tip {
    /// `None` = non si sa dove esce il set.
    pub place: Option<Place>,
    /// I set che servono da qui, tutti insieme.
    pub sets: Vec<String>,
    /// Chi serve, fra i personaggi in build.
    pub roles: Vec<String>,
    /// Chi sta in un team con loro, sempre in build. Possono esserci anche loro stessi.
    pub mates: Vec<String>,
    /// Le righe che può chiudere, dalla più urgente.
    pub rows: Vec<Need>,
}

/// Dove, quali set e per quali righe.
type Group<'a> = (Option<&'a Place>, BTreeSet<&'a str>, Vec<&'a Need>);

/// Il primo è quello da fare: serve chi l'utente ha messo più in alto, poi più personaggi, poi più compagni di team, poi meno energia
/// per il primo pezzo che serve, poi la riga più urgente. `teams`: quelli dopo le scelte dell'utente ([`crate::teams::chosen`]).
pub fn counsel(search: &Search, rows: &[Need], teams: &[Team], order: &[String]) -> Vec<Tip> {
    let inventory = search.inventory;
    let ready: BTreeSet<&str> = inventory.roles.iter().filter(|r| built(search.catalog, inventory, r)).map(|r| r.id.as_str()).collect();
    let owned = |id: &&String| inventory.roles.iter().any(|r| r.id == **id);
    let teams: Vec<Vec<&str>> = teams.iter().map(|t| t.seats.iter().filter_map(|s| s.iter().find(owned)).map(String::as_str).collect()).collect();
    // Un luogo e un set senza luogo non si confondono mai, anche con lo stesso nome.
    let mut found: BTreeMap<(bool, &str), Group> = BTreeMap::new();
    for row in rows.iter().filter(|r| ready.contains(r.role.as_str())) {
        for p in &row.places {
            let gives = search.catalog.farm.domains.iter().find(|d| d.id == p.id).map(|d| &d.sets);
            let sets = row.sets.iter().filter(|s| gives.is_none_or(|g| g.contains(s))).map(String::as_str);
            let (_, all, mine) = found.entry((false, &p.id)).or_insert((Some(p), BTreeSet::new(), Vec::new()));
            all.extend(sets);
            mine.push(row);
        }
        for set in row.sets.iter().filter(|_| row.places.is_empty()) {
            found.entry((true, set)).or_insert((None, BTreeSet::from([set.as_str()]), Vec::new())).2.push(row);
        }
    }
    let strings = |all: BTreeSet<&str>| all.into_iter().map(String::from).collect::<Vec<_>>();
    let mut tips: Vec<Tip> = found.into_values().map(|(place, sets, mut rows)| {
        let roles: BTreeSet<&str> = rows.iter().map(|r| r.role.as_str()).collect();
        let with = |team: &&Vec<&str>, r: &str| team.contains(&r);
        let mates = roles.iter().flat_map(|r| teams.iter().filter(move |t| with(t, r)).flatten().filter(move |m| *m != r)).copied().filter(|m| ready.contains(m)).collect();
        rows.sort_by_key(|r| r.rank.unwrap_or(u32::MAX));
        let place = place.map(|p| Place { yields: search.first_yield(&rows, &p.id), ..p.clone() });
        Tip { place, sets: strings(sets), roles: strings(roles), mates: strings(mates), rows: rows.into_iter().cloned().collect() }
    }).collect();
    let top = |t: &Tip| t.roles.iter().map(|r| place_of(order, r)).min();
    let key = |t: &Tip| (top(t), Reverse(t.roles.len()), Reverse(t.mates.len()));
    // A parità di tutto resta l'ordine degli id.
    tips.sort_by_key(|t| (key(t), t.rows.first().and_then(|r| r.rank)));
    cheapest_first(&mut tips, |a, b| key(a) == key(b), |t| t.place.as_ref()?.yields.as_ref()?.rank());
    tips
}
