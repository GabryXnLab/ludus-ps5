//! Registrazione della sessione: avvio, arresto, tetti di disco e rotazione.

use std::io;
use std::path::Path;
use std::sync::Mutex;

use ludus_proto::{EventKind, Reply};
use ludus_rec::{Config as RecConfig, Recorder};
use ludus_sense::audio;

use super::Daemon;

/// Video ridotto della registrazione (`LUDUS_REC_VIDEO=<L>x<A>@<fps>`). RGB non compresso: il predefinito 320x180@10
/// fa ~1,7 MB/s (~6 GB/ora), 640x360@30 ~21 MB/s e il tetto di sessione arriva in ~17 minuti.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecVideo {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

impl Default for RecVideo {
    fn default() -> Self {
        Self { width: 320, height: 180, fps: 10 }
    }
}

impl std::str::FromStr for RecVideo {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let within = |v: &str, max: u32| v.parse().ok().filter(|n| (1..=max).contains(n));
        s.split_once('@')
            .and_then(|(size, fps)| {
                let (w, h) = size.split_once('x')?;
                Some(Self { width: within(w, 1920)?, height: within(h, 1080)?, fps: within(fps, 60)? })
            })
            .ok_or(format!("«{s}»: atteso <L>x<A>@<fps>, al più 1920x1080@60"))
    }
}

/// Tetti di disco delle registrazioni (ARCHITETTURA §10): per sessione e per la cartella madre.
#[derive(Clone, Copy)]
pub struct RecLimits {
    pub session_bytes: u64,
    pub total_bytes: u64,
}

impl Default for RecLimits {
    fn default() -> Self {
        Self { session_bytes: 20 << 30, total_bytes: 50 << 30 }
    }
}

pub(super) struct Recording {
    pub(super) path: String,
    recorder: Recorder,
}

/// Applica `f` alla registrazione in corso; al primo errore la chiude (quanto scritto resta leggibile)
/// e ne restituisce il motivo.
pub(super) fn record(rec: &Mutex<Option<Recording>>, f: impl FnOnce(&mut Recorder) -> io::Result<()>) -> Option<String> {
    let mut guard = rec.lock().unwrap();
    let e = f(&mut guard.as_mut()?.recorder).err()?;
    let r = guard.take()?;
    let _ = r.recorder.finish();
    Some(format!("registrazione in {} interrotta: {e}", r.path))
}

impl Daemon {
    pub fn set_rec_limits(&self, limits: RecLimits) {
        *self.rec_limits.lock().unwrap() = limits;
    }

    /// Vale dalla prossima registrazione.
    pub fn set_rec_video(&self, video: RecVideo) {
        *self.rec_video.lock().unwrap() = video;
    }

    /// Una cartella che contiene già una sessione non si riusa: la registrazione la sovrascriverebbe.
    pub(super) fn rec_start(&self, id: u64, path: &str) -> Reply {
        self.rec_start_if(id, path, || true)
    }

    /// Se a fine avvio `wanted` è falso la registrazione si richiude, prima che ne parta un'altra: chi l'ha fermata
    /// durante la rotazione non poteva ancora trovarla.
    pub(super) fn rec_start_if(&self, id: u64, path: &str, wanted: impl Fn() -> bool) -> Reply {
        // La rotazione può cancellare decine di GB: col lock `rec` preso fermerebbe il mixer, che ci passa a ogni tick.
        let _starting = self.rec_starting.lock().unwrap();
        if let Some(r) = self.rec.lock().unwrap().as_ref() {
            return Reply::err(id, format!("rec: registrazione già in corso in {}", r.path));
        }
        if Path::new(path).join("meta.json").exists() {
            return Reply::err(id, format!("rec: {path} contiene già una sessione"));
        }
        let video = *self.rec_video.lock().unwrap();
        let cfg = RecConfig {
            clock: "ludusd_monotonic_ms".into(),
            start_ms: self.now_ms(),
            width: video.width,
            height: video.height,
            fps: video.fps,
            sample_rate: audio::RATE,
            channels: audio::CHANNELS,
        };
        let limits = *self.rec_limits.lock().unwrap();
        if let Some(parent) = Path::new(path).parent().filter(|p| !p.as_os_str().is_empty()) {
            match ludus_rec::rotate(parent, limits.total_bytes) {
                Ok(removed) => {
                    for p in removed {
                        eprintln!("ludusd: rotazione: cancellata la sessione {}", p.display());
                    }
                }
                Err(e) => eprintln!("ludusd: rotazione in {} non eseguita: {e}", parent.display()),
            }
        }
        match Recorder::start(Path::new(path), cfg) {
            Ok(recorder) => {
                let mut recorder = recorder.with_max_bytes(limits.session_bytes);
                // Il predefinito resta com'era; chi chiede una cadenza la vuole anche con arrivi irregolari.
                if video != RecVideo::default() {
                    recorder = recorder.with_steady_fps();
                }
                *self.rec.lock().unwrap() = Some(Recording { path: path.to_string(), recorder });
                if !wanted() {
                    self.rec_close(path);
                    return Reply::err(id, format!("rec: {path}: fermata durante l'avvio"));
                }
                Reply::ok(id)
            }
            Err(e) => Reply::err(id, format!("rec: {path}: {e}")),
        }
    }

