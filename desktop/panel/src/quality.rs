//! Quanto valgono i pezzi e quanta fortuna c'è stata: due numeri distinti, per pezzo e per personaggio, e la classifica di tutti.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use ludus_gear::luck::{Fortune, Luck, Untold};
use ludus_gear::{Inventory, advice};

use crate::state::{Game, points};

/// Cosa vuol dire il numero della fortuna, da mettere accanto a dove si legge.
pub const MEANING: &str = "Fortuna: su 100 pezzi fatti allo stesso modo (stessa rarità, livello e statistica principale), quanti sarebbero usciti peggio per chi lo indossa. \
    50 è nella norma. Set e principale sbagliati abbassano il punteggio, non la fortuna.";

/// Da aggiungere a [`MEANING`] dove ci sono pezzi liberi: scelto il personaggio a cui servono di più, 50 non è più la norma.
pub const FREE_MEANING: &str = "Di un pezzo libero si guarda il personaggio a cui serve di più, non uno a caso: per questo lì la fortuna è quasi sempre alta.";

/// Una fortuna da mostrare, o il motivo per cui non c'è.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LuckView {
    /// 0-100.
    pub points: Option<f64>,
    pub why: Option<&'static str>,
}

/// Di chi non ha una guida non si sa quali secondarie gli servano.
pub(crate) const NO_GUIDE: LuckView = LuckView { points: None, why: Some("Nessuna guida dice quali secondarie gli servono.") };

const NOTHING_WORN: LuckView = LuckView { points: None, why: Some("Non risulta nessun pezzo indossato.") };

impl LuckView {
    fn new(luck: Luck) -> Self {
        let Err(untold) = luck else { return Self { points: luck.ok(), why: None } };
        let why = match untold {
            Untold::Odds => "Di questa rarità non si sanno le probabilità delle secondarie.",
            Untold::Guide => return NO_GUIDE,
            Untold::Undrawn => "Non è ancora uscita nessuna secondaria.",
            Untold::Subs => "Mancano delle secondarie: non lette, o non ancora sbloccate.",
        };
        Self { points: None, why: Some(why) }
    }

    /// Il numero, o «—».
    pub fn text(&self) -> String {
        points(self.points)
    }
}

/// Un pezzo della classifica.
#[derive(Clone, Debug, PartialEq)]
pub struct RankRow {
    pub id: String,
    pub name: String,
    pub slot: String,
    pub set: String,
    pub level: u32,
    /// Chi lo indossa; di uno libero, il personaggio posseduto a cui serve di più.
    pub role: String,
    pub role_name: String,
    pub worn: bool,
    /// 0-100, per `role`.
    pub score: f64,
    pub luck: LuckView,
    /// Il peggiore fra quelli che indossa `role`: il primo da sostituire.
    pub first: bool,
    /// Sta nel posto principale senza essere il pezzo giusto: per questo il punteggio è basso.
    pub stopgap: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Which {
    #[default]
    Worn,
    Free,
    All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    #[default]
    Score,
    Luck,
}

#[derive(Clone, Debug, Default)]
pub struct Quality {
    /// I pezzi con un punteggio, dal peggiore.
    rows: Vec<RankRow>,
    /// Pezzi con almeno una secondaria a cui nessuna guida sa dare un punteggio.
    pub unjudged: usize,
    /// Pezzi senza secondarie, fuori dalla classifica.
    pub blank: usize,
    /// Da dove vengono le probabilità; vuoto = il gioco non ne ha e nessuna fortuna si può dire.
    pub sources: Vec<String>,
    /// (personaggio, modalità) → la sua, coi pezzi che indossa.
    people: BTreeMap<(String, String), LuckView>,
    /// (personaggio, modalità) → id del pezzo → la sua.
    pieces: BTreeMap<(String, String), BTreeMap<String, LuckView>>,
}

impl Quality {
    /// La classifica. Chi non ha una fortuna va in fondo da qualunque parte si parta.
    pub fn ranking(&self, which: Which, by: By, best_first: bool) -> Vec<&RankRow> {
        let wanted = |r: &&RankRow| match which {
            Which::Worn => r.worn,
            Which::Free => !r.worn,
            Which::All => true,
        };
        let mut rows: Vec<&RankRow> = self.rows.iter().filter(wanted).collect();
        let turn = |o: Ordering| if best_first { o.reverse() } else { o };
        rows.sort_by(|a, b| match by {
            By::Score => turn(a.score.total_cmp(&b.score)),
            By::Luck => match (a.luck.points, b.luck.points) {
                (Some(x), Some(y)) => turn(x.total_cmp(&y)),
                (x, y) => y.is_some().cmp(&x.is_some()),
            },
        });
        rows
    }

