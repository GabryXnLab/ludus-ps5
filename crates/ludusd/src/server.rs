//! Socket Unix JSON Lines: una richiesta per riga, una risposta per riga; dopo `subscribe` il
//! socket porta anche il flusso di eventi.

use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ludus_life::{is_in_use, Clock, Console, ConsoleConfig, LifeError, SharedFrames, StreamConfig, Supervisor, SystemClock};
use ludus_sense::audio::{self, AudioSource};
use ludus_sense::cascade::{Cascade, OcrEngine, OcrResult, OcrRoi, TitleRule};
use ludus_sense::screens::{Library, ScreenChange};
use ludus_sense::source::{Frame, FrameSource, SourceConfig};
use ludus_pad::{Mixer, NullPad, PadSink, TICK_MS};
use ludus_rec::{Config as RecConfig, Recorder};
use ludus_proto::event::SafetyReason;
use crate::config::LifeConfig;
use crate::effect::EffectTracker;
use crate::guard::PurchaseGuard;
use crate::nav;
use crate::owner::{Change, Gate, Policy};
use crate::{demo, reflex};
use ludus_pad::owner::{monotonic_ms, OwnerReader};
use ludus_pad::PadState;
use ludus_proto::command::OwnerPresence;
use ludus_proto::event::OwnerState;
use crate::power;
use ludus_proto::{lan, to_line, Command, ConsoleState, Event, EventKind, Priority, Reply, Request, Status, StreamState};

pub struct State {
    pub console: ConsoleState,
    pub stream: StreamState,
    pub screen: Option<String>,
    pub stream_error: Option<String>,
    /// Da quando la PS5 risulta occupata da un altro Remote Play (vedi `IN_USE_GRACE`).
    in_use_since: Option<Instant>,
}

pub struct Daemon {
    started: Instant,
    state: Mutex<State>,
    subscribers: Mutex<Vec<Sender<String>>>,
    mixer: Mutex<Mixer>,
    next_action: AtomicU64,
    life_cfg: Option<LifeConfig>,
    life: Mutex<Option<Life>>,
    clock: Arc<SystemClock>,
    frames: SharedFrames,
    sense: Mutex<Option<FrameSource>>,
    audio: Mutex<Option<AudioSource>>,
    rec: Arc<Mutex<Option<Recording>>>,
    /// Un avvio di registrazione alla volta, senza tenere `rec` durante la rotazione (vedi `rec_start`).
    rec_starting: Mutex<()>,
    rec_limits: Mutex<RecLimits>,
    /// Radice delle demo; `None` = `LUDUS_DEMO_DIR` o la predefinita (vedi `demo_dir`).
    demo_base: Mutex<Option<PathBuf>>,
    screens: Mutex<Option<Cascade>>,
    /// Con l'OCR attivo la cascata riceve il frame a piena risoluzione (vedi `on_screen_frame`).
    ocr_on: AtomicBool,
    /// Effetto visibile di ogni azione (evento `action.effect`, F2.2).
    effects: Mutex<EffectTracker>,
    guard: Mutex<Guarded>,
    paused: AtomicBool,
    /// Quanti `stop` finora: la navigazione alla home che ne vede uno nuovo si ferma.
    stops: AtomicU64,
    goal: Mutex<Option<String>>,
    /// Modalità e DualSense del proprietario (traccia D, `owner.rs`).
    owner: Mutex<Gate>,
    owner_reader: Mutex<Option<OwnerReader>>,
    /// Demo in corso (DA.2): `steps.jsonl` e keyframe.
    demo: Mutex<Option<demo::DemoRec>>,
    /// `CLOCK_MONOTONIC` in ms all'avvio: converte i tempi degli eventi evdev nell'orologio del demone.
    mono_origin_ms: u64,
    /// Riflessi dell'assistenza (DB.6): lock proprio, preso senza tenere gli altri.
    reflex: Mutex<Option<reflex::Armed>>,
    /// Per i callback che non ricevono l'`Arc` (audio).
    me: Weak<Daemon>,
}

/// Guardrail più il contesto per attribuire i risultati OCR alla schermata attuale.
#[derive(Default)]
struct Guarded {
    guard: PurchaseGuard,
    /// Primo frame della cascata sulla schermata attuale: un OCR di un frame precedente è della vecchia.
    screen_seq: u64,
    /// Ultima lettura di ogni ROI sulla schermata attuale: (frame, righe). Il titolo si rilegge da solo, quindi una
    /// ROI non dice niente su ciò che si legge nelle altre.
    ocr: BTreeMap<String, (u64, Vec<String>)>,
}

impl Guarded {
    fn apply_ocr(&mut self) {
        let lines: Vec<String> = self.ocr.values().flat_map(|(_, l)| l).cloned().collect();
        self.guard.on_ocr(&lines);
    }
}

/// Tetti di disco delle registrazioni (ARCHITETTURA §10): per sessione e per la cartella madre.
#[derive(Clone, Copy)]
pub struct RecLimits {
    pub session_bytes: u64,
    pub total_bytes: u64,
}

impl Default for RecLimits {
    fn default() -> Self {
        Self { session_bytes: 20 << 30, total_bytes: 50 << 30 }
    }
}

struct Recording {
    path: String,
    recorder: Recorder,
}

/// Un `up` in corso: sveglia della console e poi supervisione dello stream.
struct Life {
    stop: Arc<AtomicBool>,
    /// Vero dal momento in cui il supervisore ha preso in mano chiaki-ng.
    streaming: Arc<AtomicBool>,
    nav: Arc<Mutex<HomeNav>>,
    thread: JoinHandle<()>,
}

/// La navigazione alla home di un `up`, condivisa fra `up`, il supervisore dello stream e il thread che naviga.
struct HomeNav {
    /// Il contatore `stops` letto all'ultima richiesta di `up` (vedi `navigate_home`).
    stops: u64,
    state: NavState,
}

#[derive(PartialEq)]
enum NavState {
    /// Parte al prossimo `stream Up`.
    Pending,
    Running,
    /// Finita senza `stop`: un altro `up` non la rifà.
    Done,
    /// Fermata da `stop`: un altro `up` la rifà.
    Stopped,
}

