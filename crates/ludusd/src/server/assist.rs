//! Assistenza e riflessi (DB.6): accensione, regole, scatti. Il motore sta in `crate::reflex`, gli ingressi diversi
//! dall'audio in `reflex_feed`; qui il passaggio degli scatti al guardrail e al mixer.

use std::sync::atomic::Ordering;
use std::time::Instant;

use ludus_pad::Mixer;
use ludus_proto::{lan, EventKind, Priority, Reply};
use ludus_proto::event::SafetyReason;
use ludus_reflex::Engine;

use crate::owner::ASSIST_TTL_S;
use crate::reflex;
use super::Daemon;
use super::reflex_feed::Feed;

impl Daemon {
    /// Un blocco PCM da 10 ms che finisce a `t_ms` (orologio del demone). Restituisce gli scatti del motore, anche
    /// quelli in ombra o fermati dal guardrail. Senza assistenza accesa non fa nulla.
    #[doc(hidden)]
    pub fn on_audio(&self, t_ms: u64, pcm: &[i16]) -> usize {
        let arrived = Instant::now();
        self.last_audio.store(t_ms, Ordering::Relaxed);
        let (outcomes, shadow) = match self.reflex.lock().unwrap().as_mut() {
            Some(a) => (a.engine.on_audio(t_ms, pcm), a.shadow),
            None => return 0,
        };
        let fires = outcomes.iter().filter(|o| matches!(o, ludus_reflex::Outcome::Fired(_))).count();
        self.reflex_apply(outcomes, shadow, arrived);
        fires
    }

    /// Gli esiti del motore: eventi, o pressioni attraverso guardrail e mixer. Va chiamata senza lock in mano.
    pub(super) fn reflex_apply(&self, outcomes: Vec<ludus_reflex::Outcome>, shadow: bool, arrived: Instant) {
        for o in outcomes {
            let elapsed = arrived.elapsed().as_secs_f64() * 1000.0;
            match reflex::step(o, shadow, elapsed) {
                reflex::Step::Event { kind, wake_agent } => self.emit(kind, wake_agent),
                reflex::Step::Press { rule, count, action, lan, signal_ms, group } => self.reflex_press(rule, count, &action, &lan, signal_ms, arrived, group),
            }
        }
    }

