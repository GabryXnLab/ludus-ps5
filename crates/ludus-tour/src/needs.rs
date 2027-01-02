//! «Da farmare» da riga di comando: cosa manca a ognuno, dai dati salvati. Non tocca il gioco e non scrive niente.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ludus_gear::goal::GoalGuide;
use ludus_gear::improve::Others;
use ludus_gear::need::{Need, Place, PlaceKind, Play, Search, Unread};
use ludus_gear::report::{Data, Means};
use ludus_gear::tries::Tries;
use ludus_gear::wanted::Wanted;
use ludus_gear::words::{decimal, grouped};
use ludus_gear::yields::{Drops, Until, Yield};
use ludus_gear::{store, teams, Catalog, GameProfile, Inventory};

use crate::files::json;
use crate::several::named;
use crate::swaps::role;
use crate::{Files, Kind, Sheet};

/// Ciò che serve a dire cosa manca, oltre a catalogo e inventario.
#[derive(Clone, Debug, Default)]
pub struct Hunt {
    pub layouts: BTreeMap<String, Vec<String>>,
    /// Scritto a mano, con la fonte di ogni luogo: fuori da git come gli altri dati del gioco.
    pub places: BTreeMap<String, Vec<Place>>,
    pub unread: Option<Vec<Unread>>,
    /// Ludus sa combattere nei domini: c'è `battle.json`.
    pub fights: bool,
    /// Le rese dei domini, con la fonte.
    pub drops: Option<Drops>,
}

impl Hunt {
    pub fn search<'a>(&'a self, profile: &'a GameProfile, catalog: &'a Catalog, inventory: &'a Inventory) -> Search<'a> {
        Search { profile, catalog, inventory, unread: self.unread.as_deref(), layouts: &self.layouts, places: &self.places, fights: self.fights, drops: self.drops.as_ref() }
    }
}

/// Gli slot che ogni guida scritta vuole insieme.
pub fn layouts(goals: &[GoalGuide]) -> BTreeMap<String, Vec<String>> {
    goals.iter().filter(|g| !g.slots.is_empty()).map(|g| (g.role.clone(), g.slots.clone())).collect()
}

impl Files {
    pub fn hunt(&self) -> Result<Hunt, String> {
        Ok(Hunt {
            layouts: layouts(&self.written()?),
            places: store::read(&self.data.join("places.json"))?.unwrap_or_default(),
            unread: self.unread()?,
            fights: self.games.join("battle.json").exists(),
            drops: store::read(&self.games.join("drops.json"))?,
        })
    }

    /// Cosa cercare e dove, dai dati salvati.
    pub fn wanted_pieces(&self) -> Result<(Inventory, Wanted), String> {
        let profile = self.profile()?;
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun pezzo letto: prima serve una lettura")?;
        let catalog = self.settled_catalog(&profile, &inventory)?;
        let (ground, choices) = (self.ground()?, self.choices()?);
        let wanted = self.hunted(&ground.data(&profile, &catalog, &inventory, &choices))?;
        Ok((inventory, wanted))
    }

    pub(crate) fn hunted(&self, data: &Data) -> Result<Wanted, String> {
        let (hunt, others) = (self.hunt()?, Others::default());
        let (limits, today) = (self.limits(data.profile)?, self.today(data.profile)?);
        let means = Means { limits: &limits, today: &today, others: &others };
        Ok(hunt.search(data.profile, data.catalog, data.inventory).wanted(data, &means, &teams::chosen(&self.teams()?, data.choices)))
    }

    /// Lo stesso, da leggere, di tutti o dei nominati. Chi non ha niente da cercare non compare, se non l'si è chiesto.
    pub fn tell_needs(&self, names: &[&str]) -> Result<String, String> {
        let profile = self.profile()?;
        let (inventory, mut wanted) = self.wanted_pieces()?;
        let asked = names.iter().map(|n| role(&inventory, n)).collect::<Result<Vec<_>, _>>()?;
        if !asked.is_empty() {
            wanted.queue.rows.retain(|r| asked.contains(&r.role));
            wanted.queue.unsure.retain(|(id, _)| asked.contains(id));
            wanted.tries.retain(|(id, _)| asked.contains(id));
            wanted.aside.retain(|r| asked.contains(&r.role));
            wanted.tips.retain(|t| t.roles.iter().any(|r| asked.contains(r)));
        }
        let mut out = String::new();
        tell(&mut out, &profile, &inventory, &wanted);
        for id in asked.iter().filter(|id| !wanted.queue.rows.iter().any(|r| r.role == **id) && !wanted.queue.unsure.iter().any(|u| u.0 == **id)) {
            let _ = writeln!(out, "{}: niente da farmare", named(&inventory, id));
        }
        Ok(if out.is_empty() { "niente da farmare".into() } else { out.trim_end().into() })
    }