    pub(super) fn rec_stop(&self, id: u64) -> Reply {
        // Durante la rotazione la registrazione chiesta non c'è ancora: si aspetta che parta, o resterebbe aperta.
        let _starting = self.rec_starting.lock().unwrap();
        let Some(r) = self.rec.lock().unwrap().take() else { return Reply::err(id, "rec_stop: nessuna registrazione in corso") };
        match r.recorder.finish() {
            Ok(()) => Reply::ok(id),
            Err(e) => Reply::err(id, format!("rec_stop: {}: {e}", r.path)),
        }
    }

    /// Chiude la registrazione in corso solo se è quella in `path`: `demo_stop` chiude la sua, non una di altri.
    pub(super) fn rec_close(&self, path: &str) {
        let r = self.rec.lock().unwrap().take_if(|r| r.path == path);
        if let Some(Err(e)) = r.map(|r| r.recorder.finish()) {
            self.emit(EventKind::Notif { text: format!("registrazione in {path} non chiusa: {e}") }, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use ludus_proto::Command;
    use super::super::test_support::call;

    #[test]
    fn rec_video_parses_or_says_why() {
        assert_eq!("640x360@30".parse(), Ok(RecVideo { width: 640, height: 360, fps: 30 }));
        assert_eq!("320x180@10".parse(), Ok(RecVideo::default()));
        for bad in ["", "640x360", "640@30", "0x360@30", "640x360@0", "640x360@61", "1921x1080@10", "640x360@30.5", "640X360@30", "-1x2@3"] {
            assert!(bad.parse::<RecVideo>().unwrap_err().contains("atteso"), "{bad}");
        }
    }

    #[test]
    fn rotation_does_not_hold_the_recording_lock() {
        let parent = std::env::temp_dir().join(format!("ludus-test-{}-rotlock", std::process::id()));
        let _ = std::fs::remove_dir_all(&parent);
        std::fs::create_dir_all(parent.join("lenta")).unwrap();
        // Una FIFO al posto di meta.json: la rotazione resta ferma in lettura finché il test non la chiude.
        let fifo = parent.join("lenta/meta.json");
        assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
        let d = Daemon::new();
        let t = thread::spawn({
            let (d, path) = (Arc::clone(&d), parent.join("nuova").display().to_string());
            move || call(&d, Command::Rec { path })
        });
        let writer = std::fs::OpenOptions::new().write(true).open(&fifo).unwrap();
        // Il mixer passa da `rec` a ogni tick: fermo qui, il pad resta com'era.
        let free = d.rec.try_lock().is_ok();
        drop(writer);
        assert!(t.join().unwrap().ok);
        assert!(call(&d, Command::RecStop).ok);
        let _ = std::fs::remove_dir_all(&parent);
        assert!(free, "la rotazione tiene il lock della registrazione");
    }

    #[test]
    fn rec_stop_during_the_rotation_closes_the_recording_that_is_starting() {
        let parent = std::env::temp_dir().join(format!("ludus-test-{}-recstoprot", std::process::id()));
        let _ = std::fs::remove_dir_all(&parent);
        std::fs::create_dir_all(parent.join("lenta")).unwrap();
        let fifo = parent.join("lenta/meta.json");
        assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
        let d = Daemon::new();
        let start = thread::spawn({
            let (d, path) = (Arc::clone(&d), parent.join("nuova").display().to_string());
            move || call(&d, Command::Rec { path })
        });
        let writer = std::fs::OpenOptions::new().write(true).open(&fifo).unwrap();
        let stop = thread::spawn({
            let d = Arc::clone(&d);
            move || call(&d, Command::RecStop)
        });
        thread::sleep(Duration::from_millis(100));
        drop(writer);
        assert!(start.join().unwrap().ok);
        let stopped = stop.join().unwrap();
        assert_eq!(d.status().rec, None, "registrazione aperta dopo rec_stop ({stopped:?})");
        assert!(stopped.ok, "{stopped:?}");
        assert!(ludus_rec::Replay::open(&parent.join("nuova")).is_ok());
        let _ = std::fs::remove_dir_all(&parent);
    }
}
