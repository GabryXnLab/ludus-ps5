//! Tetto ai riposi della PS5 chiesti da `down`: la console è vera e del proprietario, e il 2026-10-31
//! una misura di cancello l'ha mandata a riposo e risvegliata 10 volte in pochi minuti. Limitare i
//! riposi basta: senza riposo `up` non ha niente da svegliare. Lo storico sta su file perché un
//! riavvio di `ludusd` non deve azzerare il tetto.

use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Distanza minima fra due riposi.
pub const MIN_GAP_S: u64 = 30 * 60;
/// Riposi al massimo nelle ultime 24 ore.
pub const MAX_PER_DAY: usize = 6;
const DAY_S: u64 = 24 * 3600;

pub fn default_path() -> PathBuf {
    if let Some(p) = std::env::var_os("LUDUS_POWER_LOG") {
        return PathBuf::from(p);
    }
    let base = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| {
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".local/state")
    });
    base.join("ludus/power.log")
}

/// `Err` con il motivo se un riposo adesso supererebbe il tetto.
pub fn check(history: &[u64], now: u64) -> Result<(), String> {
    // Distanza assoluta: con l'orologio tornato indietro un riposo appena annotato risulta nel futuro, ma c'è stato.
    if let Some(gap) = history.iter().map(|t| t.abs_diff(now)).min() {
        if gap < MIN_GAP_S {
            return Err(format!("ultimo riposo {} min fa, il minimo è {} min", gap / 60, MIN_GAP_S / 60));
        }
    }
    let recent = history.iter().filter(|t| t.abs_diff(now) < DAY_S).count();
    if recent >= MAX_PER_DAY {
        return Err(format!("{recent} riposi nelle ultime 24 ore, il tetto è {MAX_PER_DAY}"));
    }
    Ok(())
}

/// Storico dei riposi, un timestamp Unix per riga. File assente = nessun riposo; file illeggibile o
/// rovinato = errore, non «vuoto» (regola 1 di CLAUDE.md): nel dubbio il riposo non si chiede.
pub fn load(path: &Path) -> Result<Vec<u64>, String> {
    match std::fs::read_to_string(path) {
        Ok(s) => s
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.trim().parse::<u64>().map_err(|_| format!("{}: riga non valida «{l}»", path.display())))
            .collect(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

pub fn append(path: &Path, t: u64) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut f = std::fs::OpenOptions::new().create(true).read(true).append(true).open(path)?;
    // Una riga rimasta senza a capo si fonderebbe con questa in un numero solo, lontano nel futuro: due riposi persi.
    let mut last = *b"\n";
    if f.seek(SeekFrom::End(0))? > 0 {
        f.seek(SeekFrom::End(-1))?;
        f.read_exact(&mut last)?;
    }
    let newline = if last == *b"\n" { "" } else { "\n" };
    f.write_all(format!("{newline}{t}\n").as_bytes())
}

/// Si consulta prima di chiedere il riposo e si annota subito: anche un riposo poi non visto conta.
pub fn reserve(path: &Path, now: u64) -> Result<(), String> {
    check(&load(path)?, now)?;
    append(path, now).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: u64 = 1_800_000_000;

    #[test]
    fn first_sleep_is_allowed() {
        assert!(check(&[], T).is_ok());
    }

    #[test]
    fn sleep_too_soon_is_refused() {
        assert!(check(&[T - 10 * 60], T).is_err());
        assert!(check(&[T - MIN_GAP_S], T).is_ok());
    }

    #[test]
    fn daily_cap() {
        let full: Vec<u64> = (1..=MAX_PER_DAY as u64).map(|i| T - i * 3600).collect();
        assert!(check(&full, T).is_err());
        let old: Vec<u64> = full.iter().map(|t| t - DAY_S).collect();
        assert!(check(&old, T).is_ok());
    }

    #[test]
    fn missing_file_is_empty_but_garbage_is_an_error() {
        let dir = std::env::temp_dir().join(format!("ludus-power-{}", std::process::id()));
        let p = dir.join("power.log");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load(&p).unwrap(), Vec::<u64>::new());
        assert!(reserve(&p, T).is_ok());
        assert!(reserve(&p, T + 60).is_err());
        assert_eq!(load(&p).unwrap(), vec![T]);
        std::fs::write(&p, "abc\n").unwrap();
        assert!(load(&p).is_err());
        assert!(reserve(&p, T + DAY_S).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn clock_moved_back_does_not_lift_the_cap() {
        assert!(check(&[T + 10 * 60], T).is_err(), "riposo annotato 10 minuti «nel futuro»");
        let full: Vec<u64> = (1..=MAX_PER_DAY as u64).map(|i| T + i * 3600).collect();
        assert!(check(&full, T).is_err());
        assert!(check(&[T + 2 * DAY_S], T).is_ok(), "oltre un giorno non dice più niente");
    }

    #[test]
    fn a_line_cut_before_its_newline_does_not_swallow_the_next_sleep() {
        let dir = std::env::temp_dir().join(format!("ludus-power-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("power.log");
        // Processo ucciso fra il numero e l'a capo.
        std::fs::write(&p, T.to_string()).unwrap();
        reserve(&p, T + MIN_GAP_S).unwrap();
        assert_eq!(load(&p).unwrap(), vec![T, T + MIN_GAP_S]);
        assert!(reserve(&p, T + MIN_GAP_S + 60).is_err(), "riposo a un minuto dal precedente");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
