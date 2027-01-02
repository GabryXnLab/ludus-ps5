//! Tempi imparati al posto di quelli scritti nel `do` di una regola (handoff/traccia-d/IMPARA.md, voce I7): cambia quando si
//! preme, mai che cosa.

use std::fmt::Write;

use ludus_proto::lan::{Action, Track};

use crate::engine::{ASSIST_MAX_MS, STEP_GAP_MS};

/// Il gruppo di ogni regola con tempi imparati: uno scatto annulla ciò che resta da premere di quello prima.
pub const GROUP: &str = "learned";

pub(crate) struct Taught {
    /// Il primo tasto del `do`.
    press: Action,
    /// ms dall'inizio del suono, crescenti.
    times: Vec<u32>,
}

impl Taught {
    /// Errore se il `do` non preme un tasto, o se coi tempi dati non starebbe in un'assistenza col suono sentito subito.
    pub fn new(lan: Option<&Action>, times: &[u32]) -> Result<Taught, String> {
        let press = lan.and_then(first_press).ok_or("il do non preme tasti")?;
        let Action::Press { hold_ms, .. } = press else { unreachable!() };
        if times.windows(2).any(|w| w[1] < w[0].saturating_add(hold_ms + STEP_GAP_MS)) {
            return Err(format!("tempi {times:?}: due tasti si toccano"));
        }
        if times.last().is_some_and(|t| t.saturating_add(*hold_ms) > ASSIST_MAX_MS) {
            return Err(format!("tempi {times:?}: oltre {ASSIST_MAX_MS} ms"));
        }
        Ok(Taught { press: press.clone(), times: times.to_vec() })
    }

    /// Cosa premere per un suono cominciato `ago_ms` fa, anche come testo LAN. Senza tempi è un'azione senza tasti, che
    /// annulla comunque quelli rimasti del gruppo. A suono sentito tardi i tasti già passati diventano uno solo, subito.
    pub fn action(&self, ago_ms: f32) -> (Action, String) {
        let Action::Press { button, hold_ms } = &self.press else { unreachable!() };
        let (mut tracks, mut text) = (Vec::with_capacity(self.times.len()), String::from("["));
        let mut free_at = 0;
        for t in &self.times {
            let at_ms = t.saturating_sub(ago_ms.round() as u32);
            if at_ms < free_at {
                continue;
            }
            free_at = at_ms + hold_ms + STEP_GAP_MS;
            let _ = write!(text, "{}+{at_ms} {}:{hold_ms}", if tracks.is_empty() { "" } else { "; " }, button.name());
            tracks.push(Track { at_ms, action: self.press.clone() });
        }
        text.push(']');
        (Action::Parallel { tracks }, text)
    }
}

fn first_press(a: &Action) -> Option<&Action> {
    match a {
        Action::Press { .. } => Some(a),
        Action::Sequence { steps } => steps.iter().find_map(first_press),
        Action::Parallel { tracks } => tracks.iter().find_map(|t| first_press(&t.action)),
        _ => None,
    }
}
