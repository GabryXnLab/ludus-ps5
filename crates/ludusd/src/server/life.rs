//! Vita della console: `up`, supervisione dello stream e `down`.

use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ludus_life::{Clock, is_in_use, Console, ConsoleConfig, LifeError, StreamConfig, Supervisor};
use ludus_proto::{ConsoleState, EventKind, Reply, StreamState};

use crate::power;
use crate::config::LifeConfig;
use super::Daemon;
use super::home_nav::{HomeNav, NavState};

/// Attesa fra la richiesta di riposo e la chiusura dello stream: chiaki-ng manda GoToBed alla
/// chiusura della finestra, e il supervisore non deve ucciderlo prima.
const SLEEP_GRACE: Duration = Duration::from_millis(1500);
/// `sleep_cmd` manda solo un comando al compositore e torna subito; oltre si chiude, o `down` non risponderebbe mai.
const SLEEP_CMD_TIMEOUT: Duration = Duration::from_secs(5);
/// Dopo «PS5 in uso» un `up` esplicito risponde con errore per questo tempo: un autopilota che insiste riaprirebbe
/// ogni volta la finestra di chiaki sul desktop del proprietario; passata la grazia si riprova una volta.
const IN_USE_GRACE: Duration = Duration::from_secs(120);
/// Su ludus-pc la PS5 risponde `standby` ~11 s dopo la richiesta (2026-10-30).
const SLEEP_TIMEOUT: Duration = Duration::from_secs(45);

/// Un `up` in corso: sveglia della console e poi supervisione dello stream.
pub(super) struct Life {
    pub(super) stop: Arc<AtomicBool>,
    /// Vero dal momento in cui il supervisore ha preso in mano chiaki-ng.
    streaming: Arc<AtomicBool>,
    nav: Arc<Mutex<HomeNav>>,
    thread: JoinHandle<()>,
}

fn console_config(cfg: &LifeConfig) -> ConsoleConfig {
    let mut c = ConsoleConfig::new(&cfg.host, &cfg.key_file);
    if let Some(cmd) = &cfg.chiaki_cmd {
        c.base_cmd = cmd.clone();
    }
    c
}

/// `false`: non partito o uscito con errore. Chiuso allo scadere di `limit` vale `true`: la richiesta può essere
/// passata, e chi chiama verifica l'effetto.
fn run_quiet(cmd: &[String], limit: Duration) -> bool {
    let Some((prog, args)) = cmd.split_first() else { return false };
    let child = std::process::Command::new(prog)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    let Ok(mut child) = child else { return false };
    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Err(_) => return false,
            Ok(None) if Instant::now() >= deadline => {
                eprintln!("ludusd: {prog}: comando di riposo chiuso dopo {} s", limit.as_secs());
                let _ = child.kill();
                let _ = child.wait();
                return true;
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
        }
    }
}

impl Daemon {
    /// Segnala «frame visto» al supervisore dello stream. Lo chiamerà la percezione (sense/rec)
    /// quando riceve i frame di chiaki-ng; finché non è collegata, lo stream non arriva a `up`.
    pub fn mark_frame(&self) {
        self.frames.mark(self.clock.now());
    }

    fn set_stream(&self, stream: StreamState) {
        self.state.lock().unwrap().stream = stream;
        if stream == StreamState::Down && self.owner.lock().unwrap().assist_off() {
            *self.reflex.lock().unwrap() = None;
            self.emit(EventKind::Notif { text: "assistenza spenta: stream giù".into() }, true);
        }
        self.emit(EventKind::Stream { state: stream }, false);
    }

