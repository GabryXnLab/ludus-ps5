//! Motore dei riflessi v1 (ARCHITETTURA §6, traccia D DB.5): puro e deterministico, il tempo lo passa il chiamante.
//!
//! Semantica:
//! - ogni nodo dell'albero filtra il proprio valore con l'isteresi: si accende dopo `hold_frames` valutazioni vere di
//!   fila e `stable_ms` di verità continua, si spegne dopo `release_frames` valutazioni false (predefiniti 1, 0, 1);
//! - una regola si valuta solo sugli ingressi da cui dipende (audio, frame, schermata, evento): per una regola di soli
//!   colori una valutazione è un frame; `audio` ed `event` sono impulsi, veri solo nella valutazione che li porta e
//!   seguiti da una valutazione di assestamento (che conta come una in più per `hold_frames`/`release_frames`);
//! - la regola scatta sul fronte di salita della radice: dopo uno scatto si riarma solo quando la radice si spegne. Se il
//!   cooldown blocca, la regola resta armata e scatta alla prima valutazione utile con la radice ancora accesa;
//! - un ttl scaduto, `max_fires` raggiunto o più di `rate_limit.count` scatti in `per_ms` sospendono la regola
//!   (`Outcome::Suspended`, una volta sola): niente più scatti finché non la si ricarica.
//!
//! `template`, `hash` e `ocr` (F3.3) non sono ancora supportati: `add` li rifiuta.

use std::collections::VecDeque;

use ludus_proto::event::{Priority, SuspendReason};
use ludus_proto::lan::{self, Action, Button};
use ludus_sense::sound::{Matcher, SoundParams};

use crate::cross::Cross;
use crate::rule::{Condition, Do, Hysteresis, Leaf, Roi, Rule};
use crate::taught::{self, Taught};

/// Tolleranza per canale di una condizione `color` senza `tolerance`.
pub const DEFAULT_TOLERANCE: u8 = 16;
/// Durata massima del `do` di una regola di assistenza (K3).
pub const ASSIST_MAX_MS: u32 = 1000;
/// Pausa che il mixer mette fra i passi di una sequenza (`ludus_pad::STEP_GAP_MS`): conta nella durata del `do`.
pub const STEP_GAP_MS: u32 = 40;
/// Quota di pixel campionati richiesta senza `min_share`.
const DEFAULT_MIN_SHARE: f64 = 0.5;
/// Circa tanti pixel campionati per roi di colore.
const COLOR_SAMPLES: u32 = 4096;
/// Sotto la metà si cerca un lampo piccolo, che fra campioni radi passerebbe: sulla roi intera di un 1920×1080
/// il passo scende da 23 a 6 px.
const SMALL_SHARE_SAMPLES: u32 = 65536;

const AUDIO: u8 = 1;
const FRAME: u8 = 2;
const SCREEN: u8 = 4;
const EVENT: u8 = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Fire {
    pub rule: String,
    pub t_ms: u64,
    /// Scatti della regola compreso questo.
    pub count: u32,
    pub act: Do,
    /// L'azione già analizzata se `act` è testo LAN.
    pub lan: Option<Action>,
    pub priority: Priority,
    /// Il gruppo della regola: chi preme annulla lo scatto precedente dello stesso gruppo.
    pub group: Option<String>,
    pub wake_agent: bool,
    /// Se lo scatto viene da un suono: stima dei ms fra l'inizio del suono e `t_ms` (da `sound::Hit`).
    pub signal_ago_ms: Option<f32>,
    /// La regola guarda lo schermo (`screen`, `color`) e a farla scattare non è stato un suono.
    pub visual: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Fired(Fire),
    Suspended { rule: String, t_ms: u64, reason: SuspendReason },
}

/// Campione audio risolto per nome (`<scope>/sounds/<nome>.wav` + sidecar): PCM mono 48 kHz e parametri.
pub type SoundResolver<'a> = dyn FnMut(&str) -> Result<(Vec<i16>, SoundParams), String> + 'a;

enum Node {
    Leaf(usize),
    All(Vec<usize>),
    Any(Vec<usize>),
    Not(usize),
}

