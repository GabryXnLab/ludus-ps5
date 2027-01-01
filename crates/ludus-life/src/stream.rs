use std::os::unix::process::CommandExt;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ludus_proto::StreamState;

/// Tempo monotono come durata da un'origine arbitraria; iniettabile per i test.
pub trait Clock {
    fn now(&self) -> Duration;
}

pub struct SystemClock(Instant);

impl SystemClock {
    pub fn new() -> Self {
        Self(Instant::now())
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }
}

/// Segnale «frame visto» fornito da fuori (sense): istanti sulla base di `Clock`.
pub trait FrameProbe {
    /// Ultimo frame con un'immagine (non la vista grigia di connessione né uno schermo nero): fa salire lo stream.
    fn last_frame(&self) -> Option<Duration>;
    /// Ultimo frame letto dalla sorgente, qualunque sia il contenuto: dice se lo stream è vivo.
    /// Per chi non distingue vale `last_frame`.
    fn last_read(&self) -> Option<Duration> {
        self.last_frame()
    }
    /// Per il journal: istanti dei tre segnali al momento della caduta.
    fn describe(&self, _now: Duration) -> String {
        String::new()
    }
}

/// Implementazione condivisa fra thread: chi vede un frame chiama `mark(clock.now())`.
/// `mark` = frame con immagine (vale anche come letto); `mark_read` = letto dalla sorgente;
/// `mark_processed` = arrivato in fondo all'elaborazione (serve solo alla diagnosi).
#[derive(Clone, Default)]
pub struct SharedFrames {
    picture: Arc<AtomicU64>,
    read: Arc<AtomicU64>,
    processed: Arc<AtomicU64>,
}

fn load(a: &AtomicU64) -> Option<Duration> {
    match a.load(Ordering::Relaxed) {
        0 => None,
        v => Some(Duration::from_micros(v - 1)),
    }
}

fn store(a: &AtomicU64, now: Duration) {
    a.store(now.as_micros() as u64 + 1, Ordering::Relaxed);
}

impl SharedFrames {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn mark(&self, now: Duration) {
        store(&self.picture, now);
        store(&self.read, now);
    }
    pub fn mark_read(&self, now: Duration) {
        store(&self.read, now);
    }
    pub fn mark_processed(&self, now: Duration) {
        store(&self.processed, now);
    }
}

impl FrameProbe for SharedFrames {
    fn last_frame(&self) -> Option<Duration> {
        load(&self.picture)
    }
    fn last_read(&self) -> Option<Duration> {
        load(&self.read)
    }
    fn describe(&self, now: Duration) -> String {
        let ago = |t: Option<Duration>| t.map_or("mai".to_string(), |t| format!("{} ms fa", now.saturating_sub(t).as_millis()));
        format!(
            "ultimo frame letto {}, elaborato {}, con immagine {}",
            ago(load(&self.read)),
            ago(load(&self.processed)),
            ago(load(&self.picture))
        )
    }
}

#[derive(Debug, Clone)]
pub struct StreamConfig {
    /// Comando base di chiaki-ng (default: Flatpak).
    pub base_cmd: Vec<String>,
    pub nick: String,
    pub host: String,
    pub fullscreen: bool,
    pub passcode: Option<String>,
    pub frame_timeout: Duration,
    /// Tempo massimo dall'avvio al primo frame prima di dichiarare la caduta.
    pub connect_timeout: Duration,
    pub term_grace: Duration,
    pub backoff_initial: Duration,
    pub backoff_max: Duration,
    /// Stream su per tanto = il backoff riparte da `backoff_initial`.
    pub stable_after: Duration,
    /// «Già in uso» entro questo tempo dalla fine di una sessione nostra: forse è la nostra, che la console non ha ancora
    /// rilasciato (2026-12-30). Si riprova `in_use_tries` volte, distanziate, poi ci si ferma.
    pub own_session: Duration,
    pub in_use_wait: Duration,
    pub in_use_tries: u32,
    pub tick: Duration,
}

