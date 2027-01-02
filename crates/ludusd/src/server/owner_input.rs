//! DualSense del proprietario: lettore, campioni e cambi di presenza.

use std::sync::Arc;

use ludus_pad::PadState;
use ludus_pad::owner::OwnerReader;
use ludus_proto::{EventKind, Priority};
use ludus_proto::command::OwnerPresence;
use ludus_proto::event::OwnerState;

use crate::owner::{Change, Policy};
use super::Daemon;
use super::recording::record;

impl Daemon {
    /// Politica del proprietario senza lettore (i test passano i campioni con `owner_sample`).
    pub fn set_owner_policy(&self, policy: Policy) {
        self.owner.lock().unwrap().policy = policy;
    }

    /// Con `observe` o `precedence` legge il DualSense da evdev (`ludus_pad::owner`), con `off` smette.
    pub(super) fn owner_policy(self: &Arc<Self>, policy: Policy) {
        self.set_owner_policy(policy);
        let reading = self.owner_reader.lock().unwrap().is_some();
        if policy == Policy::Off {
            // Rilasciato fuori dal lock: il suo filo può star chiamando `owner_sample`.
            let reader = self.owner_reader.lock().unwrap().take();
            drop(reader);
            return;
        }
        if reading {
            return;
        }
        let c = self.owner.lock().unwrap().connected(false);
        self.apply_owner_change(c);
        let weak = Arc::downgrade(self);
        *self.owner_reader.lock().unwrap() = Some(OwnerReader::start(move |t_mono, s| {
            if let Some(d) = weak.upgrade() {
                d.owner_sample(t_mono.saturating_sub(d.mono_origin_ms), s);
            }
        }));
    }

    /// Un campione del DualSense al tempo `t_ms` del demone.
    pub fn owner_sample(&self, t_ms: u64, s: &PadState) {
        let mut gate = self.owner.lock().unwrap();
        if gate.policy == Policy::Off {
            return;
        }
        let prev = gate.last();
        let c = gate.sample(t_ms, s);
        drop(gate);
        self.demo_edge(t_ms, &prev, s);
        self.clip_press(t_ms, &prev, s);
        if let Some(msg) = record(&self.rec, |r| r.push_owner(t_ms, s)) {
            self.emit(EventKind::Notif { text: msg }, true);
        }
        self.apply_owner_change(c);
    }

    /// Solo l'orologio: idle dopo il riposo, scadenza dell'assistenza, pad scollegato o ritrovato.
    pub fn owner_poll(&self, t_ms: u64) {
        let connected = self.owner_reader.lock().unwrap().as_ref().map(OwnerReader::connected);
        let mut gate = self.owner.lock().unwrap();
        let mut c = gate.poll(t_ms);
        if let Some(yes) = connected {
            let k = gate.connected(yes);
            c.presence = k.presence.or(c.presence);
        }
        drop(gate);
        self.apply_owner_change(c);
    }

    fn apply_owner_change(&self, c: Change) {
        match c.presence {
            Some(OwnerPresence::Active) => self.emit(EventKind::OwnerInput { state: OwnerState::Active }, false),
            Some(OwnerPresence::Idle) => self.emit(EventKind::OwnerInput { state: OwnerState::Idle }, false),
            Some(OwnerPresence::Absent) => self.emit(EventKind::Notif { text: "DualSense del proprietario non trovato".into() }, false),
            None => {}
        }
        if c.preempt {
            self.stop_tracks(Some(Priority::Owner));
        }
        if c.assist_expired {
            self.reflex_disarm();
            self.stop_tracks(Some(Priority::Owner));
            self.emit(EventKind::Notif { text: "assistenza scaduta".into() }, true);
        }
    }
}
