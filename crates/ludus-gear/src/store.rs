//! La memoria fra una sessione e l'altra: file JSON, uno per cosa e per gioco.

use std::io::{ErrorKind, Write};
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::model::Inventory;

pub fn load(path: &Path) -> Result<Option<Inventory>, String> {
    read(path)
}

pub fn save(path: &Path, inventory: &Inventory) -> Result<(), String> {
    write(path, inventory)
}

/// `Ok(None)` = mai salvato. Un file che c'è ma non si legge è un errore, non un file vuoto: sovrascriverlo cancellerebbe
/// ciò che conteneva.
pub fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map(Some).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Scrive accanto e rinomina: un'interruzione a metà lascia il file precedente.
pub fn write<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    let write = || -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(value)?)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    };
    write().map_err(|e| format!("{}: {e}", path.display()))
}