impl StreamConfig {
    pub fn new(nick: impl Into<String>, host: impl Into<String>) -> Self {
        Self {
            // `--die-with-parent`: la sandbox non è nel gruppo di processi, va giù solo con `flatpak run`.
            base_cmd: ["flatpak", "run", "--die-with-parent", "io.github.streetpea.Chiaki4deck"].map(String::from).to_vec(),
            nick: nick.into(),
            host: host.into(),
            fullscreen: true,
            passcode: None,
            frame_timeout: Duration::from_secs(3),
            connect_timeout: Duration::from_secs(30),
            term_grace: Duration::from_secs(2),
            backoff_initial: Duration::from_secs(1),
            backoff_max: Duration::from_secs(30),
            stable_after: Duration::from_secs(60),
            own_session: Duration::from_secs(180),
            in_use_wait: Duration::from_secs(30),
            in_use_tries: 3,
            tick: Duration::from_millis(100),
        }
    }

    fn command(&self) -> Option<Command> {
        let (prog, base) = self.base_cmd.split_first()?;
        let mut c = Command::new(prog);
        c.args(base);
        if self.fullscreen {
            c.arg("--fullscreen");
        }
        if let Some(p) = &self.passcode {
            c.args(["--passcode", p]);
        }
        c.args(["stream", &self.nick, &self.host]);
        Some(c)
    }
}

enum Phase {
    Idle,
    Running { child: Child, started: Duration, up_since: Option<Duration>, output: Option<OutputReader> },
    Waiting { until: Duration },
    /// PS5 occupata da un'altra sessione Remote Play: nessun riavvio.
    Halted,
}

/// Errore di chiaki-ng quando la PS5 ha già una sessione Remote Play (di solito il proprietario).
pub fn is_in_use(error: &str) -> bool {
    error.contains("0x80108b10") || error.contains("Remote is already in use")
}

pub struct Supervisor<C: Clock, P: FrameProbe> {
    cfg: StreamConfig,
    clock: C,
    frames: P,
    phase: Phase,
    backoff: Duration,
    restarts: u32,
    /// Quando è finita l'ultima sessione che dava immagini, e quanti «già in uso» da allora.
    ended: Option<Duration>,
    refused: u32,
    last_error: Arc<Mutex<Option<String>>>,
}

/// Lettore dell'uscita di chiaki-ng (stdout e stderr: il log di sessione `[I]`/`[E]` va su stdout,
/// i messaggi fatali come «No configuration found» su stderr): tiene l'ultima riga e segnala la fine.
struct OutputReader {
    last_line: Arc<Mutex<Option<String>>>,
    saw_error: Arc<AtomicBool>,
    done: Receiver<()>,
    pipes: usize,
}

impl OutputReader {
    fn spawn(pipes: Vec<Box<dyn Read + Send>>, last_error: &Arc<Mutex<Option<String>>>) -> Self {
        let last_line = Arc::new(Mutex::new(None));
        let (tx, done) = mpsc::channel();
        let saw_error = Arc::new(AtomicBool::new(false));
        let n = pipes.len();
        for pipe in pipes {
            let (last, saw, last_error, tx) = (Arc::clone(&last_line), Arc::clone(&saw_error), Arc::clone(last_error), tx.clone());
            std::thread::spawn(move || read_output(pipe, &last, &saw, &last_error, tx));
        }
        Self { last_line, saw_error, done, pipes: n }
    }

    /// Attesa limitata: il chiaki nel Flatpak non è nel gruppo e può tenere aperti i pipe.
    fn wait(&self, grace: Duration) {
        let end = Instant::now() + grace;
        for _ in 0..self.pipes {
            if self.done.recv_timeout(end.saturating_duration_since(Instant::now())).is_err() {
                return;
            }
        }
    }
}

