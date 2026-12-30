//! Personaggi ed equipaggiamento (Echo, relic, dischi…) di un gioco qualsiasi. Qui non c'è nessun gioco: tutto ciò
//! che cambia da un gioco all'altro sta nel [`GameProfile`] (`games/<gioco>/profile.json`), che un agente può
//! scrivere da solo e che [`GameProfile::validate`] controlla prima dell'uso.

pub mod advice;
pub mod catalog;
pub mod cost;
pub mod goal;
pub mod labels;
pub mod model;
pub mod profile;
pub mod read;
pub mod score;
pub mod store;
pub mod upgrade;

pub use catalog::Catalog;
pub use model::{Gear, Inventory, Role, RoleGuide, Sub};
pub use profile::GameProfile;