    /// I pezzi fotografati e non capiti. `None` = l'inventario non è mai stato letto dalle foto, quindi non si sa se è tutto.
    fn unread(&self) -> Result<Option<Vec<Unread>>, String> {
        let path = self.data.join("shelf.json");
        if !path.exists() {
            return Ok(None);
        }
        let (sheets, screens): (Vec<Sheet>, _) = (json(&path)?, self.shelf()?);
        let gear: Vec<&str> = screens.pages.iter().filter(|p| matches!(p.kind, Kind::Gear)).map(|p| p.id.as_str()).collect();
        if !gear.iter().all(|page| sheets.iter().any(|s| s.page == *page)) {
            return Ok(None);
        }
        Ok(Some(sheets.iter().filter(|s| s.item.is_none() && gear.contains(&s.page.as_str())).map(|s| Unread { sets: candidates(&s.doubts) }).collect()))
    }
}

/// I set fra cui la lettura era incerta. Un dubbio è salvato come testo, e il suo elenco di nomi si rilegge come JSON.
fn candidates(doubts: &[String]) -> Vec<String> {
    let list = |d: &String| serde_json::from_str(d.strip_prefix("Ambiguous { field: Set, candidates: ")?.strip_suffix(" }")?).ok();
    doubts.iter().find_map(list).unwrap_or_default()
}

/// Il consiglio, le righe in ordine, di chi non si può dire, e a che punto sono i tentativi.
pub(crate) fn tell(out: &mut String, profile: &GameProfile, inventory: &Inventory, wanted: &Wanted) {
    let names = |ids: &[String]| ids.iter().map(|id| named(inventory, id)).collect::<Vec<_>>().join(", ");
    if !wanted.tips.is_empty() {
        title(out, "Quale set farmare, dal primo");
    }
    for (n, t) in (1..).zip(&wanted.tips) {
        let place = t.place.as_ref().map_or("luogo non noto".into(), place_line);
        let mates = if t.mates.is_empty() { String::new() } else { format!("; in team con loro: {}{}", names(&t.mates[..t.mates.len().min(5)]), if t.mates.len() > 5 { format!(" e altri {}", t.mates.len() - 5) } else { String::new() }) };
        let _ = writeln!(out, "{n}. {}: serve a {}{mates}\n   dove: {place}", if t.sets.is_empty() { "qualunque set".into() } else { t.sets.join(" e ") }, names(&t.roles));
    }
    if !wanted.queue.rows.is_empty() {
        title(out, "Pezzi da cercare");
    }
    for row in &wanted.queue.rows {
        let _ = writeln!(out, "{}. {}: {}", row.rank.unwrap_or_default(), named(inventory, &row.role), line(profile, row));
    }
    for (id, why) in &wanted.queue.unsure {
        let _ = writeln!(out, "- {}: non lo so, {why}", named(inventory, id));
    }
    if !wanted.aside.is_empty() {
        title(out, "Messi da parte da te, fuori dal consiglio");
    }
    for row in &wanted.aside {
        let _ = writeln!(out, "- {}: {}", named(inventory, &row.role), line(profile, row));
    }
    if !wanted.tries.is_empty() {
        title(out, "Tentativi coi pezzi che ci sono");
    }
    for (id, tries) in &wanted.tries {
        let _ = writeln!(out, "- {}: {}", named(inventory, id), tries_line(profile, tries));
    }
}

/// Staccato dall'elenco di prima: nel rapporto, altrimenti, ne sarebbe l'ultima riga.
fn title(out: &mut String, text: &str) {
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }
    let _ = writeln!(out, "{text}:\n");
}

