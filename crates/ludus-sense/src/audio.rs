//! Sorgente audio: un comando esterno (v0: `pw-record` sul monitor dell'uscita predefinita di `ludus-pc`, dove
//! suona chiaki-ng) che scrive PCM s16le interleaved su stdout. Come `source`: niente rete, riavvio se muore.

use std::io::{self, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::outage::Outage;

pub const RATE: u32 = 48_000;
pub const CHANNELS: u16 = 2;
/// 10 ms per blocco: l'errore di datazione di un blocco resta sotto un tick del mixer (8 ms) più il buffer.
pub const CHUNK_FRAMES: usize = RATE as usize / 100;
const RESTART_DELAY: Duration = Duration::from_millis(500);

/// Cattura del monitor di un'uscita (PipeWire 1.6, `pw-cat`): `sink` è il `node.name` (es. il null sink
/// `ludus` di MISURE §F0.5); senza, l'uscita predefinita, dove oggi suona chiaki-ng.
pub fn pw_monitor_command(sink: Option<&str>) -> Vec<String> {
    let (rate, ch) = (RATE.to_string(), CHANNELS.to_string());
    let mut cmd: Vec<String> = ["pw-record", "-P", "stream.capture.sink=true", "--format", "s16", "--rate", &rate, "--channels", &ch]
        .map(String::from)
        .to_vec();
    if let Some(sink) = sink {
        cmd.extend(["--target".to_string(), sink.to_string()]);
    }
    cmd.push("-".to_string());
    cmd
}

struct Shared {
    chunks: AtomicU64,
    stop: AtomicBool,
    child: Mutex<Option<Child>>,
}

pub struct AudioSource {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl AudioSource {
    /// `on_chunk(t0, pcm)`: `t0` è l'istante stimato del primo campione (arrivo meno la durata del blocco),
    /// `pcm` ha `CHUNK_FRAMES * CHANNELS` campioni. Gira nel thread di lettura: deve essere breve.
    pub fn start(command: Vec<String>, on_chunk: impl Fn(Instant, &[i16]) + Send + 'static) -> Self {
        let shared = Arc::new(Shared { chunks: AtomicU64::new(0), stop: AtomicBool::new(false), child: Mutex::new(None) });
        let s = Arc::clone(&shared);
        let thread = thread::spawn(move || run(&s, &command, &on_chunk));
        AudioSource { shared, thread: Some(thread) }
    }

    /// Blocchi ricevuti dall'avvio.
    pub fn chunks(&self) -> u64 {
        self.shared.chunks.load(Ordering::Relaxed)
    }
}

impl Drop for AudioSource {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(child) = self.shared.child.lock().unwrap().as_mut() {
            let _ = child.kill();
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(shared: &Shared, command: &[String], on_chunk: &dyn Fn(Instant, &[i16])) {
    let mut outage = Outage::default();
    while !shared.stop.load(Ordering::Relaxed) {
        if let Err(e) = run_once(shared, command, on_chunk) {
            if !shared.stop.load(Ordering::Relaxed) && outage.is_new(shared.chunks.load(Ordering::Relaxed), &e.to_string()) {
                eprintln!("ludus-sense: sorgente audio fermata ({e}), riprovo in silenzio");
            }
        }
        if let Some(mut child) = shared.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if !shared.stop.load(Ordering::Relaxed) {
            thread::sleep(RESTART_DELAY);
        }
    }
}

fn run_once(shared: &Shared, command: &[String], on_chunk: &dyn Fn(Instant, &[i16])) -> io::Result<()> {
    let (program, args) = command.split_first().ok_or_else(|| io::Error::other("comando vuoto"))?;
    let mut child = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let mut stdout = child.stdout.take().expect("stdout rediretto");
    *shared.child.lock().unwrap() = Some(child);
    if shared.stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let samples = CHUNK_FRAMES * CHANNELS as usize;
    let chunk_dur = Duration::from_millis(1000 * CHUNK_FRAMES as u64 / RATE as u64);
    let mut buf = vec![0u8; samples * 2];
    let mut pcm = vec![0i16; samples];
    loop {
        stdout.read_exact(&mut buf)?;
        let t0 = Instant::now().checked_sub(chunk_dur).unwrap_or_else(Instant::now);
        for (s, b) in pcm.iter_mut().zip(buf.as_chunks::<2>().0) {
            *s = i16::from_le_bytes(*b);
        }
        shared.chunks.fetch_add(1, Ordering::Relaxed);
        on_chunk(t0, &pcm);
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use super::*;
    #[cfg(unix)]
    use std::sync::mpsc::{channel, Receiver};

    #[cfg(unix)] // la sorgente finta è `sh`
    #[test]
    fn delivers_whole_chunks_in_order_and_drops_the_tail() {
        // 2,5 blocchi di campioni 0,1,2,…: arrivano 2 blocchi interi, il mezzo finale si scarta.
        let n = CHUNK_FRAMES * CHANNELS as usize;
        let bytes: Vec<String> = (0..n * 5 / 2).map(|i| format!("\\{:03o}\\{:03o}", i & 0xff, (i >> 8) & 0xff)).collect();
        let script = format!("printf '{}'", bytes.concat());
        let got = Mutex::new(Vec::new());
        let shared = Shared { chunks: AtomicU64::new(0), stop: AtomicBool::new(false), child: Mutex::new(None) };
        // Un giro solo, in questo thread: ritorna quando il processo ha chiuso il flusso, coda compresa.
        let end = run_once(&shared, &["sh".into(), "-c".into(), script], &|_, pcm| got.lock().unwrap().extend_from_slice(pcm));
        assert_eq!(end.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        shared.child.lock().unwrap().take().unwrap().wait().unwrap();
        assert_eq!(shared.chunks.load(Ordering::Relaxed), 2);
        let got = got.lock().unwrap();
        assert_eq!(got.len(), 2 * n);
        assert!(got.iter().enumerate().all(|(i, &s)| s == i as i16));
    }

    /// Limite di sicurezza: oltre questo la prova fallisce invece di restare appesa.
    #[cfg(unix)]
    const STUCK: Duration = Duration::from_secs(30);

    /// Sorgente finta che scrive un blocco di silenzio e poi esegue `then`; per ogni blocco consegnato manda la sua
    /// lunghezza e se la callback gira in un thread diverso da quello della prova.
    #[cfg(unix)]
    fn started(then: &str) -> (AudioSource, Receiver<(usize, bool)>) {
        let script = format!("head -c {} /dev/zero; {then}", CHUNK_FRAMES * CHANNELS as usize * 2);
        let (tx, rx) = channel();
        let caller = thread::current().id();
        let source = AudioSource::start(vec!["sh".into(), "-c".into(), script], move |_, pcm| {
            let _ = tx.send((pcm.len(), thread::current().id() != caller));
        });
        (source, rx)
    }

    #[cfg(unix)]
    #[test]
    fn start_reads_in_its_own_thread_and_restarts_a_dead_source() {
        let (source, rx) = started("exit 0");
        // Il secondo blocco può arrivare solo da un processo rilanciato.
        for _ in 0..2 {
            // ermetico: il tempo limita solo quanto si aspetta
            let got = rx.recv_timeout(STUCK).expect("blocco non consegnato");
            assert_eq!(got, (CHUNK_FRAMES * CHANNELS as usize, true));
        }
        assert!(source.chunks() >= 2);
        stop(source);
    }

    #[cfg(unix)]
    #[test]
    fn drop_stops_a_source_that_is_still_alive() {
        let (source, rx) = started("exec sleep 600");
        // ermetico: il tempo limita solo quanto si aspetta
        rx.recv_timeout(STUCK).expect("blocco non consegnato");
        assert_eq!(source.chunks(), 1);
        stop(source);
    }

    /// Ferma la sorgente con un limite: un `drop` appeso fa fallire la prova.
    #[cfg(unix)]
    fn stop(source: AudioSource) {
        let (done, dropped) = channel();
        thread::spawn(move || {
            drop(source);
            let _ = done.send(());
        });
        // ermetico: il tempo limita solo quanto si aspetta
        dropped.recv_timeout(STUCK).expect("drop della sorgente appeso");
    }
}
