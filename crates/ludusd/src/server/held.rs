//! ✕ dei riflessi che guardano lo schermo: aspettano che l'OCR abbia letto ciò che si vede adesso (decisione del
//! proprietario, 1/1/2027). Una regola `screen` scatta al cambio, sempre prima dell'OCR: rifiutare e basta vorrebbe
//! dire non premere mai. Gli scatti in attesa si riguardano a ogni giro del mixer e a ogni frame, senza bloccare nessuno.

use ludus_proto::EventKind;
use ludus_proto::event::SafetyReason;
use ludus_reflex::Outcome;

use crate::held::Held;
use crate::reflex;
use super::Daemon;
use super::guardrail::Guarded;

/// Quanto uno scatto aspetta la lettura. Le ROI sono due e si leggono in fila: dal vivo, a macchina carica, 4,8-5,9 s
/// l'una, la più lenta 11,9 s (MISURE §F2.13).
const HOLD_MS: u64 = 12_000;

enum Fate {
    Wait,
    Press,
    Drop(String),
}

fn fate(h: &Held, g: &Guarded, now_ms: u64) -> Fate {
    if h.screen != Some(g.screens) {
        return Fate::Drop("✕ in attesa dell'OCR: la schermata è cambiata ancora".into());
    }
    if let Some(Err(detail)) = h.fire.lan.as_ref().map(|a| g.guard.check_reflex(a)) {
        return Fate::Drop(detail);
    }
    // I colori si guardano a ogni frame, la cascata ne vede uno ogni tanto: finché non arriva a quello dello scatto
    // non sa se l'immagine è cambiata, e la lettura che ha può essere di prima.
    let unread = g.unread().or_else(|| g.looked_ms.is_none_or(|t| t < h.at_ms).then(|| "nessun frame nuovo".into()));
    match unread {
        Some(why) if now_ms.saturating_sub(h.at_ms) >= HOLD_MS => {
            Fate::Drop(format!("✕ in attesa dell'OCR: schermata non letta in {} s ({why})", HOLD_MS / 1000))
        }
        Some(_) => Fate::Wait,
        None => Fate::Press,
    }
}

impl Daemon {
    /// Preme gli scatti la cui schermata è stata letta e lascia cadere quelli che non possono più partire. Va chiamata
    /// senza lock in mano.
    pub(super) fn reflex_release(&self, now_ms: u64) {
        if self.reflex.lock().unwrap().as_ref().is_none_or(|a| a.held.is_empty()) {
            return;
        }
        // `reflex` resta preso fino al submit: chi spegne l'assistenza risponde o prima, e qui lo scatto non c'è più, o
        // dopo, quando la pressione è già al mixer. Nessuno prende il mixer con `reflex` in mano.
        let mut mixer = self.mixer.lock().unwrap();
        let (mut ready, mut dropped) = (Vec::new(), Vec::new());
        let mut slot = self.reflex.lock().unwrap();
        let Some(armed) = slot.as_mut() else { return };
        let guard = self.guard.lock().unwrap();
        for h in std::mem::take(&mut armed.held) {
            if armed.engine.enabled(&h.fire.rule) == Some(false) {
                dropped.push((h, "✕ in attesa dell'OCR: regola disabilitata".to_string()));
                continue;
            }
            match fate(&h, &guard, now_ms) {
                Fate::Wait => armed.held.push(h),
                Fate::Press => ready.push(h),
                Fate::Drop(why) => dropped.push((h, why)),
            }
        }
        drop(guard);
        for h in ready {
            if let reflex::Step::Press { rule, count, action, lan, signal_ms, group } = reflex::step(Outcome::Fired(h.fire), false, 0.0) {
                self.reflex_submit(&mut mixer, rule, count, &action, &lan, signal_ms, h.arrived, group);
            }
        }
        drop(slot);
        drop(mixer);
        for (h, why) in dropped {
            self.held_dropped(vec![h], &why);
        }
    }

