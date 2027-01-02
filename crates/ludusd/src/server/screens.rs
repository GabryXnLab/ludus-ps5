//! Cascata delle schermate sui frame: cambi di schermata, effetto delle azioni, OCR.

use std::sync::atomic::Ordering;

use ludus_proto::EventKind;
use ludus_sense::cascade::{Cascade, OcrEngine, OcrRoi, TitleRule};
use ludus_sense::screens::{Library, ScreenChange};
use ludus_sense::source::Frame;

use crate::demo;
use super::Daemon;

const SCREEN_W: u32 = 640;
const SCREEN_H: u32 = 360;
const OCR_W: u32 = 1280;
const OCR_H: u32 = 720;
impl Daemon {
    /// Libreria delle schermate: da qui ogni frame della sorgente può dare `screen.changed`/`unknown_screen`.
    pub fn attach_screens(&self, lib: Library) {
        *self.screens.lock().unwrap() = Some(Cascade::new(lib, Vec::new()));
        self.guard.lock().unwrap().rois.clear();
        self.ocr_on.store(false, Ordering::Relaxed);
    }

    /// Come `attach_screens`, con l'OCR delle `rois` sulla schermata stabile.
    pub fn attach_screens_ocr(&self, lib: Library, engine: impl OcrEngine, rois: Vec<OcrRoi>, titles: Option<TitleRule>) {
        // Tutte, anche quelle limitate a una schermata (oggi nessuna): altrove mancano, e un ✕ che le aspetta scade.
        self.guard.lock().unwrap().rois = rois.iter().map(|r| r.name.clone()).collect();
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
    pub(super) fn on_screen_frame(&self, f: &Frame) {
        let (w, h) = if self.ocr_on.load(Ordering::Relaxed) { (OCR_W, OCR_H) } else { (SCREEN_W, SCREEN_H) };
        let gray = f.to_gray_scaled(w, h);
        let mut screens = self.screens.lock().unwrap();
        let Some(cascade) = screens.as_mut() else { return };
        let p = cascade.push(&gray);
        drop(screens);
        if p.changed {
            self.picture_changed(p.seq);
        }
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
        self.picture_looked(f.at.saturating_duration_since(self.started).as_millis() as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Instant;
    use image::GrayImage;
    use ludus_sense::cascade::{ps5_settings_titles, OCR_AFTER};
    use super::super::test_support::{press_x, wait_until};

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
}