#[derive(Default)]
struct Filter {
    hyst: Hysteresis,
    on: bool,
    true_run: u32,
    false_run: u32,
    since: Option<u64>,
}

impl Filter {
    fn step(&mut self, raw: bool, t_ms: u64) -> bool {
        if raw {
            self.false_run = 0;
            self.true_run = self.true_run.saturating_add(1);
            let since = *self.since.get_or_insert(t_ms);
            if !self.on
                && self.true_run >= self.hyst.hold_frames.unwrap_or(1)
                && t_ms.saturating_sub(since) >= self.hyst.stable_ms.unwrap_or(0)
            {
                self.on = true;
            }
        } else {
            self.true_run = 0;
            self.since = None;
            self.false_run = self.false_run.saturating_add(1);
            if self.on && self.false_run >= self.hyst.release_frames.unwrap_or(1) {
                self.on = false;
            }
        }
        self.on
    }
}

enum LeafRt {
    Color { rgb: [u8; 3], roi: Roi, tol: u8, min_share: f64 },
    RedCross(Box<Cross>),
    Audio(Box<Matcher>),
    Screen { pattern: String, negate: bool },
    Event(String),
    Fired { rule: String, within_ms: u64 },
}

struct Slot {
    rule: Rule,
    lan: Option<Action>,
    nodes: Vec<(Node, Filter)>,
    leaves: Vec<LeafRt>,
    values: Vec<bool>,
    deps: u8,
    loaded_ms: u64,
    fires: u32,
    last_fire: Option<u64>,
    recent: VecDeque<u64>,
    /// Radice accesa e non ancora scattata da quando si è accesa.
    pending: bool,
    suspended: Option<SuspendReason>,
    signal_ago: Option<f32>,
    /// Spenta da `set_enabled`: resta caricata ma non valuta né scatta.
    enabled: bool,
    taught: Option<Taught>,
}

#[derive(Default)]
pub struct Engine {
    slots: Vec<Slot>,
    screen: Option<String>,
}

impl Engine {
    pub fn new() -> Engine {
        Engine::default()
    }

    /// Carica una regola al tempo `t_ms` (da qui parte il suo ttl). Errore su id doppio, condizioni non supportate,
    /// LAN non valida, `do` di un'assistenza oltre K3 (solo tasti e grilletti, niente PS, ≤ 1 s) o campione mancante.
    pub fn add(&mut self, rule: Rule, t_ms: u64, sounds: &mut SoundResolver) -> Result<(), String> {
        if self.slots.iter().any(|s| s.rule.id == rule.id) {
            return Err(format!("regola «{}» già caricata", rule.id));
        }
        let lan = match &rule.act {
            Do::Lan(text) => Some(lan::parse(text).map_err(|e| format!("{}: do «{text}»: {e}", rule.id))?),
            _ => None,
        };
        if rule.assist {
            let ms = assist_ms(lan.as_ref().unwrap()).map_err(|e| format!("{}: assistenza: {e}", rule.id))?;
            if ms > ASSIST_MAX_MS {
                return Err(format!("{}: assistenza: il do dura {ms} ms, al più {ASSIST_MAX_MS}", rule.id));
            }
        }
        let (mut nodes, mut leaves, mut deps) = (Vec::new(), Vec::new(), 0u8);
        build(&rule.when, &mut nodes, &mut leaves, &mut deps, sounds).map_err(|e| format!("{}: {e}", rule.id))?;
        if deps == 0 {
            return Err(format!("{}: `fired` da sola non fa scattare niente: serve un altro segnale", rule.id));
        }
        let values = leaves.iter().map(|l| screen_value(l, self.screen.as_deref())).collect();
        self.slots.push(Slot {
            rule,
            lan,
            nodes,
            leaves,
            values,
            deps,
            loaded_ms: t_ms,
            fires: 0,
            last_fire: None,
            recent: VecDeque::new(),
            pending: false,
            suspended: None,
            signal_ago: None,
            enabled: true,
            taught: None,
        });
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let n = self.slots.len();
        self.slots.retain(|s| s.rule.id != id);
        self.slots.len() != n
    }

