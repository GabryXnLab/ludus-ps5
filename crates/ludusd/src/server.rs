//! Socket Unix JSON Lines: una richiesta per riga, una risposta per riga; dopo `subscribe` il
//! socket porta anche il flusso di eventi.

use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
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
    rec_limits: Mutex<RecLimits>,
    screens: Mutex<Option<Cascade>>,
    /// Con l'OCR attivo la cascata riceve il frame a piena risoluzione (vedi `on_screen_frame`).
    ocr_on: AtomicBool,
    /// Effetto visibile di ogni azione (evento `action.effect`, F2.2).
    effects: Mutex<EffectTracker>,
    guard: Mutex<Guarded>,
    paused: AtomicBool,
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
    /// Sequenza della cascata all'ultimo cambio di schermata: un OCR di un frame precedente è della vecchia.
    screen_seq: u64,
    /// Righe già lette dal frame `ocr_frame`: le ROI dello stesso frame arrivano in `poll` diversi.
    ocr_frame: u64,
    ocr_lines: Vec<String>,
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
    thread: JoinHandle<()>,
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
            rec_limits: Mutex::new(RecLimits::default()),
            paused: AtomicBool::new(false),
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
            self.guard.lock().unwrap().screen_seq = p.seq;
            match change {
                ScreenChange::Changed { screen, conf, prev } => {
                    self.observe_screen_at(Some(&screen), f.seq);
                    self.emit(EventKind::ScreenChanged { screen, conf: f64::from(conf), prev }, false);
                }
                ScreenChange::Unknown { best, conf } => {
                    self.observe_screen_at(None, f.seq);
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
        self.state.lock().unwrap().screen = screen.map(str::to_string);
        self.guard.lock().unwrap().guard.on_screen(frame);
    }

    /// Uno snap ha consegnato all'agente il frame `frame`: solo questi valgono come `look` di un ✕.
    #[doc(hidden)]
    pub fn observe_snap(&self, frame: u64) {
        let now = self.now_ms();
        self.guard.lock().unwrap().guard.on_snap(frame, now);
    }

    /// Risultato OCR di una ROI: le righe delle ROI dello stesso frame si uniscono prima del guardrail;
    /// un frame precedente all'ultimo cambio di schermata si scarta.
    #[doc(hidden)]
    pub fn observe_ocr(&self, r: &OcrResult) {
        let mut g = self.guard.lock().unwrap();
        if r.frame < g.screen_seq {
            return;
        }
        if g.ocr_frame != r.frame {
            g.ocr_frame = r.frame;
            g.ocr_lines.clear();
        }
        g.ocr_lines.extend(r.lines.iter().cloned());
        let lines = g.ocr_lines.clone();
        g.guard.on_ocr(&lines);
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
        let events = self.mixer.lock().unwrap().stop();
        for event in events {
            let event = match (event, by) {
                (EventKind::ActionCancelled(a), Some(p)) => EventKind::ActionPreempted(ludus_proto::event::ActionEvent { by: Some(p), ..a }),
                (e, _) => e,
            };
            self.emit(event, false);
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
        let mut rec = self.rec.lock().unwrap();
        if let Some(r) = rec.as_ref() {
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
                *rec = Some(Recording { path: path.to_string(), recorder });
                Reply::ok(id)
            }
            Err(e) => Reply::err(id, format!("rec: {path}: {e}")),
        }
    }

    fn rec_stop(&self, id: u64) -> Reply {
        let Some(r) = self.rec.lock().unwrap().take() else { return Reply::err(id, "rec_stop: nessuna registrazione in corso") };
        match r.recorder.finish() {
            Ok(()) => Reply::ok(id),
            Err(e) => Reply::err(id, format!("rec_stop: {}: {e}", r.path)),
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
        let Some(cfg) = self.life_cfg.clone() else {
            return Reply::err(id, "up non disponibile: ludusd non ha un file di configurazione (LUDUS_CONFIG)");
        };
        let mut life = self.life.lock().unwrap();
        if life.as_ref().is_some_and(|l| !l.thread.is_finished()) {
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
        let daemon = Arc::clone(self);
        let (t_stop, t_streaming) = (Arc::clone(&stop), Arc::clone(&streaming));
        let thread = thread::spawn(move || daemon.life_loop(cfg, t_stop, t_streaming));
        *life = Some(Life { stop, streaming, thread });
        Reply::ok(id)
    }

    fn life_loop(self: &Arc<Self>, cfg: LifeConfig, stop: Arc<AtomicBool>, streaming: Arc<AtomicBool>) {
        let console_cfg = console_config(&cfg);
        let mut stream_cfg = StreamConfig::new(&cfg.nick, &cfg.host);
        if let Some(cmd) = &cfg.chiaki_cmd {
            stream_cfg.base_cmd = cmd.clone();
        }
        stream_cfg.passcode = cfg.passcode.clone();

        match Console::new(console_cfg).wake_until_ready(cfg.wake_timeout()) {
            Ok(()) => self.state.lock().unwrap().console = ConsoleState::Ready,
            Err(e) => {
                if let LifeError::Timeout(last) = &e {
                    self.state.lock().unwrap().console = *last;
                }
                self.emit(EventKind::Notif { text: format!("up fallito: {e}") }, true);
                return;
            }
        }
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let mut supervisor = Supervisor::new(stream_cfg, Arc::clone(&self.clock), self.frames.clone());
        streaming.store(true, Ordering::Relaxed);
        let mut navigating = false;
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
            // Una volta per `up`: dopo una riconnessione la PS5 è dove l'ha lasciata la navigazione.
            if s == StreamState::Up && !navigating && self.screens.lock().unwrap().is_some() {
                navigating = true;
                let (daemon, stop) = (Arc::clone(self), Arc::clone(&stop));
                thread::spawn(move || daemon.go_home(NAV_TIMEOUT, &stop));
            }
        });
    }

    /// Porta la console alla home e lo annuncia con una `notif` (che sveglia l'agente se fallisce).
    pub fn go_home(&self, timeout: Duration, stop: &AtomicBool) {
        let t0 = Instant::now();
        let (text, wake) = match self.navigate_home(timeout, stop) {
            Ok(()) => (format!("up: home raggiunta in {:.1} s", t0.elapsed().as_secs_f64()), false),
            Err(e) => (format!("up: home non raggiunta: {e}"), true),
        };
        self.emit(EventKind::Notif { text }, wake);
    }

    /// Un passo di `nav::next_step` alla volta: il successivo solo a pad fermo e dopo che la schermata è
    /// cambiata, oppure dopo `NAV_SETTLE` se l'azione non ha cambiato niente.
    fn navigate_home(&self, timeout: Duration, stop: &AtomicBool) -> Result<(), String> {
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
            let busy = !self.mixer.lock().unwrap().is_idle();
            let settled = last.as_ref().is_none_or(|(_, at, before)| *before != screen || at.elapsed() >= NAV_SETTLE);
            if !busy && settled {
                if let Some(step) = nav::next_step(screen.as_deref(), last.as_ref().map(|l| l.0)) {
                    let reply = self.submit_action(0, step, None, None);
                    if !reply.ok {
                        return Err(format!("{step}: {}", reply.error.unwrap_or_default()));
                    }
                    last = Some((step, Instant::now(), screen));
                }
            }
            thread::sleep(NAV_POLL);
        }
    }

    fn down(&self, id: u64) -> Reply {
        let Some(cfg) = self.life_cfg.clone() else {
            return Reply::err(id, "down non disponibile: ludusd non ha un file di configurazione (LUDUS_CONFIG)");
        };
        let life = self.life.lock().unwrap().take();
        let mut asked_sleep = false;
        let mut refused = None;
        if let Some(life) = life {
            // Il riposo lo chiede chiaki-ng (GoToBed) mentre lo stream è ancora vivo: va fatto prima di
            // fermare il supervisore, che altrimenti chiude chiaki-ng senza mandarlo.
            if let (true, Some(cmd)) = (life.streaming.load(Ordering::Relaxed), &cfg.sleep_cmd) {
                match power::reserve(&cfg.power_log(), power::now_unix()) {
                    Ok(()) => {
                        asked_sleep = run_quiet(cmd);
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
            // Gioca il proprietario (demo, assist, o attivo con LUDUS_OWNER=precedence): l'agente no.
            Command::Act { .. } if self.owner.lock().unwrap().blocks_act().is_some() => {
                let detail = self.owner.lock().unwrap().blocks_act().unwrap_or_default().to_string();
                self.emit(EventKind::Safety { reason: SafetyReason::Owner, detail: Some(detail.clone()) }, true);
                Reply::err(request.id, detail)
            }
            // Solo l'act dei client: la navigazione alla home di `up` chiama `act` direttamente e prosegue.
            Command::Act { .. } if self.paused.load(Ordering::Relaxed) => Reply::err(request.id, "act rifiutato: agente in pausa (resume per riprendere)"),
            Command::Act { lan, look, expect } => self.act(request.id, &lan, look, expect.as_deref()),
            Command::Pause => {
                if !self.paused.swap(true, Ordering::Relaxed) {
                    for event in self.mixer.lock().unwrap().stop() {
                        self.emit(event, false);
                    }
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
                let r = self.owner.lock().unwrap().demo_start(scope.clone(), name.clone());
                if let Err(e) = r {
                    return Reply::err(request.id, e);
                }
                let dir = demo_dir(&scope, &name);
                let rec = match demo::DemoRec::create(&dir) {
                    Ok(rec) => rec,
                    Err(e) => {
                        self.owner.lock().unwrap().demo_stop();
                        return Reply::err(request.id, format!("demo: {}: {e}", dir.display()));
                    }
                };
                *self.demo.lock().unwrap() = Some(rec);
                // la demo è una sessione di ludus-rec; con una registrazione già in corso resta quella
                let _ = self.rec_start(request.id, &dir.to_string_lossy());
                self.stop_tracks(Some(Priority::Owner));
                self.emit(EventKind::Notif { text: format!("demo {scope}/{name} in {}: gioca il proprietario", dir.display()) }, true);
                Reply::ok(request.id)
            }
            Command::DemoStop => match self.owner.lock().unwrap().demo_stop() {
                Some(d) => {
                    let rec = self.demo.lock().unwrap().take();
                    let steps = rec.map(|r| (r.dir().display().to_string(), r.finish()));
                    let text = match steps {
                        Some((dir, Ok(n))) => format!("demo {}/{} finita: {n} passi in {dir}", d.scope, d.name),
                        Some((dir, Err(e))) => format!("demo {}/{} finita, steps.jsonl in {dir}: {e}", d.scope, d.name),
                        None => format!("demo {}/{} finita", d.scope, d.name),
                    };
                    self.emit(EventKind::Notif { text }, true);
                    Reply::ok(request.id)
                }
                None => Reply::err(request.id, "demo_stop: nessuna demo in corso"),
            },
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
                let mut mixer = self.mixer.lock().unwrap();
                for event in mixer.stop() {
                    self.emit(event, false);
                }
                drop(mixer);
                self.owner.lock().unwrap().assist_off();
                *self.reflex.lock().unwrap() = None;
                self.emit(EventKind::Safety { reason: SafetyReason::Stop, detail: None }, true);
                Reply::ok(request.id)
            }
        }
    }

    fn act(&self, id: u64, text: &str, look: Option<u64>, expect: Option<&str>) -> Reply {
        let action = match lan::parse(text) {
            Ok(a) => a,
            Err(e) => return Reply::err(id, format!("LAN non valida: {e}")),
        };
        if let Err(detail) = self.guard.lock().unwrap().guard.check(&action, look, expect, self.now_ms()) {
            self.emit(EventKind::Safety { reason: SafetyReason::ForbiddenInput, detail: Some(detail.clone()) }, true);
            return Reply::err(id, detail);
        }
        self.submit_action(id, text, look, expect)
    }

    /// Passi di navigazione propri di ludusd (`up`) entrano da qui: non sono scelte dell'agente, quindi
    /// senza la regola di ✕ (`look`/`expect`).
    fn submit_action(&self, id: u64, text: &str, look: Option<u64>, expect: Option<&str>) -> Reply {
        let action = match lan::parse(text) {
            Ok(a) => a,
            Err(e) => return Reply::err(id, format!("LAN non valida: {e}")),
        };
        let action_id = format!("a{}", self.next_action.fetch_add(1, Ordering::Relaxed));
        // Il lock resta preso fino all'emissione: il tick non può mandare `done` prima di `started`.
        let mut mixer = self.mixer.lock().unwrap();
        match mixer.submit(&action_id, Priority::Plan, &action, Some(text), self.now_ms()) {
            Ok(started) => {
                let closed = self.effects.lock().unwrap().on_started(&action_id);
                if let Some(e) = closed {
                    self.emit(EventKind::ActionEffect(e), false);
                }
                self.emit(started, false);
                self.guard.lock().unwrap().guard.consume(&action, look);
                if let Some(expect) = expect.filter(|_| crate::guard::count_x(&action) > 0) {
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
        for line in BufReader::new(stream).lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let reply = match serde_json::from_str::<Request>(&line) {
                Ok(request) => self.handle(request, &writer),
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
        // come in `submit_action`: il lock resta preso fino all'emissione di `started`
        let mut mixer = self.mixer.lock().unwrap();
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
        // Dopo un ritardo si salta, non si recupera a raffica: Mixer::tick scarta un segmento che
        // finisce entro TICK_MS, quindi il tick seguente non deve arrivare prima.
        deadline = (deadline + tick).max(Instant::now());
        thread::sleep(deadline.saturating_duration_since(Instant::now()));
        let Some(daemon) = daemon.upgrade() else { return };
        let mut mixer = daemon.mixer.lock().unwrap();
        let now = daemon.now_ms();
        let (state, events) = mixer.tick(now);
        for event in events {
            if let EventKind::ActionDone(a) | EventKind::ActionCancelled(a) | EventKind::ActionPreempted(a) = &event {
                daemon.effects.lock().unwrap().on_end(&a.action_id, now);
            }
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

pub fn run(daemon: Arc<Daemon>, listener: UnixListener) -> io::Result<()> {
    for stream in listener.incoming() {
        let stream = stream?;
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

fn run_quiet(cmd: &[String]) -> bool {
    let Some((prog, args)) = cmd.split_first() else { return false };
    std::process::Command::new(prog)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// `LUDUS_DEMO_DIR` (predefinito `~/.local/share/ludus/demos`)/<scope>/<nome>-<secondi unix>.
fn demo_dir(scope: &str, name: &str) -> PathBuf {
    let base = std::env::var_os("LUDUS_DEMO_DIR").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share/ludus/demos")
    });
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    base.join(scope).join(format!("{name}-{secs}"))
}