    /// Il primo pezzo da sostituire a un personaggio, nella modalità in uso.
    pub fn weakest_of(&self, role: &str) -> Option<&RankRow> {
        self.rows.iter().find(|r| r.first && r.role == role)
    }

    pub fn of_role(&self, role: &str, mode: &str) -> LuckView {
        self.people.get(&(role.to_owned(), mode.to_owned())).copied().unwrap_or(NO_GUIDE)
    }

    pub(crate) fn of_piece(&self, role: &str, mode: &str, gear: &str) -> LuckView {
        let own = self.pieces.get(&(role.to_owned(), mode.to_owned())).and_then(|p| p.get(gear));
        own.copied().unwrap_or(NO_GUIDE)
    }
}

impl Game {
    /// Dopo le proposte: si misurano anche i pezzi che propongono.
    pub(crate) fn measure(&self, inventory: &Inventory) -> Quality {
        let (profile, guides) = (&self.data.profile, self.guides());
        let mut fortune = Fortune::new(profile);
        let (mut people, mut pieces) = (BTreeMap::new(), BTreeMap::new());
        for guide in guides.iter().filter(|g| inventory.roles.iter().any(|r| r.id == g.role)) {
            let worn: Vec<_> = inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&guide.role)).collect();
            let found = fortune.role(guide, &worn);
            let key = (guide.role.clone(), guide.mode.clone());
            let mut own: BTreeMap<String, LuckView> = found.pieces.into_iter().map(|(id, luck)| (id, LuckView::new(luck))).collect();
            let picks = self.proposals.iter().filter(|p| p.role == guide.role && p.mode == guide.mode).flat_map(|p| &p.picks);
            for id in picks.filter_map(|p| p.gear.as_ref()) {
                if let Some(gear) = inventory.gear.iter().find(|g| &g.id == id && !own.contains_key(id)) {
                    own.insert(id.clone(), LuckView::new(fortune.gear(guide, gear)));
                }
            }
            people.insert(key.clone(), if worn.is_empty() { NOTHING_WORN } else { LuckView::new(found.total) });
            pieces.insert(key, own);
        }

        let gear: BTreeMap<&str, &ludus_gear::Gear> = inventory.gear.iter().map(|g| (g.id.as_str(), g)).collect();
        let row = |gear: &ludus_gear::Gear, role: &str, score, luck| RankRow {
            id: gear.id.clone(),
            name: gear.name.clone(),
            slot: self.label(&gear.slot),
            set: gear.set.clone(),
            level: gear.level,
            role: role.to_owned(),
            role_name: self.role_name(role),
            worn: gear.equipped_by.is_some(),
            score,
            luck,
            first: false,
            stopgap: false,
        };
        let mut rows = Vec::new();
        let mut met = std::collections::BTreeSet::new();
        for weak in advice::weakest(profile, guides, &inventory.gear) {
            let mode = guides.iter().find(|g| g.role == weak.role).map(|g| g.mode.clone()).unwrap_or_default();
            let luck = pieces.get(&(weak.role.clone(), mode)).and_then(|p| p.get(&weak.gear)).copied();
            let (Some(gear), Some(luck)) = (gear.get(weak.gear.as_str()), luck) else { continue };
            rows.push(RankRow { first: met.insert(weak.role.clone()), stopgap: weak.stopgap, ..row(gear, &weak.role, weak.score, luck) });
        }
        for (gear, guide, score) in advice::spare(profile, guides, inventory) {
            rows.push(row(gear, &guide.role, score, LuckView::new(fortune.gear(guide, gear))));
        }
        rows.sort_by(|a, b| a.score.total_cmp(&b.score));
        let unjudged = inventory.gear.iter().filter(|g| !g.subs.is_empty()).count().saturating_sub(rows.iter().filter(|r| !gear[r.id.as_str()].subs.is_empty()).count());
        let blank = inventory.gear.len() - rows.len() - unjudged;
        let mut sources: Vec<String> = profile.rarities.iter().filter_map(|r| Some(r.odds.as_ref()?.source.clone())).collect();
        sources.dedup();
        Quality { rows, unjudged, blank, sources, people, pieces }
    }
}
