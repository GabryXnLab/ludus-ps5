//! Effetto visibile di ogni azione (F2.2): tiene il frame d'inizio e, a schermo fermo dopo la fine, lo confronta
//! con quello attuale. L'agente sa così se l'input è arrivato senza fidarsi della schermata riconosciuta, che sulla
//! PS5 vera a volte mente (wuwa-2, sessione 6).

use std::path::{Path, PathBuf};

use image::GrayImage;
use ludus_proto::event::{EffectEvent, VisibleEffect};
use ludus_sense::effect::{effect, EffectKind};

/// Attesa minima dopo la fine dell'azione: latenza input→schermo 165-220 ms (MISURE §F0.5) più l'animazione del
/// fuoco; prima, «nessun effetto» sarebbe solo un frame vecchio.
pub const MIN_AFTER_MS: u64 = 600;
/// Oltre questa attesa l'effetto esce comunque, col frame in movimento (sfondi animati, gioco). È anche l'unico
/// momento in cui esce «nessun effetto»: con `ludus-pc` carico lo schermo cambia fino a 1,7 s dopo l'input (MISURE
/// §F2.2 «latenza sotto carico») e a 600 ms il confronto vedeva ancora il frame di prima.
pub const MAX_AFTER_MS: u64 = 3000;
/// Ogni quanto si riconfronta, a schermo fermo, un'azione che finora non ha effetto (~30 ms a confronto).
pub const NONE_RECHECK_MS: u64 = 300;
/// Sotto questa frazione di punti cambiati un «altro» a schermo fermo si riconfronta come «nessun effetto»: il riquadro
/// di un tasto della tastiera a schermo compare in dissolvenza mentre il dHash della cascata è già fermo (sessione 12,
/// RT dal vivo: 150 punti schiariti a ~0,3 s, 399 a ~0,7 s; ludusd emetteva «piccoli cambi senza fuoco, 0,1 %»).
pub const OTHER_RECHECK_FRAC: f64 = 0.01;
/// Frame fermi della cascata (10 Hz) che contano come schermo fermo.
pub const STILL_FRAMES: u32 = ludus_sense::cascade::SETTLE_FRAMES;

struct Pending {
    action_id: String,
    before: Option<GrayImage>,
    end_ms: Option<u64>,
    next_check_ms: u64,
}

#[derive(Default)]
pub struct EffectTracker {
    last: Option<GrayImage>,
    pending: Option<Pending>,
    dump: Option<PathBuf>,
}

/// Salva la coppia di frame e l'esito di un effetto: le zone spurie al bordo delle liste (sessione 26) si vedono solo
/// nei frame del confronto, non negli snap presi al look.
fn dump(dir: &Path, before: &GrayImage, after: &GrayImage, e: &EffectEvent) {
    let base = dir.join(&e.action_id);
    let res = before
        .save(base.with_extension("before.png"))
        .and_then(|()| after.save(base.with_extension("after.png")))
        .map_err(|e| e.to_string())
        .and_then(|()| {
            let j = serde_json::to_string(e).map_err(|e| e.to_string())?;
            std::fs::write(base.with_extension("json"), j).map_err(|e| e.to_string())
        });
    if let Err(err) = res {
        eprintln!("ludusd: LUDUS_EFFECT_DUMP {}: {err}", dir.display());
    }
}

fn event(dir: Option<&Path>, action_id: String, before: Option<&GrayImage>, after: Option<&GrayImage>, settled: bool) -> Option<EffectEvent> {
    let (before, after) = (before?, after?);
    let e = effect(before, after);
    let kind = match e.kind {
        EffectKind::None => VisibleEffect::None,
        EffectKind::Focus => VisibleEffect::Focus,
        EffectKind::Screen => VisibleEffect::Screen,
        EffectKind::Other => VisibleEffect::Other,
    };
    let ev = EffectEvent { action_id, effect: kind, frac: f64::from(e.frac), to: e.to, from: e.from, settled };
    if let Some(d) = dir {
        dump(d, before, after, &ev);
    }
    Some(ev)
}

