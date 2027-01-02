//! Il demone: lo stato condiviso, la sua costruzione e il collegamento fra i moduli di `server/`.
//! Il socket sta in `socket.rs`, lo smistamento dei comandi in `dispatch.rs`; ogni altro modulo dichiara in testa
//! la sua responsabilità.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::thread;
use std::time::Instant;

use ludus_life::{SharedFrames, SystemClock};
use ludus_pad::{Mixer, NullPad, PadSink};
use ludus_pad::owner::{monotonic_ms, OwnerReader};
use ludus_proto::{ConsoleState, StreamState};
use ludus_sense::audio::AudioSource;
use ludus_sense::cascade::Cascade;
use ludus_sense::source::FrameSource;

use crate::{demo, reflex};
use crate::clips::Clips;
use crate::config::LifeConfig;
use crate::effect::EffectTracker;
use crate::owner::{Gate, Policy};
use events::Subscriber;
use guardrail::Guarded;
use life::Life;
use recording::Recording;
use tracks::mixer_loop;

mod act;
mod assist;
mod clip_feed;
mod control;
mod demo_session;
mod dispatch;
mod events;
mod guardrail;
mod held;
mod home_nav;
mod learned;
mod life;
mod owner_input;
mod recording;
mod reflex_feed;
mod screens;
mod settings;
mod socket;
mod sources;
mod status;
mod switches;
mod tracks;
#[cfg(test)]
mod test_support;

pub use recording::{RecLimits, RecVideo};
pub use socket::{bind, run};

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
    subscribers: Mutex<Vec<Subscriber>>,
    mixer: Mutex<Mixer>,
    next_action: AtomicU64,
    /// Gruppo di regole → ultima azione mandata al mixer (`Rule::group`).
    reflex_groups: Mutex<HashMap<String, String>>,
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
    rec_video: Mutex<RecVideo>,
    /// Le impostazioni; `None` finché non le si attacca.
    settings: Mutex<Option<crate::settings::Desk>>,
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
    /// Riflessi dell'assistenza (DB.6). Ordine dei lock: `mixer`, `reflex`, `guard`; `guard` si prende anche sotto `state`.
    reflex: Mutex<Option<reflex::Armed>>,
    /// Schermata ed eventi già passati ai riflessi; si prende prima di `reflex` e `state`.
    reflex_feed: Mutex<Option<reflex_feed::Feed>>,
    /// Anello di immagini e ritagli attorno ai fatti; vuoto = raccolta spenta (`clip_feed`).
    clips: OnceLock<Arc<Clips>>,
    /// Interruttori dell'assistenza; `None` finché non li si attacca. Si prende prima di ogni altro lock.
    switches: Mutex<Option<switches::Switches>>,
    /// Fine dell'ultimo blocco audio, per dire «senza audio» invece di «acceso».
    last_audio: AtomicU64,
    /// Per i callback che non ricevono l'`Arc` (audio).
    me: Weak<Daemon>,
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
        let daemon = Self::still(life_cfg);
        let weak = Arc::downgrade(&daemon);
        thread::spawn(move || mixer_loop(weak, pad));
        daemon
    }

    /// Senza il thread del mixer: i giri li dà chi lo costruisce, con [`Daemon::tick`].
    fn still(life_cfg: Option<LifeConfig>) -> Arc<Self> {
        Arc::new_cyclic(|me| Daemon {
            me: me.clone(),
            reflex: Mutex::new(None),
            clips: OnceLock::new(),
            reflex_feed: Mutex::new(None),
            switches: Mutex::new(None),
            last_audio: AtomicU64::new(0),
            started: Instant::now(),
            screens: Mutex::new(None),
            ocr_on: AtomicBool::new(false),
            effects: Mutex::new(EffectTracker::with_dump(std::env::var_os("LUDUS_EFFECT_DUMP").map(std::path::PathBuf::from))),
            guard: Mutex::new(Guarded::default()),
            state: Mutex::new(State { console: ConsoleState::Unknown, stream: StreamState::Down, screen: None, stream_error: None, in_use_since: None }),
            subscribers: Mutex::new(Vec::new()),
            mixer: Mutex::new(Mixer::new()),
            next_action: AtomicU64::new(1),
            reflex_groups: Mutex::default(),
            life_cfg,
            life: Mutex::new(None),
            clock: Arc::new(SystemClock::new()),
            frames: SharedFrames::new(),
            sense: Mutex::new(None),
            audio: Mutex::new(None),
            rec: Arc::new(Mutex::new(None)),
            rec_starting: Mutex::new(()),
            rec_limits: Mutex::new(RecLimits::default()),
            rec_video: Mutex::default(),
            settings: Mutex::new(None),
            demo_base: Mutex::new(None),
            paused: AtomicBool::new(false),
            stops: AtomicU64::new(0),
            goal: Mutex::new(None),
            owner: Mutex::new(Gate::new(Policy::Off)),
            owner_reader: Mutex::new(None),
            demo: Mutex::new(None),
            mono_origin_ms: monotonic_ms(),
        })
    }

    /// Orologio del mixer: millisecondi monotoni dall'avvio del demone.
    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }
}