    pub(super) fn up(self: &Arc<Self>, id: u64) -> Reply {
        // Letto alla richiesta: uno `stop` durante sveglia e connessione vale anche per la navigazione che segue.
        let stops = self.stops.load(Ordering::Relaxed);
        let Some(cfg) = self.life_cfg.clone() else {
            return Reply::err(id, "up non disponibile: ludusd non ha un file di configurazione (LUDUS_CONFIG)");
        };
        let mut life = self.life.lock().unwrap();
        if let Some(l) = life.as_ref().filter(|l| !l.thread.is_finished()) {
            // Richiesto di nuovo dopo uno `stop`: la navigazione da fare, in corso o fermata torna voluta.
            let mut nav = l.nav.lock().unwrap();
            nav.stops = stops;
            if nav.state == NavState::Stopped {
                // A stream caduto la schermata è vecchia: si aspetta che torni.
                if self.state.lock().unwrap().stream == StreamState::Up {
                    nav.state = NavState::Running;
                    self.spawn_go_home(&l.nav, &l.stop);
                } else {
                    nav.state = NavState::Pending;
                }
            }
            return Reply::ok(id);
        }
        {
            let state = self.state.lock().unwrap();
            if let (Some(since), Some(e)) = (state.in_use_since, &state.stream_error) {
                if since.elapsed() < IN_USE_GRACE {
                    return Reply::err(id, format!("up rifiutato: la PS5 è in uso da un'altra sessione Remote Play ({e}); riprova più tardi"));
                }
            }
        }
        let stop = Arc::new(AtomicBool::new(false));
        let streaming = Arc::new(AtomicBool::new(false));
        let nav = Arc::new(Mutex::new(HomeNav { stops, state: NavState::Pending }));
        let daemon = Arc::clone(self);
        let (t_stop, t_streaming, t_nav) = (Arc::clone(&stop), Arc::clone(&streaming), Arc::clone(&nav));
        let thread = thread::spawn(move || daemon.life_loop(cfg, t_stop, t_streaming, t_nav));
        *life = Some(Life { stop, streaming, nav, thread });
        Reply::ok(id)
    }

    fn life_loop(self: &Arc<Self>, cfg: LifeConfig, stop: Arc<AtomicBool>, streaming: Arc<AtomicBool>, nav: Arc<Mutex<HomeNav>>) {
        let console_cfg = console_config(&cfg);
        let mut stream_cfg = StreamConfig::new(&cfg.nick, &cfg.host);
        if let Some(cmd) = &cfg.chiaki_cmd {
            stream_cfg.base_cmd = cmd.clone();
        }
        stream_cfg.passcode = cfg.passcode.clone();

        let woken = Console::new(console_cfg).wake_until_ready(cfg.wake_timeout());
        // Un `down` arrivato durante la sveglia ha già risposto: esito e stato non riguardano più nessuno.
        if stop.load(Ordering::Relaxed) {
            return;
        }
        match woken {
            Ok(()) => self.state.lock().unwrap().console = ConsoleState::Ready,
            Err(e) => {
                if let LifeError::Timeout(last) = &e {
                    self.state.lock().unwrap().console = *last;
                }
                self.emit(EventKind::Notif { text: format!("up fallito: {e}") }, true);
                return;
            }
        }
        let mut supervisor = Supervisor::new(stream_cfg, Arc::clone(&self.clock), self.frames.clone());
        streaming.store(true, Ordering::Relaxed);
        let last_error = supervisor.last_error();
        supervisor.run(&stop, |s| {
            let err = last_error.lock().unwrap().clone();
            let changed = {
                let mut state = self.state.lock().unwrap();
                state.in_use_since = match (&err, s) {
                    (Some(e), StreamState::Down) if is_in_use(e) => Some(Instant::now()),
                    _ => None,
                };
                std::mem::replace(&mut state.stream_error, err.clone()) != err
            };
            if let (true, Some(e)) = (changed, &err) {
                self.emit(EventKind::Notif { text: format!("stream: {e}") }, false);
            }
            self.set_stream(s);
            // Finita la navigazione, dopo una riconnessione la PS5 è dove l'ha lasciata: non si ripete.
            if s == StreamState::Up && self.screens.lock().unwrap().is_some() {
                let mut wanted = nav.lock().unwrap();
                if wanted.state == NavState::Pending {
                    wanted.state = NavState::Running;
                    self.spawn_go_home(&nav, &stop);
                }
            }
        });
    }

