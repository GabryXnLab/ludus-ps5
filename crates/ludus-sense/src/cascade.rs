//! Cascata percettiva a costo crescente (ARCHITETTURA §5.2): livello 0 (differenza di frame,
//! dHash, colore medio), livello 1 (template su ROI), livello 2 (OCR su ROI in un thread a parte).
//!
//! Ogni frame paga solo la differenza 160×90; dHash gira finché lo schermo cambia e per
//! [`SETTLE_FRAMES`] frame dopo, i template sul primo frame fermo (e uno ogni [`TEMPLATE_EVERY`] durante
//! un cambio continuo); i risultati restano in cache finché lo schermo non cambia di nuovo.
//! L'OCR parte una volta per schermata stabile e torna in modo asincrono: il ciclo non lo aspetta.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use image::{imageops, GrayImage, RgbImage};

use crate::screens::{dhash, Library, Roi, ScreenChange, ScreenTracker, STABLE_FRAMES};

/// Lato del frame su cui lavorano dHash e template (metà del logico 1280×720).
pub const WORK_W: u32 = 640;
pub const WORK_H: u32 = 360;
const DIFF_W: u32 = 160;
const DIFF_H: u32 = 90;
/// Un punto è cambiato se la luminanza si sposta di più di questo: assorbe il rumore di codifica.
const DIFF_LEVEL: u8 = 16;
/// Frazione di punti cambiati oltre cui il frame conta come diverso (0,5 % = ~72 punti su 160×90).
const DIFF_FRACTION: f32 = 0.005;
/// Frame dopo l'ultimo cambio in cui dHash e template girano ancora: servono [`STABLE_FRAMES`]
/// classificazioni uguali di fila al tracker, più una di margine.
pub const SETTLE_FRAMES: u32 = STABLE_FRAMES + 1;
/// Durante un cambio continuo (animazioni, gioco) i template girano un frame ogni tanti.
pub const TEMPLATE_EVERY: u64 = 10;
/// Frame stabili prima di chiedere l'OCR: la dissolvenza della UI PS5 è finita.
pub const OCR_AFTER: u32 = 6;
/// Con le regole del titolo, mentre lo schermo non si ferma (anteprime animate dei giochi nella home) la ROI del
/// titolo si rilegge ogni tanti frame: altrimenti l'OCR non partirebbe mai e il dHash resterebbe senza correzione.
pub const TITLE_REFRESH_FRAMES: u64 = 15;
/// Bit di dHash entro cui la striscia del titolo conta come la stessa (rumore di compressione dello stream).
pub const TITLE_SAME_BITS: u32 = 3;
/// Riletture del titolo concesse a una pagina ferma della famiglia quando la lettura non dà un titolo noto.
pub const TITLE_RETRIES: u8 = 3;

pub type InkHash = [u64; 9];

/// Firma di una ROI: maschera 64×8 dei punti chiari (testo) più il dHash (sfondo). Il dHash 9×8 non distingue due titoli («Rete» e
/// «Impostazioni» danno 0 bit di differenza sulla striscia 1280×120, lo sfondo domina) e la cache dell'OCR
/// restituiva la lettura della pagina precedente.
pub fn ink_hash(img: &GrayImage) -> InkHash {
    let (w, h) = img.dimensions();
    let mut bright = [0u32; 64 * 8];
    let mut total = [0u32; 64 * 8];
    for (x, y, p) in img.enumerate_pixels() {
        let i = (y * 8 / h.max(1)).min(7) as usize * 64 + (x * 64 / w.max(1)).min(63) as usize;
        total[i] += 1;
        bright[i] += u32::from(p[0] > 170);
    }
    let mut out = [0u64; 9];
    out[8] = dhash(img);
    for i in 0..64 * 8 {
        if bright[i] * 10 > total[i].max(1) {
            out[i / 64] |= 1 << (i % 64);
        }
    }
    out
}

pub fn ink_distance(a: &InkHash, b: &InkHash) -> u32 {
    a.iter().zip(b).map(|(x, y)| (x ^ y).count_ones()).sum()
}

/// Frazione di punti cambiati fra due grigi delle stesse dimensioni.
pub fn diff_fraction(a: &GrayImage, b: &GrayImage) -> f32 {
    let n = a.as_raw().iter().zip(b.as_raw()).filter(|(x, y)| x.abs_diff(**y) > DIFF_LEVEL).count();
    n as f32 / a.as_raw().len().max(1) as f32
}

/// ROI logica 1280×720 → rettangolo in pixel di un frame `w`×`h`, sempre dentro il frame.
pub fn scale_roi(roi: Roi, w: u32, h: u32) -> (u32, u32, u32, u32) {
    let [x, y, rw, rh] = roi;
    let px = (x * w / 1280).min(w.saturating_sub(1));
    let py = (y * h / 720).min(h.saturating_sub(1));
    let pw = (rw * w / 1280).clamp(1, w - px);
    let ph = (rh * h / 720).clamp(1, h - py);
    (px, py, pw, ph)
}

/// Colore medio RGB di una ROI logica.
pub fn mean_rgb(frame: &RgbImage, roi: Roi) -> [f32; 3] {
    let (x, y, w, h) = scale_roi(roi, frame.width(), frame.height());
    let mut s = [0u64; 3];
    for j in y..y + h {
        for i in x..x + w {
            let p = frame.get_pixel(i, j).0;
            for c in 0..3 {
                s[c] += u64::from(p[c]);
            }
        }
    }
    let n = (w * h) as f32;
    s.map(|v| v as f32 / n)
}

/// Template da cercare in una ROI (ARCHITETTURA §5.2 livello 1; ALAS `appear`, MAA `MatchTemplate`).
#[derive(Clone, Debug)]
pub struct Template {
    pub name: String,
    /// Dove cercarlo, in coordinate logiche 1280×720.
    pub roi: Roi,
    /// Immagine in grigio alla scala di lavoro ([`WORK_W`]×[`WORK_H`]).
    pub img: GrayImage,
    /// Soglia della correlazione normalizzata (TM_CCOEFF_NORMED); 0,85 come ALAS.
    pub threshold: f32,
}

