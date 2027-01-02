//! La memoria fra una sessione e l'altra: file JSON, uno per cosa e per gioco.

use std::path::Path;

pub use ludus_settings::store::{read, write};

use crate::model::Inventory;

pub fn load(path: &Path) -> Result<Option<Inventory>, String> {
    read(path)
}

pub fn save(path: &Path, inventory: &Inventory) -> Result<(), String> {
    write(path, inventory)
}