/// A che punto sono i tentativi di uno, in una frase.
pub fn tries_line(profile: &GameProfile, tries: &Tries) -> String {
    let all = |keys: &[String]| keys.iter().map(|k| profile.label(k)).collect::<Vec<_>>().join(", ");
    match tries {
        Tries::Open { unread, .. } if unread.is_empty() => "si può provare".into(),
        Tries::Open { unread, .. } => format!("si può provare; non so se bastano i materiali, mai letti: {}", all(unread)),
        Tries::Stopped { pieces, needs, limits, stock } => {
            let why = match (limits, stock) {
                (true, true) => "fermo per i limiti di spesa e per i materiali",
                (true, false) => "fermo per i limiti di spesa",
                _ => "fermo per i materiali",
            };
            let cost = needs.cost.iter().map(|(k, v)| format!("{} {v}", profile.label(k))).collect::<Vec<_>>().join(", ");
            format!("{why}: {} ancora da provare, {} in media {cost}", if *pieces == 1 { "c'è un pezzo".into() } else { format!("ci sono {pieces} pezzi") }, if *pieces == 1 { "serve" } else { "servono" })
        }
        Tries::Nothing { chance, rows } => format!("niente da provare, coi pezzi che ci sono riesce {:.1}%{}", chance * 100.0, if rows.is_empty() { "; non so quale pezzo nuovo aiuterebbe" } else { "" }),
        Tries::Impossible(_) => "impossibile anche coi pezzi perfetti: cercarne altri non serve, va cambiata la richiesta".into(),
        Tries::Unknown(why) => format!("non lo so, {why}"),
    }
}

fn line(profile: &GameProfile, n: &Need) -> String {
    let or = |all: &[String], none: &str| if all.is_empty() { none.to_owned() } else { all.join(" o ") };
    let mains: Vec<String> = n.mains.iter().map(|m| profile.stats.iter().find(|s| s.id == *m).and_then(|s| s.names.first()).unwrap_or(m).clone()).collect();
    let mut out = format!("{} × {}, {}, {}, principale {}\n   perché: {}\n   lo chiede: {}", n.count, or(&n.names, "una specie qualsiasi"), profile.label(&n.slot), or(&n.sets, "un set qualsiasi"), or(&mains, "qualsiasi"), n.because, n.source);
    for p in &n.places {
        let _ = write!(out, "\n   dove: {}", place_line(p));
    }
    if n.places.is_empty() {
        out.push_str("\n   dove: luogo non noto");
    }
    out
}

/// Quanto ci vuole in media, e quanto fidarsene.
fn yield_line(y: &Yield) -> String {
    let span = |[low, high]: [f64; 2], show: fn(f64) -> String| {
        let (low, high) = (show(low), show(high));
        if low == high { low } else { format!("{low}-{high}") }
    };
    let what = match y.until {
        Until::First => "per il primo pezzo che serve in media",
        Until::Found => "in media ci vogliono",
        Until::Reached => "per un pezzo nuovo che basti in media almeno",
        Until::Kind => "un pezzo del tipo giusto, che da solo non basta, in media ogni",
    };
    let trust = match (y.trust.estimate, y.trust.verified) {
        (true, _) => " (stima: rese non verificate nel gioco)",
        (false, false) => " (rese non verificate nel gioco)",
        (false, true) => "",
    };
    format!("; {what} {} giri, {} energia{trust}", span(y.runs, |v| decimal(v, 1)), span(y.energy, |v| grouped(v.round() as u64)))
}

/// Un luogo in una riga: cos'è, chi ci combatte, la fonte, se si è visto davvero e quanto ci vuole.
pub fn place_line(p: &Place) -> String {
    let kind = match p.kind { PlaceKind::Domain => "dominio", PlaceKind::World => "nel mondo" };
    let who = match p.play { Play::Auto => "combatte Ludus", Play::Owner => "serve chi gioca" };
    let energy = p.energy.map_or(String::new(), |e| format!(", {e} energia"));
    let seen = if p.verified { "visto nel gioco" } else { "da confermare nel gioco" };
    let wait = p.yields.as_ref().map_or(String::new(), yield_line);
    format!("{} ({kind}{energy}, {who}), fonte {}, {seen}{wait}", p.name, p.source)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Il testo vero del dubbio, com'è scritto in `shelf.json`: se la sua forma cambia, qui si vede.
    #[test]
    fn the_sets_of_an_unread_piece_come_from_its_doubt() {
        let doubt = ludus_gear::read::Doubt::Ambiguous { field: ludus_gear::read::Field::Set, candidates: vec!["A".into(), "B's \"C\"".into()] };
        assert_eq!(candidates(&["altro".into(), format!("{doubt:?}")]), ["A", "B's \"C\""]);
        assert!(candidates(&["SubCount { read: 0, expected: 5 }".into()]).is_empty());
    }
}