    pub fn rules(&self) -> impl Iterator<Item = &Rule> {
        self.slots.iter().map(|s| &s.rule)
    }

    pub fn fires(&self, id: &str) -> Option<u32> {
        self.slot(id).map(|s| s.fires)
    }

    /// Abilita o disabilita una regola caricata (non tocca contatori né sospensione); `false` se l'id non c'è.
    /// Riabilitata, riparte da zero con isteresi e fronte: ciò che aveva visto prima di spegnersi non vale più (la
    /// schermata, che il motore segue anche a regola spenta, sì).
    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> bool {
        match self.slots.iter_mut().find(|s| s.rule.id == id) {
            Some(s) => {
                if enabled && !s.enabled {
                    rearm(s);
                }
                s.enabled = enabled;
                true
            }
            None => false,
        }
    }

    pub fn enabled(&self, id: &str) -> Option<bool> {
        self.slot(id).map(|s| s.enabled)
    }

    pub fn suspended(&self, id: &str) -> Option<SuspendReason> {
        self.slot(id).and_then(|s| s.suspended)
    }

    /// Toglie la sospensione per troppi scatti e ne azzera i conti (un ttl scaduto resta scaduto); `true` se c'era.
    pub fn resume(&mut self, id: &str) -> bool {
        match self.slots.iter_mut().find(|s| s.rule.id == id) {
            Some(s) if s.suspended.is_some_and(|r| r != SuspendReason::Ttl) => {
                s.suspended = None;
                s.fires = 0;
                s.recent.clear();
                rearm(s);
                true
            }
            _ => false,
        }
    }

    /// Da adesso la regola preme a questi ms dall'inizio del suono, nel gruppo `taught::GROUP`; `None` torna al `do`
    /// scritto. Conti, isteresi e sospensione restano; su errore non cambia niente.
    pub fn teach(&mut self, id: &str, times: Option<&[u32]>) -> Result<(), String> {
        let s = self.slots.iter_mut().find(|s| s.rule.id == id).ok_or_else(|| format!("regola «{id}» non caricata"))?;
        s.taught = times.map(|t| Taught::new(s.lan.as_ref(), t)).transpose().map_err(|e| format!("{id}: {e}"))?;
        Ok(())
    }

    /// La condizione della regola è accesa adesso, che scatti o no.
    pub fn lit(&self, id: &str) -> Option<bool> {
        self.slot(id).map(|s| s.nodes.last().is_some_and(|(_, f)| f.on))
    }

    fn slot(&self, id: &str) -> Option<&Slot> {
        self.slots.iter().find(|s| s.rule.id == id)
    }

    /// Un blocco PCM (s16 interleaved a `ludus_sense::audio::CHANNELS` canali) che finisce a `t_ms`.
    pub fn on_audio(&mut self, t_ms: u64, pcm: &[i16]) -> Vec<Outcome> {
        self.run(t_ms, AUDIO, |slot| {
            let mut ago: Option<f32> = None;
            for (l, v) in slot.leaves.iter_mut().zip(slot.values.iter_mut()) {
                if let LeafRt::Audio(m) = l {
                    let hit = m.push(pcm);
                    *v = hit.is_some();
                    if let Some(h) = hit {
                        ago = Some(ago.map_or(h.onset_ago_ms, |a| a.max(h.onset_ago_ms)));
                    }
                }
            }
            slot.signal_ago = ago;
        })
    }

    /// Un frame BGRx `width`×`height` (le roi sono nel frame logico 1280×720 e si scalano).
    pub fn on_frame(&mut self, t_ms: u64, width: u32, height: u32, bgrx: &[u8]) -> Vec<Outcome> {
        self.run(t_ms, FRAME, |slot| {
            for (l, v) in slot.leaves.iter_mut().zip(slot.values.iter_mut()) {
                match l {
                    LeafRt::Color { rgb, roi, tol, min_share } => *v = color_match(width, height, bgrx, *roi, *rgb, *tol, *min_share),
                    LeafRt::RedCross(c) => *v = c.matches(width, height, bgrx),
                    _ => {}
                }
            }
        })
    }