    pub(super) fn reflex_set(&self, id: u64, rule: &str, on: bool) -> Reply {
        match reflex::control(self.reflex.lock().unwrap().as_mut(), Some((rule, on))) {
            Ok(_) => Reply::ok(id),
            Err(e) => Reply::err(id, e),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn reflex_press(&self, rule: String, count: u32, action: &lan::Action, text: &str, signal_ms: f64, arrived: Instant, group: Option<String>) {
        let checked = self.guard.lock().unwrap().guard.check_reflex(action);
        if let Err(detail) = checked {
            return self.emit(EventKind::Safety { reason: SafetyReason::ForbiddenInput, detail: Some(format!("{rule}: {detail}")) }, false);
        }
        let mut mixer = self.mixer.lock().unwrap();
        // Sotto il lock: spenti fra lo scatto e qui (stop, assist off, scadenza, interruttore della sola azione di questa
        // regola) non si preme più.
        if self.reflex.lock().unwrap().as_ref().is_none_or(|a| a.shadow || a.engine.enabled(&rule) != Some(true)) {
            return;
        }
        self.reflex_submit(&mut mixer, rule, count, action, text, signal_ms, arrived, group);
    }

    /// Come in `submit_locked`: il lock del mixer resta preso fino all'emissione di `started`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn reflex_submit(&self, mixer: &mut Mixer, rule: String, count: u32, action: &lan::Action, text: &str, signal_ms: f64, arrived: Instant, group: Option<String>) {
        let action_id = format!("a{}", self.next_action.fetch_add(1, Ordering::Relaxed));
        match mixer.submit(&action_id, Priority::Reflex, action, Some(text), self.now_ms()) {
            Ok(started) => {
                let lat_ms = signal_ms + arrived.elapsed().as_secs_f64() * 1000.0;
                self.emit(started, false);
                self.emit(reflex::fired(rule, count, lat_ms, false), false);
                // dopo il submit: se il mixer rifiuta l'azione nuova, quella di prima resta
                let old = group.and_then(|g| self.reflex_groups.lock().unwrap().insert(g, action_id));
                if let Some(cancelled) = old.and_then(|id| mixer.cancel(&id)) {
                    self.emit(cancelled, false);
                }
            }
            Err(rejection) => {
                let reason = rejection.safety.unwrap_or(SafetyReason::ForbiddenInput);
                self.emit(EventKind::Safety { reason, detail: Some(format!("{rule}: {}", rejection.detail)) }, false);
            }
        }
    }

    pub(super) fn assist_on(&self, id: u64, rules: Option<Vec<String>>, shadow: Option<bool>, ttl_s: Option<u64>) -> Reply {
        let shadow = shadow.unwrap_or(false);
        // regole e campioni si leggono qui, una volta: il ciclo dell'audio non fa I/O
        let engine = match &rules {
            Some(list) => match reflex::load(&reflex::workspace(), list, self.now_ms()) {
                Ok(e) => Some(e),
                Err(e) => return Reply::err(id, format!("assist: {e}")),
            },
            None => None,
        };
        // gli interruttori non si scavalcano: finita la prova, chi gioca li troverebbe diversi da come li ha lasciati
        if self.owner.lock().unwrap().assist().is_some_and(|a| a.until_ms.is_none()) {
            return Reply::err(id, "assist: interruttori accesi (assist off prima)");
        }
        let ttl = Some(ttl_s.unwrap_or(ASSIST_TTL_S).min(ASSIST_TTL_S));
        match self.assist_arm(engine, rules.unwrap_or_default(), shadow, ttl) {
            Ok(()) => Reply::ok(id),
            Err(e) => Reply::err(id, e),
        }
    }

    /// Arma `engine` (`None` = quello di prima) al posto di ciò che girava, compresi i tasti in attesa. Senza `ttl_s`
    /// non scade.
    pub(super) fn assist_arm(&self, engine: Option<Engine>, rules: Vec<String>, shadow: bool, ttl_s: Option<u64>) -> Result<(), String> {
        self.owner.lock().unwrap().assist_on(self.now_ms(), rules, shadow, ttl_s)?;
        let mut armed = self.reflex.lock().unwrap();
        let (old, held) = armed.take().map(|a| (a.engine, a.held)).unzip();
        *armed = Some(reflex::Armed::new(engine.or(old).unwrap_or_default(), shadow));
        drop(armed);
        self.held_dropped(held.unwrap_or_default(), "assistenza riaccesa");
        self.stop_tracks(Some(Priority::Owner));
        // dopo lo stop (non deve annullare uno scatto da schermata) e prima del `notif`: la schermata si
        // ripassa da capo, gli eventi contano da adesso
        *self.reflex_feed.lock().unwrap() = Some(Feed::new(self));
        self.emit(EventKind::Notif { text: "assistenza accesa".into() }, true);
        Ok(())
    }

    /// Spegne i riflessi e annulla ciò che resta da premere, se l'assistenza era accesa.
    pub(super) fn assist_end(&self, why: &str) {
        self.reflex_disarm();
        if self.owner.lock().unwrap().assist_off() {
            self.stop_tracks(Some(Priority::Owner));
            self.emit(EventKind::Notif { text: why.into() }, true);
        }
    }

    pub(super) fn assist_off(&self, id: u64) -> Reply {
        self.switches_stop();
        self.assist_end("assistenza spenta");
        Reply::ok(id)
    }

    pub(super) fn reflex_list(&self, id: u64) -> Reply {
        // una regola scaduta fra due giri del mixer non deve risultare viva
        self.reflex_poll(self.now_ms());
        match reflex::control(self.reflex.lock().unwrap().as_mut(), None) {
            Ok(list) => Reply { reflexes: list, ..Reply::ok(id) },
            Err(e) => Reply::err(id, e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use ludus_proto::Command;
    use super::super::test_support::{call, listen};

    #[test]
    fn a_reflex_already_fired_does_not_press_after_stop() {
        for how in ["stop", "assist off"] {
            let d = Daemon::new();
            *d.reflex.lock().unwrap() = Some(reflex::Armed::new(Default::default(), false));
            let rx = listen(&d);
            let cmd = if how == "stop" { Command::Stop } else { Command::Assist { on: false, rules: None, shadow: None, ttl_s: None } };
            assert!(call(&d, cmd).ok);
            // Lo scatto era uscito dal motore prima dello stop e arriva adesso al mixer.
            d.reflex_press("r".into(), 1, &lan::parse("R1:900").unwrap(), "R1:900", 0.0, Instant::now(), None);
            assert!(d.mixer.lock().unwrap().is_idle(), "{how}: il riflesso preme dopo la risposta");
            assert!(!rx.try_iter().any(|l| l.contains("action.started")), "{how}");
        }
    }
}
