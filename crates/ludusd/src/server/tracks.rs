//! Ciclo del mixer a 125 Hz e fine delle azioni.

use std::sync::{MutexGuard, Weak};
use std::thread;
use std::time::{Duration, Instant};

use ludus_pad::{Mixer, PadSink, TICK_MS};
use ludus_proto::{EventKind, Priority};

use super::Daemon;
use super::recording::record;

pub(super) fn mixer_loop(daemon: Weak<Daemon>, mut pad: Box<dyn PadSink>) {
    let tick = Duration::from_millis(TICK_MS);
    let mut deadline = Instant::now();
    loop {
        // Dopo un ritardo si salta, non si recupera a raffica. Un ritardo sotto TICK_MS lascia la scadenza
        // sulla griglia, quindi il tick seguente arriva prima di TICK_MS: Mixer::tick non ci conta.
        deadline = (deadline + tick).max(Instant::now());
        thread::sleep(deadline.saturating_duration_since(Instant::now()));
        let Some(daemon) = daemon.upgrade() else { return };
        // L'ora si legge col lock preso: un'azione accettata mentre lo si aspettava sarebbe più nuova del tick.
        let mixer = daemon.mixer.lock().unwrap();
        let now = daemon.now_ms();
        daemon.tick(mixer, pad.as_mut(), now);
    }
}

impl Daemon {
    /// Un giro del mixer all'ora `now`: stato sul pad e nella registrazione, eventi agli iscritti.
    fn tick(&self, mut mixer: MutexGuard<'_, Mixer>, pad: &mut dyn PadSink, now: u64) {
        let (state, events) = mixer.tick(now);
        for event in events {
            self.action_ended(&event, now);
            self.emit(event, false);
        }
        drop(mixer);
        self.clip_output(now, &state);
        if let Err(e) = pad.write(&state) {
            eprintln!("ludusd: scrittura sul pad fallita: {e}");
        }
        if let Some(msg) = record(&self.rec, |r| r.push_input(now, &state)) {
            self.emit(EventKind::Notif { text: msg }, true);
        }
        self.owner_poll(now);
        self.reflex_poll(now);
    }

    /// Annulla tutte le tracce; con `by` le riporta come `preempted` da quella priorità.
    pub(super) fn stop_tracks(&self, by: Option<Priority>) {
        let mut mixer = self.mixer.lock().unwrap();
        for event in mixer.stop() {
            self.action_ended(&event, self.now_ms());
            let event = match (event, by) {
                (EventKind::ActionCancelled(a), Some(p)) => EventKind::ActionPreempted(ludus_proto::event::ActionEvent { by: Some(p), ..a }),
                (e, _) => e,
            };
            self.emit(event, false);
        }
    }

    /// Un'azione finita, comunque sia finita: da qui l'`EffectTracker` aspetta il suo `action.effect`.
    fn action_ended(&self, event: &EventKind, now_ms: u64) {
        if let EventKind::ActionDone(a) | EventKind::ActionCancelled(a) | EventKind::ActionPreempted(a) = event {
            self.effects.lock().unwrap().on_end(&a.action_id, now_ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use std::io;

    use ludus_proto::lan::Button;
    use ludus_pad::PadState;
    use ludus_proto::Command;
    use image::GrayImage;
    use super::super::test_support::{call, act};

    #[test]
    fn stopped_actions_still_get_their_effect() {
        type Stop = fn(&Arc<Daemon>);
        let stops: [(&str, Stop); 3] = [
            ("pause", |d| assert!(call(d, Command::Pause).ok)),
            ("stop", |d| assert!(call(d, Command::Stop).ok)),
            ("proprietario", |d| d.stop_tracks(Some(Priority::Owner))),
        ];
        let still = GrayImage::from_pixel(640, 360, image::Luma([40]));
        for (name, stop) in stops {
            let d = Daemon::new();
            d.effects.lock().unwrap().on_frame(&still, 10, 0);
            let id = call(&d, act("L 90 1 5000")).action_id.unwrap();
            stop(&d);
            let later = d.now_ms() + 60_000;
            let e = d.effects.lock().unwrap().on_frame(&still, 10, later);
            assert_eq!(e.map(|e| e.action_id), Some(id), "{name}: action.effect mai emesso");
        }
    }

    /// La durata registrata è quella chiesta, fino al primo giro che può rilasciare: con giri puntuali e con giri in ritardo.
    /// Le ore sono scelte qui: col mixer vero, a macchina carica, il ritardo del giro finiva nella misura.
    #[test]
    fn a_recorded_press_lasts_what_was_asked_up_to_the_next_tick() {
        struct Seen(Vec<bool>);
        impl PadSink for Seen {
            fn write(&mut self, s: &PadState) -> io::Result<()> {
                self.0.push(s.pressed(Button::R1));
                Ok(())
            }
        }
        // Fermate del mixer: (a quale giro della pressione, per quanto).
        for (tag, stall, held) in [("puntuale", None, 200), ("a-meta", Some((5, 96)), 200), ("alla-fine", Some((20, 96)), 160 + TICK_MS + 96)] {
            let dir = std::env::temp_dir().join(format!("ludus-test-{}-press-{tag}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let d = Daemon::still(None);
            assert!(call(&d, Command::Rec { path: dir.display().to_string() }).ok);
            assert!(call(&d, act("R1:200")).ok);
            // Oltre l'ora vera a cui il comando è stato accettato.
            let (mut now, mut pad, mut at) = (d.now_ms() + 3_600_000, Seen(vec![]), vec![]);
            for n in 0..60 {
                d.tick(d.mixer.lock().unwrap(), &mut pad, now);
                at.push(now);
                now += TICK_MS + stall.filter(|s: &(usize, u64)| s.0 == n).map_or(0, |s| s.1);
            }
            assert!(call(&d, Command::RecStop).ok);
            let replay = ludus_rec::Replay::open(&dir).unwrap();
            let edges: Vec<(u64, bool)> = replay.events().filter_map(|e| match e.unwrap() {
                ludus_rec::Event::Input { t_ms, state } => Some((t_ms, state.pressed(Button::R1))),
                _ => None,
            }).skip_while(|e| !e.1).collect();
            assert_eq!(edges, [(at[0], true), (at[0] + held, false)], "{tag}");
            // La registrazione dice ciò che il pad ha ricevuto.
            let up = pad.0.iter().position(|on| !on).unwrap();
            assert_eq!((at[up], pad.0[up..].contains(&true)), (at[0] + held, false), "{tag}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
