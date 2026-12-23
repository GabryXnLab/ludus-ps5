//! Token per dispositivo: sul disco solo l'hash SHA-256, mai il token (ARCHITETTURA §14).

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub type Hash = [u8; 32];

/// `$LUDUS_GATEWAY_TOKENS`, altrimenti `~/.config/ludus/gateway-tokens.json`.
pub fn default_path() -> PathBuf {
    if let Some(p) = std::env::var_os("LUDUS_GATEWAY_TOKENS") {
        return PathBuf::from(p);
    }
    // Windows non definisce `HOME`: lì la cartella dell'utente è `USERPROFILE`.
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_else(|| "/".into());
    PathBuf::from(home).join(".config/ludus/gateway-tokens.json")
}

pub fn hash(token: &str) -> Hash {
    Sha256::digest(token.as_bytes()).into()
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(s: &str) -> Option<Hash> {
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// Senza uscita anticipata sul primo byte diverso.
fn ct_eq(a: &Hash, b: &Hash) -> bool {
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[derive(Default)]
pub struct Tokens(BTreeMap<String, Hash>);

impl Tokens {
    /// Un file assente è un elenco vuoto (nessun dispositivo autorizzato); un file illeggibile
    /// o malformato è un errore, non un elenco vuoto.
    pub fn load(path: &Path) -> io::Result<Self> {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let raw: BTreeMap<String, String> = serde_json::from_str(&text)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {e}", path.display())))?;
        let mut map = BTreeMap::new();
        for (name, hex) in raw {
            let h = from_hex(&hex)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, format!("{}: hash non valido per {name}", path.display())))?;
            map.insert(name, h);
        }
        Ok(Tokens(map))
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let raw: BTreeMap<&String, String> = self.0.iter().map(|(n, h)| (n, to_hex(h))).collect();
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(&raw).expect("mappa di stringhe") + "\n")?;
        // Su Windows non c'è il modo 0600: il file (solo hash) eredita i permessi della cartella dell'utente.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&tmp, path)
    }

    /// Nome del dispositivo a cui appartiene il token. Scorre sempre tutte le voci.
    pub fn check(&self, token: &str) -> Option<&str> {
        let h = hash(token);
        let mut found = None;
        for (name, stored) in &self.0 {
            if ct_eq(&h, stored) {
                found = Some(name.as_str());
            }
        }
        found
    }

    pub fn insert(&mut self, name: &str, token: &str) {
        self.0.insert(name.to_string(), hash(token));
    }

    pub fn contains(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }
}

pub fn generate() -> String {
    to_hex(&rand::random::<[u8; 32]>())
}
