//! Sorgente audio: un comando esterno (v0: `pw-record` sul monitor dell'uscita predefinita di `ludus-pc`, dove
//! suona chiaki-ng) che scrive PCM s16le interleaved su stdout. Come `source`: niente rete, riavvio se muore.

use std::io::{self, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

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
    while !shared.stop.load(Ordering::Relaxed) {
        if let Err(e) = run_once(shared, command, on_chunk) {
            if !shared.stop.load(Ordering::Relaxed) {
                eprintln!("ludus-sense: sorgente audio fermata ({e}), riavvio");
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

    #[cfg(unix)] // la sorgente finta è `sh`
    #[test]
    fn delivers_whole_chunks_in_order_and_drops_the_tail() {
        // 2,5 blocchi di campioni 0,1,2,…: arrivano 2 blocchi interi, il mezzo finale si scarta.
        let n = CHUNK_FRAMES * CHANNELS as usize;
        let bytes: Vec<String> = (0..n * 5 / 2).map(|i| format!("\\{:03o}\\{:03o}", i & 0xff, (i >> 8) & 0xff)).collect();
        let script = format!("printf '{}'; exec sleep 5", bytes.concat());
        let got = Arc::new(Mutex::new(Vec::new()));
        let g = Arc::clone(&got);
        let source = AudioSource::start(vec!["sh".into(), "-c".into(), script], move |_, pcm| g.lock().unwrap().extend_from_slice(pcm));
        let deadline = Instant::now() + Duration::from_secs(5);
        while source.chunks() < 2 {
            assert!(Instant::now() < deadline, "blocchi non arrivati");
            thread::sleep(Duration::from_millis(10));
        }
        thread::sleep(Duration::from_millis(100));
        let got = got.lock().unwrap();
        assert_eq!(got.len(), 2 * n);
        assert!(got.iter().enumerate().all(|(i, &s)| s == i as i16));
    }
}
