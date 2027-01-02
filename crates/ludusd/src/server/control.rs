//! Comandi di controllo: pausa, ripresa, obiettivo, approvazione e `stop`.

use std::sync::atomic::Ordering;

use ludus_proto::{EventKind, Reply};
use ludus_proto::event::SafetyReason;

use super::Daemon;

impl Daemon {
    pub(super) fn pause(&self, id: u64) -> Reply {
        if !self.paused.swap(true, Ordering::Relaxed) {
            self.stop_tracks(None);
            self.emit(EventKind::Notif { text: "agente in pausa".into() }, true);
        }
        Reply::ok(id)
    }

    pub(super) fn resume(&self, id: u64) -> Reply {
        if self.paused.swap(false, Ordering::Relaxed) {
            self.emit(EventKind::Notif { text: "agente ripreso".into() }, true);
        }
        Reply::ok(id)
    }

    pub(super) fn set_goal(&self, id: u64, text: String) -> Reply {
        self.emit(EventKind::Notif { text: format!("obiettivo: {text}") }, true);
        *self.goal.lock().unwrap() = Some(text);
        Reply::ok(id)
    }

    pub(super) fn approve(&self, id: u64, ttl_ms: u64) -> Reply {
        self.guard.lock().unwrap().guard.approve(self.now_ms(), ttl_ms);
        Reply::ok(id)
    }

    pub(super) fn stop_all(&self, id: u64) -> Reply {
        self.stops.fetch_add(1, Ordering::Relaxed);
        self.switches_stop();
        // I riflessi si disarmano prima: uno scatto già uscito dal motore arriva al mixer e non li trova più.
        self.owner.lock().unwrap().assist_off();
        self.reflex_disarm();
        self.stop_tracks(None);
        self.emit(EventKind::Safety { reason: SafetyReason::Stop, detail: None }, true);
        Reply::ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    use ludus_proto::Command;

    use crate::reflex;
    use super::super::test_support::{call, wait_until};

    #[test]
    fn stop_disarms_the_reflexes_before_clearing_the_mixer() {
        let d = Daemon::new();
        *d.reflex.lock().unwrap() = Some(reflex::Armed::new(Default::default(), false));
        let mixer = d.mixer.lock().unwrap();
        let t = thread::spawn({
            let d = Arc::clone(&d);
            move || call(&d, Command::Stop)
        });
        wait_until("stop svuota il mixer coi riflessi ancora armati", || d.reflex.lock().unwrap().is_none());
        drop(mixer);
        assert!(t.join().unwrap().ok);
    }
}