    pub(super) fn down(&self, id: u64) -> Reply {
        let Some(cfg) = self.life_cfg.clone() else {
            return Reply::err(id, "down non disponibile: ludusd non ha un file di configurazione (LUDUS_CONFIG)");
        };
        // Il lock resta fino alla fine: un `up` arrivato intanto parte dopo, e lo stato scritto qui non copre il suo.
        let mut slot = self.life.lock().unwrap();
        let life = slot.take();
        let mut asked_sleep = false;
        let mut refused = None;
        if let Some(life) = life {
            // Il riposo lo chiede chiaki-ng (GoToBed) mentre lo stream è ancora vivo: va fatto prima di
            // fermare il supervisore, che altrimenti chiude chiaki-ng senza mandarlo.
            if let (true, Some(cmd)) = (life.streaming.load(Ordering::Relaxed), &cfg.sleep_cmd) {
                match power::reserve(&cfg.power_log(), power::now_unix()) {
                    Ok(()) => {
                        asked_sleep = run_quiet(cmd, SLEEP_CMD_TIMEOUT);
                        thread::sleep(SLEEP_GRACE);
                    }
                    Err(e) => refused = Some(e),
                }
            }
            life.stop.store(true, Ordering::Relaxed);
            // Durante la sveglia il thread non è interrompibile: lo si lascia finire da solo.
            if life.streaming.load(Ordering::Relaxed) {
                let _ = life.thread.join();
            }
        }
        // Un `Ready` rimasto da prima mentirebbe al prossimo `up` (visto su ludus-pc: ready=0 s da riposo).
        self.state.lock().unwrap().console = ConsoleState::Unknown;
        if self.state.lock().unwrap().stream != StreamState::Down {
            self.set_stream(StreamState::Down);
        }
        if asked_sleep {
            match Console::new(console_config(&cfg)).wait_standby(SLEEP_TIMEOUT) {
                Ok(()) => self.state.lock().unwrap().console = ConsoleState::Standby,
                Err(e) => return Reply::err(id, format!("down: stream chiuso, riposo della PS5 non visto: {e}")),
            }
        }
        if let Some(e) = refused {
            return Reply::err(id, format!("down: stream chiuso, PS5 lasciata accesa per il tetto ai riposi ({e}); non ritentare"));
        }
        Reply::ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::mpsc;

    use ludus_pad::NullPad;
    use ludus_proto::Command;
    use ludus_sense::screens::Library;

    use crate::nav;
    use super::super::test_support::{call, listen, wait_until};

    /// Demone con uno script al posto di chiaki-ng e del comando di riposo; `$d` è la cartella restituita.
    fn with_fake_chiaki(name: &str, cases: &str) -> (Arc<Daemon>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("ludus-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sh = dir.join("chiaki.sh");
        std::fs::write(&sh, format!("d='{}'\ncase \"$*\" in\n{cases}\n*) exec sleep 60 ;;\nesac\n", dir.display())).unwrap();
        let cmd = vec!["sh".to_string(), sh.display().to_string()];
        let cfg = LifeConfig {
            host: "192.0.2.1".into(),
            nick: "ps5".into(),
            key_file: dir.join("key"),
            sleep_cmd: Some([cmd.clone(), vec!["--dormi".into()]].concat()),
            chiaki_cmd: Some(cmd),
            passcode: None,
            wake_timeout_s: None,
            power_log: Some(dir.join("power.log")),
        };
        (Daemon::with_config(Box::new(NullPad), Some(cfg)), dir)
    }

    #[test]
    fn stop_while_up_is_starting_cancels_the_navigation_home() {
        for phase in ["sveglia", "connessione"] {
            let wait = "*discover*) touch $d/asked; while [ ! -f $d/go ]; do sleep 0.02; done; echo 'State: ready' ;;\n--dormi) exit 1 ;;";
            let (d, dir) = with_fake_chiaki(&format!("stop-{phase}"), wait);
            d.attach_screens(Library::new(vec![], 0.2));
            d.observe_screen(Some("ps5.libreria"));
            let rx = listen(&d);
            assert!(call(&d, Command::Up).ok);
            wait_until("sveglia mai iniziata", || dir.join("asked").exists());
            if phase == "sveglia" {
                assert!(call(&d, Command::Stop).ok);
            }
            std::fs::write(dir.join("go"), "").unwrap();
            wait_until("stream mai in connessione", || d.status().stream == StreamState::Connecting);
            if phase == "connessione" {
                assert!(call(&d, Command::Stop).ok);
            }
            d.mark_frame();
            let end = Instant::now() + Duration::from_secs(10);
            let outcome = loop {
                let left = end.saturating_duration_since(Instant::now());
                let line = rx.recv_timeout(left).unwrap_or_else(|_| panic!("{phase}: la navigazione prosegue dopo stop"));
                if line.contains("home non raggiunta") {
                    break line;
                }
            };
            assert!(outcome.contains("fermata da stop"), "{phase}: {outcome}");
            assert_eq!(d.next_action.load(Ordering::Relaxed), 1, "{phase}: passi mandati dopo stop");
            assert!(call(&d, Command::Down).ok);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn down_does_not_wait_forever_for_the_sleep_command() {
        let cases = "*discover*) if [ -f $d/asleep ]; then echo 'State: standby'; else echo 'State: ready'; fi ;;\n--dormi) touch $d/asleep; exec sleep 60 ;;";
        let (d, dir) = with_fake_chiaki("sleephang", cases);
        assert!(call(&d, Command::Up).ok);
        wait_until("stream mai in connessione", || d.status().stream == StreamState::Connecting);
        let (tx, rx) = mpsc::channel();
        thread::spawn({
            let d = Arc::clone(&d);
            move || {
                let _ = tx.send(call(&d, Command::Down));
            }
        });
        let reply = rx.recv_timeout(Duration::from_secs(30)).expect("down appeso al comando di riposo");
        assert!(reply.ok, "{reply:?}");
        // La richiesta può essere partita prima del blocco: decide `discover`, non l'esito del comando.
        assert_eq!(d.status().console, ConsoleState::Standby);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn up_during_down_starts_after_it_and_keeps_its_own_state() {
        let cases = "*discover*) if [ -f $d/asleep ]; then echo 'State: standby'; rm $d/asleep; else echo 'State: ready'; fi ;;\n--dormi) touch $d/asked; sleep 0.3; touch $d/asleep ;;";
        let (d, dir) = with_fake_chiaki("updown", cases);
        assert!(call(&d, Command::Up).ok);
        wait_until("stream mai in connessione", || d.status().stream == StreamState::Connecting);
        let down = thread::spawn({
            let d = Arc::clone(&d);
            move || call(&d, Command::Down)
        });
        wait_until("riposo mai chiesto", || dir.join("asked").exists());
        let up = call(&d, Command::Up);
        let down = down.join().unwrap();
        assert!(up.ok && down.ok, "up {up:?}, down {down:?}");
        wait_until("lo stream del secondo up risulta giù", || d.status().stream == StreamState::Connecting);
        thread::sleep(Duration::from_millis(200));
        assert_eq!(d.status().stream, StreamState::Connecting);
        assert!(call(&d, Command::Down).error.unwrap_or_default().contains("tetto ai riposi"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn down_during_the_wake_up_silences_its_failure() {
        // Senza chiave la sveglia di una console in standby fallisce subito.
        let cases = "*discover*) touch $d/asked; while [ ! -f $d/go ]; do sleep 0.02; done; echo 'State: standby' ;;";
        let (d, dir) = with_fake_chiaki("downwake", cases);
        let rx = listen(&d);
        assert!(call(&d, Command::Up).ok);
        wait_until("sveglia mai iniziata", || dir.join("asked").exists());
        let life = Arc::clone(&d.life.lock().unwrap().as_ref().unwrap().streaming);
        assert!(call(&d, Command::Down).ok);
        std::fs::write(dir.join("go"), "").unwrap();
        // Il thread tiene l'altra copia: quando la lascia ha finito.
        wait_until("sveglia mai finita", || Arc::strong_count(&life) == 1);
        let lines: Vec<String> = rx.try_iter().filter(|l| l.contains("up fallito")).collect();
        assert!(lines.is_empty(), "l'agente si sveglia per un up già annullato: {lines:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn up_asked_again_after_stop_navigates_home() {
        let cases = "*discover*) touch $d/asked; while [ ! -f $d/go ]; do sleep 0.02; done; echo 'State: ready' ;;\n--dormi) exit 1 ;;";
        let (d, dir) = with_fake_chiaki("upstopup", cases);
        d.attach_screens(Library::new(vec![], 0.2));
        d.observe_screen(Some("ps5.libreria"));
        assert!(call(&d, Command::Up).ok);
        wait_until("sveglia mai iniziata", || dir.join("asked").exists());
        assert!(call(&d, Command::Stop).ok);
        assert!(call(&d, Command::Up).ok);
        std::fs::write(dir.join("go"), "").unwrap();
        wait_until("stream mai in connessione", || d.status().stream == StreamState::Connecting);
        d.mark_frame();
        wait_until("nessun passo verso la home dopo il secondo up", || d.next_action.load(Ordering::Relaxed) > 1);
        assert!(call(&d, Command::Down).ok);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Demone con `up` arrivato allo stream e la navigazione alla home già partita da `ps5.libreria`.
    fn navigating(tag: &str) -> (Arc<Daemon>, PathBuf, mpsc::Receiver<String>) {
        let cases = "*discover*) echo 'State: ready' ;;\n--dormi) exit 1 ;;";
        let (d, dir) = with_fake_chiaki(tag, cases);
        d.attach_screens(Library::new(vec![], 0.2));
        d.observe_screen(Some("ps5.libreria"));
        let rx = listen(&d);
        assert!(call(&d, Command::Up).ok);
        wait_until("stream mai in connessione", || d.status().stream == StreamState::Connecting);
        d.mark_frame();
        wait_until("la navigazione non parte", || d.next_action.load(Ordering::Relaxed) > 1);
        (d, dir, rx)
    }

    fn wait_line(rx: &mpsc::Receiver<String>, what: &str) {
        // ermetico: l'orologio è solo il limite d'attesa, non cambia l'esito
        let end = Instant::now() + Duration::from_secs(10);
        while !rx.recv_timeout(end.saturating_duration_since(Instant::now())).unwrap_or_else(|_| panic!("manca: {what}")).contains(what) {}
    }

    #[test]
    fn up_after_a_stopped_navigation_runs_it_again() {
        // `subito`: il secondo up arriva prima che il thread della navigazione si accorga dello stop.
        for when in ["subito", "dopo"] {
            let (d, dir, rx) = navigating(&format!("redo-{when}"));
            assert!(call(&d, Command::Stop).ok);
            if when == "dopo" {
                wait_line(&rx, "fermata da stop");
            }
            let before = d.next_action.load(Ordering::Relaxed);
            assert!(call(&d, Command::Up).ok);
            wait_until(&format!("{when}: il secondo up non rifà la navigazione"), || {
                d.mark_frame();
                d.next_action.load(Ordering::Relaxed) > before
            });
            // Una sola navigazione alla volta: arrivata la home, l'annuncio è uno solo.
            d.observe_screen(Some(nav::HOME));
            wait_line(&rx, "home raggiunta");
            thread::sleep(Duration::from_millis(200));
            assert!(!rx.try_iter().any(|l| l.contains("home raggiunta")), "{when}: due navigazioni");
            assert!(call(&d, Command::Down).ok);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn up_after_a_stopped_navigation_waits_for_the_stream() {
        let (d, dir, rx) = navigating("redo-giu");
        assert!(call(&d, Command::Stop).ok);
        wait_line(&rx, "fermata da stop");
        // Il supervisore annuncia solo i cambi: lo stato scritto a mano resta.
        d.set_stream(StreamState::Reconnecting);
        let before = d.next_action.load(Ordering::Relaxed);
        assert!(call(&d, Command::Up).ok);
        thread::sleep(Duration::from_millis(300));
        assert_eq!(d.next_action.load(Ordering::Relaxed), before, "preme a stream caduto");
        assert!(d.life.lock().unwrap().as_ref().unwrap().nav.lock().unwrap().state == NavState::Pending);
        assert!(call(&d, Command::Down).ok);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn up_after_reaching_home_does_not_navigate_again() {
        let (d, dir, rx) = navigating("noredo");
        d.observe_screen(Some(nav::HOME));
        wait_line(&rx, "home raggiunta");
        // L'agente è andato altrove, poi stop: la navigazione era finita, non c'è niente da rifare.
        d.observe_screen(Some("game.hsr"));
        assert!(call(&d, Command::Stop).ok);
        let before = d.next_action.load(Ordering::Relaxed);
        assert!(call(&d, Command::Up).ok);
        thread::sleep(Duration::from_millis(300));
        assert_eq!(d.next_action.load(Ordering::Relaxed), before, "up preme di nuovo dopo la home");
        assert!(call(&d, Command::Down).ok);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
