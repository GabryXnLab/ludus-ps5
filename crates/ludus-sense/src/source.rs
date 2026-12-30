//! Sorgente dei frame: un comando esterno (v0: `wf-recorder` sull'uscita headless `LUDUS`) che scrive
//! frame BGRx grezzi di dimensione fissa su stdout. Niente rete: il ciclo veloce lo legge da qui.

use std::collections::VecDeque;
use std::io::{self, Cursor, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use image::{ImageBuffer, ImageFormat, Rgb};

use crate::outage::Outage;

/// Frame in cui rimangono visibili i più recenti.
pub const RING_LEN: usize = 8;
const RESTART_DELAY: Duration = Duration::from_millis(500);

/// Stesso comando di `bench/specchio.sh`: screencopy, più veloce della via PipeWire (MISURE §F0.3).
/// `-D`: senza, wf-recorder emette frame solo sul danno e una schermata ferma della PS5 non ne produce,
/// quindi il supervisore dello stream la scambiava per uno stream morto.
pub fn wfrec_command(output: &str, fps: u32) -> Vec<String> {
    ["wf-recorder", "-y", "-D", "-o", output, "-r", &fps.to_string(), "-c", "rawvideo", "-x", "bgr0", "-m", "rawvideo", "-f", "/dev/stdout"]
        .map(String::from)
        .to_vec()
}

#[derive(Debug, Clone)]
pub struct SourceConfig {
    pub command: Vec<String>,
    pub width: u32,
    pub height: u32,
}

impl SourceConfig {
    fn frame_len(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

#[derive(Debug, Clone)]
pub struct Frame {
    /// Numero progressivo dall'avvio della sorgente (parte da 1).
    pub seq: u64,
    /// Istante di ricezione, orologio monotono.
    pub at: Instant,
    pub width: u32,
    pub height: u32,
    /// BGRx, `width * height * 4` byte.
    pub bgrx: Arc<Vec<u8>>,
}

impl Frame {
    pub fn to_png(&self) -> Result<Vec<u8>, image::ImageError> {
        let mut rgb = Vec::with_capacity(self.bgrx.len() / 4 * 3);
        for px in self.bgrx.as_chunks::<4>().0 {
            rgb.extend_from_slice(&[px[2], px[1], px[0]]);
        }
        let img = ImageBuffer::<Rgb<u8>, _>::from_raw(self.width, self.height, rgb).expect("dimensioni coerenti");
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png)?;
        Ok(out.into_inner())
    }

    /// RGB `w`x`h` per punto più vicino: per la registrazione (ARCHITETTURA §10, video ridotto).
    pub fn to_rgb_scaled(&self, w: u32, h: u32) -> Vec<u8> {
        let (sw, sh) = (self.width as usize, self.height as usize);
        let (w, h) = (w as usize, h as usize);
        let mut rgb = Vec::with_capacity(w * h * 3);
        for j in 0..h {
            let row = (j * sh / h) * sw;
            for i in 0..w {
                let o = (row + i * sw / w) * 4;
                rgb.extend_from_slice(&[self.bgrx[o + 2], self.bgrx[o + 1], self.bgrx[o]]);
            }
        }
        rgb
    }

    /// Grigio `w`x`h` per punto più vicino: per il riconoscimento delle schermate.
    pub fn to_gray_scaled(&self, w: u32, h: u32) -> image::GrayImage {
        let rgb = image::RgbImage::from_raw(w, h, self.to_rgb_scaled(w, h)).expect("buffer di w*h*3 byte");
        image::DynamicImage::ImageRgb8(rgb).to_luma8()
    }

    /// Vero se il frame mostra un'immagine: almeno il 5% dei punti di una griglia 64x36 si scosta di
    /// oltre 24 livelli di luminanza dalla media. Falso per la vista grigia di chiaki-ng in
    /// connessione (#111111 con al più uno spinner) e per una schermata nera.
    pub fn has_picture(&self) -> bool {
        let (w, h) = (self.width as usize, self.height as usize);
        if w == 0 || h == 0 {
            return false;
        }
        let (gx, gy) = (64.min(w), 36.min(h));
        let mut luma = Vec::with_capacity(gx * gy);
        for j in 0..gy {
            for i in 0..gx {
                let o = ((j * h / gy) * w + i * w / gx) * 4;
                let px = &self.bgrx[o..o + 3];
                luma.push((px[0] as u32 * 29 + px[1] as u32 * 150 + px[2] as u32 * 77) >> 8);
            }
        }
        let mean = luma.iter().sum::<u32>() / luma.len() as u32;
        let off = luma.iter().filter(|&&y| y.abs_diff(mean) > 24).count();
        off * 20 >= luma.len()
    }
}

struct Shared {
    ring: Mutex<VecDeque<Frame>>,
    count: AtomicU64,
    stop: AtomicBool,
    child: Mutex<Option<Child>>,
    /// Ultimo frame non ancora consegnato a `on_frame`: se l'elaborazione è indietro viene sostituito.
    slot: Mutex<Option<Frame>>,
    slot_cv: Condvar,
    #[cfg(test)]
    hooks: StopHooks,
}

/// Punti di sincronizzazione del test sulla chiusura: fermano il worker fra il controllo di `stop` e l'attesa,
/// finestra che altrimenti non si riproduce a comando.
#[cfg(test)]
#[derive(Default)]
struct StopHooks {
    before_wait: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    stop_signalled: Mutex<Option<std::sync::mpsc::Sender<()>>>,
}

#[cfg(test)]
impl StopHooks {
    fn before_wait(&self) {
        let hook = self.before_wait.lock().unwrap().take();
        if let Some(hook) = hook {
            hook();
        }
    }

    fn stop_signalled(&self) {
        if let Some(tx) = self.stop_signalled.lock().unwrap().take() {
            let _ = tx.send(());
        }
    }
}

impl Shared {
    /// Dopo `stop` e prima del `notify_all`: il worker controlla `stop` col lock di `slot` in mano e lo lascia solo
    /// entrando in attesa, quindi preso e lasciato il lock o ha visto lo stop o il notify lo sveglia. Senza, il notify
    /// può cadere fra controllo e attesa, andare perso e lasciare appeso il `join`.
    fn wait_for_worker_check(&self) {
        #[cfg(test)]
        if self.slot.try_lock().is_err() {
            self.hooks.stop_signalled(); // il test lascia proseguire il worker, che altrimenti terrebbe il lock
        }
        drop(self.slot.lock());
    }
}

impl Shared {
    fn new() -> Self {
        Shared {
            ring: Mutex::new(VecDeque::with_capacity(RING_LEN)),
            count: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            child: Mutex::new(None),
            slot: Mutex::new(None),
            slot_cv: Condvar::new(),
            #[cfg(test)]
            hooks: StopHooks::default(),
        }
    }
}

pub struct FrameSource {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    worker: Option<JoinHandle<()>>,
}

impl FrameSource {
    /// Avvia il thread di lettura e quello di elaborazione. La lettura non aspetta mai `on_frame`: questo
    /// gira in un thread a parte e riceve sempre l'ultimo frame disponibile, saltando gli intermedi se è
    /// in ritardo (altrimenti la pipe si riempie e il ritardo accumulato in un picco non rientra più).
    /// Quindi `Frame.seq` può avere buchi.
    pub fn start(cfg: SourceConfig, on_frame: impl Fn(&Frame) + Send + 'static) -> Self {
        Self::start_tapped(cfg, || {}, on_frame)
    }

    /// Come `start`, con `on_read` chiamata dal thread di lettura a ogni frame ricevuto: deve essere
    /// istantanea, serve a sapere che la sorgente è viva anche se l'elaborazione è bloccata.
    pub fn start_tapped(cfg: SourceConfig, on_read: impl Fn() + Send + 'static, on_frame: impl Fn(&Frame) + Send + 'static) -> Self {
        let shared = Arc::new(Shared::new());
        let s = Arc::clone(&shared);
        let thread = thread::spawn(move || run(&s, &cfg, &on_read));
        let s = Arc::clone(&shared);
        let worker = thread::spawn(move || process(&s, &on_frame));
        FrameSource { shared, thread: Some(thread), worker: Some(worker) }
    }

    pub fn latest(&self) -> Option<Frame> {
        self.shared.ring.lock().unwrap().back().cloned()
    }

    /// Frame ricevuti dall'avvio.
    pub fn count(&self) -> u64 {
        self.shared.count.load(Ordering::Relaxed)
    }
}

impl Drop for FrameSource {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(child) = self.shared.child.lock().unwrap().as_mut() {
            let _ = child.kill();
        }
        self.shared.wait_for_worker_check();
        self.shared.slot_cv.notify_all();
        #[cfg(test)]
        self.shared.hooks.stop_signalled();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        if let Some(t) = self.worker.take() {
            let _ = t.join();
        }
    }
}

fn process(shared: &Shared, on_frame: &dyn Fn(&Frame)) {
    loop {
        let frame = {
            let mut slot = shared.slot.lock().unwrap();
            loop {
                if shared.stop.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(f) = slot.take() {
                    break f;
                }
                #[cfg(test)]
                shared.hooks.before_wait();
                slot = shared.slot_cv.wait(slot).unwrap();
            }
        };
        on_frame(&frame);
    }
}

fn run(shared: &Shared, cfg: &SourceConfig, on_read: &dyn Fn()) {
    let mut outage = Outage::default();
    while !shared.stop.load(Ordering::Relaxed) {
        if let Err(e) = run_once(shared, cfg, on_read) {
            if !shared.stop.load(Ordering::Relaxed) && outage.is_new(shared.count.load(Ordering::Relaxed), &e.to_string()) {
                eprintln!("ludus-sense: sorgente fermata ({e}), riprovo in silenzio");
            }
        }
        // Il figlio è già finito o in chiusura: lo si raccoglie per non lasciare zombie.
        if let Some(mut child) = shared.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if !shared.stop.load(Ordering::Relaxed) {
            thread::sleep(RESTART_DELAY);
        }
    }
}

fn run_once(shared: &Shared, cfg: &SourceConfig, on_read: &dyn Fn()) -> io::Result<()> {
    let (program, args) = cfg.command.split_first().ok_or_else(|| io::Error::other("comando vuoto"))?;
    let mut child = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let mut stdout = child.stdout.take().expect("stdout rediretto");
    *shared.child.lock().unwrap() = Some(child);
    if shared.stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    // Buffer dell'ultimo frame uscito dall'anello, se nessuno lo tiene più: evita 3,7 MB nuovi a ogni frame.
    let mut spare: Option<Vec<u8>> = None;
    loop {
        let mut buf = spare.take().unwrap_or_else(|| vec![0u8; cfg.frame_len()]);
        stdout.read_exact(&mut buf)?;
        on_read();
        let seq = shared.count.fetch_add(1, Ordering::Relaxed) + 1;
        let frame = Frame { seq, at: Instant::now(), width: cfg.width, height: cfg.height, bgrx: Arc::new(buf) };
        let mut ring = shared.ring.lock().unwrap();
        if ring.len() == RING_LEN {
            spare = ring.pop_front().and_then(|f| Arc::try_unwrap(f.bgrx).ok());
        }
        ring.push_back(frame.clone());
        drop(ring);
        *shared.slot.lock().unwrap() = Some(frame);
        shared.slot_cv.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::sync::atomic::AtomicUsize;
    #[cfg(unix)]
    use std::sync::mpsc::{channel, Receiver, Sender};

    #[cfg(unix)] // la sorgente finta è `sh`
    /// 4x2 pixel BGRx = 32 byte per frame: B=1 G=2 R=3.
    fn fake(frames: usize) -> SourceConfig {
        let px = r"\001\002\003\000";
        let script = format!("for i in $(seq {frames}); do printf '{}'; done", px.repeat(8));
        SourceConfig { command: vec!["sh".into(), "-c".into(), script], width: 4, height: 2 }
    }

    #[cfg(unix)]
    fn wait_for(what: &str, cond: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !cond() {
            assert!(Instant::now() < deadline, "{what}");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[cfg(unix)]
    #[test]
    fn receives_frames_and_keeps_a_short_ring() {
        let marks = Arc::new(AtomicUsize::new(0));
        let m = Arc::clone(&marks);
        let source = FrameSource::start(fake(20), move |_| {
            m.fetch_add(1, Ordering::Relaxed);
        });
        wait_for("frame non arrivati", || source.count() >= 20);
        wait_for("on_frame non chiamato", || marks.load(Ordering::Relaxed) >= 1);
        let f = source.latest().unwrap();
        assert!(f.seq >= 20);
        assert_eq!(f.bgrx.len(), 32);
        assert!(source.shared.ring.lock().unwrap().len() <= RING_LEN);
    }

    /// Limite di sicurezza: oltre questo la prova fallisce invece di restare appesa.
    #[cfg(unix)]
    const STUCK: Duration = Duration::from_secs(30);

    /// Sorgente con `on_frame` fermo finché la prova non lo libera, e lettore fermo sui frame 2 e `hold` finché
    /// la prova non lo lascia passare. L'ordine dei due thread lo decidono i canali, non il tempo.
    #[cfg(unix)]
    struct Gated {
        // Prima di `source`: alla distruzione i cancelli si chiudono e i due thread escono.
        pass: Sender<()>,
        release: Sender<()>,
        /// Numero progressivo di ogni frame letto, mandato dal thread di lettura.
        reads: Receiver<usize>,
        /// `seq` di ogni frame consegnato a `on_frame`.
        delivered: Receiver<u64>,
        source: FrameSource,
    }

    #[cfg(unix)]
    impl Gated {
        fn start(frames: usize, hold: usize) -> Self {
            let mut cfg = fake(frames);
            cfg.command[2].push_str("; exec sleep 600"); // il processo resta vivo: nessun riavvio
            let (pass, pass_rx) = channel::<()>();
            let (release, release_rx) = channel::<()>();
            let (reads_tx, reads) = channel();
            let (delivered_tx, delivered) = channel();
            let n = AtomicUsize::new(0);
            let on_read = move || {
                let n = n.fetch_add(1, Ordering::Relaxed) + 1;
                let _ = reads_tx.send(n);
                if n == 2 || n == hold {
                    // ermetico: il tempo limita solo quanto si aspetta
                    let _ = pass_rx.recv_timeout(STUCK);
                }
            };
            let source = FrameSource::start_tapped(cfg, on_read, move |f| {
                let _ = delivered_tx.send(f.seq);
                let _ = release_rx.recv();
            });
            Gated { pass, release, reads, delivered, source }
        }

        fn read_up_to(&self, n: usize) {
            // ermetico: il tempo limita solo quanto si aspetta
            while self.reads.recv_timeout(STUCK).expect("letture non segnalate") < n {}
        }

        fn delivery(&self, within: Duration) -> u64 {
            // ermetico: il tempo limita solo quanto si aspetta
            self.delivered.recv_timeout(within).expect("on_frame non chiamato")
        }
    }

    #[cfg(unix)]
    #[test]
    fn slow_consumer_gets_recent_frames_and_reading_keeps_pace() {
        let g = Gated::start(101, 101);
        assert_eq!(g.delivery(STUCK), 1);
        // `on_frame` è fermo sul primo frame e la lettura arriva lo stesso in fondo. Il lettore è fermo sul 101,
        // quindi l'ultimo frame già pronto per `on_frame` è il 100.
        g.pass.send(()).unwrap();
        g.read_up_to(101);
        // Liberato, `on_frame` riceve il più recente: i frame 2..99 sono scartati, niente coda da smaltire.
        g.release.send(()).unwrap();
        assert_eq!(g.delivery(Duration::from_secs(1)), 100);
        assert!(g.source.shared.ring.lock().unwrap().len() <= RING_LEN);
        // Un frame che arriva quando `on_frame` ha finito viene consegnato subito.
        g.release.send(()).unwrap();
        g.pass.send(()).unwrap();
        assert_eq!(g.delivery(Duration::from_secs(1)), 101);
    }

    #[cfg(unix)]
    #[test]
    fn reading_is_signalled_even_if_on_frame_is_blocked() {
        let g = Gated::start(50, 0);
        g.delivery(STUCK); // da qui `on_frame` non ritorna più
        g.pass.send(()).unwrap();
        g.read_up_to(50);
    }

    #[test]
    fn drop_returns_when_stop_lands_between_the_check_and_the_wait() {
        // Comando vuoto: nessun processo e nessun frame, quindi nessun `notify_one` che risvegli il worker per caso.
        let source = FrameSource::start(SourceConfig { command: Vec::new(), width: 4, height: 2 }, |_| {});
        let (at_tx, at_window) = std::sync::mpsc::channel();
        let (go, go_rx) = std::sync::mpsc::channel();
        {
            // Col lock in mano il worker è già in attesa (il notify lo sveglia) o non ha ancora controllato.
            let _slot = source.shared.slot.lock().unwrap();
            *source.shared.hooks.before_wait.lock().unwrap() = Some(Box::new(move || {
                at_tx.send(()).unwrap();
                go_rx.recv().unwrap();
            }));
            *source.shared.hooks.stop_signalled.lock().unwrap() = Some(go);
            source.shared.slot_cv.notify_all();
        }
        at_window.recv().unwrap();
        let (done_tx, done) = std::sync::mpsc::channel();
        thread::spawn(move || {
            drop(source);
            done_tx.send(()).unwrap();
        });
        // ermetico: solo guardia contro il blocco; l'intreccio lo fissano i canali, non il tempo
        done.recv_timeout(Duration::from_secs(20)).expect("drop appeso: il segnale di stop è andato perso");
    }

    #[test]
    fn wfrec_does_not_wait_for_damage() {
        assert!(wfrec_command("LUDUS", 30).contains(&"-D".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn restarts_when_the_process_dies() {
        let source = FrameSource::start(fake(3), |_| {});
        wait_for("la sorgente non è ripartita", || source.count() >= 7);
    }

    #[cfg(unix)]
    #[test]
    fn partial_frame_is_dropped_not_delivered() {
        // Un giro solo, in questo thread: il processo scrive 3 byte su 32 e finisce.
        let cfg = SourceConfig { command: vec!["sh".into(), "-c".into(), "printf 'abc'".into()], width: 4, height: 2 };
        let shared = Shared::new();
        let end = run_once(&shared, &cfg, &|| panic!("frame parziale segnalato"));
        assert_eq!(end.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        assert_eq!(shared.count.load(Ordering::Relaxed), 0);
        assert!(shared.ring.lock().unwrap().is_empty());
        assert!(shared.slot.lock().unwrap().is_none());
        shared.child.lock().unwrap().take().unwrap().wait().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn png_swaps_bgr_to_rgb() {
        let source = FrameSource::start(fake(1), |_| {});
        wait_for("frame", || source.latest().is_some());
        let png = source.latest().unwrap().to_png().unwrap();
        let img = image::load_from_memory_with_format(&png, ImageFormat::Png).unwrap().to_rgb8();
        assert_eq!((img.width(), img.height()), (4, 2));
        assert_eq!(img.get_pixel(0, 0).0, [3, 2, 1]);
    }

    #[test]
    fn scaled_rgb_takes_the_nearest_pixel() {
        // 4x2 BGRx con R = indice del pixel: riduzione a 2x1 prende i pixel (0,0) e (2,0).
        let bgrx: Vec<u8> = (0..8u8).flat_map(|i| [0, 0, i, 0]).collect();
        assert_eq!(frame(4, 2, bgrx.clone()).to_rgb_scaled(2, 1), vec![0, 0, 0, 2, 0, 0]);
        assert_eq!(frame(4, 2, bgrx).to_rgb_scaled(4, 2).len(), 24);
    }

    fn frame(width: u32, height: u32, bgrx: Vec<u8>) -> Frame {
        Frame { seq: 1, at: Instant::now(), width, height, bgrx: Arc::new(bgrx) }
    }

    fn flat(width: u32, height: u32, v: u8) -> Vec<u8> {
        [v, v, v, 0].repeat((width * height) as usize)
    }

    #[test]
    fn chiaki_grey_view_and_black_are_not_a_picture() {
        assert!(!frame(1280, 720, flat(1280, 720, 0x11)).has_picture());
        assert!(!frame(1280, 720, flat(1280, 720, 0)).has_picture());
        // Uno spinner bianco di 64x64 al centro non basta.
        let mut px = flat(1280, 720, 0x11);
        for y in 328..392 {
            for x in 608..672 {
                px[(y * 1280 + x) * 4..][..3].fill(0xff);
            }
        }
        assert!(!frame(1280, 720, px).has_picture());
    }

    #[test]
    fn ps5_frames_are_a_picture() {
        // Un'immagine piena di dettagli costruita qui; in più le schermate vere, se ci sono (fuori da git).
        let drawn = image::GrayImage::from_fn(1280, 720, |x, y| image::Luma([((x / 40 + y / 20) * 37 % 200) as u8]));
        let real = ["frames/ps5_01", "frames/ps5_02"].into_iter().filter_map(crate::test_fixtures::gray);
        for (i, img) in std::iter::once(drawn).chain(real).enumerate() {
            let bgrx = img.pixels().flat_map(|p| [p.0[0], p.0[0], p.0[0], 0]).collect();
            assert!(frame(img.width(), img.height(), bgrx).has_picture(), "immagine {i}");
        }
    }
}
