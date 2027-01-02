//! Ingressi del motore dei riflessi oltre all'audio: frame (`color`), schermata (`screen`), eventi del demone
//! (`event`) e le scadenze dei ttl. Schermata, eventi e ttl si leggono dal ciclo del mixer a 125 Hz: `emit` è chiamata
//! col lock del mixer in mano e uno scatto lo riprende, quindi da lì dentro non si può premere.

use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use ludus_proto::{Event, EventKind};
use ludus_reflex::Outcome;

use crate::reflex;
use super::Daemon;

/// Ciò che il motore armato ha già ricevuto; vive quanto l'assistenza.
pub(super) struct Feed {
    /// Iscrizione interna agli eventi, come un client del socket ma in non blocco.
    events: Option<BufReader<UnixStream>>,
    line: Vec<u8>,
    /// Ultima schermata passata al motore; `None` = nessuna ancora.
    screen: Option<Option<String>>,
}

impl Feed {
    pub(super) fn new(d: &Daemon) -> Feed {
        let events = UnixStream::pair().ok().and_then(|(tx, rx)| {
            rx.set_nonblocking(true).ok()?;
            d.subscribe(0, &Arc::new(Mutex::new(tx))).ok.then(|| BufReader::new(rx))
        });
        if events.is_none() {
            eprintln!("ludusd: riflessi senza eventi: iscrizione interna fallita");
        }
        Feed { events, line: Vec::new(), screen: None }
    }

    /// Le righe complete arrivate dall'ultima lettura.
    fn drain(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        let Some(events) = self.events.as_mut() else { return out };
        // In errore (niente da leggere) `read_until` tiene in `line` la riga a metà.
        while events.read_until(b'\n', &mut self.line).is_ok_and(|n| n > 0) && self.line.ends_with(b"\n") {
            out.extend(serde_json::from_slice::<Event>(&self.line).ok());
            self.line.clear();
        }
        out
    }
}

impl Daemon {
    /// Un frame BGRx al tempo `t_ms`. Senza assistenza accesa non fa nulla.
    pub(super) fn reflex_frame(&self, t_ms: u64, width: u32, height: u32, bgrx: &[u8]) {
        let arrived = Instant::now();
        self.switches_frame(t_ms, width, height, bgrx);
        let (outcomes, shadow) = match self.reflex.lock().unwrap().as_mut() {
            Some(a) => {
                let out = a.engine.on_frame(t_ms, width, height, bgrx);
                // i cambi di schermata vengono da questo stesso thread: il numero è quello di questo frame
                let screens = self.guard.lock().unwrap().screens;
                (a.hold(out, t_ms, Some(screens), arrived), a.shadow)
            }
            None => return,
        };
        self.reflex_apply(outcomes, shadow, arrived);
        self.reflex_release(t_ms);
    }

