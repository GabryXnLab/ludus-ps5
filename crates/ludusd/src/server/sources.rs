//! Sorgenti video e audio dello stream e `snap`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ludus_life::Clock;
use ludus_proto::Reply;
use ludus_sense::audio::AudioSource;
use ludus_sense::source::{FrameSource, SourceConfig};

use super::Daemon;
use super::recording::record;

const SCREEN_EVERY_MS: u64 = 90;
impl Daemon {
    /// Collega la sorgente video: ogni frame con un'immagine vale `mark_frame` per il supervisore dello
    /// stream; la vista quasi uniforme di chiaki-ng in connessione no (altrimenti `Up` prima del video).
    /// Se c'è una registrazione, il frame ci entra ridotto, col tempo di arrivo sull'orologio del mixer.
    pub fn attach_sense(self: &Arc<Self>, cfg: SourceConfig) {
        let (frames, clock) = (self.frames.clone(), Arc::clone(&self.clock));
        let (rec, started) = (Arc::clone(&self.rec), self.started);
        let daemon = Arc::downgrade(self);
        let last_screen_ms = AtomicU64::new(0);
        let (read_frames, read_clock) = (frames.clone(), Arc::clone(&clock));
        let on_read = move || read_frames.mark_read(read_clock.now());
        *self.sense.lock().unwrap() = Some(FrameSource::start_tapped(cfg, on_read, move |f| {
            frames.mark_processed(clock.now());
            if f.has_picture() {
                frames.mark(clock.now());
            }
            let t_ms = f.at.saturating_duration_since(started).as_millis() as u64;
            // La sorgente salta i frame se siamo indietro, quindi `seq % N` non è più un passo affidabile.
            if let Some(d) = daemon.upgrade() {
                if t_ms >= last_screen_ms.load(Ordering::Relaxed) + SCREEN_EVERY_MS {
                    last_screen_ms.store(t_ms, Ordering::Relaxed);
                    d.on_screen_frame(f);
                }
                // le condizioni `color` vedono ogni frame elaborato, non solo quelli della cascata
                d.reflex_frame(t_ms, f.width, f.height, &f.bgrx);
            }
            let failed = record(&rec, |r| {
                let (w, h) = r.frame_size();
                r.push_frame(t_ms, w, h, &f.to_rgb_scaled(w, h)).map(drop)
            });
            if let Some(msg) = failed {
                eprintln!("ludusd: {msg}");
            }
            // in fondo: i riflessi hanno già finito con questa immagine
            if let Some(clips) = daemon.upgrade().as_ref().and_then(|d| d.clips.get()) {
                clips.frame(t_ms, f);
            }
        }));
    }

    /// L'audio serve alla registrazione e ai riflessi (gancio `reflex::on_audio`).
    pub fn attach_audio(&self, command: Vec<String>) {
        let (rec, started, me) = (Arc::clone(&self.rec), self.started, self.me.clone());
        *self.audio.lock().unwrap() = Some(AudioSource::start(command, move |t0, pcm| {
            let t_ms = t0.saturating_duration_since(started).as_millis() as u64;
            if let Some(d) = me.upgrade() {
                d.on_audio(t_ms, pcm);
                if let Some(clips) = d.clips.get() {
                    clips.audio(t_ms, pcm);
                }
            }
            if let Some(msg) = record(&rec, |r| r.push_audio(t_ms, pcm)) {
                eprintln!("ludusd: {msg}");
            }
        }));
    }

    pub(super) fn snap(&self, id: u64, path: &str) -> Reply {
        let frame = match self.sense.lock().unwrap().as_ref() {
            None => return Reply::err(id, "snap non disponibile: percezione spenta (LUDUS_SENSE)"),
            Some(source) => source.latest(),
        };
        let Some(frame) = frame else { return Reply::err(id, "snap: nessun frame ricevuto dallo stream") };
        match frame.to_png().map_err(|e| e.to_string()).and_then(|png| std::fs::write(path, png).map_err(|e| e.to_string())) {
            Ok(()) => {
                self.observe_snap(frame.seq);
                Reply { frame: Some(frame.seq), ..Reply::ok(id) }
            }
            Err(e) => Reply::err(id, format!("snap: {path}: {e}")),
        }
    }
}
