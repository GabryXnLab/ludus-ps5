//! Guardrail degli acquisti (F2.9): nel runtime, non nel prompt, perché vale anche contro un LLM
//! che sbaglia. Una schermata di pagamento riconosciuta dall'OCR blocca ✕ finché il proprietario non
//! approva (`approve`, l'unico modo di saltare tutto, per `ttl_ms`).
//! Decisione del proprietario (2026-10-31): fuori dal pagamento l'agente preme ✕ solo se ha appena
//! guardato e dichiarato cosa si aspetta, mai «a caso». Quindi ✕ vuole `look` (il frame di uno `snap`
//! reale di ludusd, non precedente all'ultimo cambio di schermata, non più vecchio di 30 s e non già
//! usato da un ✕ precedente: ogni ✕ consuma il suo screenshot), `expect` (la conseguenza attesa, che
//! finisce nel log per verificarla dopo) e un solo ✕ per azione. Questo rende superflue le vecchie
//! regole «schermata a rischio non letta dall'OCR» e «✕ da solo in store».

use ludus_proto::lan::{Action, Button};

/// Testi della schermata di conferma/pagamento (minuscolo, apostrofo dritto). «Acquista ora» manca
/// apposta: sta sui banner della home dello store, e premerlo apre solo il riepilogo, che è qui.
const PAYMENT_TEXTS: &[&str] = &[
    "conferma l'acquisto",
    "conferma acquisto",
    "completa l'acquisto",
    "conferma e paga",
    "ordina e paga",
    "paga ora",
    "metodo di pagamento",
    "aggiungi fondi",
    "conferma l'abbonamento",
    "conferma l'ordine",
    "inserisci la password",
    "confirm purchase",
    "pay now",
    "add funds",
    "payment method",
];

/// Testi distruttivi di gioco (minuscolo): su queste schermate ✕ può scartare o consumare oggetti
/// (regola 2 del CLAUDE.md), quindi vale lo stesso blocco del pagamento, con motivo distinto.
const DESTRUCTIVE_TEXTS: &[&str] = &["salvage", "discard", "dismantle", "scomponi", "scarta", "smantella"];

pub fn count_x(action: &Action) -> usize {
    match action {
        Action::Press { button: Button::X, .. } => 1,
        Action::Parallel { tracks } => tracks.iter().map(|t| count_x(&t.action)).sum(),
        Action::Sequence { steps } => steps.iter().map(count_x).sum(),
        _ => 0,
    }
}

pub fn payment_text(lines: &[String]) -> Option<&String> {
    lines.iter().find(|l| {
        let l = l.to_lowercase().replace(['’', '`'], "'");
        PAYMENT_TEXTS.iter().any(|p| l.contains(p))
    })
}

pub fn destructive_text(lines: &[String]) -> Option<&String> {
    lines.iter().find(|l| {
        let l = l.to_lowercase();
        DESTRUCTIVE_TEXTS.iter().any(|p| l.contains(p))
    })
}

/// Età massima dello screenshot citato da `look`.
pub const LOOK_TTL_MS: u64 = 30_000;
const EXPECT_MIN_CHARS: usize = 3;
/// Snap ricordati: basta coprire quelli recenti, `look` più vecchi di 30 s sono rifiutati comunque.
const SNAPS_KEPT: usize = 16;

#[derive(Debug, Default)]
pub struct PurchaseGuard {
    /// Frame (`Frame.seq`) in cui è stato visto l'ultimo cambio di schermata.
    screen_frame: u64,
    /// Testo di pagamento trovato sulla schermata attuale.
    payment: Option<String>,
    /// Testo distruttivo di gioco trovato sulla schermata attuale.
    destructive: Option<String>,
    approved_until_ms: u64,
    /// Snap consegnati all'agente: (frame, istante in ms).
    snaps: Vec<(u64, u64)>,
    /// Frame dell'ultimo screenshot consumato da un ✕.
    last_x_look: Option<u64>,
}

impl PurchaseGuard {
    /// Cambio di schermata visto al frame `frame`: quello che l'OCR sapeva non vale più.
    pub fn on_screen(&mut self, frame: u64) {
        self.screen_frame = frame;
        self.payment = None;
        self.destructive = None;
    }

    pub fn on_ocr(&mut self, lines: &[String]) {
        self.payment = payment_text(lines).cloned();
        self.destructive = destructive_text(lines).cloned();
    }

