//! I fogli già letti di una lettura non ancora finita. Si scrivevano tutti alla fine: l'1/1 un lettore muto dopo 17 minuti li ha
//! buttati via.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::files::Sheet;

/// Una riga del file: il foglio e la data della foto da cui viene. Un'altra data è un'altra foto.
#[derive(Serialize, Deserialize)]
struct Line {
    taken: SystemTime,
    sheet: Sheet,
}

pub(crate) struct Partial {
    path: PathBuf,
    known: BTreeMap<(String, usize), Line>,
    file: Mutex<std::fs::File>,
}

impl Partial {
    /// Riprende il file di `path`; con `again` ricomincia. L'ultima riga può essere a metà: quella foto si rilegge.
    pub(crate) fn open(path: &Path, again: bool) -> Result<Self, String> {
        let old = match std::fs::read_to_string(path) {
            Ok(old) if !again => old,
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{}: {e}", path.display())),
            _ => String::new(),
        };
        let known: BTreeMap<_, _> = old.lines().filter_map(|l| serde_json::from_str::<Line>(l).ok()).map(|l| ((l.sheet.page.clone(), l.sheet.n), l)).collect();
        // Riscritto, così una riga a metà non si attacca alla prossima.
        let mut file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        for line in known.values() {
            append(&mut file, line)?;
        }
        Ok(Self { path: path.to_owned(), known, file: Mutex::new(file) })
    }

    pub(crate) fn get(&self, page: &str, n: usize, taken: SystemTime) -> Option<&Sheet> {
        self.known.get(&(page.to_owned(), n)).filter(|l| l.taken == taken && l.sheet.doubts.is_empty()).map(|l| &l.sheet)
    }

    pub(crate) fn add(&self, taken: SystemTime, sheet: &Sheet) -> Result<(), String> {
        let mut file = self.file.lock().map_err(|e| e.to_string())?;
        append(&mut file, &Line { taken, sheet: sheet.clone() })
    }

    /// Finita la lettura non serve più.
    pub(crate) fn close(self) -> Result<(), String> {
        std::fs::remove_file(&self.path).map_err(|e| format!("{}: {e}", self.path.display()))
    }
}

fn append(file: &mut std::fs::File, line: &Line) -> Result<(), String> {
    let mut text = serde_json::to_string(line).map_err(|e| e.to_string())?;
    text.push('\n');
    file.write_all(text.as_bytes()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stopped_reading_goes_on_from_what_it_had() {
        let path = std::env::temp_dir().join(format!("ludus-test-{}-partial.jsonl", std::process::id()));
        let taken = SystemTime::UNIX_EPOCH + std::time::Duration::from_nanos(1_500_000_001);
        let sheet = |n, doubts: &[&str]| Sheet { page: "discs".into(), n, item: None, doubts: doubts.iter().map(|d| (*d).to_owned()).collect(), same: false };
        let first = Partial::open(&path, false).unwrap();
        first.add(taken, &sheet(3, &[])).unwrap();
        first.add(taken, &sheet(4, &["posto non letto"])).unwrap();
        drop(first);
        // Fermata mentre scriveva.
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"{\"taken\":{\"se").unwrap();

        let next = Partial::open(&path, false).unwrap();
        next.add(taken, &sheet(5, &[])).unwrap();
        drop(next);
        let next = Partial::open(&path, false).unwrap();
        assert!([3, 5].iter().all(|n| next.get("discs", *n, taken).is_some()));
        assert!(next.get("discs", 4, taken).is_none(), "un dubbio si rilegge");
        assert!(next.get("discs", 3, taken + std::time::Duration::from_secs(1)).is_none(), "la foto è stata rifatta");
        drop(next);
        assert!(Partial::open(&path, true).unwrap().get("discs", 3, taken).is_none());
        Partial::open(&path, false).unwrap().close().unwrap();
        assert!(!path.exists());
    }
}