impl EffectTracker {
    /// Con `dir`, ogni effetto emesso lascia lì i due frame confrontati e l'evento (`LUDUS_EFFECT_DUMP`).
    pub fn with_dump(dir: Option<PathBuf>) -> Self {
        Self { dump: dir, ..Self::default() }
    }

    /// Un'azione parte: il frame attuale è il «prima». Un'azione precedente ancora senza effetto lo riceve adesso,
    /// col frame attuale come «dopo» e `settled: false`.
    pub fn on_started(&mut self, action_id: &str) -> Option<EffectEvent> {
        let prev = self.pending.take();
        self.pending = Some(Pending { action_id: action_id.to_string(), before: self.last.clone(), end_ms: None, next_check_ms: 0 });
        let p = prev?;
        event(self.dump.as_deref(), p.action_id, p.before.as_ref(), self.last.as_ref(), false)
    }

    /// Fine dell'azione (done, cancelled o preempted).
    pub fn on_end(&mut self, action_id: &str, now_ms: u64) {
        if let Some(p) = self.pending.as_mut().filter(|p| p.action_id == action_id && p.end_ms.is_none()) {
            p.end_ms = Some(now_ms);
        }
    }

    /// Frame della cascata con i frame fermi di fila (`Perception::stable`).
    pub fn on_frame(&mut self, gray: &GrayImage, stable: u32, now_ms: u64) -> Option<EffectEvent> {
        self.last = Some(gray.clone());
        let end = self.pending.as_ref()?.end_ms?;
        let waited = now_ms.saturating_sub(end);
        let settled = waited >= MIN_AFTER_MS && stable >= STILL_FRAMES;
        if !settled && waited < MAX_AFTER_MS {
            return None;
        }
        if waited < MAX_AFTER_MS {
            let p = self.pending.as_mut()?;
            if now_ms < p.next_check_ms {
                return None;
            }
            let e = event(self.dump.as_deref(), p.action_id.clone(), p.before.as_ref(), Some(gray), true);
            let unsure = |e: &EffectEvent| {
                e.effect == VisibleEffect::None || (e.effect == VisibleEffect::Other && e.frac < OTHER_RECHECK_FRAC)
            };
            if e.as_ref().is_none_or(unsure) {
                p.next_check_ms = now_ms + NONE_RECHECK_MS;
                return None;
            }
            self.pending = None;
            return e;
        }
        let p = self.pending.take()?;
        event(self.dump.as_deref(), p.action_id, p.before.as_ref(), Some(gray), settled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(v: u8) -> GrayImage {
        GrayImage::from_pixel(640, 360, image::Luma([v]))
    }

    fn with_box(y: u32) -> GrayImage {
        let mut f = frame(40);
        for x in 50..250 {
            for t in 0..3 {
                f.put_pixel(x, y + t, image::Luma([230]));
                f.put_pixel(x, y + 30 - t, image::Luma([230]));
            }
        }
        f
    }

    #[test]
    fn effetto_a_schermo_fermo_dopo_la_fine() {
        let mut t = EffectTracker::default();
        t.on_frame(&with_box(50), 10, 0);
        assert!(t.on_started("a1").is_none());
        t.on_end("a1", 100);
        // Subito dopo la fine il «dopo» sarebbe un frame vecchio.
        assert!(t.on_frame(&with_box(50), 10, 300).is_none());
        // Lo schermo cambia e non è ancora fermo.
        assert!(t.on_frame(&with_box(90), 0, 750).is_none());
        let e = t.on_frame(&with_box(90), STILL_FRAMES, 1100).expect("effetto");
        assert_eq!((e.action_id.as_str(), e.effect, e.settled), ("a1", VisibleEffect::Focus, true));
        assert!(e.to.unwrap()[1].abs_diff(180) <= 4, "{e:?}");
        // Uno solo per azione.
        assert!(t.on_frame(&with_box(90), 20, 1200).is_none());
    }

    #[test]
    fn input_perso_esce_come_nessun_effetto() {
        let mut t = EffectTracker::default();
        t.on_frame(&with_box(50), 10, 0);
        t.on_started("a1");
        t.on_end("a1", 100);
        // «Nessun effetto» solo alla scadenza: prima potrebbe essere un input ancora in viaggio.
        assert!(t.on_frame(&with_box(50), 12, 700).is_none());
        assert!(t.on_frame(&with_box(50), 30, MAX_AFTER_MS + 99).is_none());
        let e = t.on_frame(&with_box(50), 31, MAX_AFTER_MS + 100).expect("effetto");
        assert_eq!((e.effect, e.settled), (VisibleEffect::None, true));
    }

    #[test]
    fn schermo_che_cambia_tardi_non_e_nessun_effetto() {
        // Dal vivo con carico ~9 (MISURE §F2.2): fermo fino a ~1,5 s dopo l'act, poi il fuoco si sposta.
        let mut t = EffectTracker::default();
        t.on_frame(&with_box(50), 10, 0);
        t.on_started("a1");
        t.on_end("a1", 200);
        assert!(t.on_frame(&with_box(50), 12, 900).is_none());
        assert!(t.on_frame(&with_box(50), 13, 1100).is_none());
        assert!(t.on_frame(&with_box(90), 0, 1700).is_none());
        let e = t.on_frame(&with_box(90), STILL_FRAMES, 2100).expect("effetto");
        assert_eq!((e.action_id.as_str(), e.effect, e.settled), ("a1", VisibleEffect::Focus, true));
    }

    #[test]
    fn fuoco_in_dissolvenza_non_esce_come_altro() {
        let mut t = EffectTracker::default();
        t.on_frame(&with_box(50), 10, 0);
        t.on_started("a1");
        t.on_end("a1", 100);
        // Il vecchio riquadro è sparito, del nuovo si vede solo un tratto: «altro» piccolo, non ancora l'effetto.
        let mut fading = frame(40);
        for x in 50..75 {
            for y in 90..92 {
                fading.put_pixel(x, y, image::Luma([230]));
            }
        }
        assert!(t.on_frame(&fading, STILL_FRAMES, 800).is_none());
        let e = t.on_frame(&with_box(90), STILL_FRAMES, 1200).expect("effetto");
        assert_eq!((e.effect, e.settled), (VisibleEffect::Focus, true));
    }

    #[test]
    fn schermo_mai_fermo_esce_alla_scadenza() {
        let mut t = EffectTracker::default();
        t.on_frame(&frame(40), 10, 0);
        t.on_started("a1");
        t.on_end("a1", 0);
        assert!(t.on_frame(&frame(200), 0, MAX_AFTER_MS - 1).is_none());
        let e = t.on_frame(&frame(200), 0, MAX_AFTER_MS).expect("effetto");
        assert_eq!((e.effect, e.settled), (VisibleEffect::Screen, false));
    }

    #[test]
    fn azione_nuova_chiude_la_precedente_e_ignora_fini_altrui() {
        let mut t = EffectTracker::default();
        t.on_frame(&with_box(50), 10, 0);
        t.on_started("a1");
        t.on_end("a9", 50);
        t.on_frame(&with_box(90), 10, 900);
        let e = t.on_started("a2").expect("effetto di a1");
        assert_eq!((e.action_id.as_str(), e.effect, e.settled), ("a1", VisibleEffect::Focus, false));
        t.on_end("a2", 1000);
        let e = t.on_frame(&with_box(90), 10, 1000 + MAX_AFTER_MS).expect("effetto di a2");
        assert_eq!((e.action_id.as_str(), e.effect), ("a2", VisibleEffect::None));
    }

    #[test]
    fn la_coppia_dell_effetto_si_salva_con_la_variabile() {
        let dir = std::env::temp_dir().join(format!("ludus-effect-dump-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut t = EffectTracker::with_dump(Some(dir.clone()));
        t.on_frame(&with_box(50), 10, 0);
        t.on_started("a7");
        t.on_end("a7", 100);
        t.on_frame(&with_box(90), STILL_FRAMES, 1100).expect("effetto");
        let before = image::open(dir.join("a7.before.png")).unwrap().to_luma8();
        assert_eq!(before, with_box(50));
        assert_eq!(image::open(dir.join("a7.after.png")).unwrap().to_luma8(), with_box(90));
        let j: EffectEvent = serde_json::from_slice(&std::fs::read(dir.join("a7.json")).unwrap()).unwrap();
        assert_eq!(j.effect, VisibleEffect::Focus);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
