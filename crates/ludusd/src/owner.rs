//! Chi gioca (ARCHITETTURA §4, Modalità; traccia D, D0.5): modalità `agent`/`demo`/`assist`, presenza del
//! DualSense del proprietario e cancello su `act`. Puro: il demone gli passa campioni e orologio.

use ludus_pad::owner::Activity;
use ludus_pad::PadState;
use ludus_proto::command::{Mode, OwnerPresence};

/// `owner.policy` nelle impostazioni, o `LUDUS_OWNER`: `off` non legge il DualSense, `observe` (predefinito) registra soltanto,
/// `precedence` dà al proprietario la precedenza in `agent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    Off,
    Observe,
    Precedence,
}

impl Policy {
    pub fn parse(v: &str) -> Result<Policy, String> {
        match v {
            "observe" => Ok(Policy::Observe),
            "off" => Ok(Policy::Off),
            "precedence" => Ok(Policy::Precedence),
            other => Err(format!("{other}: atteso off|observe|precedence")),
        }
    }
}

/// Durata predefinita e massima dell'assistenza (ARCHITETTURA §4).
pub const ASSIST_TTL_S: u64 = 7200;

#[derive(Debug, Clone, PartialEq)]
pub struct Assist {
    pub rules: Vec<String>,
    pub shadow: bool,
    /// `None` = accesa dagli interruttori, senza scadenza.
    pub until_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Demo {
    pub scope: String,
    pub name: String,
}

/// Cosa cambia dopo un campione o un passo d'orologio.
#[derive(Debug, Default, PartialEq)]
pub struct Change {
    pub presence: Option<OwnerPresence>,
    /// Il proprietario ha preso il pad in `agent` con precedenza: le tracce dell'agente vanno annullate.
    pub preempt: bool,
    /// L'assistenza è scaduta.
    pub assist_expired: bool,
}

pub struct Gate {
    pub policy: Policy,
    activity: Activity,
    last: PadState,
    assist: Option<Assist>,
    demo: Option<Demo>,
}

impl Gate {
    pub fn new(policy: Policy) -> Gate {
        Gate { policy, activity: Activity::default(), last: PadState::default(), assist: None, demo: None }
    }

    pub fn mode(&self) -> Mode {
        match (&self.demo, &self.assist) {
            (Some(_), _) => Mode::Demo,
            (_, Some(_)) => Mode::Assist,
            _ => Mode::Agent,
        }
    }

    /// `None` con `LUDUS_OWNER=off`: il DualSense non si guarda.
    pub fn presence(&self) -> Option<OwnerPresence> {
        (self.policy != Policy::Off).then(|| self.activity.presence())
    }

    pub fn assist(&self) -> Option<&Assist> {
        self.assist.as_ref()
    }

    pub fn demo(&self) -> Option<&Demo> {
        self.demo.as_ref()
    }

    pub fn last(&self) -> PadState {
        self.last
    }

    fn change(&self, presence: Option<OwnerPresence>) -> Change {
        let preempt = presence == Some(OwnerPresence::Active) && self.policy == Policy::Precedence && self.mode() == Mode::Agent;
        Change { presence, preempt, assist_expired: false }
    }

    pub fn sample(&mut self, t_ms: u64, s: &PadState) -> Change {
        self.last = *s;
        let p = self.activity.sample(t_ms, s);
        self.change(p)
    }

    pub fn connected(&mut self, yes: bool) -> Change {
        if !yes {
            self.last = PadState::default();
        }
        let p = self.activity.connected(yes);
        self.change(p)
    }

    pub fn poll(&mut self, t_ms: u64) -> Change {
        let p = self.activity.poll(t_ms);
        let mut c = self.change(p);
        if self.assist.as_ref().and_then(|a| a.until_ms).is_some_and(|end| t_ms >= end) {
            self.assist = None;
            c.assist_expired = true;
        }
        c
    }

    /// Motivo per cui `act` non passa, o `None`.
    pub fn blocks_act(&self) -> Option<&'static str> {
        match self.mode() {
            Mode::Demo => Some("act rifiutato: modalità demo, gioca il proprietario"),
            Mode::Assist => Some("act rifiutato: modalità assist, gioca il proprietario"),
            Mode::Agent if self.policy == Policy::Precedence && self.activity.presence() == OwnerPresence::Active => {
                Some("act rifiutato: il proprietario sta usando il pad")
            }
            Mode::Agent => None,
        }
    }

