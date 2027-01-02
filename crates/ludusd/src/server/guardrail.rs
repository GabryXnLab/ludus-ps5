//! Guardrail d'acquisto: schermata attuale, snap e letture OCR che lo alimentano.

use std::collections::BTreeMap;

use ludus_sense::cascade::OcrResult;

use crate::guard::PurchaseGuard;
use super::Daemon;

/// Guardrail più il contesto per attribuire i risultati OCR alla schermata attuale.
#[derive(Default)]
pub(super) struct Guarded {
    pub(super) guard: PurchaseGuard,
    /// Primo frame della cascata sulla schermata attuale: un OCR di un frame precedente è della vecchia.
    screen_seq: u64,
    /// Ultima lettura di ogni ROI sulla schermata attuale: (frame, righe). Il titolo si rilegge da solo, quindi una
    /// ROI non dice niente su ciò che si legge nelle altre.
    pub(super) ocr: BTreeMap<String, (u64, Vec<String>)>,
    /// Le ROI che la cascata legge; vuoto = OCR spento.
    pub(super) rois: Vec<String>,
    /// Ultimo frame della cascata in cui l'immagine è cambiata: una lettura più vecchia non descrive ciò che si vede.
    changed_seq: u64,
    /// Arrivo dell'ultimo frame di cui la cascata ha dato tutti gli esiti.
    pub(super) looked_ms: Option<u64>,
    /// Quanti cambi di schermata finora.
    pub(super) screens: u64,
}

impl Guarded {
    fn apply_ocr(&mut self) {
        let lines: Vec<String> = self.ocr.values().flat_map(|(_, l)| l).cloned().collect();
        self.guard.on_ocr(&lines);
    }

    /// `from`: primo frame della cascata già sulla schermata nuova; le letture da lì in poi restano valide.
    fn change_screen(&mut self, frame: u64, from: u64) {
        self.screens += 1;
        self.screen_seq = from;
        self.guard.on_screen(frame);
        self.ocr.retain(|_, (f, _)| *f >= from);
        self.apply_ocr();
    }

    /// Cosa manca perché la schermata sia letta. `None` = letta: ogni ROI ha dato del testo da quando l'immagine è ferma.
    /// Il testo di pagamento può stare in una ROI sola, e una ROI muta non dice se è vuota o se l'OCR non risponde.
    pub(super) fn unread(&self) -> Option<String> {
        if self.rois.is_empty() {
            return Some("OCR spento".into());
        }
        let read = |r: &String| self.ocr.get(r).is_some_and(|(f, _)| *f >= self.changed_seq);
        let missing: Vec<_> = self.rois.iter().filter(|r| !read(r)).map(String::as_str).collect();
        (!missing.is_empty()).then(|| format!("niente testo in: {}", missing.join(", ")))
    }
}

impl Daemon {
    /// L'immagine è cambiata al frame `seq` della cascata.
    pub(super) fn picture_changed(&self, seq: u64) {
        self.guard.lock().unwrap().changed_seq = seq;
    }

    /// La cascata ha finito col frame arrivato a `t_ms`: cambi e letture sono già nel guardrail.
    pub(super) fn picture_looked(&self, t_ms: u64) {
        self.guard.lock().unwrap().looked_ms = Some(t_ms);
    }

    /// Schermata attuale per `status` e per il guardrail.
    #[doc(hidden)]
    pub fn observe_screen(&self, screen: Option<&str>) {
        self.observe_screen_at(screen, 0);
    }

    /// Come `observe_screen`, col `Frame.seq` in cui il cambio è stato visto (serve a invalidare gli snap precedenti).
    #[doc(hidden)]
    pub fn observe_screen_at(&self, screen: Option<&str>, frame: u64) {
        let mut state = self.state.lock().unwrap();
        state.screen = screen.map(str::to_string);
        // Un lock solo: con letture e scrittura separate, un OCR nel mezzo ricalcolava il guardrail senza le
        // letture già scartate, sbloccando ✕ prima del cambio di schermata.
        let mut g = self.guard.lock().unwrap();
        g.ocr.clear();
        let from = g.screen_seq;
        g.change_screen(frame, from);
    }

    /// Cambio visto dalla cascata; per `from` vedi `Guarded::change_screen`.
    pub(super) fn screen_changed(&self, screen: Option<&str>, frame: u64, from: u64) {
        // `state` resta preso: chi legge la schermata e il numero del cambio li vede concordi.
        let mut state = self.state.lock().unwrap();
        state.screen = screen.map(str::to_string);
        self.guard.lock().unwrap().change_screen(frame, from);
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use ludus_proto::lan;

    use super::super::test_support::{press_x, ocr};

    #[test]
    fn a_screen_change_still_waiting_has_not_dropped_any_reading() {
        let d = Daemon::new();
        d.observe_ocr(&ocr("dialogo", 10, &["Conferma acquisto"]));
        // Il cambio di schermata resta fermo sullo stato: finché non avviene, il guardrail non deve cambiare.
        let state = d.state.lock().unwrap();
        let t = thread::spawn({
            let d = Arc::clone(&d);
            move || d.observe_screen_at(Some("ps5.home"), 20)
        });
        thread::sleep(Duration::from_millis(100));
        // Un'altra ROI letta nel mezzo ricalcola il guardrail da tutte le letture rimaste.
        d.observe_ocr(&ocr("titolo", 15, &["PlayStation Store"]));
        let x = lan::parse("X").unwrap();
        let during = d.guard.lock().unwrap().guard.check_reflex(&x);
        drop(state);
        t.join().unwrap();
        assert!(during.is_err(), "pagamento sbloccato prima che la schermata cambiasse");
        assert_eq!(d.guard.lock().unwrap().guard.check_reflex(&x), Ok(()));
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
}