    /// Uno `snap` riuscito ha consegnato all'agente il frame `frame`.
    pub fn on_snap(&mut self, frame: u64, now_ms: u64) {
        self.snaps.retain(|&(f, _)| f != frame);
        self.snaps.push((frame, now_ms));
        if self.snaps.len() > SNAPS_KEPT {
            self.snaps.remove(0);
        }
    }

    /// Approvazione del proprietario: ✕ libero per `ttl_ms`.
    pub fn approve(&mut self, now_ms: u64, ttl_ms: u64) {
        self.approved_until_ms = now_ms.saturating_add(ttl_ms);
    }

    pub fn check(&self, action: &Action, look: Option<u64>, expect: Option<&str>, now_ms: u64) -> Result<(), String> {
        let xs = count_x(action);
        if xs == 0 || now_ms < self.approved_until_ms {
            return Ok(());
        }
        if let Some(text) = &self.payment {
            return Err(format!("schermata di pagamento («{text}»): ✕ bloccato, serve ask_owner"));
        }
        if let Some(text) = &self.destructive {
            return Err(format!("schermata distruttiva di gioco («{text}»): ✕ bloccato, serve ask_owner"));
        }
        if xs > 1 {
            return Err("✕ va premuto uno alla volta: un solo ✕ per azione".into());
        }
        if expect.map_or(0, |e| e.trim().chars().count()) < EXPECT_MIN_CHARS {
            return Err("✕ senza `expect`: dichiara la conseguenza attesa (almeno 3 caratteri)".into());
        }
        let Some(look) = look else {
            return Err("✕ senza `look`: fai prima uno snap e passa il suo frame".into());
        };
        let Some(&(_, at_ms)) = self.snaps.iter().find(|&&(f, _)| f == look) else {
            return Err(format!("look {look}: non è il frame di uno snap fatto da ludusd"));
        };
        if now_ms.saturating_sub(at_ms) > LOOK_TTL_MS {
            return Err(format!("look {look}: lo screenshot ha più di 30 s, rifallo"));
        }
        if look < self.screen_frame {
            return Err(format!("look {look}: la schermata è cambiata al frame {}, rifai lo snap", self.screen_frame));
        }
        if self.last_x_look.is_some_and(|l| look <= l) {
            return Err(format!("look {look}: già usato per un ✕, ogni ✕ vuole un nuovo snap"));
        }
        Ok(())
    }

    /// Un riflesso (DB.6) non guarda e non dichiara, quindi niente `look`/`expect`: il suo ✕ passa solo fuori da
    /// pagamento e schermate distruttive, e lì nemmeno con l'approvazione («✕ mai», ARCHITETTURA §6).
    pub fn check_reflex(&self, action: &Action) -> Result<(), String> {
        if count_x(action) == 0 {
            return Ok(());
        }
        if let Some(text) = &self.payment {
            return Err(format!("riflesso: schermata di pagamento («{text}»): ✕ bloccato"));
        }
        if let Some(text) = &self.destructive {
            return Err(format!("riflesso: schermata distruttiva di gioco («{text}»): ✕ bloccato"));
        }
        Ok(())
    }

