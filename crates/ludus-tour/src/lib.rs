//! Il giro delle schermate di un gioco: quali tasti, quali zone leggere, e i dati che ne escono. Nessun gioco è
//! nominato: percorsi e zone sono dati ([`Screens`]), la console è dietro [`Console`].

mod album;
mod battle;
mod databank;
mod faces;
mod files;
mod kept;
mod planfill;
mod plans;
mod relabel;
mod roster;
mod live;
mod ludusd;
mod screens;
mod shelf;
mod sheet;
mod stock;
mod tag;
mod tour;

pub use album::{Album, AlbumScreens, Photo};
pub use battle::{spent, Battle, BattleScreens, Fight};
pub use databank::{Listed, PlanScreens, Survey};
pub use faces::Faces;
pub use files::{Files, Reading, Sheet};
pub use kept::{astray, Kept};
pub use live::Live;
pub use ludusd::Ludusd;
pub use planfill::{Cell, Editor, Mark};
pub use plans::{plans, Count, SetPlan};
pub use relabel::{absorb, unlabeled, Known, Lap, Visit};
pub use roster::{join, SOMEONE};
pub use screens::{GearScreens, Place, Press, RarityColor, Screens, Zone};
pub use shelf::{print_of, Grid, Kind, Page, ShelfScreens, Shot, Walk, Wearers};
pub use sheet::{sheet, Item, Strip};
pub use stock::{arrow, Ask, Stock};
pub use tag::{Outcome, Rule, Tagged};
pub use tour::{merge, rarity, Console, RoleReport, Slot, Tour};