    /// Schermata cambiata, eventi nuovi e ttl scaduti al tempo `now_ms`. Va chiamata senza lock in mano.
    pub(super) fn reflex_poll(&self, now_ms: u64) {
        let arrived = Instant::now();
        let mut slot = self.reflex_feed.lock().unwrap();
        if self.reflex.lock().unwrap().is_none() {
            *slot = None;
            return;
        }
        let (mut screen, mut events) = (None, Vec::new());
        let (mut current, mut screens) = (None, 0);
        if let Some(feed) = slot.as_mut() {
            // prima della schermata: un evento che la contraddice parla allora di una già passata
            events = feed.drain();
            let state = self.state.lock().unwrap();
            screens = self.guard.lock().unwrap().screens;
            current.clone_from(&state.screen);
            if feed.screen.as_ref() != Some(&state.screen) {
                screen = Some(state.screen.clone());
                feed.screen.clone_from(&screen);
            }
            drop(state);
        }
        let (outcomes, shadow) = match self.reflex.lock().unwrap().as_mut() {
            Some(a) => {
                let mut out = a.engine.tick(now_ms);
                if let Some(screen) = screen {
                    let fired = a.engine.on_screen(now_ms, screen.as_deref());
                    out.extend(a.hold(fired, now_ms, Some(screens), arrived));
                }
                for e in &events {
                    let Some(key) = reflex::event_key(&e.kind) else { continue };
                    let mut fired = a.engine.on_event(now_ms, &key);
                    let seen = match &e.kind {
                        EventKind::ScreenChanged { screen, .. } => Some(Some(screen)),
                        EventKind::UnknownScreen { .. } => Some(None),
                        _ => None,
                    };
                    if seen.is_some() {
                        for o in &mut fired {
                            if let Outcome::Fired(f) = o {
                                f.visual = true;
                            }
                        }
                    }
                    let passed = seen.is_some_and(|s| s != current.as_ref());
                    out.extend(a.hold(fired, now_ms, (!passed).then_some(screens), arrived));
                }
                (out, a.shadow)
            }
            None => return,
        };
        drop(slot);
        self.reflex_apply(outcomes, shadow, arrived);
        self.reflex_release(now_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use ludus_proto::event::{GoalEvent, GoalFailReason, SuspendReason};
    use ludus_proto::Command;
    use ludus_reflex::{Engine, Rule};

    use super::super::test_support::{call, wait_until};

    /// Demone con l'assistenza armata sulla sola regola `r`, che emette invece di premere, e un ascoltatore.
    fn armed(when: &str, extra: &str) -> (Arc<Daemon>, Feed) {
        let d = Daemon::new();
        let tap = Feed::new(&d);
        let rule = format!(r#"{{"id":"r","owner":"system","scope":"ps5","when":{when},"do":{{"emit":"x"}}{extra}}}"#);
        let mut engine = Engine::new();
        engine.add(Rule::parse(&rule).unwrap(), 0, &mut |_| Err("nessun campione".into())).unwrap();
        // in quest'ordine, come `assist_on`: il mixer butta il `Feed` di un motore non armato
        *d.reflex.lock().unwrap() = Some(reflex::Armed::new(engine, false));
        *d.reflex_feed.lock().unwrap() = Some(Feed::new(&d));
        (d, tap)
    }

    fn wait_event(tap: &mut Feed, what: &str, pred: impl Fn(&EventKind) -> bool) {
        wait_until(what, || tap.drain().iter().any(|e| pred(&e.kind)));
    }

    fn fired(k: &EventKind) -> bool {
        matches!(k, EventKind::ReflexFired { .. })
    }

    #[test]
    fn a_colour_rule_sees_the_frames() {
        let (d, mut tap) = armed(r#"{"color":[200,30,30],"roi":[0,0,1280,720]}"#, "");
        d.reflex_frame(10, 16, 9, &[30, 30, 200, 255].repeat(16 * 9));
        wait_event(&mut tap, "color senza ingressi", fired);
    }

    #[test]
    fn a_screen_rule_sees_the_screen() {
        let (d, mut tap) = armed(r#"{"screen":"game.a.*"}"#, "");
        d.observe_screen(Some("game.a.play"));
        d.reflex_poll(10);
        wait_event(&mut tap, "screen senza ingressi", fired);
    }

    #[test]
    fn an_event_rule_sees_the_daemon_events() {
        let (d, mut tap) = armed(r#"{"event":"goal.failed:stuck"}"#, "");
        d.emit(EventKind::GoalFailed(GoalEvent { goal_id: "g".into(), d: None, reason: Some(GoalFailReason::Stuck) }), false);
        d.reflex_poll(10);
        wait_event(&mut tap, "event senza ingressi", fired);
    }

    #[test]
    fn ttl_expires_without_any_input_and_the_list_shows_it() {
        let (d, mut tap) = armed(r#"{"screen":"mai"}"#, r#","ttl_s":60"#);
        // orologio finto: il demone è acceso da pochi millisecondi
        d.reflex_poll(60_000);
        wait_event(&mut tap, "ttl senza rule_suspended", |k| matches!(k, EventKind::RuleSuspended { reason: SuspendReason::Ttl, .. }));
        let list = call(&d, Command::ReflexList).reflexes.unwrap();
        assert_eq!(list[0].suspended, Some(SuspendReason::Ttl));
    }

    #[test]
    fn disarming_drops_the_feed() {
        let (d, _tap) = armed(r#"{"screen":"a"}"#, "");
        *d.reflex.lock().unwrap() = None;
        d.reflex_poll(10);
        assert!(d.reflex_feed.lock().unwrap().is_none());
    }
}