impl Template {
    /// Ritaglia il template da un frame qualsiasi (riportato alla scala di lavoro).
    pub fn from_frame(name: &str, frame: &GrayImage, at: Roi, search: Roi, threshold: f32) -> Self {
        let work = to_work(frame);
        let (x, y, w, h) = scale_roi(at, WORK_W, WORK_H);
        let img = imageops::crop_imm(&work, x, y, w, h).to_image();
        Self { name: name.to_string(), roi: search, img, threshold }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TemplateHit {
    pub name: String,
    pub score: f32,
    /// Riquadro trovato, in coordinate logiche 1280×720.
    pub at: Roi,
}

/// Correlazione normalizzata (TM_CCOEFF_NORMED) del template in ogni posizione della ROI:
/// restituisce il massimo e la sua posizione nella scala di `frame`. `None` se il template non ci sta
/// o è uniforme (correlazione indefinita).
pub fn match_template(frame: &GrayImage, tpl: &GrayImage, roi: Roi) -> Option<(f32, u32, u32)> {
    let (rx, ry, rw, rh) = scale_roi(roi, frame.width(), frame.height());
    let (tw, th) = tpl.dimensions();
    if tw < COARSE_MIN || th < COARSE_MIN || tw > rw || th > rh {
        return ncc_search(frame, tpl, (rx, ry, rw, rh));
    }
    // A metà scala il costo scende di ~16 volte; poi si rifinisce ±2 px attorno al migliore.
    let half = |im: &GrayImage| imageops::resize(im, im.width() / 2, im.height() / 2, imageops::FilterType::Triangle);
    let (cs, cx, cy) = ncc_search(&half(frame), &half(tpl), (rx / 2, ry / 2, rw / 2, rh / 2))?;
    if cs < COARSE_GATE {
        return Some((cs, cx * 2, cy * 2));
    }
    let x0 = (cx * 2).saturating_sub(2).max(rx);
    let y0 = (cy * 2).saturating_sub(2).max(ry);
    let x1 = (cx * 2 + 2 + tw).min(rx + rw);
    let y1 = (cy * 2 + 2 + th).min(ry + rh);
    ncc_search(frame, tpl, (x0, y0, x1 - x0, y1 - y0))
}

/// Lato minimo del template perché valga la ricerca a metà scala.
const COARSE_MIN: u32 = 16;
/// Sotto questa correlazione a metà scala il template non c'è: niente rifinitura.
const COARSE_GATE: f32 = 0.5;

/// Ricerca esaustiva della correlazione normalizzata in un rettangolo in pixel di `frame`.
fn ncc_search(frame: &GrayImage, tpl: &GrayImage, (rx, ry, rw, rh): (u32, u32, u32, u32)) -> Option<(f32, u32, u32)> {
    let (tw, th) = tpl.dimensions();
    if tw > rw || th > rh {
        return None;
    }
    let n = (tw * th) as f64;
    let t: Vec<f64> = tpl.as_raw().iter().map(|&v| f64::from(v)).collect();
    let tmean = t.iter().sum::<f64>() / n;
    let t: Vec<f64> = t.iter().map(|v| v - tmean).collect();
    let tnorm = t.iter().map(|v| v * v).sum::<f64>().sqrt();
    if tnorm < 1e-6 {
        return None;
    }
    // Integrali di somma e somma dei quadrati: media e varianza di ogni finestra in O(1).
    let (iw, ih) = (rw as usize + 1, rh as usize + 1);
    let mut s1 = vec![0f64; iw * ih];
    let mut s2 = vec![0f64; iw * ih];
    for j in 0..rh as usize {
        for i in 0..rw as usize {
            let v = f64::from(frame.get_pixel(rx + i as u32, ry + j as u32)[0]);
            let k = (j + 1) * iw + i + 1;
            s1[k] = v + s1[k - 1] + s1[k - iw] - s1[k - iw - 1];
            s2[k] = v * v + s2[k - 1] + s2[k - iw] - s2[k - iw - 1];
        }
    }
    let rect = |s: &[f64], x: usize, y: usize| {
        s[(y + th as usize) * iw + x + tw as usize] - s[y * iw + x + tw as usize] - s[(y + th as usize) * iw + x]
            + s[y * iw + x]
    };
    let raw = frame.as_raw();
    let fw = frame.width() as usize;
    let mut best = (f32::MIN, 0u32, 0u32);
    for y in 0..=(rh - th) as usize {
        for x in 0..=(rw - tw) as usize {
            let (a, b) = (rect(&s1, x, y), rect(&s2, x, y));
            let var = b - a * a / n;
            if var < 1e-6 {
                continue;
            }
            let mut cross = 0f64;
            for ty in 0..th as usize {
                let row = (ry as usize + y + ty) * fw + rx as usize + x;
                let trow = &t[ty * tw as usize..(ty + 1) * tw as usize];
                for (tx, tv) in trow.iter().enumerate() {
                    cross += tv * f64::from(raw[row + tx]);
                }
            }
            let score = (cross / (tnorm * var.sqrt())) as f32;
            if score > best.0 {
                best = (score, rx + x as u32, ry + y as u32);
            }
        }
    }
    (best.0 > f32::MIN).then_some(best)
}

/// Motore OCR: riceve il ritaglio di una ROI in grigio, restituisce le righe lette.
pub trait OcrEngine: Send + 'static {
    fn read(&mut self, roi: &GrayImage) -> Vec<String>;
}

#[derive(Clone, Debug, PartialEq)]
pub struct OcrResult {
    pub name: String,
    /// Sequenza del frame da cui è stato ritagliato: chi lo usa sa quanto è vecchio.
    pub frame: u64,
    pub lines: Vec<String>,
    pub ms: f32,
}

/// Thread dell'OCR: una richiesta alla volta in coda; quelle che arrivano mentre lavora si accodano.
pub struct OcrWorker {
    tx: Option<Sender<(String, u64, GrayImage)>>,
    rx: Receiver<OcrResult>,
    handle: Option<JoinHandle<()>>,
    /// Letture chieste di cui non è ancora arrivata risposta.
    pending: Cell<usize>,
    /// Risposte già arrivate con [`Self::wait`], che escono al prossimo [`Self::poll`].
    ready: Cell<Vec<OcrResult>>,
    /// Alzata alla chiusura: le letture ancora in coda si saltano.
    stop: Arc<AtomicBool>,
    drop_wait: Duration,
}

/// Quanto la chiusura aspetta la lettura in corso prima di abbandonare il thread: più di [`OCR_READ_TIMEOUT`], così
/// un server bloccato viene ucciso dalla sua scadenza mentre il thread è ancora atteso.
const OCR_DROP_WAIT: Duration = Duration::from_secs(32);

impl OcrWorker {
    pub fn start(mut engine: impl OcrEngine) -> Self {
        let (tx, jobs) = mpsc::channel::<(String, u64, GrayImage)>();
        let (out, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let handle = std::thread::Builder::new()
            .name("ludus-ocr".into())
            .spawn(move || {
                for (name, frame, img) in jobs {
                    if stopped.load(Ordering::Relaxed) {
                        break;
                    }
                    let t = Instant::now();
                    let lines = engine.read(&img);
                    let ms = t.elapsed().as_secs_f32() * 1000.0;
                    if out.send(OcrResult { name, frame, lines, ms }).is_err() {
                        break;
                    }
                }
            })
            .expect("thread dell'OCR");
        Self { tx: Some(tx), rx, handle: Some(handle), pending: Cell::new(0), ready: Cell::default(), stop, drop_wait: OCR_DROP_WAIT }
    }

    fn submit(&self, name: &str, frame: u64, img: GrayImage) {
        if self.tx.as_ref().is_some_and(|tx| tx.send((name.to_string(), frame, img)).is_ok()) {
            self.pending.set(self.pending.get() + 1);
        }
    }

    fn poll(&self) -> Vec<OcrResult> {
        let mut v = self.ready.take();
        loop {
            match self.rx.try_recv() {
                Ok(r) => {
                    self.pending.set(self.pending.get() - 1);
                    v.push(r);
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return v,
            }
        }
    }

    fn wait(&mut self, within: Duration) {
        // ermetico: il tempo limita solo quanto si aspetta
        let deadline = Instant::now() + within;
        while self.pending.get() > 0 {
            // ermetico: il tempo limita solo quanto si aspetta
            let r = match self.rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(r) => r,
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => panic!("OCR: lettura senza risposta entro {within:?}"),
            };
            self.pending.set(self.pending.get() - 1);
            self.ready.get_mut().push(r);
        }
    }
}

impl Drop for OcrWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.tx.take();
        let Some(h) = self.handle.take() else { return };
        // ermetico: il tempo limita solo quanto si aspetta
        let deadline = Instant::now() + self.drop_wait;
        loop {
            // ermetico: il tempo limita solo quanto si aspetta
            match self.rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(_) => {}
                // Il thread ha lasciato il canale: sta uscendo (il motore si distrugge con lui).
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    eprintln!("ludus-sense: OCR ancora in lettura dopo {:?}, thread abbandonato", self.drop_wait);
                    return;
                }
            }
        }
        let _ = h.join();
    }
}