    /// Schermata corrente (`None` = sconosciuta).
    pub fn on_screen(&mut self, t_ms: u64, screen: Option<&str>) -> Vec<Outcome> {
        match screen {
            Some(new) => {
                let cur = self.screen.get_or_insert_default();
                cur.clear();
                cur.push_str(new);
            }
            None => self.screen = None,
        }
        // anche le regole spente: al riarmo devono sapere dove si è
        for slot in &mut self.slots {
            for (l, v) in slot.leaves.iter().zip(slot.values.iter_mut()) {
                if matches!(l, LeafRt::Screen { .. }) {
                    *v = screen_value(l, screen);
                }
            }
        }
        self.run(t_ms, SCREEN, |_| {})
    }

    /// Un evento del demone come `tipo[:dettaglio]` (es. `goal.failed:stuck`). Una condizione senza dettaglio vale
    /// per ogni dettaglio.
    pub fn on_event(&mut self, t_ms: u64, event: &str) -> Vec<Outcome> {
        self.run(t_ms, EVENT, |slot| {
            for (l, v) in slot.leaves.iter().zip(slot.values.iter_mut()) {
                if let LeafRt::Event(p) = l {
                    *v = event == p || event.strip_prefix(p.as_str()).is_some_and(|r| r.starts_with(':'));
                }
            }
        })
    }

    /// Solo le scadenze dei ttl, per chi non ha ingressi da passare.
    pub fn tick(&mut self, t_ms: u64) -> Vec<Outcome> {
        let mut out = Vec::new();
        for s in &mut self.slots {
            expire(s, t_ms, &mut out);
        }
        out
    }

    /// Le condizioni `fired`, prima di valutare le regole: due regole sullo stesso segnale non si vedono a vicenda,
    /// quindi l'ordine in cui sono caricate non conta.
    fn look_back(&mut self, t_ms: u64) {
        for i in 0..self.slots.len() {
            for j in 0..self.slots[i].leaves.len() {
                if let LeafRt::Fired { rule, within_ms } = &self.slots[i].leaves[j] {
                    let recent = self.slot(rule).and_then(|s| s.last_fire).is_some_and(|f| t_ms.saturating_sub(f) < *within_ms);
                    self.slots[i].values[j] = recent;
                }
            }
        }
    }

    /// Gli id nominati da una condizione `fired` che non sono caricati: con un refuso la condizione sarebbe sempre falsa.
    pub fn unknown_fired(&self) -> Vec<&str> {
        let named = self.slots.iter().flat_map(|s| &s.leaves).filter_map(|l| if let LeafRt::Fired { rule, .. } = l { Some(rule.as_str()) } else { None });
        named.filter(|id| self.slot(id).is_none()).collect()
    }

    fn run(&mut self, t_ms: u64, source: u8, mut feed: impl FnMut(&mut Slot)) -> Vec<Outcome> {
        let mut out = Vec::new();
        self.look_back(t_ms);
        for s in &mut self.slots {
            if !s.enabled || s.deps & source == 0 || expire(s, t_ms, &mut out) {
                continue;
            }
            feed(s);
            let root = evaluate(s, t_ms);
            if root {
                attempt(s, t_ms, source, &mut out);
            } else {
                s.pending = false;
            }
            // impulsi: valgono solo per questa valutazione; se ce n'era uno, una valutazione di assestamento lo spegne
            // perché il prossimo sia un fronte nuovo
            let mut pulse = false;
            for (l, v) in s.leaves.iter().zip(s.values.iter_mut()) {
                if matches!(l, LeafRt::Audio(_) | LeafRt::Event(_)) {
                    pulse |= *v;
                    *v = false;
                }
            }
            if pulse && !evaluate(s, t_ms) {
                s.pending = false;
            }
            // il ritardo del suono vale solo per gli scatti di questo blocco, non per quelli di un frame successivo
            s.signal_ago = None;
        }
        out
    }
}