impl Daemon {
    /// Demone con il pad nullo: non apre mai `/dev/uinput`.
    pub fn new() -> Arc<Self> {
        Self::with_pad(Box::new(NullPad))
    }

    /// Avvia anche il thread del mixer a 125 Hz, che finisce quando il demone viene rilasciato.
    pub fn with_pad(pad: Box<dyn PadSink>) -> Arc<Self> {
        Self::with_config(pad, None)
    }

    /// Con `life_cfg` assente `up`/`down` rispondono con un errore.
    pub fn with_config(pad: Box<dyn PadSink>, life_cfg: Option<LifeConfig>) -> Arc<Self> {
        let daemon = Arc::new_cyclic(|me| Daemon {
            me: me.clone(),
            reflex: Mutex::new(None),
            started: Instant::now(),
            screens: Mutex::new(None),
            ocr_on: AtomicBool::new(false),
            effects: Mutex::new(EffectTracker::with_dump(std::env::var_os("LUDUS_EFFECT_DUMP").map(std::path::PathBuf::from))),
            guard: Mutex::new(Guarded::default()),
            state: Mutex::new(State { console: ConsoleState::Unknown, stream: StreamState::Down, screen: None, stream_error: None, in_use_since: None }),
            subscribers: Mutex::new(Vec::new()),
            mixer: Mutex::new(Mixer::new()),
            next_action: AtomicU64::new(1),
            life_cfg,
            life: Mutex::new(None),
            clock: Arc::new(SystemClock::new()),
            frames: SharedFrames::new(),
            sense: Mutex::new(None),
            audio: Mutex::new(None),
            rec: Arc::new(Mutex::new(None)),
            rec_starting: Mutex::new(()),
            rec_limits: Mutex::new(RecLimits::default()),
            demo_base: Mutex::new(None),
            paused: AtomicBool::new(false),
            stops: AtomicU64::new(0),
            goal: Mutex::new(None),
            owner: Mutex::new(Gate::new(Policy::Off)),
            owner_reader: Mutex::new(None),
            demo: Mutex::new(None),
            mono_origin_ms: monotonic_ms(),
        });
        let weak = Arc::downgrade(&daemon);
        thread::spawn(move || mixer_loop(weak, pad));
        daemon
    }

    pub fn set_rec_limits(&self, limits: RecLimits) {
        *self.rec_limits.lock().unwrap() = limits;
    }

    pub fn set_demo_dir(&self, base: PathBuf) {
        *self.demo_base.lock().unwrap() = Some(base);
    }

    /// Orologio del mixer: millisecondi monotoni dall'avvio del demone.
    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    pub fn status(&self) -> Status {
        let state = self.state.lock().unwrap();
        let owner = self.owner.lock().unwrap();
        Status {
            version: env!("CARGO_PKG_VERSION").to_string(),
            uptime_s: self.started.elapsed().as_secs_f64(),
            console: state.console,
            stream: state.stream,
            screen: state.screen.clone(),
            frames: self.sense.lock().unwrap().as_ref().map(FrameSource::count),
            rec: self.rec.lock().unwrap().as_ref().map(|r| r.path.clone()),
            paused: self.paused.load(Ordering::Relaxed),
            goal: self.goal.lock().unwrap().clone(),
            stream_error: state.stream_error.clone(),
            mode: Some(owner.mode()),
            owner: owner.presence(),
        }
    }

    /// Manda l'evento a tutti gli iscritti; chi ha chiuso il socket esce dall'elenco.
    pub fn emit(&self, kind: EventKind, wake_agent: bool) {
        let line = to_line(&Event { t: self.started.elapsed().as_secs_f64(), wake_agent, kind });
        self.subscribers.lock().unwrap().retain(|tx| tx.send(line.clone()).is_ok());
    }

    /// Segnala «frame visto» al supervisore dello stream. Lo chiamerà la percezione (sense/rec)
    /// quando riceve i frame di chiaki-ng; finché non è collegata, lo stream non arriva a `up`.
    pub fn mark_frame(&self) {
        self.frames.mark(self.clock.now());
    }

    /// Libreria delle schermate: da qui ogni frame della sorgente può dare `screen.changed`/`unknown_screen`.
    pub fn attach_screens(&self, lib: Library) {
        *self.screens.lock().unwrap() = Some(Cascade::new(lib, Vec::new()));
        self.ocr_on.store(false, Ordering::Relaxed);
    }

    /// Come `attach_screens`, con l'OCR delle `rois` sulla schermata stabile.
    pub fn attach_screens_ocr(&self, lib: Library, engine: impl OcrEngine, rois: Vec<OcrRoi>, titles: Option<TitleRule>) {
        let mut cascade = Cascade::new(lib, Vec::new()).with_ocr(engine, rois);
        if let Some(rule) = titles {
            cascade = cascade.with_titles(rule);
        }
        *self.screens.lock().unwrap() = Some(cascade);
        self.ocr_on.store(true, Ordering::Relaxed);
    }