/// ROI da leggere con l'OCR quando la schermata è stabile; `screen` limita la lettura a una schermata.
#[derive(Clone, Debug)]
pub struct OcrRoi {
    pub name: String,
    pub roi: Roi,
    pub screen: Option<String>,
}

/// Tempi del frame per livello, in microsecondi (0 = livello saltato).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timings {
    pub diff_us: u32,
    pub dhash_us: u32,
    pub template_us: u32,
    pub total_us: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Perception {
    pub seq: u64,
    pub changed: bool,
    /// Frame consecutivi senza cambiamenti (0 sul frame che cambia).
    pub stable: u32,
    pub screen: Option<ScreenChange>,
    /// Con `screen`: primo frame della cascata già sulla schermata nuova. Un cambio deciso dal titolo esce frame dopo, e
    /// le ROI lette nel frattempo sono della nuova.
    pub screen_from: u64,
    /// Template trovati sopra soglia (ultimo calcolo, vedi [`TEMPLATE_EVERY`]).
    pub hits: Vec<TemplateHit>,
    pub ocr: Vec<OcrResult>,
    /// Una riga per lettura del titolo arrivata in questo frame (diagnosi nel journal di ludusd, basso volume).
    pub title_log: Vec<String>,
    pub timings: Timings,
}

/// Pagine distinte dal titolo letto con l'OCR: fra le pagine delle Impostazioni il dHash ha margini di 1-3
/// bit su 448 (MISURE §F2.3), quindi dà solo la famiglia; la pagina la decide il titolo nella ROI `roi`.
#[derive(Clone, Debug)]
pub struct TitleRule {
    pub roi: String,
    /// Prefisso degli id della famiglia (es. `ps5.impostazioni`).
    pub family: String,
    /// (titolo, schermata).
    pub titles: Vec<(String, String)>,
    /// Regole sul testo della stessa ROI che valgono anche fuori dalla famiglia, prima dei titoli.
    pub texts: Vec<TextRule>,
}

/// Schermata decisa dal testo letto nella ROI del titolo, quando il dHash non basta: la home della PS5
/// cambia sfondo col fuoco (gioco, Store, PS Plus) e lo Store cambia copertina ogni giorno, quindi il
/// dHash le scambia per altre classi (MISURE §F2.13, corsa 5); la fascia alta invece resta uguale.
#[derive(Clone, Debug)]
pub struct TextRule {
    pub screen: String,
    /// Testi tutti presenti (confronto dopo `norm`, come sottostringhe).
    pub all: Vec<String>,
    /// Testi che escludono la regola.
    pub none: Vec<String>,
    /// Schermate del dHash che la regola non tocca (sovrapposizioni come il centro di controllo, che
    /// lascia leggere la fascia alta della schermata sotto).
    pub keep: Vec<String>,
}

