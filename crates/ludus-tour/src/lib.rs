//! Il giro delle schermate di un gioco: quali tasti, quali zone leggere, e i dati che ne escono. Nessun gioco è
//! nominato: percorsi e zone sono dati ([`Screens`]), la console è dietro [`Console`].

mod files;
mod live;
mod ludusd;
mod screens;
mod stock;
mod tag;
mod tour;

pub use files::{Files, Reading};
pub use live::Live;
pub use ludusd::Ludusd;
pub use screens::{GearScreens, Place, Press, RarityColor, Screens, Zone};
pub use stock::{arrow, Ask, Stock};
pub use tag::{Outcome, Rule, Tagged};
pub use tour::{merge, rarity, Console, RoleReport, Slot, Tour};