/// Dimentica isteresi, fronte, colori e audio visti: la regola torna come appena caricata (contatori e sospensione restano).
fn rearm(s: &mut Slot) {
    s.pending = false;
    for (_, f) in &mut s.nodes {
        *f = Filter { hyst: f.hyst, ..Filter::default() };
    }
    for (l, v) in s.leaves.iter_mut().zip(s.values.iter_mut()) {
        match l {
            LeafRt::Color { .. } | LeafRt::RedCross(_) => *v = false,
            LeafRt::Audio(m) => m.reset(),
            _ => {}
        }
    }
}

/// Valuta l'albero; ritorna il valore filtrato della radice e tiene `pending` sul fronte di salita.
fn evaluate(s: &mut Slot, t_ms: u64) -> bool {
    let was_on = s.nodes.last().is_some_and(|(_, f)| f.on);
    // i figli vengono prima dei genitori: il valore filtrato di un nodo è il suo `Filter::on`, senza allocare
    let mut on = false;
    for i in 0..s.nodes.len() {
        let (done, rest) = s.nodes.split_at_mut(i);
        let (node, filter) = &mut rest[0];
        let raw = match node {
            Node::Leaf(l) => s.values[*l],
            Node::All(c) => c.iter().all(|&j| done[j].1.on),
            Node::Any(c) => c.iter().any(|&j| done[j].1.on),
            Node::Not(j) => !done[*j].1.on,
        };
        on = filter.step(raw, t_ms);
    }
    if on && !was_on {
        s.pending = true;
    }
    on
}

fn attempt(s: &mut Slot, t_ms: u64, source: u8, out: &mut Vec<Outcome>) {
    if !s.pending || s.suspended.is_some() {
        return;
    }
    let r = &s.rule;
    if let (Some(cd), Some(last)) = (r.cooldown_ms, s.last_fire) {
        if t_ms.saturating_sub(last) < cd {
            return;
        }
    }
    if let Some(rl) = r.rate_limit {
        while s.recent.front().is_some_and(|&f| t_ms.saturating_sub(f) >= rl.per_ms) {
            s.recent.pop_front();
        }
        if s.recent.len() as u32 >= rl.count {
            suspend(s, t_ms, SuspendReason::Burst, out);
            return;
        }
    }
    s.fires += 1;
    s.last_fire = Some(t_ms);
    if s.rule.rate_limit.is_some() {
        s.recent.push_back(t_ms);
    }
    s.pending = false;
    let (act, lan, group) = match &s.taught {
        Some(t) => {
            let (action, text) = t.action(s.signal_ago.unwrap_or(0.0));
            (Do::Lan(text), Some(action), Some(taught::GROUP.to_string()))
        }
        None => (s.rule.act.clone(), s.lan.clone(), s.rule.group.clone()),
    };
    out.push(Outcome::Fired(Fire {
        rule: s.rule.id.clone(),
        t_ms,
        count: s.fires,
        act,
        lan,
        priority: s.rule.priority,
        group,
        wake_agent: s.rule.wake_agent,
        signal_ago_ms: s.signal_ago,
        visual: source != AUDIO && s.deps & (FRAME | SCREEN) != 0,
    }));
    if s.rule.max_fires.is_some_and(|m| s.fires >= m) {
        suspend(s, t_ms, SuspendReason::MaxFires, out);
    }
}

/// `true` se la regola è (o diventa ora) sospesa.
fn expire(s: &mut Slot, t_ms: u64, out: &mut Vec<Outcome>) -> bool {
    if s.suspended.is_none() && s.rule.ttl_s.is_some_and(|ttl| t_ms >= s.loaded_ms.saturating_add(ttl.saturating_mul(1000))) {
        suspend(s, t_ms, SuspendReason::Ttl, out);
    }
    s.suspended.is_some()
}

fn suspend(s: &mut Slot, t_ms: u64, reason: SuspendReason, out: &mut Vec<Outcome>) {
    s.suspended = Some(reason);
    s.pending = false;
    out.push(Outcome::Suspended { rule: s.rule.id.clone(), t_ms, reason });
}

