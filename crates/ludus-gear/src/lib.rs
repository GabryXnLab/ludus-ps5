//! Personaggi ed equipaggiamento (Echo, relic, dischi…) di un gioco qualsiasi. Qui non c'è nessun gioco: tutto ciò
//! che cambia da un gioco all'altro sta nel [`GameProfile`] (`games/<gioco>/profile.json`), che un agente può
//! scrivere da solo e che [`GameProfile::validate`] controlla prima dell'uso.

pub mod advice;
pub mod build;
pub mod catalog;
pub mod choices;
pub mod cost;
pub mod effect;
pub mod farm;
pub mod floors;
pub mod goal;
pub mod labels;
pub mod model;
pub mod profile;
pub mod read;
pub mod score;
pub mod store;
pub mod teams;
pub mod upgrade;
pub mod weigh;

pub use catalog::Catalog;
pub use choices::{Book, Choices};
pub use model::{Gear, Inventory, Role, RoleGuide, Sub, Weapon};
pub use profile::GameProfile;
