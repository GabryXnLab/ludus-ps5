//! Configurazione di `ludusd` da file JSON (percorso in `LUDUS_CONFIG`).

use std::path::{Path, PathBuf};

use serde::Deserialize;

const DEFAULT_WAKE_TIMEOUT_S: u64 = 120;
/// Un valore enorme («senza limite») farebbe traboccare la scadenza nel thread di `up`, dopo l'ok al client.
const MAX_WAKE_TIMEOUT_S: u64 = 24 * 3600;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LifeConfig {
    pub host: String,
    pub nick: String,
    /// File con la chiave di registrazione (in `secrets/`); non si legge né si logga qui.
    pub key_file: PathBuf,
    /// Comando base di chiaki-ng; se assente vale il default di `ludus-life` (Flatpak).
    #[serde(default)]
    pub chiaki_cmd: Option<Vec<String>>,
    #[serde(default)]
    pub passcode: Option<String>,
    #[serde(default)]
    pub wake_timeout_s: Option<u64>,
    /// Comando che chiede a chiaki-ng di mandare la PS5 a riposo (su ludus-pc `chiaki_ludus.sh --dormi`);
    /// se assente `down` chiude solo lo stream.
    #[serde(default)]
    pub sleep_cmd: Option<Vec<String>>,
    /// Storico dei riposi per il tetto di `power`; se assente vale `power::default_path()`.
    #[serde(default)]
    pub power_log: Option<PathBuf>,
}

impl LifeConfig {
    pub fn power_log(&self) -> PathBuf {
        self.power_log.clone().unwrap_or_else(crate::power::default_path)
    }

    pub fn wake_timeout(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.wake_timeout_s.unwrap_or(DEFAULT_WAKE_TIMEOUT_S).min(MAX_WAKE_TIMEOUT_S))
    }
}

pub fn default_path() -> PathBuf {
    if let Some(p) = std::env::var_os("LUDUS_CONFIG") {
        return PathBuf::from(p);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    home.join(".config/ludus/ludusd.json")
}

/// `Ok(None)` se il file non esiste (up/down risponderanno con errore); un file che c'è ma non si
/// legge o non è valido è un errore, non «assente».
pub fn load(path: &Path) -> Result<Option<LifeConfig>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    serde_json::from_str(&text).map(Some).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_huge_wake_timeout_does_not_overflow_the_deadline() {
        let cfg: LifeConfig = serde_json::from_str(r#"{"host":"h","nick":"n","key_file":"/k","wake_timeout_s":18446744073709551615}"#).unwrap();
        // ermetico: orologio solo per la somma che fa `wake_until_ready`
        assert!(std::time::Instant::now().checked_add(cfg.wake_timeout()).is_some());
    }
}