fn build(c: &Condition, nodes: &mut Vec<(Node, Filter)>, leaves: &mut Vec<LeafRt>, deps: &mut u8, sounds: &mut SoundResolver) -> Result<usize, String> {
    let (node, hyst) = match c {
        Condition::Leaf(leaf, h) => {
            let (rt, dep) = match leaf {
                Leaf::Color { rgb, roi, tolerance, min_share } => {
                    let (tol, min_share) = (tolerance.unwrap_or(DEFAULT_TOLERANCE), min_share.unwrap_or(DEFAULT_MIN_SHARE));
                    (LeafRt::Color { rgb: *rgb, roi: *roi, tol, min_share }, FRAME)
                }
                Leaf::RedCross { at, roi, threshold, tilt } => (LeafRt::RedCross(Box::new(Cross::new(*at, *roi, *threshold, *tilt))), FRAME),
                Leaf::Audio { sample, threshold } => {
                    let (pcm, mut params) = sounds(sample).map_err(|e| format!("campione «{sample}»: {e}"))?;
                    if let Some(t) = threshold {
                        params.threshold = *t as f32;
                    }
                    // come `sound.schema.json`: una soglia NaN o negativa scatterebbe su qualunque suono
                    if !(0.0..=1.0).contains(&params.threshold) {
                        return Err(format!("campione «{sample}»: soglia {} fuori da [0, 1]", params.threshold));
                    }
                    let m = Matcher::new(&pcm, params).map_err(|e| format!("campione «{sample}»: {e}"))?;
                    (LeafRt::Audio(Box::new(m)), AUDIO)
                }
                Leaf::Screen { pattern, negate } => (LeafRt::Screen { pattern: pattern.clone(), negate: *negate }, SCREEN),
                Leaf::Event(e) => (LeafRt::Event(e.clone()), EVENT),
                Leaf::Fired { rule, within_ms } => (LeafRt::Fired { rule: rule.clone(), within_ms: *within_ms }, 0),
                Leaf::Template { .. } | Leaf::Hash { .. } | Leaf::Ocr { .. } => {
                    return Err("condizioni template/hash/ocr non ancora supportate (F3.3)".into());
                }
            };
            *deps |= dep;
            leaves.push(rt);
            (Node::Leaf(leaves.len() - 1), *h)
        }
        Condition::All(cs, h) | Condition::Any(cs, h) => {
            let kids = cs.iter().map(|c| build(c, nodes, leaves, deps, sounds)).collect::<Result<Vec<_>, _>>()?;
            (if matches!(c, Condition::All(..)) { Node::All(kids) } else { Node::Any(kids) }, *h)
        }
        Condition::Not(inner) => (Node::Not(build(inner, nodes, leaves, deps, sounds)?), Hysteresis::default()),
    };
    nodes.push((node, Filter { hyst, ..Filter::default() }));
    Ok(nodes.len() - 1)
}

fn screen_value(l: &LeafRt, screen: Option<&str>) -> bool {
    match l {
        LeafRt::Screen { pattern, negate } => screen.is_some_and(|s| glob(pattern, s)) != *negate,
        _ => false,
    }
}

/// `*` vale qualunque sequenza (anche vuota). Ogni pezzo fra due `*` si prende alla prima occorrenza: lascia più
/// testo ai seguenti, quindi non serve tornare indietro.
fn glob(pattern: &str, s: &str) -> bool {
    let Some((head, tail)) = pattern.split_once('*') else { return pattern == s };
    let Some(mut rest) = s.strip_prefix(head) else { return false };
    let (middle, last) = tail.rsplit_once('*').unwrap_or(("", tail));
    for part in middle.split('*') {
        let Some(i) = rest.find(part) else { return false };
        rest = &rest[i + part.len()..];
    }
    rest.ends_with(last)
}