    /// Spegne i riflessi, compresi gli scatti in attesa. Chi vuole fermare anche ciò che è già al mixer lo svuota dopo.
    pub(super) fn reflex_disarm(&self) {
        let armed = self.reflex.lock().unwrap().take();
        self.held_dropped(armed.map(|a| a.held).unwrap_or_default(), "assistenza spenta");
    }

    pub(super) fn held_dropped(&self, held: Vec<Held>, why: &str) {
        for h in held {
            self.emit(EventKind::Safety { reason: SafetyReason::ForbiddenInput, detail: Some(format!("{}: {why}", h.fire.rule)) }, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::mpsc::Receiver;
    use std::time::Duration;

    use image::GrayImage;
    use ludus_proto::Command;
    use ludus_reflex::{Engine, Rule};
    use ludus_sense::cascade::{OcrEngine, OcrRoi, OCR_AFTER};
    use ludus_sense::screens::Library;
    use ludus_sense::sound::SoundParams;
    use ludus_sense::source::Frame;

    use super::super::reflex_feed::Feed;
    use super::super::test_support::{call, listen, ocr, wait_until};

    const SCREEN: &str = r#"{"screen":"game.a.*"}"#;
    const RED: &str = r#"{"color":[200,30,30],"roi":[0,0,1280,720]}"#;

    /// Demone fermo (i giri e l'ora li dà la prova) con una regola armata e le due ROI di produzione.
    struct Bench {
        d: Arc<Daemon>,
        rx: Receiver<String>,
    }

    impl Bench {
        fn new(when: &str, act: &str) -> Bench {
            let d = Daemon::still(None);
            let rule = format!(r#"{{"id":"r","owner":"system","scope":"ps5","when":{when},"do":"{act}"}}"#);
            let mut engine = Engine::new();
            engine.add(Rule::parse(&rule).unwrap(), 0, &mut |_| Err("nessun campione".into())).unwrap();
            *d.reflex.lock().unwrap() = Some(reflex::Armed::new(engine, false));
            *d.reflex_feed.lock().unwrap() = Some(Feed::new(&d));
            d.guard.lock().unwrap().rois = vec!["dialogo".into(), "titolo".into()];
            let rx = listen(&d);
            Bench { d, rx }
        }

        /// Un frame passato dalla cascata: il numero fa anche da ora.
        fn look(&self, t: u64, changed: bool) {
            if changed {
                self.d.picture_changed(t);
            }
            self.d.picture_looked(t);
        }

        fn read(&self, frame: u64, dialog: &str, title: &str) {
            self.d.observe_ocr(&ocr("dialogo", frame, &[dialog]));
            self.d.observe_ocr(&ocr("titolo", frame, &[title]));
        }

        /// La schermata `name` arriva al frame `t` e la regola `screen` scatta: nessuna pressione ancora.
        fn enter(&self, name: &str, t: u64) {
            self.d.picture_changed(t);
            self.d.screen_changed(Some(name), t, t);
            self.d.picture_looked(t);
            self.d.reflex_poll(t);
            assert!(!self.pressed(), "premuto prima della lettura");
        }

        fn pressed(&self) -> bool {
            !self.d.mixer.lock().unwrap().is_idle()
        }

        fn held(&self) -> usize {
            self.d.reflex.lock().unwrap().as_ref().map_or(0, |a| a.held.len())
        }

        /// Lo scatto è caduto senza premere, e un solo evento `safety` dice perché.
        fn dropped(&self, why: &str) {
            let safety: Vec<String> = self.rx.try_iter().filter(|l| l.contains("forbidden_input")).collect();
            assert!(safety.len() == 1 && safety[0].contains(why), "atteso «{why}»: {safety:?}");
            assert!(!self.pressed() && self.held() == 0);
        }
    }

    #[test]
    fn the_press_waits_for_the_reading_of_every_roi() {
        let b = Bench::new(SCREEN, "X");
        b.enter("game.a.play", 100);
        b.look(700, false);
        b.d.observe_ocr(&ocr("titolo", 700, &["Gioca"]));
        b.d.reflex_poll(710);
        assert!(!b.pressed(), "il dialogo non è ancora letto");
        b.d.observe_ocr(&ocr("dialogo", 700, &["Continua"]));
        b.d.reflex_poll(720);
        assert!(b.pressed());
        assert!(b.rx.try_iter().any(|l| l.contains("reflex.fired")));
    }

    #[test]
    fn payment_or_destructive_text_drops_the_press() {
        for (text, why) in [("Conferma l'acquisto", "pagamento"), ("Salvage", "distruttiva")] {
            let b = Bench::new(SCREEN, "X");
            b.enter("game.a.shop", 100);
            b.look(700, false);
            b.read(700, text, "Negozio");
            b.d.reflex_poll(710);
            b.dropped(why);
            b.read(800, "Continua", "Negozio");
            b.look(800, false);
            b.d.reflex_poll(810);
            assert!(!b.pressed(), "{why}: caduto vuol dire caduto");
        }
    }

    #[test]
    fn empty_or_missing_readings_expire() {
        for empty in [true, false] {
            let b = Bench::new(SCREEN, "X");
            b.enter("game.a.play", 100);
            b.look(700, false);
            b.d.observe_ocr(&ocr("titolo", 700, &["Gioca"]));
            if empty {
                b.d.observe_ocr(&ocr("dialogo", 700, &["", " "]));
            }
            b.d.reflex_poll(100 + HOLD_MS - 1);
            assert_eq!((b.pressed(), b.held()), (false, 1), "aspetta fino alla scadenza");
            b.d.reflex_poll(100 + HOLD_MS);
            b.dropped("niente testo in: dialogo");
        }
    }

    #[test]
    fn without_ocr_the_press_expires() {
        let b = Bench::new(SCREEN, "X");
        b.d.attach_screens(Library::new(vec![], 0.2));
        b.enter("game.a.play", 100);
        b.d.reflex_poll(100 + HOLD_MS);
        b.dropped("OCR spento");
    }

    #[test]
    fn another_screen_change_drops_the_press() {
        let b = Bench::new(SCREEN, "X");
        b.enter("game.a.play", 100);
        b.d.screen_changed(Some("ps5.home"), 300, 300);
        b.read(700, "Continua", "Home");
        b.look(700, false);
        b.d.reflex_poll(710);
        b.dropped("cambiata ancora");
    }

    #[test]
    fn a_picture_that_moves_after_the_reading_must_be_read_again() {
        let b = Bench::new(SCREEN, "X");
        b.enter("game.a.play", 100);
        // Lettura chiesta al frame 200 e arrivata quando l'immagine è già un'altra.
        b.look(300, true);
        b.read(200, "Continua", "Gioca");
        b.d.reflex_poll(310);
        assert!(!b.pressed(), "la lettura è di prima");
        b.look(900, false);
        b.read(900, "Continua", "Gioca");
        b.d.reflex_poll(910);
        assert!(b.pressed());
    }

    #[test]
    fn a_still_screen_already_read_is_pressed_at_once() {
        let b = Bench::new(SCREEN, "X");
        b.look(100, true);
        b.d.screen_changed(Some("game.a.play"), 100, 100);
        b.read(600, "Continua", "Gioca");
        b.look(700, false);
        b.d.reflex_poll(700);
        assert!(b.pressed());
    }

    #[test]
    fn a_colour_newer_than_the_last_look_waits_for_the_cascade() {
        let red = [30, 30, 200, 255].repeat(16 * 9);
        for payment in [false, true] {
            let b = Bench::new(RED, "X");
            b.look(100, true);
            b.read(600, "Continua", "Gioca");
            b.look(600, false);
            // Il colore compare fra due frame della cascata: la lettura del 600 è di prima.
            b.d.reflex_frame(630, 16, 9, &red);
            assert_eq!((b.pressed(), b.held()), (false, 1));
            if payment {
                b.look(690, true);
                b.d.reflex_poll(700);
                assert!(!b.pressed(), "immagine nuova, non ancora letta");
                b.read(1200, "Conferma l'acquisto", "Gioca");
                b.d.reflex_poll(1210);
                b.dropped("pagamento");
            } else {
                b.look(690, false);
                b.d.reflex_frame(690, 16, 9, &red);
                assert!(b.pressed(), "niente è cambiato: la lettura vale ancora");
            }
        }
    }

    #[test]
    fn a_rule_on_the_screen_event_waits_too() {
        let changed = |to: &str| EventKind::ScreenChanged { screen: to.into(), conf: 1.0, prev: None };
        let b = Bench::new(r#"{"event":"screen.changed"}"#, "X");
        b.d.screen_changed(Some("game.a.play"), 100, 100);
        b.d.emit(changed("game.a.play"), false);
        wait_until("evento mai arrivato", || {
            b.d.reflex_poll(100);
            b.held() == 1
        });
        b.read(700, "Continua", "Gioca");
        b.look(700, false);
        b.d.reflex_poll(710);
        assert!(b.pressed());

        // L'evento arriva quando la schermata è già un'altra, pulita e letta: il ✕ non era per lei.
        let b = Bench::new(r#"{"event":"screen.changed"}"#, "X");
        b.d.emit(changed("game.a.play"), false);
        b.d.screen_changed(Some("ps5.home"), 200, 200);
        b.read(700, "Continua", "Home");
        b.look(700, false);
        let mut seen = Vec::new();
        wait_until("lo scatto non cade", || {
            b.d.reflex_poll(700);
            seen.extend(b.rx.try_iter());
            seen.iter().any(|l| l.contains("cambiata ancora"))
        });
        assert!(!b.pressed());
    }

    #[test]
    fn stop_off_and_a_new_assist_on_drop_the_press() {
        let assist = |on| Command::Assist { on, rules: None, shadow: None, ttl_s: None };
        for (cmd, why) in [(Command::Stop, "spenta"), (assist(false), "spenta"), (assist(true), "riaccesa")] {
            let b = Bench::new(SCREEN, "X");
            b.enter("game.a.play", 100);
            assert_eq!(b.held(), 1);
            assert!(call(&b.d, cmd).ok);
            b.dropped(why);
            b.read(700, "Continua", "Gioca");
            b.look(700, false);
            b.d.reflex_release(710);
            assert!(!b.pressed(), "{why}: preme dopo la risposta");
        }
    }

    #[test]
    fn stop_while_the_press_is_leaving_wins() {
        let b = Bench::new(SCREEN, "X");
        b.enter("game.a.play", 100);
        b.read(700, "Continua", "Gioca");
        b.look(700, false);
        let mixer = b.d.mixer.lock().unwrap();
        let spawn = |f: fn(&Arc<Daemon>)| {
            let d = Arc::clone(&b.d);
            std::thread::spawn(move || f(&d))
        };
        // Uno dei due ottiene il mixer per primo: in entrambi gli ordini dopo la risposta non resta una pressione.
        let release = spawn(|d| d.reflex_release(710));
        let stop = spawn(|d| assert!(call(d, Command::Stop).ok));
        wait_until("stop non disarma", || b.d.reflex.lock().unwrap().is_none());
        drop(mixer);
        stop.join().unwrap();
        release.join().unwrap();
        assert!(!b.pressed());
    }

    #[test]
    fn a_disabled_rule_drops_its_press() {
        let b = Bench::new(SCREEN, "X");
        b.enter("game.a.play", 100);
        assert!(call(&b.d, Command::ReflexDisable { rule: "r".into() }).ok);
        b.read(700, "Continua", "Gioca");
        b.look(700, false);
        b.d.reflex_poll(710);
        b.dropped("disabilitata");
    }

    #[test]
    fn an_action_without_cross_does_not_wait() {
        let b = Bench::new(SCREEN, "O");
        b.d.screen_changed(Some("game.a.play"), 100, 100);
        b.d.reflex_poll(100);
        assert!(b.pressed());
    }

    /// La schivata non può aspettare l'OCR: con l'OCR acceso e mai letto R1 parte subito, da colore come da suono.
    #[test]
    fn r1_does_not_wait_for_a_reading_that_never_came() {
        let b = Bench::new(RED, "R1");
        b.d.reflex_frame(100, 16, 9, &[30, 30, 200, 255].repeat(16 * 9));
        assert!(b.pressed(), "R1 da colore trattenuto");
        assert_eq!(b.held(), 0);

        // 300 ms di chirp dopo 1 s di fruscio, stereo, a blocchi di 10 ms.
        let cue: Vec<i16> = (0..14_400)
            .map(|i| {
                let t = f64::from(i) / 48_000.0;
                let env = (t / 0.005).min(1.0) * ((0.3 - t) / 0.03).min(1.0);
                (9000.0 * env * (std::f64::consts::TAU * (600.0 * t + 4000.0 * t * t)).sin()) as i16
            })
            .collect();
        let b = Bench::new(SCREEN, "R1");
        let mut engine = Engine::new();
        let rule = r#"{"id":"r","owner":"system","scope":"ps5","when":{"audio":"cue","threshold":0.6},"do":"R1"}"#;
        engine
            .add(Rule::parse(rule).unwrap(), 0, &mut |_| Ok((cue.clone(), SoundParams { prefix_ms: 100, threshold: 0.6, bands: [200.0, 8000.0], method: ludus_sense::sound::Method::Mel })))
            .unwrap();
        *b.d.reflex.lock().unwrap() = Some(reflex::Armed::new(engine, false));
        let mut seed = 7u32;
        let mut mono: Vec<i16> = (0..96_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 24) as i16 - 128
            })
            .collect();
        mono[48_000..62_400].iter_mut().zip(&cue).for_each(|(a, b)| *a += b);
        let fires: usize = mono
            .chunks(480)
            .enumerate()
            .map(|(n, c)| b.d.on_audio((n as u64 + 1) * 10, &c.iter().flat_map(|&x| [x, x]).collect::<Vec<_>>()))
            .sum();
        assert_eq!(fires, 1);
        assert!(b.pressed(), "R1 da suono trattenuto");
        assert_eq!(b.held(), 0);
    }

    /// Frame veri nella cascata: ROI, cambi e letture arrivano al guardrail da lì.
    #[test]
    fn the_cascade_feeds_the_wait() {
        /// Ogni lettura aspetta il permesso della prova: altrimenti la risposta può arrivare nello stesso frame.
        struct Fake(&'static str, Receiver<()>);
        impl OcrEngine for Fake {
            fn read(&mut self, roi: &GrayImage) -> Vec<String> {
                let _ = self.1.recv();
                vec![if roi.height() == 480 { self.0 } else { "Gioca" }.to_string()]
            }
        }
        let px: Vec<u8> = (0..1280 * 720).flat_map(|i| [(i % 1280 / 6) as u8; 4]).collect();
        let px = Arc::new(px);
        for (text, ok) in [("Continua", true), ("Conferma acquisto", false)] {
            let b = Bench::new(SCREEN, "X");
            let frame = |n: u64| Frame { seq: n, at: b.d.started + Duration::from_millis(n * 100), width: 1280, height: 720, bgrx: Arc::clone(&px) };
            let mut lib = Library::new(vec![], 0.2);
            lib.add("game.a.play", &frame(0).to_gray_scaled(320, 180));
            let roi = |name: &str, roi| OcrRoi { name: name.into(), roi, screen: None };
            let (permit, permits) = std::sync::mpsc::channel();
            b.d.attach_screens_ocr(lib, Fake(text, permits), vec![roi("dialogo", [240, 120, 800, 480]), roi("titolo", [0, 0, 1280, 120])], None);
            // Il primo frame conta come cambio, poi l'immagine è ferma.
            let settled = u64::from(OCR_AFTER) + 1;
            for n in 1..=settled {
                b.d.on_screen_frame(&frame(n));
                b.d.reflex_poll(n * 100);
            }
            assert_eq!((b.pressed(), b.held()), (false, 1), "{text}: la lettura è solo chiesta");
            (0..2).for_each(|_| permit.send(()).unwrap());
            b.d.screens.lock().unwrap().as_mut().unwrap().wait_ocr(Duration::from_secs(60));
            b.d.on_screen_frame(&frame(settled + 1));
            b.d.reflex_poll((settled + 1) * 100);
            if ok {
                assert!(b.pressed());
            } else {
                b.dropped("pagamento");
            }
        }
    }
}
