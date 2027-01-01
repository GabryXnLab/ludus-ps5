//! Demo del proprietario sul lato del demone: comandi, fronti del DualSense e cartella.
//! Il formato su disco sta in `crate::demo`.

use std::path::PathBuf;
use std::sync::Arc;

use ludus_pad::PadState;
use ludus_proto::{EventKind, Priority, Reply};

use crate::demo;
use super::Daemon;

/// Un pezzo di ambito o il nome di una demo, come i pattern di `command.schema.json`: diventano cartelle.
fn is_demo_part(s: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    s.starts_with(plain) && s.chars().all(|c| plain(c) || "_.-".contains(c))
}

/// `LUDUS_DEMO_DIR` (predefinito `~/.local/share/ludus/demos`)/<scope>/<nome>-<secondi unix>.
fn demo_dir(base: Option<PathBuf>, scope: &str, name: &str) -> PathBuf {
    let base = base.or_else(|| std::env::var_os("LUDUS_DEMO_DIR").map(PathBuf::from)).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share/ludus/demos")
    });
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // Una demo ripartita nello stesso secondo riscriverebbe i passi della prima: si prende il secondo libero.
    (secs..).map(|s| base.join(scope).join(format!("{name}-{s}"))).find(|p| !p.exists()).expect("secondi finiti")
}

impl Daemon {
    pub fn set_demo_dir(&self, base: PathBuf) {
        *self.demo_base.lock().unwrap() = Some(base);
    }

    /// Un fronte del proprietario in demo diventa una pseudo-azione `o<N>` dell'`EffectTracker`.
    pub(super) fn demo_edge(&self, t_ms: u64, prev: &PadState, s: &PadState) {
        let mut guard = self.demo.lock().unwrap();
        let Some(rec) = guard.as_mut() else { return };
        let screen = self.state.lock().unwrap().screen.clone();
        let edge = rec.edge(t_ms, prev, s, screen.as_deref());
        let closed = match edge {
            Ok(demo::Edge::Started(id)) => self.effects.lock().unwrap().on_started(&id),
            Ok(demo::Edge::Ended(id)) => {
                self.effects.lock().unwrap().on_end(&id, t_ms);
                None
            }
            Ok(demo::Edge::Nothing) => None,
            Err(e) => {
                drop(guard);
                return self.emit(EventKind::Notif { text: format!("demo: {e}") }, true);
            }
        };
        if let Some(e) = closed {
            if let Err(err) = rec.on_effect(&e, screen.as_deref()) {
                eprintln!("ludusd: demo: {err}");
            }
            drop(guard);
            self.emit(EventKind::ActionEffect(e), false);
        }
    }

    pub(super) fn start_demo(self: &Arc<Self>, id: u64, scope: String, name: String) -> Reply {
        if !(scope.split('/').all(is_demo_part) && is_demo_part(&name)) {
            return Reply::err(id, format!("demo: ambito «{scope}» o nome «{name}» non validi (minuscole, cifre, «_ . -»)"));
        }
        let r = self.owner.lock().unwrap().demo_start(scope.clone(), name.clone());
        if let Err(e) = r {
            return Reply::err(id, e);
        }
        let dir = demo_dir(self.demo_base.lock().unwrap().clone(), &scope, &name);
        let rec = match demo::DemoRec::create(&dir) {
            Ok(rec) => rec,
            Err(e) => {
                self.owner.lock().unwrap().demo_stop();
                return Reply::err(id, format!("demo: {}: {e}", dir.display()));
            }
        };
        *self.demo.lock().unwrap() = Some(rec);
        // la demo è una sessione di ludus-rec; con una registrazione già in corso resta quella
        let running = || {
            let active = self.owner.lock().unwrap().demo().is_some();
            active && self.demo.lock().unwrap().as_ref().is_some_and(|r| r.dir() == dir)
        };
        let started = self.rec_start_if(id, &dir.to_string_lossy(), running);
        if !running() {
            // Una `demo_stop` arrivata prima che `demo` fosse pieno non ha trovato niente da chiudere.
            let left = self.demo.lock().unwrap().take_if(|r| r.dir() == dir);
            self.rec_close(&dir.to_string_lossy());
            if let Some(Err(e)) = left.map(|r| r.finish()) {
                eprintln!("ludusd: demo: {}: {e}", dir.display());
            }
            return Reply::err(id, "demo: fermata da demo_stop durante l'avvio");
        }
        // Il rifiuto perché ce n'è già una non è un guasto; restare senza sì. La demo prosegue: i passi si salvano.
        if !started.ok && self.rec.lock().unwrap().is_none() {
            let why = started.error.unwrap_or_default();
            self.emit(EventKind::Notif { text: format!("demo {scope}/{name} senza registrazione: {why}") }, true);
        }
        self.stop_tracks(Some(Priority::Owner));
        self.emit(EventKind::Notif { text: format!("demo {scope}/{name} in {}: gioca il proprietario", dir.display()) }, true);
        Reply::ok(id)
    }