/// Almeno la quota `min_share` dei pixel (campionati) della roi entro `tol` per canale da `rgb`.
fn color_match(width: u32, height: u32, bgrx: &[u8], roi: Roi, rgb: [u8; 3], tol: u8, min_share: f64) -> bool {
    if width == 0 || height == 0 || (bgrx.len() as u64 / 4) < width as u64 * height as u64 {
        return false;
    }
    let sx = |x: u32| (x as u64 * width as u64 / 1280) as u32;
    let sy = |y: u32| (y as u64 * height as u64 / 720) as u32;
    let (x0, y0) = (sx(roi[0]), sy(roi[1]));
    let (x1, y1) = (sx((roi[0] + roi[2]).min(1280)).max(x0 + 1).min(width), sy((roi[1] + roi[3]).min(720)).max(y0 + 1).min(height));
    let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
    if w == 0 || h == 0 {
        return false;
    }
    let samples = if min_share < DEFAULT_MIN_SHARE { SMALL_SHARE_SAMPLES } else { COLOR_SAMPLES };
    let step = ((w as u64 * h as u64 / samples as u64) as f64).sqrt().ceil().max(1.0) as u32;
    let (mut hits, mut total) = (0u32, 0u32);
    for y in (y0..y1).step_by(step as usize) {
        for x in (x0..x1).step_by(step as usize) {
            let i = (y as usize * width as usize + x as usize) * 4;
            let px = [bgrx[i + 2], bgrx[i + 1], bgrx[i]];
            total += 1;
            if px.iter().zip(rgb).all(|(&a, b)| a.abs_diff(b) <= tol) {
                hits += 1;
            }
        }
    }
    f64::from(hits) / f64::from(total) >= min_share
}

/// Durata del `do` di un'assistenza; errore se esce da K3 (levette, attese, PS).
fn assist_ms(a: &Action) -> Result<u32, String> {
    Ok(match a {
        Action::Press { button: Button::PS, .. } => return Err("niente PS".into()),
        Action::Press { hold_ms, .. } => *hold_ms,
        Action::Trigger { ms, .. } => *ms,
        Action::Stick { .. } => return Err("niente levette".into()),
        Action::Wait { .. } => return Err("niente wait".into()),
        Action::Sequence { steps } => {
            let gaps = STEP_GAP_MS.saturating_mul(steps.len().saturating_sub(1) as u32);
            steps.iter().try_fold(gaps, |tot, s| Ok::<_, String>(tot.saturating_add(assist_ms(s)?)))?
        }
        Action::Parallel { tracks } => {
            tracks.iter().map(|t| Ok(t.at_ms.saturating_add(assist_ms(&t.action)?))).collect::<Result<Vec<u32>, String>>()?.into_iter().max().unwrap_or(0)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_matches_any_sequence() {
        for (pattern, s, want) in [
            ("game.hsr", "game.hsr", true),
            ("game.hsr", "game.hsr2", false),
            ("game.*", "game.", true),
            ("game.*", "game.hsr.menu", true),
            ("game.*", "ps5.home", false),
            ("a*a", "a", false),
            ("a*a", "aa", true),
            ("a*bc*c", "abc", false),
            ("a*bc*c", "abcbc", true),
            ("a**b", "ab", true),
            ("*menu*", "game.è.menu", true),
            ("a*b*ab", "abab", true),
            ("a*b*ab", "aab", false),
        ] {
            assert_eq!(glob(pattern, s), want, "{pattern} su {s}");
        }
    }

    #[test]
    fn glob_with_many_stars_ends() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(glob(&format!("{}b", "a*".repeat(20)), &"a".repeat(64))));
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(10)), Ok(false), "tempo esponenziale nel numero di `*`");
    }

    #[test]
    fn fires_history_is_kept_only_for_the_rate_limit() {
        let mut none = |_: &str| Err(String::new());
        let mut e = Engine::new();
        let rule = r#"{"id":"r","owner":"system","scope":"ps5","when":{"event":"x"},"do":{"emit":"y"}}"#;
        e.add(Rule::parse(rule).unwrap(), 0, &mut none).unwrap();
        for t in 0..1000 {
            assert_eq!(e.on_event(t, "x").len(), 1);
        }
        assert_eq!(e.slots[0].recent.len(), 0, "senza rate_limit la storia degli scatti cresce per sempre");
    }
}
