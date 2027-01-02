//! Le squadre fra cui Ludus sceglie, e come l'utente le cambia. Ogni cambio è una bozza come le altre scelte ([`crate::edit`]).

use ludus_gear::teams::key;

use crate::state::{Game, Panel};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeamOrigin {
    /// Come la dà la fonte.
    Told,
    /// Consigliata, cambiata dall'utente.
    Changed,
    /// Consigliata, ma l'utente non la vuole.
    Removed,
    Mine,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TeamRow {
    pub key: String,
    pub source: String,
    pub origin: TeamOrigin,
    /// Per posto, dal preferito. Di una tolta, i posti della consigliata.
    pub seats: Vec<Vec<TeamRole>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TeamRole {
    pub id: String,
    pub name: String,
    pub owned: bool,
}

impl TeamRow {
    /// Gli id, da cambiare e ridare a [`Panel::set_team`].
    pub fn ids(&self) -> Vec<Vec<String>> {
        self.seats.iter().map(|s| s.iter().map(|r| r.id.clone()).collect()).collect()
    }

    /// Tutte le parole stanno fra i nomi dei suoi personaggi.
    pub fn says(&self, words: &str) -> bool {
        let all = crate::settings::plain(&self.seats.iter().flatten().map(|r| r.name.as_str()).collect::<Vec<_>>().join(" "));
        crate::settings::plain(words).split_whitespace().all(|w| all.contains(w))
    }
}

impl Game {
    fn team_role(&self, id: &str) -> TeamRole {
        let owned = self.data.inventory.ready().is_some_and(|i| i.roles.iter().any(|r| r.id == id));
        TeamRole { id: id.to_owned(), name: self.role_name(id), owned }
    }

    /// Chi si può mettere in un posto, per nome.
    pub fn team_choices(&self) -> Vec<TeamRole> {
        let mut all: Vec<TeamRole> = self.data.catalog.ready().map_or(&[][..], |c| &c.roles).iter().map(|r| self.team_role(&r.id)).collect();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    }
}

impl Panel {
    /// Le squadre come si vedono adesso, bozza compresa: prima quelle dell'utente.
    pub fn team_rows(&self) -> Vec<TeamRow> {
        let Some(game) = &self.game else { return Vec::new() };
        let (choices, told) = (self.choices(), game.data.teams.ready().map_or(&[][..], Vec::as_slice));
        let row = |key: String, source: &str, origin, seats: &[Vec<String>]| TeamRow {
            key,
            source: source.to_owned(),
            origin,
            seats: seats.iter().map(|s| s.iter().map(|id| game.team_role(id)).collect()).collect(),
        };
        let known: std::collections::BTreeSet<String> = told.iter().map(|t| key(&t.seats)).collect();
        // Una tolta che la fonte non consiglia più non ha niente da mostrare.
        let own = choices.teams.iter().filter(|(k, seats)| !known.contains(*k) && !seats.is_empty());
        let mine = own.map(|(k, seats)| row(k.clone(), ludus_gear::teams::BY_HAND, TeamOrigin::Mine, seats));
        let told = told.iter().map(|t| {
            let key = key(&t.seats);
            match choices.teams.get(&key) {
                None => row(key, &t.source, TeamOrigin::Told, &t.seats),
                Some(seats) if seats.is_empty() => row(key, &t.source, TeamOrigin::Removed, &t.seats),
                Some(seats) => row(key, &t.source, TeamOrigin::Changed, seats),
            }
        });
        mine.chain(told).collect()
    }

    /// Cambia i posti di una squadra.
    pub fn set_team(&mut self, team: &str, seats: Vec<Vec<String>>) {
        self.change(|c, game| {
            whole(&seats)?;
            if told(game, team).is_some_and(|t| *t == seats) { c.teams.remove(team) } else { c.teams.insert(team.to_owned(), seats) };
            Ok(())
        });
    }

    /// Una squadra nuova: un solo personaggio per posto, i sostituti si aggiungono dopo.
    pub fn add_team(&mut self, roles: Vec<String>) {
        self.change(|c, game| {
            let seats: Vec<Vec<String>> = roles.into_iter().map(|r| vec![r]).collect();
            whole(&seats)?;
            let key = key(&seats);
            if c.teams.contains_key(&key) || told(game, &key).is_some() {
                return Err("Questa squadra c'è già.".into());
            }
            c.teams.insert(key, seats);
            Ok(())
        });
    }

    /// Una consigliata non si usa più; una dell'utente si cancella.
    pub fn remove_team(&mut self, team: &str) {
        self.change(|c, game| {
            if told(game, team).is_some() { c.teams.insert(team.to_owned(), Vec::new()) } else { c.teams.remove(team) };
            Ok(())
        });
    }

    /// Torna com'è consigliata.
    pub fn reset_team(&mut self, team: &str) {
        self.change(|c, game| {
            if told(game, team).is_some() {
                c.teams.remove(team);
            }
            Ok(())
        });
    }
}

fn told<'a>(game: &'a Game, team: &str) -> Option<&'a Vec<Vec<String>>> {
    game.data.teams.ready()?.iter().map(|t| &t.seats).find(|s| key(s) == team)
}

fn whole(seats: &[Vec<String>]) -> Result<(), String> {
    if seats.is_empty() || seats.iter().any(Vec::is_empty) {
        return Err("Ogni posto vuole almeno un personaggio.".into());
    }
    let firsts: std::collections::BTreeSet<&String> = seats.iter().filter_map(|s| s.first()).collect();
    if firsts.len() < seats.len() {
        return Err("Lo stesso personaggio è in due posti.".into());
    }
    Ok(())
}