/// Titoli delle pagine delle Impostazioni della PS5 (interfaccia in italiano) e la ROI del titolo.
pub fn ps5_settings_titles() -> (OcrRoi, TitleRule) {
    let titles = [
        ("Impostazioni", "impostazioni"),
        ("Guida e suggerimenti", "impostazioni_guida"),
        ("Accessibilità", "impostazioni_accessibilita"),
        ("Rete", "impostazioni_rete"),
        ("Utenti e account", "impostazioni_utenti"),
        ("Famiglia e filtro contenuti", "impostazioni_famiglia"),
        ("Sistema", "impostazioni_sistema"),
        ("Memoria di archiviazione", "impostazioni_archiviazione"),
        ("Audio", "impostazioni_audio"),
        ("Accessori", "impostazioni_accessori"),
        ("Dati salvati e impostazioni giochi/app", "impostazioni_dati_salvati"),
        ("Notifiche", "impostazioni_notifiche"),
        ("Catture e trasmissioni", "impostazioni_catture"),
    ];
    let keep: Vec<String> = ["home_media", "centro_controllo", "cc_download", "cc_download_dettaglio", "cc_notifiche"]
        .iter()
        .map(|s| format!("ps5.{s}"))
        .collect();
    let text = |screen: &str, all: &[&str], none: &[&str], more: &[&str]| TextRule {
        screen: format!("ps5.{screen}"),
        all: all.iter().map(|t| t.to_string()).collect(),
        none: none.iter().map(|t| t.to_string()).collect(),
        keep: keep.iter().cloned().chain(more.iter().map(|s| format!("ps5.{s}"))).collect(),
    };
    let rule = TitleRule {
        roi: "titolo".into(),
        family: "ps5.impostazioni".into(),
        titles: titles.iter().map(|(t, s)| (t.to_string(), format!("ps5.{s}"))).collect(),
        texts: vec![
            // Il pannello Download cambia col contenuto e con la schermata sotto (dalla home il dHash lo dà
            // ps5.home o nessuna classe, reg30-36b t14/t30); la sua intestazione resta. Il dettaglio non la ha.
            text("cc_download", &["download/copie"], &[], &[]),
            text("store", &["playstation store"], &["contenuti multimediali"], &[]),
            text("libreria", &["raccolta giochi"], &["contenuti multimediali"], &[]),
            // Anche su hub_gioco/home_app: il dHash le dà pure col fuoco sullo Store (corsa 6, t19), e lo
            // sfarfallio fra le due invalidava il look prima di ✕. L'avvio di un gioco si vede da game.*.
            text("home", &["giochi", "contenuti multimediali"], &[], &[]),
        ],
    };
    (OcrRoi { name: "titolo".into(), roi: [0, 0, 1280, 120], screen: None }, rule)
}