    pub fn assist_on(&mut self, now_ms: u64, rules: Vec<String>, shadow: bool, ttl_s: Option<u64>) -> Result<(), String> {
        if self.demo.is_some() {
            return Err("assist: demo in corso (demo_stop prima)".into());
        }
        let until_ms = ttl_s.map(|s| now_ms + s.min(ASSIST_TTL_S) * 1000);
        self.assist = Some(Assist { rules, shadow, until_ms });
        Ok(())
    }

    /// `true` se era accesa.
    pub fn assist_off(&mut self) -> bool {
        self.assist.take().is_some()
    }

    pub fn demo_start(&mut self, scope: String, name: String) -> Result<(), String> {
        if self.assist.is_some() {
            return Err("demo: assist acceso (assist off prima)".into());
        }
        if let Some(d) = &self.demo {
            return Err(format!("demo: già in corso ({}/{})", d.scope, d.name));
        }
        self.demo = Some(Demo { scope, name });
        Ok(())
    }

    pub fn demo_stop(&mut self) -> Option<Demo> {
        self.demo.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ludus_proto::lan::Button;

    fn x() -> PadState {
        PadState { buttons: 1 << Button::ALL.iter().position(|b| *b == Button::X).unwrap(), ..Default::default() }
    }

    #[test]
    fn policy_from_text() {
        assert_eq!(Policy::parse("observe"), Ok(Policy::Observe));
        assert_eq!(Policy::parse("precedence"), Ok(Policy::Precedence));
        assert!(Policy::parse("si").is_err());
    }

    #[test]
    fn observe_never_blocks_precedence_blocks_until_idle() {
        let mut g = Gate::new(Policy::Observe);
        assert_eq!(g.sample(0, &x()).presence, Some(OwnerPresence::Active));
        assert!(!g.sample(0, &x()).preempt);
        assert_eq!(g.blocks_act(), None);

        let mut g = Gate::new(Policy::Precedence);
        assert!(g.sample(0, &x()).preempt);
        assert!(g.blocks_act().is_some());
        g.sample(10, &PadState::default());
        assert!(g.blocks_act().is_some(), "fermo da poco: ancora attivo");
        assert_eq!(g.poll(3100).presence, Some(OwnerPresence::Idle));
        assert_eq!(g.blocks_act(), None);
    }

    #[test]
    fn demo_and_assist_block_act_and_exclude_each_other() {
        let mut g = Gate::new(Policy::Off);
        assert_eq!(g.presence(), None);
        g.demo_start("games/hsr".into(), "build".into()).unwrap();
        assert_eq!(g.mode(), Mode::Demo);
        assert!(g.blocks_act().is_some());
        assert!(g.assist_on(0, vec![], false, None).is_err());
        assert!(g.demo_start("a".into(), "b".into()).is_err());
        assert_eq!(g.demo_stop().unwrap().name, "build");

        g.assist_on(1000, vec!["games/zzz/triggers/dodge".into()], true, Some(10)).unwrap();
        assert_eq!(g.mode(), Mode::Assist);
        assert!(g.blocks_act().is_some());
        assert!(!g.poll(10_999).assist_expired);
        assert!(g.poll(11_000).assist_expired);
        assert_eq!(g.mode(), Mode::Agent);
    }

    #[test]
    fn precedence_does_not_preempt_outside_agent() {
        let mut g = Gate::new(Policy::Precedence);
        g.assist_on(0, vec![], false, None).unwrap();
        assert!(!g.sample(0, &x()).preempt, "in assist l'agente è già fermo");
    }

    #[test]
    fn assist_ttl_is_capped_at_the_contract_maximum() {
        for ttl in [ASSIST_TTL_S + 1, u64::MAX] {
            let mut g = Gate::new(Policy::Observe);
            g.assist_on(5_000, vec![], false, Some(ttl)).unwrap();
            assert_eq!(g.assist().unwrap().until_ms, Some(5_000 + ASSIST_TTL_S * 1000));
        }
    }
}