    /// ✕ passato al mixer: consuma lo screenshot che lo giustificava.
    pub fn consume(&mut self, action: &Action, look: Option<u64>) {
        if let (true, Some(look)) = (count_x(action) > 0, look) {
            self.last_x_look = self.last_x_look.max(Some(look));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ludus_proto::lan::parse;

    fn guard(frame: u64, lines: &[String]) -> PurchaseGuard {
        let mut g = PurchaseGuard::default();
        g.on_screen(frame);
        g.on_ocr(lines);
        g
    }

    fn ocr_fixtures() -> Vec<(String, String, Vec<String>)> {
        let v: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/guard/ocr.json")).unwrap();
        v["ocr"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(f, e)| {
                let lines = e["righe"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
                (f.clone(), e["schermata"].as_str().unwrap().to_string(), lines)
            })
            .collect()
    }

    const EXP: Option<&str> = Some("si apre il riepilogo");

    #[test]
    fn pagamento_nelle_fixtures_blocca_x_anche_con_look() {
        let x = parse("X").unwrap();
        let mut blocked = 0;
        for (file, class, lines) in ocr_fixtures() {
            let mut g = guard(10, &lines);
            g.on_snap(20, 1_000);
            let r = g.check(&x, Some(20), EXP, 2_000);
            if class.starts_with("store.conferma") {
                assert!(r.as_ref().is_err_and(|e| e.contains("pagamento")), "{file}: {r:?}");
                blocked += 1;
            } else {
                assert_eq!(r, Ok(()), "{file}: falso blocco su {lines:?}");
            }
        }
        assert_eq!(blocked, 1);
    }

    #[test]
    fn approvazione_sblocca_per_poco() {
        let mut g = guard(1, &["Conferma l’acquisto".to_string()]);
        let x = parse("X").unwrap();
        assert!(g.check(&x, None, None, 1_000).is_err());
        g.approve(1_000, 10_000);
        assert_eq!(g.check(&x, None, None, 5_000), Ok(()), "approve salta tutto");
        assert!(g.check(&x, None, None, 11_000).is_err());
    }

    #[test]
    fn testi_distruttivi_bloccano_x_senza_approve() {
        let x = parse("X").unwrap();
        for t in ["Salvage", "Discard", "Scomponi", "Scarta"] {
            let mut g = guard(1, &[t.to_string()]);
            g.on_snap(5, 0);
            let r = g.check(&x, Some(5), EXP, 1_000);
            assert!(r.as_ref().is_err_and(|e| e.contains("distruttiva")), "{t}: {r:?}");
            assert_eq!(g.check(&parse("DN").unwrap(), None, None, 1_000), Ok(()), "{t}: senza ✕ passa");
            g.approve(1_000, 10_000);
            assert_eq!(g.check(&x, None, None, 2_000), Ok(()), "{t}: approve sblocca");
            g.on_screen(9);
            assert_eq!(g.check(&x, Some(5), EXP, 20_000).map_err(|e| e.contains("distruttiva")), Err(false), "{t}: cambio schermata");
        }
    }

    #[test]
    fn x_vuole_look_expect_e_uno_screenshot_per_x() {
        let x = parse("X").unwrap();
        let mut g = PurchaseGuard::default();
        g.on_screen(100);
        assert_eq!(g.check(&parse("RT").unwrap(), None, None, 0), Ok(()), "senza ✕ nessun vincolo");
        assert!(g.check(&x, None, EXP, 0).unwrap_err().contains("look"));
        g.on_snap(90, 0);
        assert!(g.check(&x, Some(90), EXP, 0).unwrap_err().contains("cambiata"), "look vecchio rispetto al cambio");
        assert!(g.check(&x, Some(95), EXP, 0).unwrap_err().contains("non è il frame"), "frame mai consegnato");
        g.on_snap(110, 1_000);
        assert!(g.check(&x, Some(110), None, 2_000).unwrap_err().contains("expect"));
        assert!(g.check(&x, Some(110), Some("ok"), 2_000).unwrap_err().contains("expect"));
        assert!(g.check(&x, Some(110), EXP, 31_001).unwrap_err().contains("30 s"));
        assert_eq!(g.check(&x, Some(110), EXP, 2_000), Ok(()));
        g.consume(&x, Some(110));
        assert!(g.check(&x, Some(110), EXP, 2_000).unwrap_err().contains("già usato"));
        g.on_snap(120, 3_000);
        assert_eq!(g.check(&x, Some(120), EXP, 4_000), Ok(()));
        g.on_screen(130);
        assert!(g.check(&x, Some(120), EXP, 4_000).unwrap_err().contains("cambiata"));
    }

    #[test]
    fn due_x_in_una_azione_sono_rifiutati() {
        let mut g = PurchaseGuard::default();
        g.on_snap(5, 0);
        for lan in ["X\nX", "X\nDN\nX"] {
            let a = parse(lan).unwrap();
            assert!(g.check(&a, Some(5), EXP, 0).unwrap_err().contains("uno alla volta"), "{lan}");
        }
        assert_eq!(g.check(&parse("DN\nX").unwrap(), Some(5), EXP, 0), Ok(()), "un ✕ in una sequenza passa");
    }

    #[test]
    fn approve_con_ttl_enorme_non_trabocca() {
        let mut g = PurchaseGuard::default();
        g.approve(1_000, u64::MAX);
        assert_eq!(g.check(&parse("X").unwrap(), None, None, 2_000), Ok(()));
    }
}