fn read_output(pipe: Box<dyn Read + Send>, last: &Mutex<Option<String>>, saw: &AtomicBool, last_error: &Mutex<Option<String>>, tx: mpsc::Sender<()>) {
    // Byte, non `lines()`: una riga non UTF-8 chiuderebbe il pipe, e chiaki-ng morirebbe di SIGPIPE.
    for line in BufReader::new(pipe).split(b'\n').map_while(Result::ok) {
        let line = strip_ansi(&String::from_utf8_lossy(&line));
        let line = line.trim();
        // La prima `[E]` del tentativo è la causa («connect failed: No route to host»); le
        // successive la riassumono («connect failed eventually.»).
        match line.strip_prefix("[E]") {
            Some(e) if !saw.swap(true, Ordering::Relaxed) => *last_error.lock().unwrap() = Some(e.trim().to_string()),
            _ => {}
        }
        if !line.is_empty() {
            *last.lock().unwrap() = Some(line.to_string());
        }
    }
    let _ = tx.send(());
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            // CSI: ESC [ parametri lettera finale
            if chars.next() == Some('[') {
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl<C: Clock, P: FrameProbe> Supervisor<C, P> {
    pub fn new(cfg: StreamConfig, clock: C, frames: P) -> Self {
        let backoff = cfg.backoff_initial;
        Self { cfg, clock, frames, phase: Phase::Idle, backoff, restarts: 0, ended: None, refused: 0, last_error: Arc::default() }
    }

    /// Ultimo errore di chiaki-ng (prima riga `[E]` del tentativo, o l'ultima riga se è uscito con errore);
    /// resta fra un tentativo e l'altro e si azzera quando lo stream sale.
    pub fn last_error(&self) -> Arc<Mutex<Option<String>>> {
        Arc::clone(&self.last_error)
    }

    /// Un passo della macchina a stati; ritorna la transizione, se c'è.
    pub fn tick(&mut self) -> Option<StreamState> {
        let now = self.clock.now();
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Idle => self.start(now),
            Phase::Halted => {
                self.phase = Phase::Halted;
                None
            }
            Phase::Waiting { until } if now >= until => self.start(now),
            Phase::Waiting { until } => {
                self.phase = Phase::Waiting { until };
                None
            }
            Phase::Running { mut child, started, mut up_since, output } => {
                let status = child.try_wait();
                let exited = matches!(status, Ok(Some(_)) | Err(_));
                let failed = matches!(status, Ok(Some(st)) if !st.success());
                let last = self.frames.last_frame().filter(|t| *t >= started);
                let fell = if exited {
                    true
                } else if up_since.is_some() {
                    // Vivo = frame letti, non frame con immagine: una schermata scura o ferma non è uno stream morto.
                    let read = self.frames.last_read().filter(|t| *t >= started);
                    read.is_none_or(|t| now.saturating_sub(t) > self.cfg.frame_timeout)
                } else {
                    last.is_none() && now.saturating_sub(started) > self.cfg.connect_timeout
                };
                if fell {
                    let cause = match &status {
                        Ok(Some(st)) => format!("chiaki uscito ({st})"),
                        Err(e) => format!("stato del processo illeggibile ({e})"),
                        Ok(None) if up_since.is_some() => format!("nessun frame da oltre {} s", self.cfg.frame_timeout.as_secs()),
                        Ok(None) => format!("nessun frame entro {} s dalla connessione", self.cfg.connect_timeout.as_secs()),
                    };
                    let up_s = up_since.map(|t| now.saturating_sub(t).as_secs());
                    return Some(self.fall(child, up_since, now, output, failed, &cause, now.saturating_sub(started).as_secs(), up_s));
                }
                if up_since.is_none() && last.is_some() {
                    up_since = Some(now);
                    *self.last_error.lock().unwrap() = None;
                    self.phase = Phase::Running { child, started, up_since, output };
                    return Some(StreamState::Up);
                }
                self.phase = Phase::Running { child, started, up_since, output };
                None
            }
        }
    }

    fn start(&mut self, now: Duration) -> Option<StreamState> {
        let spawned = self.cfg.command().and_then(|mut c| {
            die_with_parent(&mut c);
            c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0).spawn().ok()
        });
        let first = self.restarts == 0;
        self.restarts += 1;
        match spawned {
            Some(mut child) => {
                let mut pipes: Vec<Box<dyn Read + Send>> = vec![];
                if let Some(p) = child.stdout.take() {
                    pipes.push(Box::new(p));
                }
                if let Some(p) = child.stderr.take() {
                    pipes.push(Box::new(p));
                }
                let output = OutputReader::spawn(pipes, &self.last_error);
                self.phase = Phase::Running { child, started: now, up_since: None, output: Some(output) };
                Some(if first { StreamState::Connecting } else { StreamState::Reconnecting })
            }
            None => {
                self.phase = Phase::Waiting { until: now + self.next_backoff() };
                Some(StreamState::Down)
            }
        }
    }

    fn next_backoff(&mut self) -> Duration {
        let d = self.backoff;
        self.backoff = (self.backoff * 2).min(self.cfg.backoff_max);
        d
    }

    // Il perché di ogni caduta va nel journal: senza, le riconnessioni di chiaki non si distinguono (rifiuto della PS5,
    // processo morto, frame fermi) e non si può scegliere la correzione.
    #[allow(clippy::too_many_arguments)]
    fn fall(
        &mut self,
        mut child: Child,
        up_since: Option<Duration>,
        now: Duration,
        output: Option<OutputReader>,
        failed: bool,
        cause: &str,
        lived_s: u64,
        up_s: Option<u64>,
    ) -> StreamState {
        terminate(&mut child, self.cfg.term_grace);
        if let Some(r) = output {
            r.wait(self.cfg.term_grace);
            if failed && !r.saw_error.load(Ordering::Relaxed) {
                if let Some(line) = r.last_line.lock().unwrap().clone() {
                    *self.last_error.lock().unwrap() = Some(line);
                }
            }
        }
        let err = self.last_error.lock().unwrap().clone().unwrap_or_default();
        let seen = self.frames.describe(now);
        eprintln!("ludusd: stream giù: {cause}; processo vivo {lived_s} s, su da {up_s:?} s; ultimo errore: {err:?}; {seen}");
        if up_since.is_some_and(|t| now.saturating_sub(t) >= self.cfg.stable_after) {
            self.backoff = self.cfg.backoff_initial;
        }
        if up_since.is_some() {
            (self.ended, self.refused) = (Some(now), 0);
        }
        self.phase = if !is_in_use(&err) {
            Phase::Waiting { until: now + self.next_backoff() }
        } else if self.refused < self.cfg.in_use_tries && self.ended.is_some_and(|t| now.saturating_sub(t) <= self.cfg.own_session) {
            self.refused += 1;
            Phase::Waiting { until: now + self.cfg.in_use_wait }
        } else {
            Phase::Halted
        };
        StreamState::Down
    }

    /// Fermo per «PS5 in uso»: `tick` non rilancia più chiaki-ng.
    pub fn halted(&self) -> bool {
        matches!(self.phase, Phase::Halted)
    }

    /// Chiude il processo e resta fermo (nessun riavvio finché non si richiama `tick`).
    pub fn stop(&mut self) {
        if let Phase::Running { mut child, .. } = std::mem::replace(&mut self.phase, Phase::Idle) {
            terminate(&mut child, self.cfg.term_grace);
        }
    }

    /// Cicla `tick` ogni `cfg.tick` finché `stop` è falso; alla fine chiude il processo.
    pub fn run(&mut self, stop: &AtomicBool, mut on_state: impl FnMut(StreamState)) {
        while !stop.load(Ordering::Relaxed) {
            if let Some(s) = self.tick() {
                on_state(s);
            }
            if self.halted() {
                break;
            }
            std::thread::sleep(self.cfg.tick);
        }
        self.stop();
    }
}

