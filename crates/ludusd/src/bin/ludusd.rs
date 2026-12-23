//! Demone in tempo reale (ARCHITETTURA §2).

use std::process::ExitCode;
#[cfg(unix)]
use std::sync::Arc;

#[cfg(not(unix))]
fn main() -> ExitCode {
    eprintln!("ludusd è solo Linux (uinput, evdev, socket Unix, chiaki-ng): vedi docs/WINDOWS.md");
    ExitCode::FAILURE
}

#[cfg(unix)]
use ludus_pad::{NullPad, UinputPad};
#[cfg(unix)]
use ludus_proto::socket_path;
#[cfg(unix)]
use ludus_sense::cascade::{OcrRoi, ProcessOcr};
#[cfg(unix)]
use ludus_sense::screens::Library;
#[cfg(unix)]
use ludusd::config;
#[cfg(unix)]
use ludusd::server::{bind, run, Daemon, RecLimits};

#[cfg(unix)]
fn main() -> ExitCode {
    let path = socket_path();
    let life_cfg = match config::load(&config::default_path()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("ludusd: configurazione: {e}");
            return ExitCode::FAILURE;
        }
    };
    let listener = match bind(&path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("ludusd: {e}");
            return ExitCode::FAILURE;
        }
    };
    // Solo su richiesta esplicita: la PS5 è vera, e su dev-server /dev/uinput non si apre.
    let daemon = if std::env::var("LUDUS_PAD").as_deref() == Ok("uinput") {
        match UinputPad::create() {
            Ok(pad) => Daemon::with_config(Box::new(pad), life_cfg),
            Err(e) => {
                eprintln!("ludusd: pad uinput non creato: {e}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        Daemon::with_config(Box::new(NullPad), life_cfg)
    };
    let mut limits = RecLimits::default();
    for (var, slot) in [("LUDUS_REC_SESSION_MAX_BYTES", &mut limits.session_bytes), ("LUDUS_REC_TOTAL_MAX_BYTES", &mut limits.total_bytes)] {
        if let Ok(v) = std::env::var(var) {
            match v.parse() {
                Ok(n) => *slot = n,
                Err(e) => {
                    eprintln!("ludusd: {var}: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
    }
    daemon.set_rec_limits(limits);
    if let Err(e) = attach_screens(&daemon) {
        eprintln!("ludusd: {e}");
        return ExitCode::FAILURE;
    }
    if let Err(e) = attach_sense(&daemon) {
        eprintln!("ludusd: {e}");
        return ExitCode::FAILURE;
    }
    if let Err(e) = attach_audio(&daemon) {
        eprintln!("ludusd: {e}");
        return ExitCode::FAILURE;
    }
    match ludusd::owner::Policy::from_env(std::env::var("LUDUS_OWNER").ok().as_deref()) {
        Ok(policy) => daemon.attach_owner(policy),
        Err(e) => {
            eprintln!("ludusd: {e}");
            return ExitCode::FAILURE;
        }
    }
    eprintln!("ludusd {} in ascolto su {}", env!("CARGO_PKG_VERSION"), path.display());
    match run(daemon, listener) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ludusd: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(unix)]
/// `LUDUS_SCREENS`: libreria delle schermate in JSON (`Library::save`) oppure una cartella con
/// `INDEX.json` e i PNG etichettati (come `fixtures/frames/`). Senza, nessun evento di schermata.
fn attach_screens(daemon: &Daemon) -> Result<(), String> {
    let Ok(path) = std::env::var("LUDUS_SCREENS") else { return Ok(()) };
    let path = std::path::Path::new(&path);
    let lib = if path.is_dir() {
        Library::from_fixtures(path).ok_or_else(|| format!("LUDUS_SCREENS: frame etichettati illeggibili in {}", path.display()))?
    } else {
        Library::load(path).map_err(|e| format!("LUDUS_SCREENS: {}: {e}", path.display()))?
    };
    // Solo wfrec cattura la finestra di chiaki-ng; le altre sorgenti (chiaki-tap) danno lo stream decodificato,
    // dove le viste chiaki.* non possono comparire: i pannelli scuri che somigliano loro sono unknown (regressione-30-1/t14).
    let lib = if std::env::var("LUDUS_SENSE").as_deref() == Ok("wfrec") { lib } else { lib.unknown_prefix("chiaki.") };
    eprintln!("ludusd: {} schermate da {}", lib.screens.len(), path.display());
    // `LUDUS_OCR`: cartella `harness` (uv, gruppo `ocr`). ROI in coordinate 1280x720: il centro per i
    // dialoghi di conferma e la fascia alta per il titolo, che decide la pagina delle Impostazioni.
    match std::env::var("LUDUS_OCR") {
        Ok(dir) if !dir.is_empty() => {
            let (title_roi, titles) = ludus_sense::cascade::ps5_settings_titles();
            let rois = vec![OcrRoi { name: "dialogo".into(), roi: [240, 120, 800, 480], screen: None }, title_roi];
            daemon.attach_screens_ocr(lib, ProcessOcr::harness(std::path::Path::new(&dir)), rois, Some(titles));
        }
        _ => daemon.attach_screens(lib),
    }
    Ok(())
}

#[cfg(unix)]
/// Percezione solo su richiesta: `LUDUS_SENSE=wfrec` (uscita headless `LUDUS`, 1280x720, 30 fps) oppure
/// `LUDUS_SENSE=cmd` con `LUDUS_SENSE_CMD` (eseguito da `sh -c`, frame BGRx su stdout) e `LUDUS_SENSE_SIZE=LxA`.
fn attach_sense(daemon: &Arc<Daemon>) -> Result<(), String> {
    let (width, height) = match std::env::var("LUDUS_SENSE_SIZE") {
        Ok(v) => v
            .split_once('x')
            .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
            .ok_or(format!("LUDUS_SENSE_SIZE non valida: {v} (atteso LxA)"))?,
        Err(_) => (1280, 720),
    };
    let command = match std::env::var("LUDUS_SENSE").as_deref() {
        Err(_) | Ok("") | Ok("off") => return Ok(()),
        Ok("wfrec") => ludus_sense::source::wfrec_command("LUDUS", 30),
        Ok("cmd") => {
            let cmd = std::env::var("LUDUS_SENSE_CMD").map_err(|_| "LUDUS_SENSE=cmd richiede LUDUS_SENSE_CMD".to_string())?;
            vec!["sh".to_string(), "-c".to_string(), cmd]
        }
        Ok(other) => return Err(format!("LUDUS_SENSE sconosciuto: {other} (wfrec | cmd | off)")),
    };
    daemon.attach_sense(ludus_sense::source::SourceConfig { command, width, height });
    Ok(())
}

#[cfg(unix)]
/// Audio per `rec` solo su richiesta: `LUDUS_AUDIO=pw` (monitor dell'uscita predefinita, o del sink
/// `LUDUS_AUDIO_TARGET`) oppure `LUDUS_AUDIO=cmd`
/// con `LUDUS_AUDIO_CMD` (eseguito da `sh -c`, PCM s16le stereo a 48 kHz su stdout).
fn attach_audio(daemon: &Daemon) -> Result<(), String> {
    let command = match std::env::var("LUDUS_AUDIO").as_deref() {
        Err(_) | Ok("") | Ok("off") => return Ok(()),
        Ok("pw") => ludus_sense::audio::pw_monitor_command(std::env::var("LUDUS_AUDIO_TARGET").ok().as_deref()),
        Ok("cmd") => {
            let cmd = std::env::var("LUDUS_AUDIO_CMD").map_err(|_| "LUDUS_AUDIO=cmd richiede LUDUS_AUDIO_CMD".to_string())?;
            vec!["sh".to_string(), "-c".to_string(), cmd]
        }
        Ok(other) => return Err(format!("LUDUS_AUDIO sconosciuto: {other} (pw | cmd | off)")),
    };
    daemon.attach_audio(command);
    Ok(())
}
