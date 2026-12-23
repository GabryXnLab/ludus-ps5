//! Mixer a tracce (ARCHITETTURA §4): a ogni tick compone lo stato del pad dalle azioni attive; un
//! canale conteso va alla priorità più alta (a parità, all'azione più recente) e chi perde riceve
//! `preempted` per quel canale.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ludus_proto::event::{ActionEvent, EventKind, Priority, SafetyReason};
use ludus_proto::lan::{Action, Button, CircleDir, Motion, StickSide, TriggerSide};

/// 125 Hz.
pub const TICK_MS: u64 = 8;
/// Pausa fra i passi di una sequenza: senza, `X` seguito da `X` sarebbe un'unica pressione lunga.
pub const STEP_GAP_MS: u64 = 40;
/// Durata di `flick`: va all'angolo a intensità piena e torna al centro.
pub const FLICK_MS: u64 = 60;
/// Tetto di azioni al secondo per le tracce dell'agente (`reflex`, `skill`, `plan`).
pub const MAX_ACTIONS_PER_S: usize = 20;
/// PS tenuto così a lungo apre il menu di spegnimento: vietato alle tracce dell'agente.
pub const PS_LONG_MS: u32 = 800;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Channel {
    Btn(Button),
    Stick(StickSide),
    Trig(TriggerSide),
}

impl Channel {
    /// Nome del canale negli eventi (`btn:X`, `stick:L`, `trig:R2`).
    pub fn name(self) -> String {
        match self {
            Channel::Btn(b) => format!("btn:{}", b.name()),
            Channel::Stick(StickSide::L) => "stick:L".into(),
            Channel::Stick(StickSide::R) => "stick:R".into(),
            Channel::Trig(TriggerSide::L2) => "trig:L2".into(),
            Channel::Trig(TriggerSide::R2) => "trig:R2".into(),
        }
    }
}

/// Stato del pad in unità del dispositivo: levette int16 (y verso il basso, come evdev),
/// grilletti 0..255, un bit per tasto nell'ordine di `Button::ALL`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PadState {
    pub buttons: u16,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
    pub l2: u8,
    pub r2: u8,
}

impl PadState {
    pub fn pressed(&self, b: Button) -> bool {
        self.buttons & bit(b) != 0
    }
}

fn bit(b: Button) -> u16 {
    1 << Button::ALL.iter().position(|x| *x == b).unwrap()
}

#[derive(Debug, Clone, PartialEq)]
enum Shape {
    On,
    Level(f64),
    Hold { angle: f64, intensity: f64 },
    Arc { from: f64, delta: f64, intensity: f64 },
    Ramp { angle: f64, from: f64, to: f64 },
    Circle { intensity: f64, sign: f64 },
}

#[derive(Debug, Clone, PartialEq)]
struct Segment {
    channel: Channel,
    start: u64,
    end: u64,
    shape: Shape,
    /// Già passato da un tick: prima di allora non si scarta.
    shown: bool,
}

impl Segment {
    fn active(&self, now: u64) -> bool {
        self.start <= now && now < self.end
    }

    /// Valore polare (angolo in gradi, intensità) per le levette.
    fn polar(&self, now: u64) -> (f64, f64) {
        let f = (now - self.start) as f64 / (self.end - self.start) as f64;
        match self.shape {
            Shape::Hold { angle, intensity } => (angle, intensity),
            Shape::Arc { from, delta, intensity } => (from + delta * f, intensity),
            Shape::Ramp { angle, from, to } => (angle, from + (to - from) * f),
            Shape::Circle { intensity, sign } => (sign * 360.0 * f, intensity),
            Shape::On | Shape::Level(_) => (0.0, 0.0),
        }
    }
}

/// Bussola (0 = su, 90 = destra) → int16 con y verso il basso. Intensità logica lineare: la
/// calibrazione per gioco arriverà sopra (ARCHITETTURA §4.1).
pub fn polar_to_axes(angle_deg: f64, intensity: f64) -> (i16, i16) {
    let r = angle_deg.to_radians();
    let x = (r.sin() * intensity * 32767.0).round();
    let y = (-r.cos() * intensity * 32767.0).round();
    (x as i16, y as i16)
}