impl<C: Clock, P: FrameProbe> Drop for Supervisor<C, P> {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Se `ludusd` muore senza passare da `stop` (SIGKILL, OOM, abort), chiaki sta in un gruppo suo e fuori da systemd
/// resterebbe orfano: il kernel gli manda SIGTERM. Non SIGKILL, perché il lanciatore (`bench/chiaki_ludus.sh`) su
/// SIGTERM chiude anche il chiaki nel Flatpak. Il segnale scatta quando muore il *thread* che ha avviato il figlio:
/// il supervisore va fatto girare dal thread che lo possiede.
#[cfg(target_os = "linux")]
fn die_with_parent(cmd: &mut Command) {
    let parent = std::process::id() as libc::pid_t;
    // SAFETY: fra fork ed exec si chiamano solo prctl e getppid, senza allocare.
    unsafe {
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM as libc::c_ulong) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            // Padre morto fra fork e prctl: il segnale non arriverebbe più.
            if libc::getppid() != parent {
                return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
}

#[cfg(not(target_os = "linux"))]
fn die_with_parent(_cmd: &mut Command) {}

/// SIGTERM al gruppo, SIGKILL dopo `grace` (chiaki-ng ignora SIGTERM durante lo stream). Il
/// termine è misurato con l'orologio di sistema: non dipende da quello iniettato.
fn terminate(child: &mut Child, grace: Duration) {
    let pgid = child.id() as i32;
    // SAFETY: kill con un pgid di un processo figlio avviato con process_group(0).
    unsafe { libc::kill(-pgid, libc::SIGTERM) };
    let deadline = Instant::now() + grace;
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            // il capogruppo è uscito; i discendenti che ignorano SIGTERM vanno comunque chiusi
            unsafe { libc::kill(-pgid, libc::SIGKILL) };
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    unsafe { libc::kill(-pgid, libc::SIGKILL) };
    let _ = child.wait();
}

impl<T: Clock> Clock for Arc<T> {
    fn now(&self) -> Duration {
        (**self).now()
    }
}
