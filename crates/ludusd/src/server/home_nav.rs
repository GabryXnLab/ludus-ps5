//! Navigazione alla home di un `up`: thread, stato condiviso e passi di `crate::nav`.

use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ludus_proto::EventKind;

use crate::nav;
use super::Daemon;

/// Dal centro di controllo alla home ci sono voluti ~3 s a mano; 45 s lasciano spazio a qualche
/// tentativo e al primo frame classificato dopo `Up`.
const NAV_TIMEOUT: Duration = Duration::from_secs(45);
/// Attesa massima del cambio di schermata dopo un'azione di navigazione: la classificazione chiede
/// alcuni frame uguali di fila a 10 Hz, le animazioni della PS5 durano meno di un secondo.
const NAV_SETTLE: Duration = Duration::from_millis(2500);
const NAV_POLL: Duration = Duration::from_millis(50);

/// La navigazione alla home di un `up`, condivisa fra `up`, il supervisore dello stream e il thread che naviga.
pub(super) struct HomeNav {
    /// Il contatore `stops` letto all'ultima richiesta di `up` (vedi `navigate_home`).
    pub(super) stops: u64,
    pub(super) state: NavState,
}

#[derive(PartialEq)]
pub(super) enum NavState {
    /// Parte al prossimo `stream Up`.
    Pending,
    Running,
    /// Finita senza `stop`: un altro `up` non la rifà.
    Done,
    /// Fermata da `stop`: un altro `up` la rifà.
    Stopped,
}

impl Daemon {
    pub(super) fn spawn_go_home(self: &Arc<Self>, nav: &Arc<Mutex<HomeNav>>, stop: &Arc<AtomicBool>) {
        let (daemon, nav, stop) = (Arc::clone(self), Arc::clone(nav), Arc::clone(stop));
        thread::spawn(move || daemon.go_home_wanted(NAV_TIMEOUT, &stop, &nav));
    }

    /// Porta la console alla home e lo annuncia con una `notif` (che sveglia l'agente se fallisce).
    pub fn go_home(&self, timeout: Duration, stop: &AtomicBool) {
        let stops = self.stops.load(Ordering::Relaxed);
        self.go_home_wanted(timeout, stop, &Mutex::new(HomeNav { stops, state: NavState::Running }));
    }

    /// Come `go_home`, fermata dagli `stop` arrivati dopo `nav.stops`; se intanto un `up` la richiede di nuovo,
    /// ricomincia invece di finire.
    fn go_home_wanted(&self, timeout: Duration, stop: &AtomicBool, nav: &Mutex<HomeNav>) {
        let t0 = Instant::now();
        let result = loop {
            let stops = nav.lock().unwrap().stops;
            let result = self.navigate_home(timeout, stop, stops);
            // Esito e nuovo stato sotto lo stesso lock: un `up` o trova il thread che riparte o la trova fermata.
            let mut wanted = nav.lock().unwrap();
            let stopped = result.is_err() && self.stops.load(Ordering::Relaxed) != stops;
            if stopped && wanted.stops != stops && !stop.load(Ordering::Relaxed) {
                continue;
            }
            wanted.state = if stopped { NavState::Stopped } else { NavState::Done };
            break result;
        };
        let (text, wake) = match result {
            Ok(()) => (format!("up: home raggiunta in {:.1} s", t0.elapsed().as_secs_f64()), false),
            Err(e) => (format!("up: home non raggiunta: {e}"), true),
        };
        self.emit(EventKind::Notif { text }, wake);
    }

    /// Un passo di `nav::next_step` alla volta: il successivo solo a pad fermo e dopo che la schermata è
    /// cambiata, oppure dopo `NAV_SETTLE` se l'azione non ha cambiato niente.
    fn navigate_home(&self, timeout: Duration, stop: &AtomicBool, stops: u64) -> Result<(), String> {
        let deadline = Instant::now() + timeout;
        let mut last: Option<(&str, Instant, Option<String>)> = None;
        loop {
            let screen = self.state.lock().unwrap().screen.clone();
            if screen.as_deref() == Some(nav::HOME) {
                return Ok(());
            }
            if stop.load(Ordering::Relaxed) {
                return Err("up interrotto".into());
            }
            if Instant::now() >= deadline {
                return Err(format!("timeout di {} s, ultima schermata {}", timeout.as_secs(), screen.as_deref().unwrap_or("ignota")));
            }
            let settled = last.as_ref().is_none_or(|(_, at, before)| *before != screen || at.elapsed() >= NAV_SETTLE);
            let mixer = self.mixer.lock().unwrap();
            // Sotto il lock: uno `stop` arrivato dopo annulla il passo appena mandato.
            if self.stops.load(Ordering::Relaxed) != stops {
                return Err("fermata da stop".into());
            }
            let ready = mixer.is_idle() && settled;
            match nav::next_step(screen.as_deref(), last.as_ref().map(|l| l.0)).filter(|_| ready) {
                Some(step) => {
                    let reply = self.submit_nav(mixer, step);
                    if !reply.ok {
                        return Err(format!("{step}: {}", reply.error.unwrap_or_default()));
                    }
                    last = Some((step, Instant::now(), screen));
                }
                None => drop(mixer),
            }
            thread::sleep(NAV_POLL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    use ludus_proto::Command;
    use super::super::test_support::{call, wait_until};

    #[test]
    fn stop_ends_the_navigation_home() {
        let d = Daemon::new();
        d.observe_screen(Some("ps5.libreria"));
        let t = thread::spawn({
            let d = Arc::clone(&d);
            move || d.navigate_home(Duration::from_secs(4), &AtomicBool::new(false), 0)
        });
        wait_until("nessun passo di navigazione", || d.next_action.load(Ordering::Relaxed) > 1);
        assert!(call(&d, Command::Stop).ok);
        let after = d.next_action.load(Ordering::Relaxed);
        assert!(t.join().unwrap().unwrap_err().contains("stop"));
        assert_eq!(d.next_action.load(Ordering::Relaxed), after, "la navigazione preme ancora dopo stop");
    }
}