/// Pausa da rifare prima di `next`: il segmento precedente dello stesso canale è finito dopo l'ultimo tick, quindi il pad
/// lo tiene ancora e senza un tick a riposo le due pressioni sarebbero una sola.
fn skipped_gap(segments: &[Segment], next: &Segment, now: u64) -> u64 {
    let held = segments.iter().filter(|s| s.shown && s.channel == next.channel && s.end <= now);
    held.map(|s| next.start.saturating_sub(s.end)).min().unwrap_or(0).min(STEP_GAP_MS)
}

/// Albero LAN → segmenti con tempi relativi; restituisce anche la durata totale.
fn compile(action: &Action, at: u64, out: &mut Vec<Segment>) -> Result<u64, String> {
    let mut seg = |channel, len: u64, shape| {
        out.push(Segment { channel, start: at, end: at + len, shape, shown: false });
        Ok(at + len)
    };
    match action {
        Action::Press { button, hold_ms } => seg(Channel::Btn(*button), *hold_ms as u64, Shape::On),
        Action::Trigger { side, value, ms } => seg(Channel::Trig(*side), *ms as u64, Shape::Level(*value)),
        Action::Stick { stick, motion } => {
            let ch = Channel::Stick(*stick);
            match *motion {
                Motion::Hold { angle, intensity, ms } => seg(ch, ms as u64, Shape::Hold { angle, intensity }),
                Motion::Arc { from_angle, to_angle, intensity, ms } => {
                    // Per la via più corta: 350>10 gira di 20°, non di 340°.
                    let delta = (to_angle - from_angle + 540.0).rem_euclid(360.0) - 180.0;
                    seg(ch, ms as u64, Shape::Arc { from: from_angle, delta, intensity })
                }
                Motion::Ramp { angle, from_intensity, to_intensity, ms } => {
                    seg(ch, ms as u64, Shape::Ramp { angle, from: from_intensity, to: to_intensity })
                }
                Motion::Circle { intensity, ms, dir } => {
                    let sign = if dir == CircleDir::Cw { 1.0 } else { -1.0 };
                    seg(ch, ms as u64, Shape::Circle { intensity, sign })
                }
                Motion::Flick { angle } => seg(ch, FLICK_MS, Shape::Hold { angle, intensity: 1.0 }),
            }
        }
        Action::Parallel { tracks } => {
            let mut end = at;
            for track in tracks {
                end = end.max(compile(&track.action, at + track.at_ms as u64, out)?);
            }
            Ok(end)
        }
        Action::Sequence { steps } => {
            let mut t = at;
            for (i, step) in steps.iter().enumerate() {
                if i > 0 {
                    t += STEP_GAP_MS;
                }
                t = compile(step, t, out)?;
            }
            Ok(t)
        }
        Action::Wait { .. } => Err("`wait` richiede la percezione (F1.9): non ancora nel mixer".into()),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rejection {
    /// `None`: azione non eseguibile (errore del chiamante), non un intervento di sicurezza.
    pub safety: Option<SafetyReason>,
    pub detail: String,
}

struct Active {
    id: String,
    priority: Priority,
    seq: u64,
    channels: Vec<String>,
    segments: Vec<Segment>,
    /// Istante di `submit`, finché nessun tick l'ha ancora emessa.
    pending: Option<u64>,
    /// `action.done` già emesso: resta solo da rilasciare il pad quando la durata è passata.
    done: bool,
}

impl Active {
    fn event(&self, channels: Vec<String>) -> ActionEvent {
        ActionEvent { action_id: self.id.clone(), priority: self.priority, channels, by: None, lan: None }
    }
}

#[derive(Default)]
pub struct Mixer {
    actions: Vec<Active>,
    seq: u64,
    recent: VecDeque<u64>,
    /// PS premuto adesso: primo e ultimo tick della pressione.
    ps_down: Option<(u64, u64)>,
}

impl Mixer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_idle(&self) -> bool {
        self.actions.is_empty()
    }

    /// PS resterebbe premuto ≥ `PS_LONG_MS`: contano insieme i segmenti di `new`, quelli in corso e la pressione già sul
    /// pad, perché due pressioni che si toccano sono per la PS5 una sola.
    fn holds_ps_long(&self, new: &[Segment]) -> bool {
        let ps = |s: &&Segment| s.channel == Channel::Btn(Button::PS);
        if !new.iter().any(|s| ps(&s)) {
            return false;
        }
        let active = self.actions.iter().flat_map(|a| &a.segments);
        let mut spans: Vec<(u64, u64)> = new.iter().chain(active).filter(ps).map(|s| (s.start, s.end)).collect();
        spans.extend(self.ps_down.map(|(from, last)| (from, last + TICK_MS)));
        spans.sort_unstable();
        let (mut from, mut to) = spans[0];
        for (s, e) in spans {
            // Un rilascio più corto di un tick può non arrivare al pad.
            if s > to + TICK_MS {
                from = s;
            }
            to = to.max(e);
            if to - from >= u64::from(PS_LONG_MS) {
                return true;
            }
        }
        false
    }

    /// Accoda un'azione che parte al tick `now`; restituisce l'evento `action.started`.
    pub fn submit(&mut self, id: &str, priority: Priority, action: &Action, lan: Option<&str>, now: u64) -> Result<EventKind, Rejection> {
        let agent = priority > Priority::Owner;
        let mut segments = Vec::new();
        compile(action, now, &mut segments).map_err(|detail| Rejection { safety: None, detail })?;
        if agent && self.holds_ps_long(&segments) {
            return Err(Rejection { safety: Some(SafetyReason::ForbiddenInput), detail: format!("PS tenuto ≥ {PS_LONG_MS} ms (menu di spegnimento)") });
        }
        if agent {
            while self.recent.front().is_some_and(|t| now >= t + 1000) {
                self.recent.pop_front();
            }
            if self.recent.len() >= MAX_ACTIONS_PER_S {
                return Err(Rejection { safety: Some(SafetyReason::RateLimit), detail: format!("più di {MAX_ACTIONS_PER_S} azioni al secondo") });
            }
        }
        if agent {
            self.recent.push_back(now);
        }
        let channels: Vec<String> = segments.iter().map(|s| s.channel).collect::<BTreeSet<_>>().into_iter().map(Channel::name).collect();
        self.seq += 1;
        let active = Active { id: id.to_string(), priority, seq: self.seq, channels: channels.clone(), segments, pending: Some(now), done: false };
        let mut started = active.event(channels);
        started.lan = lan.map(str::to_string);
        self.actions.push(active);
        Ok(EventKind::ActionStarted(started))
    }

    pub fn cancel(&mut self, id: &str) -> Option<EventKind> {
        let i = self.actions.iter().position(|a| a.id == id && !a.done)?;
        let a = self.actions.remove(i);
        Some(EventKind::ActionCancelled(a.event(a.channels.clone())))
    }

    /// `ludus stop`: annulla tutto; il tick successivo dà il pad a riposo.
    pub fn stop(&mut self) -> Vec<EventKind> {
        self.actions.drain(..).filter(|a| !a.done).map(|a| EventKind::ActionCancelled(a.event(a.channels.clone()))).collect()
    }

    /// Stato del pad al tick `now` e gli eventi che ne nascono.
    pub fn tick(&mut self, now: u64) -> (PadState, Vec<EventKind>) {
        let mut events = Vec::new();

        // L'azione parte dal primo tick che la emette, non dal comando: se quel tick arriva in
        // ritardo, la pressione sul pad durerebbe meno del chiesto.
        for a in &mut self.actions {
            if let Some(at) = a.pending.take() {
                let d = now.saturating_sub(at);
                for s in &mut a.segments {
                    s.start += d;
                    s.end += d;
                }
            }
            // Anche un passo successivo preso in ritardo dura quanto chiesto: tutto ciò che non è ancora
            // uscito slitta insieme, così pause e ordine restano.
            let due = a.segments.iter().filter(|s| !s.shown && s.start <= now);
            let late = due.map(|s| now - s.start + skipped_gap(&a.segments, s, now)).max().unwrap_or(0);
            for s in a.segments.iter_mut().filter(|s| !s.shown) {
                s.start += late;
                s.end += late;
                if s.start <= now {
                    // Un segmento di durata zero si preme comunque una volta.
                    s.end = s.end.max(now + 1);
                    s.shown = true;
                }
            }
        }

        // `submit` non può prevedere i ritardi: se spostano una pressione di PS contro un'altra, si rilascia qui.
        if let Some((from, _)) = self.ps_down.filter(|(from, _)| now + TICK_MS >= from + u64::from(PS_LONG_MS)) {
            let agents = self.actions.iter_mut().filter(|a| a.priority > Priority::Owner).flat_map(|a| &mut a.segments);
            let mut cut = false;
            for s in agents.filter(|s| s.channel == Channel::Btn(Button::PS) && s.active(now) && s.start > from) {
                s.end = now;
                cut = true;
            }
            if cut {
                let detail = format!("PS rilasciato: pressioni unite dai ritardi, quasi {PS_LONG_MS} ms (menu di spegnimento)");
                events.push(EventKind::Safety { reason: SafetyReason::ForbiddenInput, detail: Some(detail) });
            }
        }

        // Per ogni canale, l'azione vincente fra quelle con un segmento attivo adesso.
        // Un'azione già `done` cede il canale a chiunque.
        let mut winners: BTreeMap<Channel, (bool, Priority, std::cmp::Reverse<u64>, usize)> = BTreeMap::new();
        for (i, a) in self.actions.iter().enumerate() {
            for s in a.segments.iter().filter(|s| s.active(now)) {
                let key = (a.done, a.priority, std::cmp::Reverse(a.seq), i);
                winners.entry(s.channel).and_modify(|w| *w = (*w).min(key)).or_insert(key);
            }
        }
        for i in 0..self.actions.len() {
            let mut lost: BTreeMap<Priority, Vec<String>> = BTreeMap::new();
            let a = &mut self.actions[i];
            a.segments.retain(|s| {
                if !s.active(now) {
                    return true;
                }
                let (_, p, _, w) = winners[&s.channel];
                if w == i {
                    return true;
                }
                if !a.done {
                    lost.entry(p).or_default().push(s.channel.name());
                }
                false
            });
            for (by, channels) in lost {
                let mut e = a.event(channels);
                e.by = Some(by);
                events.push(EventKind::ActionPreempted(e));
            }
        }

        let mut state = PadState::default();
        for (channel, (.., i)) in &winners {
            let s = self.actions[*i].segments.iter().find(|s| s.channel == *channel && s.active(now)).unwrap();
            match (*channel, &s.shape) {
                (Channel::Btn(b), _) => state.buttons |= bit(b),
                (Channel::Trig(side), Shape::Level(v)) => {
                    let v = (v * 255.0).round() as u8;
                    if side == TriggerSide::L2 { state.l2 = v } else { state.r2 = v }
                }
                (Channel::Stick(side), _) => {
                    let (angle, intensity) = s.polar(now);
                    let (x, y) = polar_to_axes(angle, intensity);
                    if side == StickSide::L { (state.lx, state.ly) = (x, y) } else { (state.rx, state.ry) = (x, y) }
                }
                (Channel::Trig(_), _) => unreachable!("i grilletti hanno solo Level"),
            }
        }

        self.ps_down = state.pressed(Button::PS).then(|| (self.ps_down.map_or(now, |d| d.0), now));

        // `done` esce sull'ultimo tick previsto, ma il segmento resta finché un tick non è davvero oltre
        // la sua fine: quando arriverà il prossimo non si sa.
        self.actions.retain_mut(|a| {
            a.segments.retain(|s| !s.shown || s.end > now);
            if !a.done && a.segments.iter().all(|s| s.shown && s.end <= now + TICK_MS) {
                a.done = true;
                events.push(EventKind::ActionDone(a.event(Vec::new())));
            }
            !a.segments.is_empty()
        });
        (state, events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ludus_proto::lan::parse;

    fn run(m: &mut Mixer, from: u64, to: u64) -> Vec<(u64, PadState, Vec<EventKind>)> {
        (from..to).step_by(TICK_MS as usize).map(|t| { let (s, e) = m.tick(t); (t, s, e) }).collect()
    }

    fn submit(m: &mut Mixer, id: &str, p: Priority, lan: &str, now: u64) -> Result<EventKind, Rejection> {
        m.submit(id, p, &parse(lan).unwrap(), Some(lan), now)
    }

    #[test]
    fn press_lasts_hold_ms_then_done() {
        let mut m = Mixer::new();
        let started = submit(&mut m, "a1", Priority::Plan, "X", 0).unwrap();
        assert!(matches!(&started, EventKind::ActionStarted(e) if e.channels == ["btn:X"] && e.lan.as_deref() == Some("X")));
        let ticks = run(&mut m, 0, 200);
        let pressed: Vec<u64> = ticks.iter().filter(|(_, s, _)| s.pressed(Button::X)).map(|(t, _, _)| *t).collect();
        assert_eq!(pressed, (0..80).step_by(8).collect::<Vec<_>>());
        let done: Vec<u64> = ticks.iter().filter(|(_, _, e)| e.iter().any(|e| matches!(e, EventKind::ActionDone(_)))).map(|(t, _, _)| *t).collect();
        assert_eq!(done, vec![72], "done sull'ultimo tick premuto");
        assert!(m.is_idle());
    }

    #[test]
    fn late_first_tick_does_not_shorten_the_press() {
        let mut m = Mixer::new();
        submit(&mut m, "a1", Priority::Plan, "X:200", 0).unwrap();
        let ticks = run(&mut m, 7, 400);
        let pressed: Vec<u64> = ticks.iter().filter(|(_, s, _)| s.pressed(Button::X)).map(|(t, _, _)| *t).collect();
        assert_eq!((pressed[0], pressed.last().copied()), (7, Some(199)));
        let released = ticks.iter().find(|(t, s, _)| *t > 7 && !s.pressed(Button::X)).unwrap().0;
        assert_eq!(released - 7, 200);
    }

    #[test]
    fn sequence_releases_between_steps() {
        let mut m = Mixer::new();
        submit(&mut m, "a1", Priority::Plan, "X\nX", 0).unwrap();
        let ticks = run(&mut m, 0, 300);
        let edges = ticks.windows(2).filter(|w| !w[0].1.pressed(Button::X) && w[1].1.pressed(Button::X)).count();
        assert_eq!(edges, 1, "due fronti di salita: il primo al tick 0, il secondo dopo la pausa");
        assert!(ticks[0].1.pressed(Button::X));
    }

    #[test]
    fn higher_priority_preempts_only_the_contested_channel() {
        let mut m = Mixer::new();
        submit(&mut m, "plan", Priority::Plan, "[ L 90 1 2000 ; +0 X:1000 ]", 0).unwrap();
        submit(&mut m, "reflex", Priority::Reflex, "X:100", 100).unwrap();
        let (state, events) = m.tick(104);
        assert!(state.pressed(Button::X));
        assert_eq!(state.lx, 32767, "la levetta resta al piano");
        let pre = events.iter().find_map(|e| match e { EventKind::ActionPreempted(a) => Some(a), _ => None }).unwrap();
        assert_eq!((pre.action_id.as_str(), pre.channels.as_slice(), pre.by), ("plan", ["btn:X".to_string()].as_slice(), Some(Priority::Reflex)));
        // Il riflesso finisce: ✕ non torna al piano, che l'ha perso.
        let (state, _) = m.tick(400);
        assert!(!state.pressed(Button::X));
        assert_eq!(state.lx, 32767);
    }

    #[test]
    fn same_priority_newest_wins() {
        let mut m = Mixer::new();
        submit(&mut m, "a", Priority::Plan, "L 0 1 1000", 0).unwrap();
        submit(&mut m, "b", Priority::Plan, "L 180 1 1000", 8).unwrap();
        let (state, _) = m.tick(16);
        assert_eq!(state.ly, 32767, "180° = giù = y positiva");
    }

    #[test]
    fn stick_shapes() {
        assert_eq!(polar_to_axes(0.0, 1.0), (0, -32767));
        assert_eq!(polar_to_axes(90.0, 0.5), (16384, 0));
        let mut m = Mixer::new();
        submit(&mut m, "arc", Priority::Plan, "L 350>10 1 400", 0).unwrap();
        m.tick(0);
        let (s, _) = m.tick(200);
        assert_eq!((s.lx, s.ly), (0, -32767), "a metà dell'arco corto 350→10 si passa da 0°");
        submit(&mut m, "ramp", Priority::Plan, "R 90 0>1 400", 200).unwrap();
        m.tick(200);
        let (s, _) = m.tick(400);
        assert_eq!(s.rx, 16384);
    }

    #[test]
    fn trigger_and_flick() {
        let mut m = Mixer::new();
        submit(&mut m, "t", Priority::Plan, "[ R2 1 100 ; R flick 270 ]", 0).unwrap();
        let (s, _) = m.tick(0);
        assert_eq!((s.r2, s.rx), (255, -32767));
        let (s, _) = m.tick(64);
        assert_eq!((s.r2, s.rx), (255, 0), "il flick è tornato al centro");
    }

    #[test]
    fn stop_cancels_everything_in_one_tick() {
        let mut m = Mixer::new();
        submit(&mut m, "a", Priority::Plan, "L 90 1 5000", 0).unwrap();
        submit(&mut m, "b", Priority::Skill, "X:5000", 0).unwrap();
        m.tick(0);
        let ev = m.stop();
        assert_eq!(ev.len(), 2);
        assert!(ev.iter().all(|e| matches!(e, EventKind::ActionCancelled(_))));
        assert_eq!(m.tick(8).0, PadState::default());
    }

    #[test]
    fn rate_limit_and_forbidden_ps() {
        let mut m = Mixer::new();
        for i in 0..MAX_ACTIONS_PER_S {
            submit(&mut m, &format!("a{i}"), Priority::Plan, "X", i as u64).unwrap();
        }
        let r = submit(&mut m, "troppo", Priority::Plan, "X", 500).unwrap_err();
        assert_eq!(r.safety, Some(SafetyReason::RateLimit));
        assert!(submit(&mut m, "owner", Priority::Owner, "X", 500).is_ok(), "il proprietario non ha tetto");
        assert!(submit(&mut m, "dopo", Priority::Plan, "X", 1001).is_ok(), "la finestra scorre");
        let r = submit(&mut m, "ps", Priority::Plan, "PS:1000", 2000).unwrap_err();
        assert_eq!(r.safety, Some(SafetyReason::ForbiddenInput));
        assert!(submit(&mut m, "ps", Priority::Plan, "PS", 2000).is_ok(), "PS breve va bene");
    }

    #[test]
    fn wait_is_rejected_without_safety() {
        let r = submit(&mut Mixer::new(), "w", Priority::Plan, "wait screen=ps5.home 100", 0).unwrap_err();
        assert_eq!(r.safety, None);
    }

    #[test]
    fn ps_long_is_forbidden_even_in_pieces() {
        for lan in ["[ PS:700 ; +600 PS:700 ]", "[ PS:500 ; +500 PS:500 ]", "[ PS:500 ; +505 PS:500 ]"] {
            let r = submit(&mut Mixer::new(), "ps", Priority::Plan, lan, 0).expect_err(lan);
            assert_eq!(r.safety, Some(SafetyReason::ForbiddenInput), "{lan}");
        }
        assert!(submit(&mut Mixer::new(), "ps", Priority::Plan, "PS:700\nPS:700", 0).is_ok(), "la pausa fra i passi rilascia");
        // Due azioni: la seconda arriva mentre la prima tiene PS, oppure subito dopo il suo `done`.
        for at in [600, 697] {
            let mut m = Mixer::new();
            submit(&mut m, "a", Priority::Plan, "PS:700", 0).unwrap();
            run(&mut m, 0, at);
            let r = submit(&mut m, "b", Priority::Plan, "PS:700", at).expect_err("PS prolungato");
            assert_eq!(r.safety, Some(SafetyReason::ForbiddenInput), "seconda pressione a {at} ms");
            assert!(submit(&mut m, "c", Priority::Plan, "O", at).is_ok(), "gli altri tasti passano");
        }
        let mut m = Mixer::new();
        submit(&mut m, "a", Priority::Plan, "PS:700", 0).unwrap();
        run(&mut m, 0, 760);
        assert!(submit(&mut m, "b", Priority::Plan, "PS:700", 760).is_ok(), "PS era già rilasciato");
    }

    #[test]
    fn a_segment_shorter_than_a_tick_is_still_pressed() {
        // X da 121 a 126 ms: fra i tick 120 e 128.
        let mut m = Mixer::new();
        submit(&mut m, "a", Priority::Plan, "O:81\nX:5", 0).unwrap();
        let ticks = run(&mut m, 0, 300);
        assert_eq!(ticks.iter().filter(|(_, s, _)| s.pressed(Button::X)).count(), 1);
        // Un tick in ritardo di 60 ms salta tutto il secondo passo (120-140 ms): parte da lì e dura i suoi 20 ms.
        let mut m = Mixer::new();
        submit(&mut m, "a", Priority::Plan, "O\nX:20", 0).unwrap();
        run(&mut m, 0, 100);
        assert!(m.tick(160).0.pressed(Button::X));
        assert!(m.tick(168).0.pressed(Button::X));
        assert!(!m.tick(180).0.pressed(Button::X));
        assert!(m.is_idle());
    }

    /// Istanti di tick come li dà `mixer_loop` (scadenza `max(precedente + 8, adesso)`), con il
    /// risveglio di ogni tick in ritardo di quanto dice `late`, a turno.
    fn delayed_ticks(late: &[u64], until: u64) -> Vec<u64> {
        let (mut deadline, mut now, mut out) = (0, 0, Vec::new());
        for l in late.iter().cycle() {
            deadline = (deadline + TICK_MS).max(now);
            now = deadline + l;
            if now >= until {
                break;
            }
            out.push(now);
        }
        out
    }

    /// Durata di ogni pressione di X: dal primo tick che la emette al primo che la rilascia.
    fn x_presses(lan: &str, ticks: &[u64]) -> Vec<u64> {
        let mut m = Mixer::new();
        submit(&mut m, "a", Priority::Plan, lan, 0).unwrap();
        let (mut down, mut out) = (None, Vec::new());
        for &t in ticks {
            match (m.tick(t).0.pressed(Button::X), down) {
                (true, None) => down = Some(t),
                (false, Some(d)) => {
                    out.push(t - d);
                    down = None;
                }
                _ => {}
            }
        }
        assert!(down.is_none() && m.is_idle(), "{lan}: rimasta premuta con {ticks:?}");
        out
    }

    #[test]
    fn a_press_is_never_shorter_than_asked_however_late_the_ticks_are() {
        // Primo tick a 3 ms, poi quello di 192 arriva a 197 e il seguente torna sulla griglia, 3 ms dopo.
        let ticks: Vec<u64> = [3].into_iter().chain((8..192).step_by(8)).chain([197, 200, 208, 216, 224]).collect();
        assert!(x_presses("X:200", &ticks)[0] >= 200, "tick in ritardo di 5 ms");
        // Ritardi più lunghi di un tick e vari di fila, in ogni fase rispetto alla pressione.
        let late = [0, 3, 7, 5, 0, 30, 1, 0, 6, 6, 6, 12, 2, 0, 0, 9, 4, 61, 7, 0, 5];
        for phase in 0..late.len() {
            let mut pattern = late.to_vec();
            pattern.rotate_left(phase);
            let ticks = delayed_ticks(&pattern, 3000);
            for (lan, asked) in [("X:200", &[200][..]), ("X:5", &[5]), ("O\nX:200", &[200]), ("O:81\nX:99\nO\nX:50", &[99, 50])] {
                let held = x_presses(lan, &ticks);
                assert_eq!(held.len(), asked.len(), "{lan}, fase {phase}: {held:?}");
                assert!(held.iter().zip(asked).all(|(h, a)| h >= a), "{lan}, fase {phase}: {held:?}");
            }
        }
        // Senza ritardi la durata resta quella chiesta, a meno di un tick.
        let ticks = delayed_ticks(&[0], 1000);
        for (lan, asked) in [("X:200", 200), ("X:199", 199), ("O:81\nX:99", 99)] {
            let held = x_presses(lan, &ticks)[0];
            assert!((asked..asked + TICK_MS).contains(&held), "{lan}: {held}");
        }
    }

    #[test]
    fn a_tick_later_than_the_gap_still_releases_between_two_presses() {
        // Il tick salta tutta la pausa di 40 ms: senza un rilascio visto dal pad due ✕ diventano una pressione sola.
        for lan in ["X\nX", "[ X ; +120 X ]"] {
            for late in [41, 60, 200] {
                let ticks: Vec<u64> = (0..80).step_by(8).chain((79 + late..900).step_by(8)).collect();
                let held = x_presses(lan, &ticks);
                assert_eq!(held.len(), 2, "{lan}, ritardo {late}: pressioni {held:?}");
                assert!(held[1] >= 80, "{lan}, ritardo {late}: {held:?}");
            }
        }
        // Ritardi di ogni taglia in ogni fase: il numero di pressioni e le durate restano quelle chieste.
        let late = [0, 45, 0, 3, 90, 0, 0, 41, 7, 130, 0, 38, 0, 0, 39, 1, 200, 0, 5];
        for phase in 0..late.len() {
            let mut pattern = late.to_vec();
            pattern.rotate_left(phase);
            let held = x_presses("X\nX:5\nX:120\nO\nX:33", &delayed_ticks(&pattern, 6000));
            assert!(held.len() == 4 && held.iter().zip([80, 5, 120, 33]).all(|(h, a)| *h >= a), "fase {phase}: {held:?}");
        }
        // Due tenute che si toccano apposta restano una sola: nessuna pausa era stata chiesta.
        let ticks: Vec<u64> = (0..80).step_by(8).chain((140..900).step_by(8)).collect();
        assert_eq!(x_presses("[ X:80 ; +80 X:200 ]", &ticks).len(), 1);
    }

    #[test]
    fn late_ticks_never_join_presses_into_a_long_ps() {
        let longest = |m: &mut Mixer, ticks: &mut dyn Iterator<Item = u64>| {
            let (mut down, mut max) = (None, 0);
            for t in ticks {
                if m.tick(t).0.pressed(Button::PS) {
                    max = max.max(t - *down.get_or_insert(t));
                } else {
                    down = None;
                }
            }
            max
        };
        // Stessa azione: il tick salta la pausa.
        let mut m = Mixer::new();
        submit(&mut m, "a", Priority::Plan, "PS:700\nPS:700", 0).unwrap();
        let held = longest(&mut m, &mut (0..700).step_by(8).chain((745..2000).step_by(8)));
        assert!(held < u64::from(PS_LONG_MS), "una azione: PS tenuto {held} ms");
        // Due azioni: il ritardo sposta la prima, già in corso, contro la seconda, non ancora partita.
        let mut m = Mixer::new();
        submit(&mut m, "a", Priority::Plan, "O:20\nPS:700", 0).unwrap();
        submit(&mut m, "b", Priority::Plan, "[ +808 PS:700 ]", 0).unwrap();
        let held = longest(&mut m, &mut (0..56).step_by(8).chain((160..3000).step_by(8)));
        assert!(held < u64::from(PS_LONG_MS), "due azioni: PS tenuto {held} ms");
    }
}
