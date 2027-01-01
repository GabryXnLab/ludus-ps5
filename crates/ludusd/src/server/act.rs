//! L'`act` dei client e il submit al mixer: controlli e submit sotto lo stesso lock.

use std::sync::MutexGuard;
use std::sync::atomic::Ordering;

use ludus_pad::Mixer;
use ludus_proto::{lan, EventKind, Priority, Reply};
use ludus_proto::event::SafetyReason;

use super::Daemon;

impl Daemon {
    /// L'`act` dei client. Il lock del mixer copre controlli e submit: un `look` vale un solo ✕ anche con due client
    /// insieme, e un act non scavalca una pausa o il proprietario arrivati fra il controllo e il submit.
    pub(super) fn act(&self, id: u64, text: &str, look: Option<u64>, expect: Option<&str>) -> Reply {
        let mixer = self.mixer.lock().unwrap();
        // Gioca il proprietario (demo, assist, o attivo con LUDUS_OWNER=precedence): l'agente no.
        let blocked = self.owner.lock().unwrap().blocks_act();
        if let Some(detail) = blocked {
            self.emit(EventKind::Safety { reason: SafetyReason::Owner, detail: Some(detail.into()) }, true);
            return Reply::err(id, detail);
        }
        // Solo i client: la navigazione alla home di `up` passa da `submit_nav` e prosegue.
        if self.paused.load(Ordering::Relaxed) {
            return Reply::err(id, "act rifiutato: agente in pausa (resume per riprendere)");
        }
        let action = match lan::parse(text) {
            Ok(a) => a,
            Err(e) => return Reply::err(id, format!("LAN non valida: {e}")),
        };
        if let Err(detail) = self.guard.lock().unwrap().guard.check(&action, look, expect, self.now_ms()) {
            self.emit(EventKind::Safety { reason: SafetyReason::ForbiddenInput, detail: Some(detail.clone()) }, true);
            return Reply::err(id, detail);
        }
        self.submit_locked(mixer, id, &action, text, look, expect)
    }

    /// Passi di navigazione propri di ludusd (`up`) entrano da qui: non sono scelte dell'agente, quindi
    /// senza la regola di ✕ (`look`/`expect`).
    pub(super) fn submit_nav(&self, mixer: MutexGuard<Mixer>, text: &str) -> Reply {
        match lan::parse(text) {
            Ok(action) => self.submit_locked(mixer, 0, &action, text, None, None),
            Err(e) => Reply::err(0, format!("LAN non valida: {e}")),
        }
    }

    /// Il lock resta preso fino all'emissione: il tick non può mandare `done` prima di `started`.
    fn submit_locked(&self, mut mixer: MutexGuard<Mixer>, id: u64, action: &lan::Action, text: &str, look: Option<u64>, expect: Option<&str>) -> Reply {
        let action_id = format!("a{}", self.next_action.fetch_add(1, Ordering::Relaxed));
        match mixer.submit(&action_id, Priority::Plan, action, Some(text), self.now_ms()) {
            Ok(started) => {
                let closed = self.effects.lock().unwrap().on_started(&action_id);
                if let Some(e) = closed {
                    self.emit(EventKind::ActionEffect(e), false);
                }
                self.emit(started, false);
                self.guard.lock().unwrap().guard.consume(action, look);
                if let Some(expect) = expect.filter(|_| crate::guard::count_x(action) > 0) {
                    // Serve a verificare dopo se la conseguenza dichiarata è avvenuta.
                    eprintln!("ludusd: ✕ {action_id} look={} expect: {expect}", look.map_or("-".into(), |l| l.to_string()));
                }
                Reply { action_id: Some(action_id), ..Reply::ok(id) }
            }
            Err(rejection) => {
                if let Some(reason) = rejection.safety {
                    self.emit(EventKind::Safety { reason, detail: Some(rejection.detail.clone()) }, true);
                }
                Reply::err(id, rejection.detail)
            }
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
    use super::super::test_support::{call, act};

    #[test]
    fn one_look_is_worth_one_x_even_with_two_clients() {
        let d = Daemon::new();
        d.observe_snap(5);
        let x = Command::Act { lan: "X".into(), look: Some(5), expect: Some("apre il menu".into()) };
        // Col mixer occupato i due client arrivano insieme al submit.
        let mixer = d.mixer.lock().unwrap();
        let ts: Vec<_> = (0..2)
            .map(|_| {
                let (d, x) = (Arc::clone(&d), x.clone());
                thread::spawn(move || call(&d, x).ok)
            })
            .collect();
        thread::sleep(Duration::from_millis(100));
        drop(mixer);
        assert_eq!(ts.into_iter().map(|t| t.join().unwrap()).filter(|ok| *ok).count(), 1);
    }

    #[test]
    fn act_waiting_for_the_mixer_does_not_slip_past_pause_or_owner() {
        type Block = fn(&Daemon);
        let blocks: [(&str, Block); 2] = [
            ("pausa", |d| d.paused.store(true, Ordering::Relaxed)),
            ("demo", |d| d.owner.lock().unwrap().demo_start("s".into(), "n".into()).unwrap()),
        ];
        for (name, block) in blocks {
            let d = Daemon::new();
            let mixer = d.mixer.lock().unwrap();
            let t = thread::spawn({
                let d = Arc::clone(&d);
                move || call(&d, act("O"))
            });
            thread::sleep(Duration::from_millis(100));
            block(&d);
            drop(mixer);
            assert!(!t.join().unwrap().ok, "{name}: act eseguito dopo il blocco");
        }
    }
}