fn norm(s: &str) -> String {
    let mapped: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' => 'a',
            'è' | 'é' => 'e',
            'ì' | 'í' => 'i',
            'ò' | 'ó' => 'o',
            'ù' | 'ú' => 'u',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl TitleRule {
    /// Schermata della prima regola di testo soddisfatta, con `current` la schermata del dHash.
    pub fn match_text(&self, lines: &[String], current: Option<&str>) -> Option<&str> {
        let text = norm(&lines.join(" "));
        self.texts
            .iter()
            .find(|r| {
                !current.is_some_and(|c| r.keep.iter().any(|k| k == c))
                    && r.all.iter().all(|t| text.contains(&norm(t)))
                    && !r.none.iter().any(|t| text.contains(&norm(t)))
            })
            .map(|r| r.screen.as_str())
    }

    pub fn in_family(&self, screen: &str) -> bool {
        screen.starts_with(&self.family)
    }

    /// Schermata del primo titolo noto fra le righe lette. Il titolo lungo può uscire troncato o
    /// seguito da altro testo: oltre 10 caratteri basta che uno sia prefisso dell'altro.
    pub fn match_lines(&self, lines: &[String]) -> Option<&str> {
        lines.iter().map(|l| norm(l)).find_map(|l| {
            self.titles.iter().find_map(|(t, screen)| {
                let t = norm(t);
                let short = t.len().min(l.len());
                (l == t || (short >= 10 && (l.starts_with(&t) || t.starts_with(&l)))).then_some(screen.as_str())
            })
        })
    }
}

/// Un cambio verso la famiglia di [`TitleRule`] attende il titolo al massimo per tanti frame della cascata
/// (3 s a 10 Hz): senza OCR (processo morto, testo illeggibile) vale la classificazione del dHash.
pub const TITLE_WAIT_FRAMES: u64 = 30;

pub struct Cascade {
    tracker: ScreenTracker,
    templates: Vec<Template>,
    ocr_rois: Vec<OcrRoi>,
    ocr: Option<OcrWorker>,
    titles: Option<TitleRule>,
    /// Ultima schermata uscita dalla cascata (può differire da quella del tracker: la corregge il titolo).
    emitted: Option<String>,
    /// Cambio del tracker verso la famiglia, in attesa del titolo: (schermata, confidenza, seq).
    pending: Option<(String, f32, u64)>,
    /// Seq dell'ultima ROI del titolo inviata all'OCR: vale solo la sua risposta.
    title_seq: u64,
    /// Una lettura del titolo è in volo: la seguente parte solo alla sua risposta. Sotto carico l'OCR su `ludus-pc`
    /// impiega 0,5-0,8 s (corsa 10, carico 15), più di [`TITLE_REFRESH_FRAMES`]: sottomettere comunque rendeva
    /// vecchia ogni risposta prima che arrivasse e allungava la coda del worker (pagine delle Impostazioni lette
    /// dal solo dHash, t02/t04/t05).
    title_busy: bool,
    /// Lo schermo si è fermato mentre una lettura del titolo era in volo: la seguente parte alla sua risposta.
    title_wanted: bool,
    /// Seq a cui è arrivata l'ultima risposta del titolo: le riletture per animazione contano da qui, così l'OCR
    /// lavora al più una lettura ogni [`TITLE_REFRESH_FRAMES`] (in coda continua prendeva 2 core su ludus-pc, sessione 6).
    title_done: u64,
    /// dHash della ROI del titolo all'ultima lettura: la rilettura per animazione salta finché la striscia del
    /// titolo non cambia (sfondo animato fuori dalla striscia = stesso testo, sessione 6 punto 4).
    title_hash: Option<InkHash>,
    /// Riletture del titolo già chieste sulla pagina ferma dopo una lettura vuota o senza titolo noto.
    title_retries: u8,
    /// L'ultima schermata emessa viene da una regola di testo: i cambi del dHash aspettano il titolo seguente,
    /// perché sugli sfondi animati il dHash salta fra classi sbagliate (sfarfallio che invalida il look).
    by_text: bool,
    /// `unknown` del tracker in attesa del titolo (con `by_text`): sugli sfondi animati dello Store il dHash esce
    /// dalla soglia a ogni copertina, e farlo passare invalidava il look a ogni frame (corsa 8, t18).
    pending_unknown: Option<(ScreenChange, u64)>,
    /// `unknown` del tracker che il titolo ha coperto confermando la schermata di testo: il tracker resta su
    /// unknown e un'altra schermata unknown non lo cambia più, quindi esce qui quando il titolo smette di
    /// confermare (corsa cancello2-2: centro di controllo sopra la home «eroe», sempre `ps5.home`).
    held_unknown: Option<ScreenChange>,
    /// Per ROI: dHash del ritaglio letto e righe lette. Un assestamento su un ritaglio uguale ridà le righe senza
    /// chiamare il motore: sugli sfondi animati (home, sessione 13) `stable` torna a zero ogni ~20 s e ogni
    /// assestamento rileggeva dialogo e titolo, ~7 letture al minuto e ~30 % di CPU a schermo fermo.
    read_cache: HashMap<String, (InkHash, Vec<String>)>,
    /// Per ROI: (seq, dHash) del ritaglio in volo, che entra in `read_cache` alla risposta.
    in_flight: HashMap<String, (u64, InkHash)>,
    prev: Option<GrayImage>,
    stable: u32,
    /// Seq dell'ultimo frame cambiato: da lì lo schermo è fermo.
    still_from: u64,
    seq: u64,
    hits: Vec<TemplateHit>,
}

fn to_work(frame: &GrayImage) -> GrayImage {
    if frame.dimensions() == (WORK_W, WORK_H) {
        frame.clone()
    } else {
        imageops::resize(frame, WORK_W, WORK_H, imageops::FilterType::Triangle)
    }
}

fn us(t: Instant) -> u32 {
    t.elapsed().as_micros().min(u128::from(u32::MAX)) as u32
}

impl Cascade {
    pub fn new(lib: Library, templates: Vec<Template>) -> Self {
        Self {
            tracker: ScreenTracker::new(lib),
            templates,
            ocr_rois: Vec::new(),
            ocr: None,
            titles: None,
            emitted: None,
            pending: None,
            title_seq: 0,
            by_text: false,
            pending_unknown: None,
            held_unknown: None,
            title_busy: false,
            title_wanted: false,
            title_done: 0,
            title_hash: None,
            title_retries: 0,
            read_cache: HashMap::new(),
            in_flight: HashMap::new(),
            prev: None,
            stable: 0,
            still_from: 0,
            seq: 0,
            hits: Vec::new(),
        }
    }

    pub fn with_ocr(mut self, engine: impl OcrEngine, rois: Vec<OcrRoi>) -> Self {
        self.ocr = Some(OcrWorker::start(engine));
        self.ocr_rois = rois;
        self
    }

    /// Riconosce le pagine della famiglia dal titolo (serve anche l'OCR con la ROI `rule.roi`).
    pub fn with_titles(mut self, rule: TitleRule) -> Self {
        self.titles = Some(rule);
        self
    }

    /// Letture chieste all'OCR di cui non è ancora arrivata risposta.
    pub fn ocr_pending(&self) -> usize {
        self.ocr.as_ref().map_or(0, |o| o.pending.get())
    }

    /// Aspetta le risposte di tutte le letture in volo: escono dalla prossima [`Self::push`]. Serve alle prove, per
    /// decidere a quale frame arriva una risposta; il ciclo veloce non la chiama. Va in panico se dopo `within` manca
    /// ancora una risposta: una prova difettosa fallisce invece di restare appesa.
    pub fn wait_ocr(&mut self, within: Duration) {
        if let Some(ocr) = &mut self.ocr {
            ocr.wait(within);
        }
    }

    pub fn current_screen(&self) -> Option<&str> {
        self.emitted.as_deref()
    }

    fn emit(&mut self, screen: String, conf: f32) -> Option<ScreenChange> {
        self.pending = None;
        let held = self.pending_unknown.take().map(|u| u.0).or(self.held_unknown.take());
        self.held_unknown = held.filter(|_| self.tracker.current().is_none());
        if self.emitted.as_deref() == Some(screen.as_str()) {
            return None;
        }
        let prev = self.emitted.replace(screen.clone());
        Some(ScreenChange::Changed { screen, conf, prev })
    }

    /// Cambio del tracker: verso la famiglia del titolo, o dopo una schermata decisa dal testo, resta in attesa
    /// della lettura del titolo.
    fn gate(&mut self, change: ScreenChange) -> Option<ScreenChange> {
        match change {
            ScreenChange::Changed { screen, conf, .. } => {
                if self.ocr.is_some() && (self.by_text || self.titles.as_ref().is_some_and(|t| t.in_family(&screen))) {
                    self.pending = Some((screen, conf, self.seq));
                    return None;
                }
                self.emit(screen, conf)
            }
            unknown @ ScreenChange::Unknown { .. } => {
                self.pending = None;
                if self.by_text && self.ocr.is_some() {
                    self.pending_unknown = Some((unknown, self.seq));
                    return None;
                }
                self.emitted = None;
                self.by_text = false;
                Some(unknown)
            }
        }
    }

    /// Risposta dell'OCR sul titolo: se il tracker è nella famiglia, la pagina è quella del titolo; un
    /// titolo non riconosciuto lascia passare il cambio in attesa.
    fn title_strip_changed(&self, frame: &GrayImage, title: Option<&str>) -> bool {
        let Some(r) = self.ocr_rois.iter().find(|r| Some(r.name.as_str()) == title) else { return false };
        let Some(prev) = self.title_hash else { return true };
        let (x, y, w, h) = scale_roi(r.roi, frame.width(), frame.height());
        ink_distance(&ink_hash(&imageops::crop_imm(frame, x, y, w, h).to_image()), &prev) > TITLE_SAME_BITS
    }

    /// Frame del cambio in attesa del titolo.
    fn waiting_since(&self) -> Option<u64> {
        self.pending.as_ref().map(|p| p.2).or(self.pending_unknown.as_ref().map(|u| u.1))
    }

    /// Lettura del titolo: cambio da emettere e motivo della decisione (per il journal).
    fn on_title(&mut self, r: &OcrResult) -> (Option<ScreenChange>, &'static str) {
        let Some(rule) = self.titles.as_ref() else { return (None, "") };
        // Una lettura di prima del cambio in attesa descrive la schermata vecchia.
        let since = self.waiting_since();
        if r.name != rule.roi {
            return (None, "");
        }
        if r.frame != self.title_seq || since.is_some_and(|at| r.frame < at) {
            return (None, "scartata (vecchia)");
        }
        if let Some(screen) = rule.match_text(&r.lines, self.tracker.current()).map(str::to_string) {
            self.by_text = true;
            return (self.emit(screen, 1.0), "regola di testo");
        }
        self.by_text = false;
        if let Some(unknown) = self.pending_unknown.take().map(|u| u.0).or(self.held_unknown.take().filter(|_| self.tracker.current().is_none())) {
            self.emitted = None;
            return (Some(unknown), "unknown del dHash");
        }
        if !self.tracker.current().is_some_and(|s| rule.in_family(s)) {
            return (self.pending.take().and_then(|(s, c, _)| self.emit(s, c)), "fuori famiglia (dHash)");
        }
        match rule.match_lines(&r.lines).map(str::to_string) {
            Some(screen) => (self.emit(screen, 1.0), "titolo"),
            None => {
                // Su una pagina ferma nessun altro evento rilegge il titolo: senza questo il dHash resterebbe
                // la pagina (impostazioni_accessori al posto di impostazioni_rete, corsa dal vivo del 2026-11-01).
                let why = if self.title_retries < TITLE_RETRIES {
                    self.title_retries += 1;
                    self.title_wanted = true;
                    "nessun titolo noto, rilettura"
                } else {
                    "nessun titolo noto, riletture finite"
                };
                (self.pending.take().and_then(|(s, c, _)| self.emit(s, c)), why)
            }
        }
    }

    /// Un frame in grigio alla scala di lavoro ([`WORK_W`]×[`WORK_H`]; altre dimensioni si riducono).
    pub fn push(&mut self, frame: &GrayImage) -> Perception {
        let t0 = Instant::now();
        self.seq += 1;
        let work = to_work(frame);
        let small = imageops::resize(&work, DIFF_W, DIFF_H, imageops::FilterType::Nearest);
        let changed = self.prev.as_ref().is_none_or(|p| diff_fraction(p, &small) > DIFF_FRACTION);
        self.prev = Some(small);
        self.stable = if changed { 0 } else { self.stable + 1 };
        if changed {
            self.still_from = self.seq;
            self.title_retries = 0;
        }
        let mut p = Perception { seq: self.seq, screen_from: self.seq, changed, stable: self.stable, ..Default::default() };
        p.timings.diff_us = us(t0);

        if self.stable <= SETTLE_FRAMES {
            let t = Instant::now();
            p.screen = self.tracker.push(&work).and_then(|c| self.gate(c));
            p.timings.dhash_us = us(t);
        }
        if let Some((s, c, at)) = self.pending.clone() {
            if self.seq - at > TITLE_WAIT_FRAMES {
                p.screen = self.emit(s, c);
                p.screen_from = at;
            }
        }
        if self.pending_unknown.as_ref().is_some_and(|u| self.seq - u.1 > TITLE_WAIT_FRAMES) {
            self.by_text = false;
            self.emitted = None;
            if let Some((unknown, at)) = self.pending_unknown.take() {
                p.screen = Some(unknown);
                p.screen_from = at;
            }
        }
        // Template: sul primo frame fermo dopo un cambio, e di rado mentre lo schermo cambia ancora.
        if self.stable == 1 || (changed && self.seq.is_multiple_of(TEMPLATE_EVERY)) || self.seq == 1 {
            let t = Instant::now();
            self.hits = self
                .templates
                .iter()
                .filter_map(|tpl| {
                    let (score, x, y) = match_template(&work, &tpl.img, tpl.roi)?;
                    (score >= tpl.threshold).then(|| TemplateHit {
                        name: tpl.name.clone(),
                        score,
                        at: [x * 2, y * 2, tpl.img.width() * 2, tpl.img.height() * 2],
                    })
                })
                .collect();
            p.timings.template_us = us(t);
        }
        p.hits = self.hits.clone();

        if let Some(ocr) = &self.ocr {
            let mut cached = Vec::new();
            let settled = self.stable == OCR_AFTER;
            let title = self.titles.as_ref().map(|t| t.roi.clone());
            let refresh = self.stable < OCR_AFTER
                && !self.title_busy
                && self.seq - self.title_seq.max(self.title_done) >= TITLE_REFRESH_FRAMES
                && (self.pending.is_some() || self.title_strip_changed(frame, title.as_deref()));
            let wanted = self.title_wanted && !self.title_busy;
            if settled || ((refresh || wanted) && title.is_some()) {
                let screen = self.tracker.current().map(str::to_string);
                for r in self.ocr_rois.iter().filter(|r| {
                    (r.screen.is_none() || r.screen == screen) && (settled || Some(&r.name) == title.as_ref())
                }) {
                    let is_title = Some(&r.name) == title.as_ref();
                    if is_title && self.title_busy {
                        self.title_wanted |= settled;
                        continue;
                    }
                    let (x, y, w, h) = scale_roi(r.roi, frame.width(), frame.height());
                    let crop = imageops::crop_imm(frame, x, y, w, h).to_image();
                    let hash = ink_hash(&crop);
                    if is_title {
                        self.title_hash = Some(hash);
                        self.title_seq = self.seq;
                        self.title_wanted = false;
                    }
                    // Il titolo nella famiglia non passa dalla cache: la firma a inchiostro della striscia separa male
                    // le pagine (Accessibilità/Impostazioni 1 bit, Sistema/Accessori 2, Rete/Audio 3 sulle fixtures),
                    // e un ritaglio preso a metà transizione resta in cache con il titolo vecchio e la firma del
                    // nuovo: la pagina Rete restava `ps5.impostazioni` (corse dal vivo del 2026-11-01).
                    let in_family = self.titles.as_ref().is_some_and(|t| {
                        self.tracker.current().is_some_and(|c| t.in_family(c)) || self.pending.as_ref().is_some_and(|p| t.in_family(&p.0))
                    });
                    match self.read_cache.get(&r.name).filter(|_| !(is_title && in_family)) {
                        Some((h, lines)) if ink_distance(h, &hash) <= TITLE_SAME_BITS => {
                            cached.push(OcrResult { name: r.name.clone(), frame: self.seq, lines: lines.clone(), ms: 0.0 });
                        }
                        _ => {
                            ocr.submit(&r.name, self.seq, crop);
                            self.in_flight.insert(r.name.clone(), (self.seq, hash));
                            self.title_busy |= is_title;
                        }
                    }
                }
            }
            let fresh = ocr.poll();
            for r in &fresh {
                if let Some((at, hash)) = self.in_flight.get(&r.name).copied() {
                    if at == r.frame {
                        self.in_flight.remove(&r.name);
                        // Una lettura vuota non è un'informazione: RapidOCR dà `[]` anche su un titolo presente.
                        if r.lines.iter().any(|l| !l.trim().is_empty()) {
                            self.read_cache.insert(r.name.clone(), (hash, r.lines.clone()));
                        }
                    }
                }
            }
            let n_cached = cached.len();
            p.ocr = cached;
            p.ocr.extend(fresh);
            if p.ocr.iter().any(|r| Some(&r.name) == title.as_ref()) {
                self.title_busy = false;
                self.title_done = self.seq;
            }
            for (i, r) in p.ocr.clone().into_iter().enumerate() {
                let tracker = self.tracker.current().map(str::to_string);
                let since = self.waiting_since();
                let (change, why) = self.on_title(&r);
                if !why.is_empty() {
                    let sig = self.title_hash.map_or(0, |h| h.iter().fold(0, |a, w| a ^ w));
                    let out = match &change {
                        Some(ScreenChange::Changed { screen, .. }) => screen.clone(),
                        Some(ScreenChange::Unknown { .. }) => "unknown".into(),
                        None => format!("= {}", self.emitted.as_deref().unwrap_or("-")),
                    };
                    p.title_log.push(format!(
                        "titolo seq={} chiesto={} firma={sig:016x} da={} righe={:?} dhash={} → {out} ({why})",
                        self.seq,
                        r.frame,
                        if i < n_cached { "cache" } else { "ocr" },
                        r.lines,
                        tracker.as_deref().unwrap_or("-"),
                    ));
                }
                if let Some(change) = change {
                    p.screen = Some(change);
                    // Un titolo riletto a schermo fermo descrive la pagina da quando si è fermata: le ROI lette
                    // all'assestamento, prima di lui, sono della stessa pagina.
                    p.screen_from = since.unwrap_or(r.frame.min(self.still_from));
                }
            }
        }
        p.timings.total_us = us(t0);
        p
    }
}

/// Scadenza della prima lettura di un server appena avviato (`uv run` e caricamento del modello) *[stima]*.
const OCR_START_TIMEOUT: Duration = Duration::from_secs(120);
/// Scadenza delle letture seguenti: a stream acceso e macchina carica se ne sono misurate da 5 s, una da 11,9 s
/// (MISURE §F2.13). Sotto quei tempi si ucciderebbe un server sano, e ricaricare il modello costa di più.
const OCR_READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Byte di una risposta del server OCR: senza tetto un server guasto che non va mai a capo riempie la memoria.
const MAX_OCR_LINE: u64 = 1 << 20;

/// Il server avviato: un thread proprio scrive la richiesta e legge la risposta, così chi aspetta ha una scadenza
/// anche se il server non legge lo stdin o non risponde.
struct OcrServer {
    child: std::process::Child,
    requests: Sender<String>,
    replies: Receiver<std::io::Result<String>>,
    io: JoinHandle<()>,
    answered: bool,
}

impl OcrServer {
    fn spawn(cmd: &[String]) -> std::io::Result<Self> {
        use std::io::{BufRead, Read, Write};
        let mut command = std::process::Command::new(&cmd[0]);
        command.args(&cmd[1..]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped());
        // Gruppo proprio: `uv run` ha come figlio il server vero, che va ucciso con lui.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command.spawn()?;
        let mut stdin = child.stdin.take().expect("stdin in pipe");
        let mut out = std::io::BufReader::new(child.stdout.take().expect("stdout in pipe"));
        let (requests, jobs) = mpsc::channel::<String>();
        let (tx, replies) = mpsc::channel();
        let io = std::thread::Builder::new().name("ludus-ocr-io".into()).spawn(move || {
            for req in jobs {
                let mut line = String::new();
                let reply = writeln!(stdin, "{req}").and_then(|()| match Read::take(&mut out, MAX_OCR_LINE).read_line(&mut line)? {
                    0 => Err(std::io::Error::other("server OCR chiuso")),
                    n if n as u64 == MAX_OCR_LINE && !line.ends_with('\n') => Err(std::io::Error::other("risposta OCR troppo lunga")),
                    _ => Ok(line),
                });
                if tx.send(reply).is_err() {
                    break;
                }
            }
        });
        match io {
            Ok(io) => Ok(Self { child, requests, replies, io, answered: false }),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(e)
            }
        }
    }

    /// Uccide il server (su unix tutto il suo gruppo) e restituisce il thread di I/O, che con le pipe chiuse esce.
    fn kill(mut self) -> JoinHandle<()> {
        // Prima di `wait`: finché il figlio non è raccolto il suo pid, e quindi il gruppo, non si riusa.
        #[cfg(unix)]
        // SAFETY: `kill` non tocca memoria; il gruppo è quello creato da `spawn` per questo figlio.
        unsafe {
            libc::kill(-(self.child.id() as libc::pid_t), libc::SIGKILL);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.io
    }
}

/// OCR vero: `python -m ludus.ocr_server` (harness, gruppo `ocr`) come processo figlio persistente.
/// Se il processo muore o non risponde entro la scadenza la ROI risulta vuota, il server viene ucciso e rilanciato
/// alla richiesta seguente.
pub struct ProcessOcr {
    cmd: Vec<String>,
    child: Option<OcrServer>,
    start_timeout: Duration,
    read_timeout: Duration,
}

impl ProcessOcr {
    pub fn new(cmd: Vec<String>) -> Self {
        Self { cmd, child: None, start_timeout: OCR_START_TIMEOUT, read_timeout: OCR_READ_TIMEOUT }
    }

    /// Comando predefinito: l'harness con uv, dalla cartella `harness` data. `LUDUS_UV` dà il percorso di
    /// uv dove il PATH del servizio non lo contiene (ludusd come servizio utente su NixOS).
    pub fn harness(dir: &std::path::Path) -> Self {
        let d = dir.display().to_string();
        let uv = std::env::var("LUDUS_UV").unwrap_or_else(|_| "uv".into());
        Self::new(
            [uv.as_str(), "run", "-q", "--group", "ocr", "--directory", &d, "python", "-m", "ludus.ocr_server"]
                .map(String::from)
                .to_vec(),
        )
    }

    fn ask(&mut self, png: &[u8]) -> std::io::Result<Vec<(String, [f64; 4])>> {
        if self.child.is_none() {
            self.child = Some(OcrServer::spawn(&self.cmd)?);
        }
        let server = self.child.as_mut().expect("appena avviato");
        use base64::Engine as _;
        let req = serde_json::json!({ "png": base64::engine::general_purpose::STANDARD.encode(png) });
        let within = if server.answered { self.read_timeout } else { self.start_timeout };
        let closed = || std::io::Error::other("server OCR chiuso");
        server.requests.send(req.to_string()).map_err(|_| closed())?;
        let line = match server.replies.recv_timeout(within) {
            Ok(reply) => reply?,
            Err(RecvTimeoutError::Disconnected) => return Err(closed()),
            Err(RecvTimeoutError::Timeout) => {
                return Err(std::io::Error::other(format!("server OCR senza risposta entro {within:?}")));
            }
        };
        server.answered = true;
        let v: serde_json::Value = serde_json::from_str(&line).map_err(std::io::Error::other)?;
        if let Some(error) = v["error"].as_str() {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, error.to_owned()));
        }
        let texts = v["lines"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(String::from));
        let boxes = v["boxes"].as_array().into_iter().flatten();
        Ok(texts.zip(boxes.map(|b| std::array::from_fn(|i| b[i].as_f64().unwrap_or(0.0)))).collect())
    }

    /// Righe con il loro riquadro `[x, y, w, h]`. A differenza di [`OcrEngine::read`] un server caduto è un errore,
    /// non «nessun testo».
    pub fn boxes(&mut self, roi: &GrayImage) -> std::io::Result<Vec<(String, [f64; 4])>> {
        let mut png = std::io::Cursor::new(Vec::new());
        roi.write_to(&mut png, image::ImageFormat::Png).map_err(std::io::Error::other)?;
        let read = self.ask(png.get_ref());
        // Una ROI che il server rifiuta non è un server caduto.
        if read.as_ref().is_err_and(|e| e.kind() != std::io::ErrorKind::InvalidInput) {
            if let Some(server) = self.child.take() {
                server.kill();
            }
        }
        read
    }
}