    /// Un frame ogni ~100 ms (10 Hz a 30 fps) entra nella cascata. Senza OCR basta il grigio 640×360 (la scala
    /// di lavoro: dHash e diff riducono comunque); con l'OCR la cascata ritaglia le ROI dal frame che
    /// riceve e a 640×360 il testo di un dialogo (ROI 280×180 px) è illeggibile, quindi gli si dà il
    /// 1280×720 e `push` si riduce da sé per il resto. Costo del grigio 1280×720: vedi il test
    /// `gray_cost_for_ocr` (tests/screens.rs).
    fn on_screen_frame(&self, f: &Frame) {
        let (w, h) = if self.ocr_on.load(Ordering::Relaxed) { (OCR_W, OCR_H) } else { (SCREEN_W, SCREEN_H) };
        let gray = f.to_gray_scaled(w, h);
        let mut screens = self.screens.lock().unwrap();
        let Some(cascade) = screens.as_mut() else { return };
        let p = cascade.push(&gray);
        drop(screens);
        for line in &p.title_log {
            eprintln!("ludusd: {line} frame={}", f.seq);
        }
        let effect = self.effects.lock().unwrap().on_frame(&gray, p.stable, self.now_ms());
        if let Some(rec) = self.demo.lock().unwrap().as_mut() {
            let key = if (w, h) == (demo::KEY_W, demo::KEY_H) { gray.clone() } else { f.to_gray_scaled(demo::KEY_W, demo::KEY_H) };
            rec.on_frame(&key);
            if let Some(e) = effect.as_ref().filter(|e| e.action_id.starts_with('o')) {
                let screen = self.state.lock().unwrap().screen.clone();
                if let Err(err) = rec.on_effect(e, screen.as_deref()) {
                    eprintln!("ludusd: demo: {err}");
                }
            }
        }
        if let Some(e) = effect {
            self.emit(EventKind::ActionEffect(e), false);
        }
        if let Some(change) = p.screen {
            match change {
                ScreenChange::Changed { screen, conf, prev } => {
                    self.screen_changed(Some(&screen), f.seq, p.screen_from);
                    self.emit(EventKind::ScreenChanged { screen, conf: f64::from(conf), prev }, false);
                }
                ScreenChange::Unknown { best, conf } => {
                    self.screen_changed(None, f.seq, p.screen_from);
                    self.emit(EventKind::UnknownScreen { best, conf: Some(f64::from(conf)) }, false);
                }
            }
        }
        for r in p.ocr {
            self.observe_ocr(&r);
        }
    }

    /// Schermata attuale per `status` e per il guardrail.
    #[doc(hidden)]
    pub fn observe_screen(&self, screen: Option<&str>) {
        self.observe_screen_at(screen, 0);
    }

    /// Come `observe_screen`, col `Frame.seq` in cui il cambio è stato visto (serve a invalidare gli snap precedenti).
    #[doc(hidden)]
    pub fn observe_screen_at(&self, screen: Option<&str>, frame: u64) {
        let from = self.guard.lock().unwrap().screen_seq;
        self.guard.lock().unwrap().ocr.clear();
        self.screen_changed(screen, frame, from);
    }

    /// `from`: primo frame della cascata già sulla schermata nuova; le letture da lì in poi restano valide.
    fn screen_changed(&self, screen: Option<&str>, frame: u64, from: u64) {
        self.state.lock().unwrap().screen = screen.map(str::to_string);
        let mut g = self.guard.lock().unwrap();
        g.screen_seq = from;
        g.guard.on_screen(frame);
        g.ocr.retain(|_, (f, _)| *f >= from);
        g.apply_ocr();
    }

    /// Uno snap ha consegnato all'agente il frame `frame`: solo questi valgono come `look` di un ✕.
    #[doc(hidden)]
    pub fn observe_snap(&self, frame: u64) {
        let now = self.now_ms();
        self.guard.lock().unwrap().guard.on_snap(frame, now);
    }

