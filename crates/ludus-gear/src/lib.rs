//! Personaggi ed equipaggiamento (Echo, relic, dischi…) di un gioco qualsiasi. Qui non c'è nessun gioco: tutto ciò
//! che cambia da un gioco all'altro sta nel [`GameProfile`] (`games/<gioco>/profile.json`), che un agente può
//! scrivere da solo e che [`GameProfile::validate`] controlla prima dell'uso.

pub mod advice;
pub mod aim;
pub mod aims;
pub mod build;
pub mod catalog;
pub mod choices;
pub mod cost;
pub mod counsel;
mod draw;
pub mod derive;
pub mod effect;
pub mod farm;
pub mod floors;
pub mod forecast;
pub mod goal;
pub mod improve;
pub mod labels;
pub mod lift;
pub mod limits;
pub mod luck;
pub mod model;
pub mod need;
pub mod odds;
pub mod partial;
pub mod pins;
pub mod profile;
pub mod prospects;
pub mod queue;
pub mod raise;
pub mod report;
pub mod read;
mod reach;
pub mod score;
pub mod search;
pub mod several;
pub mod store;
pub mod swaps;
pub mod teams;
pub mod total;
pub mod tries;
pub mod tuning;
pub mod upgrade;
pub mod wanted;
pub mod weigh;
pub mod words;
pub mod yields;

pub use catalog::Catalog;
pub use choices::{Book, Choices};
pub use model::{Gear, Inventory, Role, RoleGuide, Sub, Weapon};
pub use profile::GameProfile;