impl OcrEngine for ProcessOcr {
    fn read(&mut self, roi: &GrayImage) -> Vec<String> {
        match self.boxes(roi) {
            Ok(lines) => lines.into_iter().map(|l| l.0).collect(),
            Err(e) => {
                eprintln!("ludus-sense: OCR non disponibile ({e}), rilancio alla prossima ROI");
                Vec::new()
            }
        }
    }
}

impl Drop for ProcessOcr {
    fn drop(&mut self) {
        if let Some(server) = self.child.take() {
            server.kill();
        }
    }
}

#[cfg(all(test, unix))]
mod ocr_deadline_tests {
    use super::*;

    /// Solo per non far appendere la suite se la scadenza provata manca.
    const STUCK: Duration = Duration::from_secs(30);

    fn script(sh: &str) -> ProcessOcr {
        let mut ocr = ProcessOcr::new(["sh", "-c", sh].map(String::from).to_vec());
        ocr.start_timeout = Duration::from_millis(200);
        ocr.read_timeout = Duration::from_millis(200);
        ocr
    }

    fn within_stuck<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(f()));
        rx.recv_timeout(STUCK).expect("appeso oltre la scadenza")
    }

    #[test]
    fn una_risposta_senza_fine_e_un_errore() {
        within_stuck(|| {
            let mut ocr = script("exec cat /dev/zero");
            ocr.start_timeout = STUCK;
            let e = ocr.ask(b"png").unwrap_err();
            assert!(e.to_string().contains("troppo lunga"), "{e}");
        });
    }

    #[test]
    fn a_silent_server_times_out_and_is_replaced() {
        within_stuck(|| {
            let mut ocr = script("exec sleep 1000");
            for _ in 0..2 {
                let e = ocr.ask(b"png").unwrap_err();
                assert!(e.to_string().contains("senza risposta"), "{e}");
                ocr.child.take().expect("server ancora da uccidere").kill().join().unwrap();
            }
            assert!(ocr.read(&GrayImage::new(4, 4)).is_empty());
            assert!(ocr.child.is_none(), "dopo la scadenza il server si butta");
        });
    }

    #[test]
    fn a_server_that_does_not_read_stdin_times_out_too() {
        within_stuck(|| {
            // Richiesta più grande del buffer della pipe: si blocca la scrittura.
            let e = script("exec sleep 1000").ask(&vec![0; 1 << 20]).unwrap_err();
            assert!(e.to_string().contains("senza risposta"), "{e}");
        });
    }

    #[test]
    fn killing_the_server_reaches_its_children() {
        within_stuck(|| {
            // Come `uv run`: il server vero è un nipote che tiene aperto lo stdout.
            let mut ocr = script("sleep 1000 & wait");
            ocr.ask(b"png").unwrap_err();
            // Il thread di I/O vede la fine del flusso solo se anche il nipote è morto.
            ocr.child.take().unwrap().kill().join().unwrap();
        });
    }

    #[test]
    fn an_answering_server_is_kept() {
        within_stuck(|| {
            let mut ocr = script(r#"while read -r _; do echo '{"lines":["ok"],"boxes":[[1,2,3,4]]}'; done"#);
            ocr.start_timeout = STUCK;
            ocr.read_timeout = STUCK;
            for _ in 0..2 {
                assert_eq!(ocr.ask(b"png").unwrap(), [("ok".to_owned(), [1.0, 2.0, 3.0, 4.0])]);
            }
        });
    }

    /// Motore che segnala l'ingresso in lettura e risponde solo quando il test lo dice.
    struct Held {
        entered: Sender<()>,
        release: Receiver<()>,
    }

    impl OcrEngine for Held {
        fn read(&mut self, _roi: &GrayImage) -> Vec<String> {
            let _ = self.entered.send(());
            let _ = self.release.recv();
            Vec::new()
        }
    }

    fn held_worker() -> (OcrWorker, Receiver<()>, Sender<()>) {
        let (entered, entries) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let mut worker = OcrWorker::start(Held { entered, release: gate });
        worker.drop_wait = Duration::from_millis(200);
        worker.submit("a", 1, GrayImage::new(4, 4));
        worker.submit("b", 2, GrayImage::new(4, 4));
        (worker, entries, release)
    }

    #[test]
    fn drop_gives_up_on_a_read_that_never_returns_and_skips_the_queue() {
        let (worker, entries, release) = held_worker();
        entries.recv_timeout(STUCK).unwrap();
        within_stuck(move || drop(worker));
        release.send(()).unwrap();
        // La coda si salta: il motore esce di scena senza una seconda lettura.
        assert_eq!(entries.recv_timeout(STUCK), Err(RecvTimeoutError::Disconnected));
    }
}