    /// Risultato OCR di una ROI: sostituisce la sua lettura precedente e il guardrail vede le righe di tutte le ROI;
    /// un frame precedente all'ultimo cambio di schermata si scarta.
    #[doc(hidden)]
    pub fn observe_ocr(&self, r: &OcrResult) {
        let mut g = self.guard.lock().unwrap();
        if r.frame < g.screen_seq {
            return;
        }
        // Vuota anche quando il server OCR è caduto o non vede un testo che c'è: non smentisce la lettura di prima.
        if r.lines.iter().all(|l| l.trim().is_empty()) {
            return;
        }
        let (frame, lines) = g.ocr.entry(r.name.clone()).or_default();
        if r.frame < *frame {
            return;
        }
        if r.frame > *frame {
            *frame = r.frame;
            lines.clear();
        }
        lines.extend(r.lines.iter().cloned());
        g.apply_ocr();
    }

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
            if t_ms >= last_screen_ms.load(Ordering::Relaxed) + SCREEN_EVERY_MS {
                last_screen_ms.store(t_ms, Ordering::Relaxed);
                if let Some(d) = daemon.upgrade() {
                    d.on_screen_frame(f);
                }
            }
            let failed = record(&rec, |r| r.push_frame(t_ms, REC_W, REC_H, &f.to_rgb_scaled(REC_W, REC_H)).map(drop));
            if let Some(msg) = failed {
                eprintln!("ludusd: {msg}");
            }
        }));
    }

    /// Politica del proprietario senza lettore (i test passano i campioni con `owner_sample`).
    pub fn set_owner_policy(&self, policy: Policy) {
        self.owner.lock().unwrap().policy = policy;
    }

    /// `LUDUS_OWNER`: con `observe` o `precedence` legge il DualSense da evdev (`ludus_pad::owner`).
    pub fn attach_owner(self: &Arc<Self>, policy: Policy) {
        self.set_owner_policy(policy);
        if policy == Policy::Off {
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

    /// Un fronte del proprietario in demo diventa una pseudo-azione `o<N>` dell'`EffectTracker`.
    fn demo_edge(&self, t_ms: u64, prev: &PadState, s: &PadState) {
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
            *self.reflex.lock().unwrap() = None;
            self.emit(EventKind::Notif { text: "assistenza scaduta".into() }, true);
        }
    }

    /// Annulla tutte le tracce; con `by` le riporta come `preempted` da quella priorità.
    fn stop_tracks(&self, by: Option<Priority>) {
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

    /// L'audio serve alla registrazione e ai riflessi (gancio `reflex::on_audio`).
    pub fn attach_audio(&self, command: Vec<String>) {
        let (rec, started, me) = (Arc::clone(&self.rec), self.started, self.me.clone());
        *self.audio.lock().unwrap() = Some(AudioSource::start(command, move |t0, pcm| {
            let t_ms = t0.saturating_duration_since(started).as_millis() as u64;
            if let Some(d) = me.upgrade() {
                d.on_audio(t_ms, pcm);
            }
            if let Some(msg) = record(&rec, |r| r.push_audio(t_ms, pcm)) {
                eprintln!("ludusd: {msg}");
            }
        }));
    }

    /// Una cartella che contiene già una sessione non si riusa: la registrazione la sovrascriverebbe.
    fn rec_start(&self, id: u64, path: &str) -> Reply {
        self.rec_start_if(id, path, || true)
    }

    /// Se a fine avvio `wanted` è falso la registrazione si richiude, prima che ne parta un'altra: chi l'ha fermata
    /// durante la rotazione non poteva ancora trovarla.
    fn rec_start_if(&self, id: u64, path: &str, wanted: impl Fn() -> bool) -> Reply {
        // La rotazione può cancellare decine di GB: col lock `rec` preso fermerebbe il mixer, che ci passa a ogni tick.
        let _starting = self.rec_starting.lock().unwrap();
        if let Some(r) = self.rec.lock().unwrap().as_ref() {
            return Reply::err(id, format!("rec: registrazione già in corso in {}", r.path));
        }
        if Path::new(path).join("meta.json").exists() {
            return Reply::err(id, format!("rec: {path} contiene già una sessione"));
        }
        let cfg = RecConfig {
            clock: "ludusd_monotonic_ms".into(),
            start_ms: self.now_ms(),
            width: REC_W,
            height: REC_H,
            fps: REC_FPS,
            sample_rate: audio::RATE,
            channels: audio::CHANNELS,
        };
        let limits = *self.rec_limits.lock().unwrap();
        if let Some(parent) = Path::new(path).parent().filter(|p| !p.as_os_str().is_empty()) {
            match ludus_rec::rotate(parent, limits.total_bytes) {
                Ok(removed) => {
                    for p in removed {
                        eprintln!("ludusd: rotazione: cancellata la sessione {}", p.display());
                    }
                }
                Err(e) => eprintln!("ludusd: rotazione in {} non eseguita: {e}", parent.display()),
            }
        }
        match Recorder::start(Path::new(path), cfg) {
            Ok(recorder) => {
                let recorder = recorder.with_max_bytes(limits.session_bytes);
                *self.rec.lock().unwrap() = Some(Recording { path: path.to_string(), recorder });
                if !wanted() {
                    self.rec_close(path);
                    return Reply::err(id, format!("rec: {path}: fermata durante l'avvio"));
                }
                Reply::ok(id)
            }
            Err(e) => Reply::err(id, format!("rec: {path}: {e}")),
        }
    }

    fn rec_stop(&self, id: u64) -> Reply {
        // Durante la rotazione la registrazione chiesta non c'è ancora: si aspetta che parta, o resterebbe aperta.
        let _starting = self.rec_starting.lock().unwrap();
        let Some(r) = self.rec.lock().unwrap().take() else { return Reply::err(id, "rec_stop: nessuna registrazione in corso") };
        match r.recorder.finish() {
            Ok(()) => Reply::ok(id),
            Err(e) => Reply::err(id, format!("rec_stop: {}: {e}", r.path)),
        }
    }

    /// Chiude la registrazione in corso solo se è quella in `path`: `demo_stop` chiude la sua, non una di altri.
    fn rec_close(&self, path: &str) {
        let r = self.rec.lock().unwrap().take_if(|r| r.path == path);
        if let Some(Err(e)) = r.map(|r| r.recorder.finish()) {
            self.emit(EventKind::Notif { text: format!("registrazione in {path} non chiusa: {e}") }, true);
        }
    }

    fn snap(&self, id: u64, path: &str) -> Reply {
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

    fn set_stream(&self, stream: StreamState) {
        self.state.lock().unwrap().stream = stream;
        if stream == StreamState::Down && self.owner.lock().unwrap().assist_off() {
            *self.reflex.lock().unwrap() = None;
            self.emit(EventKind::Notif { text: "assistenza spenta: stream giù".into() }, true);
        }
        self.emit(EventKind::Stream { state: stream }, false);
    }

    fn up(self: &Arc<Self>, id: u64) -> Reply {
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

    fn spawn_go_home(self: &Arc<Self>, nav: &Arc<Mutex<HomeNav>>, stop: &Arc<AtomicBool>) {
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

    fn down(&self, id: u64) -> Reply {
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

    fn handle(self: &Arc<Self>, request: Request, writer: &Arc<Mutex<UnixStream>>) -> Reply {
        match request.cmd {
            Command::Status => Reply { status: Some(self.status()), ..Reply::ok(request.id) },
            Command::Subscribe => {
                let (tx, rx) = mpsc::channel::<String>();
                self.subscribers.lock().unwrap().push(tx);
                let writer = Arc::clone(writer);
                thread::spawn(move || {
                    for line in rx {
                        if write_line(&writer, &line).is_err() {
                            break;
                        }
                    }
                });
                Reply::ok(request.id)
            }
            Command::Act { lan, look, expect } => self.act(request.id, &lan, look, expect.as_deref()),
            Command::Pause => {
                if !self.paused.swap(true, Ordering::Relaxed) {
                    self.stop_tracks(None);
                    self.emit(EventKind::Notif { text: "agente in pausa".into() }, true);
                }
                Reply::ok(request.id)
            }
            Command::Resume => {
                if self.paused.swap(false, Ordering::Relaxed) {
                    self.emit(EventKind::Notif { text: "agente ripreso".into() }, true);
                }
                Reply::ok(request.id)
            }
            Command::Goal { text } => {
                self.emit(EventKind::Notif { text: format!("obiettivo: {text}") }, true);
                *self.goal.lock().unwrap() = Some(text);
                Reply::ok(request.id)
            }
            Command::Approve { ttl_ms } => {
                self.guard.lock().unwrap().guard.approve(self.now_ms(), ttl_ms);
                Reply::ok(request.id)
            }
            Command::Assist { on: true, rules, shadow, ttl_s } => {
                let shadow = shadow.unwrap_or(false);
                // regole e campioni si leggono qui, una volta: il ciclo dell'audio non fa I/O
                let engine = match &rules {
                    Some(list) => match reflex::load(&reflex::workspace(), list, self.now_ms()) {
                        Ok(e) => Some(e),
                        Err(e) => return Reply::err(request.id, format!("assist: {e}")),
                    },
                    None => None,
                };
                let r = self.owner.lock().unwrap().assist_on(self.now_ms(), rules.unwrap_or_default(), shadow, ttl_s);
                match r {
                    Ok(()) => {
                        let mut armed = self.reflex.lock().unwrap();
                        let engine = engine.or_else(|| armed.take().map(|a| a.engine)).unwrap_or_default();
                        *armed = Some(reflex::Armed { engine, shadow });
                        drop(armed);
                        self.stop_tracks(Some(Priority::Owner));
                        self.emit(EventKind::Notif { text: "assistenza accesa".into() }, true);
                        Reply::ok(request.id)
                    }
                    Err(e) => Reply::err(request.id, e),
                }
            }
            Command::Assist { on: false, .. } => {
                *self.reflex.lock().unwrap() = None;
                if self.owner.lock().unwrap().assist_off() {
                    self.emit(EventKind::Notif { text: "assistenza spenta".into() }, true);
                }
                Reply::ok(request.id)
            }
            Command::ReflexList => match reflex::control(self.reflex.lock().unwrap().as_mut(), None) {
                Ok(list) => Reply { reflexes: list, ..Reply::ok(request.id) },
                Err(e) => Reply::err(request.id, e),
            },
            Command::ReflexEnable { rule } => self.reflex_set(request.id, &rule, true),
            Command::ReflexDisable { rule } => self.reflex_set(request.id, &rule, false),
            Command::Demo { scope, name } => {
                if !(scope.split('/').all(is_demo_part) && is_demo_part(&name)) {
                    return Reply::err(request.id, format!("demo: ambito «{scope}» o nome «{name}» non validi (minuscole, cifre, «_ . -»)"));
                }
                let r = self.owner.lock().unwrap().demo_start(scope.clone(), name.clone());
                if let Err(e) = r {
                    return Reply::err(request.id, e);
                }
                let dir = demo_dir(self.demo_base.lock().unwrap().clone(), &scope, &name);
                let rec = match demo::DemoRec::create(&dir) {
                    Ok(rec) => rec,
                    Err(e) => {
                        self.owner.lock().unwrap().demo_stop();
                        return Reply::err(request.id, format!("demo: {}: {e}", dir.display()));
                    }
                };
                *self.demo.lock().unwrap() = Some(rec);
                // la demo è una sessione di ludus-rec; con una registrazione già in corso resta quella
                let running = || {
                    let active = self.owner.lock().unwrap().demo().is_some();
                    active && self.demo.lock().unwrap().as_ref().is_some_and(|r| r.dir() == dir)
                };
                let _ = self.rec_start_if(request.id, &dir.to_string_lossy(), running);
                if !running() {
                    // Una `demo_stop` arrivata prima che `demo` fosse pieno non ha trovato niente da chiudere.
                    let left = self.demo.lock().unwrap().take_if(|r| r.dir() == dir);
                    self.rec_close(&dir.to_string_lossy());
                    if let Some(Err(e)) = left.map(|r| r.finish()) {
                        eprintln!("ludusd: demo: {}: {e}", dir.display());
                    }
                    return Reply::err(request.id, "demo: fermata da demo_stop durante l'avvio");
                }
                self.stop_tracks(Some(Priority::Owner));
                self.emit(EventKind::Notif { text: format!("demo {scope}/{name} in {}: gioca il proprietario", dir.display()) }, true);
                Reply::ok(request.id)
            }
            Command::DemoStop => {
                // `owner` si rilascia prima di prendere `demo`: chi tiene `demo` aspetta `state`, e `status` tiene
                // `state` mentre aspetta `owner`.
                let Some(d) = self.owner.lock().unwrap().demo_stop() else {
                    return Reply::err(request.id, "demo_stop: nessuna demo in corso");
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
                Reply::ok(request.id)
            }
            Command::DemoMark { text } => {
                if self.owner.lock().unwrap().demo().is_none() {
                    return Reply::err(request.id, "demo_mark: nessuna demo in corso");
                }
                if let Some(rec) = self.demo.lock().unwrap().as_mut() {
                    rec.mark(&text);
                }
                self.emit(EventKind::Notif { text: format!("demo: {text}") }, false);
                Reply::ok(request.id)
            }
            Command::Snap { path } => self.snap(request.id, &path),
            Command::Rec { path } => self.rec_start(request.id, &path),
            Command::RecStop => self.rec_stop(request.id),
            Command::Up => self.up(request.id),
            Command::Down => self.down(request.id),
            Command::Stop => {
                self.stops.fetch_add(1, Ordering::Relaxed);
                // I riflessi si disarmano prima: uno scatto già uscito dal motore arriva al mixer e non li trova più.
                self.owner.lock().unwrap().assist_off();
                *self.reflex.lock().unwrap() = None;
                self.stop_tracks(None);
                self.emit(EventKind::Safety { reason: SafetyReason::Stop, detail: None }, true);
                Reply::ok(request.id)
            }
        }
    }

    /// L'`act` dei client. Il lock del mixer copre controlli e submit: un `look` vale un solo ✕ anche con due client
    /// insieme, e un act non scavalca una pausa o il proprietario arrivati fra il controllo e il submit.
    fn act(&self, id: u64, text: &str, look: Option<u64>, expect: Option<&str>) -> Reply {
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
    fn submit_nav(&self, mixer: MutexGuard<Mixer>, text: &str) -> Reply {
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

    fn serve_client(self: Arc<Self>, stream: UnixStream) -> io::Result<()> {
        let writer = Arc::new(Mutex::new(stream.try_clone()?));
        // Un'iscrizione per connessione: con due ogni evento arriverebbe doppio.
        let mut subscribed = false;
        for line in BufReader::new(stream).lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let reply = match serde_json::from_str::<Request>(&line) {
                Ok(request) if subscribed && matches!(request.cmd, Command::Subscribe) => Reply::ok(request.id),
                Ok(request) => {
                    subscribed |= matches!(request.cmd, Command::Subscribe);
                    self.handle(request, &writer)
                }
                // L'id si recupera se c'è, così il client abbina comunque l'errore alla richiesta.
                Err(e) => {
                    let id = serde_json::from_str::<serde_json::Value>(&line)
                        .ok()
                        .and_then(|v| v.get("id").and_then(|id| id.as_u64()))
                        .unwrap_or(0);
                    Reply::err(id, format!("richiesta non valida: {e}"))
                }
            };
            write_line(&writer, &to_line(&reply))?;
        }
        Ok(())
    }
}

/// Riflessi (DB.6): il motore sta in `reflex.rs`, qui solo il passaggio al guardrail e al mixer.
impl Daemon {
    /// Un blocco PCM da 10 ms che finisce a `t_ms` (orologio del demone). Restituisce gli scatti del motore, anche
    /// quelli in ombra o fermati dal guardrail. Senza assistenza accesa non fa nulla.
    #[doc(hidden)]
    pub fn on_audio(&self, t_ms: u64, pcm: &[i16]) -> usize {
        let arrived = Instant::now();
        let (outcomes, shadow) = match self.reflex.lock().unwrap().as_mut() {
            Some(a) => (a.engine.on_audio(t_ms, pcm), a.shadow),
            None => return 0,
        };
        let fires = outcomes.iter().filter(|o| matches!(o, ludus_reflex::Outcome::Fired(_))).count();
        for o in outcomes {
            let elapsed = arrived.elapsed().as_secs_f64() * 1000.0;
            match reflex::step(o, shadow, elapsed) {
                reflex::Step::Event { kind, wake_agent } => self.emit(kind, wake_agent),
                reflex::Step::Press { rule, count, action, lan, signal_ms } => self.reflex_press(rule, count, &action, &lan, signal_ms, arrived),
            }
        }
        fires
    }

    fn reflex_set(&self, id: u64, rule: &str, on: bool) -> Reply {
        match reflex::control(self.reflex.lock().unwrap().as_mut(), Some((rule, on))) {
            Ok(_) => Reply::ok(id),
            Err(e) => Reply::err(id, e),
        }
    }

    fn reflex_press(&self, rule: String, count: u32, action: &lan::Action, text: &str, signal_ms: f64, arrived: Instant) {
        let checked = self.guard.lock().unwrap().guard.check_reflex(action);
        if let Err(detail) = checked {
            return self.emit(EventKind::Safety { reason: SafetyReason::ForbiddenInput, detail: Some(format!("{rule}: {detail}")) }, false);
        }
        let action_id = format!("a{}", self.next_action.fetch_add(1, Ordering::Relaxed));
        // come in `submit_locked`: il lock resta preso fino all'emissione di `started`
        let mut mixer = self.mixer.lock().unwrap();
        // Sotto il lock: spenti fra lo scatto e qui (stop, assist off, scadenza) non si preme più.
        if self.reflex.lock().unwrap().as_ref().is_none_or(|a| a.shadow) {
            return;
        }
        match mixer.submit(&action_id, Priority::Reflex, action, Some(text), self.now_ms()) {
            Ok(started) => {
                let lat_ms = signal_ms + arrived.elapsed().as_secs_f64() * 1000.0;
                self.emit(started, false);
                drop(mixer);
                self.emit(reflex::fired(rule, count, lat_ms, false), false);
            }
            Err(rejection) => {
                drop(mixer);
                let reason = rejection.safety.unwrap_or(SafetyReason::ForbiddenInput);
                self.emit(EventKind::Safety { reason, detail: Some(format!("{rule}: {}", rejection.detail)) }, false);
            }
        }
    }
}

fn mixer_loop(daemon: Weak<Daemon>, mut pad: Box<dyn PadSink>) {
    let tick = Duration::from_millis(TICK_MS);
    let mut deadline = Instant::now();
    loop {
        // Dopo un ritardo si salta, non si recupera a raffica. Un ritardo sotto TICK_MS lascia la scadenza
        // sulla griglia, quindi il tick seguente arriva prima di TICK_MS: Mixer::tick non ci conta.
        deadline = (deadline + tick).max(Instant::now());
        thread::sleep(deadline.saturating_duration_since(Instant::now()));
        let Some(daemon) = daemon.upgrade() else { return };
        let mut mixer = daemon.mixer.lock().unwrap();
        let now = daemon.now_ms();
        let (state, events) = mixer.tick(now);
        for event in events {
            daemon.action_ended(&event, now);
            daemon.emit(event, false);
        }
        drop(mixer);
        if let Err(e) = pad.write(&state) {
            eprintln!("ludusd: scrittura sul pad fallita: {e}");
        }
        if let Some(msg) = record(&daemon.rec, |r| r.push_input(now, &state)) {
            daemon.emit(EventKind::Notif { text: msg }, true);
        }
        daemon.owner_poll(now);
    }
}

/// Applica `f` alla registrazione in corso; al primo errore la chiude (quanto scritto resta leggibile)
/// e ne restituisce il motivo.
fn record(rec: &Mutex<Option<Recording>>, f: impl FnOnce(&mut Recorder) -> io::Result<()>) -> Option<String> {
    let mut guard = rec.lock().unwrap();
    let e = f(&mut guard.as_mut()?.recorder).err()?;
    let r = guard.take()?;
    let _ = r.recorder.finish();
    Some(format!("registrazione in {} interrotta: {e}", r.path))
}

fn write_line(writer: &Mutex<UnixStream>, line: &str) -> io::Result<()> {
    let mut w = writer.lock().unwrap();
    w.write_all(line.as_bytes())?;
    w.write_all(b"\n")
}

/// Apre il socket. Un file rimasto da un demone morto si rimuove; se un demone risponde ancora,
/// errore: non si ruba il socket a un `ludusd` vivo.
pub fn bind(path: &Path) -> io::Result<UnixListener> {
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            return Err(io::Error::new(io::ErrorKind::AddrInUse, format!("un ludusd risponde già su {}", path.display())));
        }
        std::fs::remove_file(path)?;
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    UnixListener::bind(path)
}

/// Con i descrittori finiti `accept` fallisce subito: senza pausa il ciclo occuperebbe un core.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

pub fn run(daemon: Arc<Daemon>, listener: UnixListener) -> io::Result<()> {
    for stream in listener.incoming() {
        // Un client già andato o i descrittori finiti (EMFILE) passano: uscire fermerebbe il pad e lo stream di tutti.
        let stream = match stream {
            Ok(s) => s,
            Err(e) => {
                eprintln!("ludusd: accept: {e}");
                thread::sleep(ACCEPT_RETRY);
                continue;
            }
        };
        let daemon = Arc::clone(&daemon);
        thread::spawn(move || {
            if let Err(e) = daemon.serve_client(stream) {
                eprintln!("ludusd: client chiuso con errore: {e}");
            }
        });
    }
    Ok(())
}

/// Video ridotto della registrazione v0: raw RGB a 320x180 e 10 fps fa ~1,7 MB/s (~6 GB/ora).
const REC_W: u32 = 320;
const REC_H: u32 = 180;
const REC_FPS: u32 = 10;
const SCREEN_EVERY_MS: u64 = 90;
/// Dal centro di controllo alla home ci sono voluti ~3 s a mano; 45 s lasciano spazio a qualche
/// tentativo e al primo frame classificato dopo `Up`.
const NAV_TIMEOUT: Duration = Duration::from_secs(45);
/// Attesa massima del cambio di schermata dopo un'azione di navigazione: la classificazione chiede
/// alcuni frame uguali di fila a 10 Hz, le animazioni della PS5 durano meno di un secondo.
const NAV_SETTLE: Duration = Duration::from_millis(2500);
const NAV_POLL: Duration = Duration::from_millis(50);
const SCREEN_W: u32 = 640;
const SCREEN_H: u32 = 360;
const OCR_W: u32 = 1280;
const OCR_H: u32 = 720;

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

#[cfg(test)]
mod tests {
    use super::*;
    use image::GrayImage;
    use ludus_sense::cascade::{ps5_settings_titles, OCR_AFTER};

    fn call(d: &Arc<Daemon>, cmd: Command) -> Reply {
        let (a, _b) = UnixStream::pair().unwrap();
        d.handle(Request { id: 1, cmd }, &Arc::new(Mutex::new(a)))
    }

    fn act(lan: &str) -> Command {
        Command::Act { lan: lan.into(), look: None, expect: None }
    }

    /// ✕ con uno snap fresco e la conseguenza dichiarata: lo ferma solo il testo della schermata.
    fn press_x(d: &Arc<Daemon>, frame: u64) -> Reply {
        d.observe_snap(frame);
        call(d, Command::Act { lan: "X".into(), look: Some(frame), expect: Some("apre il menu".into()) })
    }

    fn ocr(name: &str, frame: u64, lines: &[&str]) -> OcrResult {
        OcrResult { name: name.into(), frame, lines: lines.iter().map(|l| l.to_string()).collect(), ms: 1.0 }
    }

    fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !ok() {
            assert!(Instant::now() < end, "{what}");
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn payment_text_survives_the_reading_of_another_roi() {
        let d = Daemon::new();
        d.observe_ocr(&ocr("dialogo", 10, &["Conferma acquisto"]));
        // Sfondo animato: si rilegge il solo titolo, da un frame più nuovo.
        d.observe_ocr(&ocr("titolo", 25, &["PlayStation Store"]));
        assert!(press_x(&d, 30).error.unwrap_or_default().contains("pagamento"));
        // La stessa ROI riletta senza il testo di pagamento sblocca.
        d.observe_ocr(&ocr("dialogo", 40, &["Giochi"]));
        assert!(press_x(&d, 41).ok);
    }

    #[test]
    fn empty_reading_is_not_a_missing_payment_text() {
        let d = Daemon::new();
        d.observe_ocr(&ocr("dialogo", 10, &["Conferma acquisto"]));
        d.observe_ocr(&ocr("dialogo", 20, &[]));
        assert!(press_x(&d, 21).error.unwrap_or_default().contains("pagamento"), "il server OCR caduto risponde vuoto");
        d.observe_screen(Some("ps5.home"));
        assert!(press_x(&d, 22).ok, "un cambio di schermata riparte da zero");
    }

    #[test]
    fn payment_read_while_the_title_decides_the_screen_still_blocks() {
        let px: Vec<u8> = (0..1280 * 720).flat_map(|i| [(i % 1280 / 6) as u8; 4]).collect();
        let frame = |seq| Frame { seq, at: Instant::now(), width: 1280, height: 720, bgrx: Arc::new(px.clone()) };
        let mut lib = Library::new(vec![], 0.2);
        lib.add("ps5.impostazioni", &frame(0).to_gray_scaled(320, 180));
        struct Fake;
        impl OcrEngine for Fake {
            /// La ROI alta 480 è il dialogo, l'altra il titolo.
            fn read(&mut self, roi: &GrayImage) -> Vec<String> {
                vec![if roi.height() == 480 { "Conferma acquisto" } else { "Sistema" }.to_string()]
            }
        }
        let (title_roi, titles) = ps5_settings_titles();
        let dialog = OcrRoi { name: "dialogo".into(), roi: [240, 120, 800, 480], screen: None };
        let d = Daemon::new();
        d.attach_screens_ocr(lib, Fake, vec![dialog, title_roi], Some(titles));
        let mut seq = 0;
        wait_until("titolo mai letto", || {
            seq += 1;
            d.on_screen_frame(&frame(seq));
            d.status().screen.as_deref() == Some("ps5.impostazioni_sistema")
        });
        for _ in 0..OCR_AFTER {
            seq += 1;
            d.on_screen_frame(&frame(seq));
        }
        assert!(press_x(&d, seq).error.unwrap_or_default().contains("pagamento"));
    }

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
    fn rotation_does_not_hold_the_recording_lock() {
        let parent = std::env::temp_dir().join(format!("ludus-test-{}-rotlock", std::process::id()));
        let _ = std::fs::remove_dir_all(&parent);
        std::fs::create_dir_all(parent.join("lenta")).unwrap();
        // Una FIFO al posto di meta.json: la rotazione resta ferma in lettura finché il test non la chiude.
        let fifo = parent.join("lenta/meta.json");
        assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
        let d = Daemon::new();
        let t = thread::spawn({
            let (d, path) = (Arc::clone(&d), parent.join("nuova").display().to_string());
            move || call(&d, Command::Rec { path })
        });
        let writer = std::fs::OpenOptions::new().write(true).open(&fifo).unwrap();
        // Il mixer passa da `rec` a ogni tick: fermo qui, il pad resta com'era.
        let free = d.rec.try_lock().is_ok();
        drop(writer);
        assert!(t.join().unwrap().ok);
        assert!(call(&d, Command::RecStop).ok);
        let _ = std::fs::remove_dir_all(&parent);
        assert!(free, "la rotazione tiene il lock della registrazione");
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
            let (tx, rx) = mpsc::channel();
            d.subscribers.lock().unwrap().push(tx);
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
    fn an_accept_error_does_not_end_the_server() {
        let sock = std::env::temp_dir().join(format!("ludus-test-{}-accept.sock", std::process::id()));
        let listener = bind(&sock).unwrap();
        // Non bloccante e senza client: `accept` risponde subito con un errore (`WouldBlock`).
        listener.set_nonblocking(true).unwrap();
        let t = thread::spawn(move || run(Daemon::new(), listener));
        thread::sleep(Duration::from_millis(200));
        assert!(!t.is_finished(), "run() esce al primo errore di accept");
        let reply = crate::client::Client::connect(&sock).unwrap().call(Command::Status).unwrap();
        assert!(reply.ok, "{reply:?}");
        let _ = std::fs::remove_file(&sock);
    }

    #[test]
    fn payment_text_survives_a_title_read_again_on_the_same_still_page() {
        let px: Vec<u8> = (0..1280 * 720).flat_map(|i| [(i % 1280 / 6) as u8; 4]).collect();
        let frame = |seq| Frame { seq, at: Instant::now(), width: 1280, height: 720, bgrx: Arc::new(px.clone()) };
        let mut lib = Library::new(vec![], 0.2);
        lib.add("ps5.impostazioni", &frame(0).to_gray_scaled(320, 180));
        /// Il titolo (l'altra ROI è alta 480) esce vuoto la prima volta, come fa RapidOCR.
        struct Fake(bool);
        impl OcrEngine for Fake {
            fn read(&mut self, roi: &GrayImage) -> Vec<String> {
                match roi.height() {
                    480 => vec!["Conferma acquisto".into()],
                    _ if std::mem::replace(&mut self.0, true) => vec!["Sistema".into()],
                    _ => vec![],
                }
            }
        }
        let (title_roi, titles) = ps5_settings_titles();
        let dialog = OcrRoi { name: "dialogo".into(), roi: [240, 120, 800, 480], screen: None };
        let d = Daemon::new();
        d.attach_screens_ocr(lib, Fake(false), vec![dialog, title_roi], Some(titles));
        let mut seq = 0;
        wait_until("titolo mai letto", || {
            seq += 1;
            d.on_screen_frame(&frame(seq));
            d.status().screen.as_deref() == Some("ps5.impostazioni_sistema")
        });
        for _ in 0..20 {
            seq += 1;
            d.on_screen_frame(&frame(seq));
        }
        assert!(press_x(&d, seq).error.unwrap_or_default().contains("pagamento"), "✕ libero sulla conferma d'acquisto");
    }

    #[test]
    fn a_reflex_already_fired_does_not_press_after_stop() {
        for how in ["stop", "assist off"] {
            let d = Daemon::new();
            *d.reflex.lock().unwrap() = Some(reflex::Armed { engine: Default::default(), shadow: false });
            let (tx, rx) = mpsc::channel();
            d.subscribers.lock().unwrap().push(tx);
            let cmd = if how == "stop" { Command::Stop } else { Command::Assist { on: false, rules: None, shadow: None, ttl_s: None } };
            assert!(call(&d, cmd).ok);
            // Lo scatto era uscito dal motore prima dello stop e arriva adesso al mixer.
            d.reflex_press("r".into(), 1, &lan::parse("R1:900").unwrap(), "R1:900", 0.0, Instant::now());
            assert!(d.mixer.lock().unwrap().is_idle(), "{how}: il riflesso preme dopo la risposta");
            assert!(!rx.try_iter().any(|l| l.contains("action.started")), "{how}");
        }
    }

    #[test]
    fn stop_disarms_the_reflexes_before_clearing_the_mixer() {
        let d = Daemon::new();
        *d.reflex.lock().unwrap() = Some(reflex::Armed { engine: Default::default(), shadow: false });
        let mixer = d.mixer.lock().unwrap();
        let t = thread::spawn({
            let d = Arc::clone(&d);
            move || call(&d, Command::Stop)
        });
        wait_until("stop svuota il mixer coi riflessi ancora armati", || d.reflex.lock().unwrap().is_none());
        drop(mixer);
        assert!(t.join().unwrap().ok);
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

    #[test]
    fn rec_stop_during_the_rotation_closes_the_recording_that_is_starting() {
        let parent = std::env::temp_dir().join(format!("ludus-test-{}-recstoprot", std::process::id()));
        let _ = std::fs::remove_dir_all(&parent);
        std::fs::create_dir_all(parent.join("lenta")).unwrap();
        let fifo = parent.join("lenta/meta.json");
        assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
        let d = Daemon::new();
        let start = thread::spawn({
            let (d, path) = (Arc::clone(&d), parent.join("nuova").display().to_string());
            move || call(&d, Command::Rec { path })
        });
        let writer = std::fs::OpenOptions::new().write(true).open(&fifo).unwrap();
        let stop = thread::spawn({
            let d = Arc::clone(&d);
            move || call(&d, Command::RecStop)
        });
        thread::sleep(Duration::from_millis(100));
        drop(writer);
        assert!(start.join().unwrap().ok);
        let stopped = stop.join().unwrap();
        assert_eq!(d.status().rec, None, "registrazione aperta dopo rec_stop ({stopped:?})");
        assert!(stopped.ok, "{stopped:?}");
        assert!(ludus_rec::Replay::open(&parent.join("nuova")).is_ok());
        let _ = std::fs::remove_dir_all(&parent);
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
        let (tx, rx) = mpsc::channel();
        d.subscribers.lock().unwrap().push(tx);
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
        let (tx, rx) = mpsc::channel();
        d.subscribers.lock().unwrap().push(tx);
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