    pub(super) fn stop_demo(&self, id: u64) -> Reply {
        // `owner` si rilascia prima di prendere `demo`: chi tiene `demo` aspetta `state`, e `status` tiene
        // `state` mentre aspetta `owner`.
        let Some(d) = self.owner.lock().unwrap().demo_stop() else {
            return Reply::err(id, "demo_stop: nessuna demo in corso");
        };
        let rec = self.demo.lock().unwrap().take();
        let steps = rec.map(|r| (r.dir().display().to_string(), r.finish()));
        if let Some((dir, _)) = &steps {
            self.rec_close(dir);
        }
        let text = match steps {
            Some((dir, Ok(n))) => format!("demo {}/{} finita: {n} passi in {dir}", d.scope, d.name),
            Some((dir, Err(e))) => format!("demo {}/{} finita, steps.jsonl in {dir}: {e}", d.scope, d.name),
            None => format!("demo {}/{} finita", d.scope, d.name),
        };
        self.emit(EventKind::Notif { text }, true);
        Reply::ok(id)
    }

    pub(super) fn mark_demo(&self, id: u64, text: String) -> Reply {
        if self.owner.lock().unwrap().demo().is_none() {
            return Reply::err(id, "demo_mark: nessuna demo in corso");
        }
        if let Some(rec) = self.demo.lock().unwrap().as_mut() {
            rec.mark(&text);
        }
        self.emit(EventKind::Notif { text: format!("demo: {text}") }, false);
        Reply::ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::thread;

    use ludus_proto::Command;

    use crate::owner::Policy;
    use super::super::test_support::{call, listen, wait_until};

    #[test]
    fn demo_stop_does_not_hold_the_owner_gate_while_it_waits() {
        let d = Daemon::new();
        d.set_demo_dir(std::env::temp_dir().join(format!("ludus-test-{}-demolock", std::process::id())));
        assert!(call(&d, Command::Demo { scope: "s".into(), name: "n".into() }).ok);
        // Come `demo_edge` e `on_screen_frame`, che tengono `demo` mentre chiedono `state`; `status` tiene `state` e
        // chiede `owner`: se demo_stop tiene `owner` mentre aspetta `demo`, il cerchio si chiude.
        let demo = d.demo.lock().unwrap();
        let t = thread::spawn({
            let d = Arc::clone(&d);
            move || call(&d, Command::DemoStop)
        });
        wait_until("demo_stop aspetta `demo` tenendo `owner`", || d.owner.try_lock().is_ok_and(|o| o.demo().is_none()));
        drop(demo);
        assert!(t.join().unwrap().ok);
        let _ = std::fs::remove_dir_all(d.demo_base.lock().unwrap().as_ref().unwrap());
    }

    #[test]
    fn demo_stop_closes_the_recording_it_opened() {
        let base = std::env::temp_dir().join(format!("ludus-test-{}-demorec", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let d = Daemon::new();
        d.set_demo_dir(base.clone());
        let demo = Command::Demo { scope: "s".into(), name: "n".into() };
        assert!(call(&d, demo.clone()).ok);
        let dir = d.status().rec.expect("la demo registra");
        assert!(call(&d, Command::DemoStop).ok);
        assert_eq!(d.status().rec, None, "la registrazione della demo continua dopo demo_stop");
        assert!(ludus_rec::Replay::open(Path::new(&dir)).is_ok());

        // Una registrazione aperta da altri resta.
        let mine = base.join("mia").display().to_string();
        assert!(call(&d, Command::Rec { path: mine.clone() }).ok);
        assert!(call(&d, demo).ok);
        assert!(call(&d, Command::DemoStop).ok);
        assert_eq!(d.status().rec, Some(mine));
        assert!(call(&d, Command::RecStop).ok);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn demo_stop_during_the_first_rotation_leaves_nothing_open() {
        let base = std::env::temp_dir().join(format!("ludus-test-{}-demorot", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("s/lenta")).unwrap();
        // Come in `rotation_does_not_hold_the_recording_lock`: la rotazione della demo aspetta la FIFO.
        let fifo = base.join("s/lenta/meta.json");
        assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
        let d = Daemon::new();
        d.set_demo_dir(base.clone());
        let demo = |name: &str| {
            let (d, name) = (Arc::clone(&d), name.to_string());
            thread::spawn(move || call(&d, Command::Demo { scope: "s".into(), name }))
        };
        let first = demo("prima");
        let writer = std::fs::OpenOptions::new().write(true).open(&fifo).unwrap();
        std::fs::remove_file(&fifo).unwrap();
        assert!(call(&d, Command::DemoStop).ok);
        // Una demo ripartita subito dopo ha la sua registrazione, non quella della prima.
        let second = demo("seconda");
        wait_until("seconda demo mai partita", || d.demo.lock().unwrap().is_some());
        drop(writer);
        let (first, second) = (first.join().unwrap(), second.join().unwrap());
        let rec = d.status().rec.unwrap_or_default();
        assert!(rec.contains("seconda-"), "registrazione in corso: «{rec}»");
        assert!(!first.ok, "la demo fermata durante l'avvio risponde ok");
        assert!(second.ok, "{second:?}");
        assert!(call(&d, Command::DemoStop).ok);
        assert_eq!(d.status().rec, None);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_demo_that_cannot_record_says_why() {
        let base = std::env::temp_dir().join(format!("ludus-test-{}-demonorec", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let d = Daemon::new();
        d.set_demo_dir(base.clone());
        let rx = listen(&d);
        // L'avvio della registrazione resta fermo finché nella cartella della demo non c'è l'ostacolo.
        let starting = d.rec_starting.lock().unwrap();
        let t = thread::spawn({
            let d = Arc::clone(&d);
            move || call(&d, Command::Demo { scope: "s".into(), name: "n".into() })
        });
        wait_until("demo mai partita", || d.demo.lock().unwrap().is_some());
        let dir = d.demo.lock().unwrap().as_ref().unwrap().dir().to_path_buf();
        // Un file al posto della cartella `frames`: `Recorder::start` fallisce.
        std::fs::write(dir.join("frames"), "").unwrap();
        drop(starting);
        assert!(t.join().unwrap().ok, "i passi si salvano anche senza registrazione");
        assert_eq!(d.status().rec, None);
        assert!(rx.try_iter().any(|l| l.contains("senza registrazione")), "il proprietario non sa che non si registra");
        assert!(call(&d, Command::DemoStop).ok);

        // Con una registrazione di altri la demo non avvisa: si registra già.
        assert!(call(&d, Command::Rec { path: base.join("mia").display().to_string() }).ok);
        assert!(call(&d, Command::Demo { scope: "s".into(), name: "n".into() }).ok);
        assert!(!rx.try_iter().any(|l| l.contains("senza registrazione")));
        assert!(call(&d, Command::DemoStop).ok);
        assert!(call(&d, Command::RecStop).ok);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn two_demos_with_the_same_name_do_not_share_the_folder() {
        let base = std::env::temp_dir().join(format!("ludus-test-{}-demotwice", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let d = Daemon::new();
        d.set_demo_dir(base.clone());
        d.set_owner_policy(Policy::Observe);
        let demo = Command::Demo { scope: "s".into(), name: "n".into() };
        let mut dirs = Vec::new();
        // Fermata e ripartita nello stesso secondo: più giri, perché il secondo può scattare in mezzo.
        for i in 0..4u64 {
            assert!(call(&d, demo.clone()).ok);
            dirs.push(PathBuf::from(d.status().rec.expect("la demo registra")));
            d.owner_sample(i * 1000, &PadState { buttons: 1, ..Default::default() });
            d.owner_sample(i * 1000 + 90, &PadState::default());
            assert!(call(&d, Command::DemoStop).ok);
        }
        for dir in &dirs {
            assert_eq!(std::fs::read_to_string(dir.join("steps.jsonl")).unwrap().lines().count(), 1, "{}", dir.display());
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
