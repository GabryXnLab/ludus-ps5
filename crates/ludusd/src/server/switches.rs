//! Interruttori dell'assistenza sul demone vivo: accendono le regole quando si gioca a quel gioco, le fermano quando no
//! e dicono perché. Un giro ogni `POLL`; lo spegnimento chiesto da qualcuno non lo aspetta.
//! Ordine dei lock: `switches` prima di ogni altro, e mai da chi ne ha già uno.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use ludus_proto::assist::{AssistAction, GameSwitches, Switch, SwitchReason, SwitchState};
use ludus_proto::command::Mode;
use ludus_proto::event::SuspendReason;
use ludus_proto::{EventKind, Reply, StreamState};
use ludus_reflex::Engine;

use crate::learned::Learned;
use crate::switches::{self, Actions, Choices, Kit};
use super::Daemon;

const POLL: Duration = Duration::from_millis(100);
/// Immagini o suoni fermi da tanto = ingresso perso.
const INPUT_LOST_MS: u64 = 2000;
/// Uno stream giù più a lungo può tornare su un altro gioco.
const GAME_KNOWN_MS: u64 = 120_000;
/// Pausa di una regola che ha sparato a raffica.
const REARM_MS: u64 = 10_000;

pub(super) struct Switches {
    pub(super) kits: BTreeMap<String, Kit>,
    path: PathBuf,
    on: Result<Choices, String>,
    /// Il gioco in corso: l'ultimo riconosciuto, o quello di cui si è acceso un interruttore.
    pub(super) game: Option<String>,
    down_since: Option<u64>,
    stopped: bool,
    fault: Option<String>,
    battle: Option<(Engine, String)>,
    last_frame: Option<u64>,
    /// Regole sospese e da quando.
    resting: BTreeMap<String, u64>,
    /// Il piano già dato a questo motore, accettato o no; `None` = motore nuovo.
    pub(super) given: Option<Option<Arc<Learned>>>,
    /// Il piano che le regole usano davvero.
    pub(super) taught: Option<Arc<Learned>>,
}

impl Switches {
    fn chosen(&self, game: &str) -> Actions {
        self.on.as_ref().ok().and_then(|c| c.get(game)).cloned().unwrap_or_default()
    }
}

/// `game.zzz` da `game.zzz.menu`.
fn game_of(screen: &str) -> Option<String> {
    let name = screen.strip_prefix("game.")?.split('.').next()?;
    Some(format!("game.{name}"))
}

impl Daemon {
    /// Giochi in `ws`, scelte salvate in `path`. Dopo un riavvio si riparte in pausa finché non si sa che gioco è.
    pub fn attach_switches(self: &Arc<Self>, ws: &Path, path: PathBuf) {
        self.load_switches(ws, path);
        let weak = Arc::downgrade(self);
        thread::spawn(move || {
            while let Some(d) = weak.upgrade() {
                d.switches_poll(d.now_ms());
                drop(d);
                thread::sleep(POLL);
            }
        });
    }

    fn load_switches(&self, ws: &Path, path: PathBuf) {
        let on = switches::read(&path);
        if let Err(e) = &on {
            eprintln!("ludusd: interruttori: {e}");
        }
        *self.switches.lock().unwrap() = Some(Switches {
            kits: switches::kits(ws), path, on, game: None, down_since: None, stopped: false, fault: None, battle: None, last_frame: None, resting: BTreeMap::new(), given: None, taught: None,
        });
    }

    pub(super) fn assist_set(&self, id: u64, game: &str, action: AssistAction, on: bool) -> Reply {
        let now = self.now_ms();
        let mut slot = self.switches.lock().unwrap();
        let Some(s) = slot.as_mut() else { return Reply::err(id, "interruttori non disponibili") };
        let Some(kit) = s.kits.get(game) else { return Reply::err(id, format!("{game}: nessuna regola di assistenza")) };
        if on && !kit.has(action) {
            return Reply::err(id, format!("{game}: nessuna regola per quest'azione"));
        }
        let mut choices = match &s.on {
            Ok(c) => c.clone(),
            Err(e) => return Reply::err(id, e.clone()),
        };
        let set = choices.entry(game.into()).or_default();
        if on { set.insert(action) } else { set.remove(&action) };
        let saved = switches::write(&s.path, &choices);
        if on {
            if let Err(e) = saved {
                return Reply::err(id, e);
            }
            s.game = Some(game.into());
            s.stopped = false;
            s.fault = None;
        }
        // spegnere vale anche se non si riesce a salvarlo
        s.on = Ok(choices);
        self.switches_apply(s, now);
        self.learned_apply(s, now);
        drop(slot);
        self.emit(EventKind::Notif { text: format!("{game}: {} {}", name(action), if on { "accesa" } else { "spenta" }) }, false);
        match saved_error(on, saved) {
            Some(e) => Reply::err(id, e),
            None => Reply { status: Some(self.status()), ..Reply::ok(id) },
        }
    }

    /// `stop` e `assist off`: niente preme più finché non si riaccende un interruttore. Le scelte salvate restano.
    pub(super) fn switches_stop(&self) {
        if let Some(s) = self.switches.lock().unwrap().as_mut() {
            s.stopped = true;
        }
    }

    pub(super) fn switches_poll(&self, now: u64) {
        if let Some(s) = self.switches.lock().unwrap().as_mut() {
            self.switches_apply(s, now);
            self.learned_apply(s, now);
            self.switches_rest(s, now);
        }
    }

    /// Un frame, per sapere se si è in battaglia.
    pub(super) fn switches_frame(&self, t_ms: u64, width: u32, height: u32, bgrx: &[u8]) {
        if let Some(s) = self.switches.lock().unwrap().as_mut() {
            s.last_frame = Some(t_ms);
            if let Some((engine, _)) = &mut s.battle {
                engine.on_frame(t_ms, width, height, bgrx);
            }
        }
    }

    /// Le regole armate dagli interruttori (`assist on --rules` ha sempre una scadenza, questi mai).
    pub(super) fn switches_armed(&self) -> Option<Vec<String>> {
        self.owner.lock().unwrap().assist().filter(|a| a.until_ms.is_none()).map(|a| a.rules.clone())
    }

    /// Perché adesso nessuna azione di `game` può premere.
    fn switches_block(&self, s: &Switches, game: &str) -> Option<SwitchReason> {
        if s.stopped {
            return Some(SwitchReason::Stopped);
        }
        let (stream, screen) = {
            let st = self.state.lock().unwrap();
            (st.stream, st.screen.clone())
        };
        if stream != StreamState::Up {
            return Some(SwitchReason::NoStream);
        }
        if screen.as_deref().is_some_and(|x| x.starts_with("ps5.")) {
            return Some(SwitchReason::NotPlaying);
        }
        match &s.game {
            None => return Some(SwitchReason::UnknownGame),
            Some(g) if g != game => return Some(SwitchReason::OtherGame),
            Some(_) => {}
        }
        let owner = self.owner.lock().unwrap();
        let busy = owner.mode() == Mode::Demo || owner.assist().is_some_and(|a| a.until_ms.is_some());
        busy.then_some(SwitchReason::Busy)
    }

    /// Porta il motore a ciò che gli interruttori chiedono adesso.
    fn switches_apply(&self, s: &mut Switches, now: u64) {
        let (stream, screen) = {
            let st = self.state.lock().unwrap();
            (st.stream, st.screen.clone())
        };
        if stream == StreamState::Up {
            s.down_since = None;
        } else if now.saturating_sub(*s.down_since.get_or_insert(now)) >= GAME_KNOWN_MS {
            s.game = None;
        }
        if let Some(game) = screen.as_deref().and_then(game_of) {
            s.game = Some(game);
        }
        let armed = self.switches_armed();
        let game = s.game.clone().filter(|g| self.switches_block(s, g).is_none());
        let kit = game.as_deref().and_then(|g| s.kits.get(g));
        let rules = kit.map_or_else(Vec::new, |k| k.pick(&s.chosen(&k.game)));
        let Some(kit) = kit.filter(|_| !rules.is_empty()) else {
            s.battle = None;
            s.resting.clear();
            if armed.is_some() {
                self.assist_end("assistenza in pausa");
            }
            return;
        };
        if armed.as_ref() == Some(&rules) || s.fault.is_some() {
            return;
        }
        let ready = kit.engine(&rules, now).and_then(|e| Ok((e, kit.battle()?)));
        let done = ready.and_then(|(engine, battle)| {
            self.assist_arm(Some(engine), rules, false, None)?;
            Ok(battle)
        });
        s.resting.clear();
        s.given = None;
        match done {
            Ok(battle) => {
                // cambiando azioni in battaglia non si riparte da «fuori battaglia»
                s.battle.get_or_insert(battle);
            }
            Err(e) => {
                s.battle = None;
                // ciò che era acceso prima non corrisponde più agli interruttori
                self.assist_end("assistenza spenta: guasto");
                s.fault = Some(e);
            }
        }
    }

    /// Una regola sospesa per troppi scatti riprende dopo una pausa: qui nessuno la ricaricherebbe.
    fn switches_rest(&self, s: &mut Switches, now: u64) {
        if self.switches_armed().is_none() {
            return;
        }
        let mut slot = self.reflex.lock().unwrap();
        let Some(a) = slot.as_mut() else { return };
        let suspended: Vec<String> = a.engine.rules().map(|r| r.id.clone()).filter(|id| a.engine.suspended(id).is_some_and(|r| r != SuspendReason::Ttl)).collect();
        let mut back = Vec::new();
        for id in suspended {
            let since = *s.resting.entry(id.clone()).or_insert(now);
            if now.saturating_sub(since) >= REARM_MS && a.engine.resume(&id) {
                s.resting.remove(&id);
                back.push(id);
            }
        }
        drop(slot);
        for id in back {
            self.emit(EventKind::Notif { text: format!("regola «{id}» di nuovo attiva") }, false);
        }
    }

    /// Lo stato di ogni interruttore. Va chiamata senza lock in mano.
    pub(super) fn switches_status(&self) -> Vec<GameSwitches> {
        let now = self.now_ms();
        let slot = self.switches.lock().unwrap();
        let Some(s) = slot.as_ref() else { return Vec::new() };
        s.kits.values().map(|k| GameSwitches { game: k.game.clone(), switches: AssistAction::ALL.iter().map(|a| self.switch(s, k, *a, now)).collect() }).collect()
    }

    fn switch(&self, s: &Switches, kit: &Kit, action: AssistAction, now: u64) -> Switch {
        let on = s.chosen(&kit.game).contains(&action);
        let say = |state, reason, detail| Switch { action, on, state, reason, detail };
        if !kit.has(action) {
            return say(SwitchState::Unavailable, Some(SwitchReason::NoRules), None);
        }
        if let Some(why) = kit.broken.get(&action).or(s.on.as_ref().err()) {
            return say(SwitchState::Unavailable, Some(SwitchReason::Fault), Some(why.clone()));
        }
        if !on {
            return say(SwitchState::Off, None, None);
        }
        let paused = |reason| say(SwitchState::Paused, Some(reason), None);
        if let Some(reason) = self.switches_block(s, &kit.game) {
            return paused(reason);
        }
        if self.switches_armed() != Some(kit.pick(&s.chosen(&kit.game))) {
            return say(SwitchState::Paused, Some(SwitchReason::Fault), Some(s.fault.clone().unwrap_or_else(|| "in avvio".into())));
        }
        let lost = |last: Option<u64>| last.is_none_or(|t| now.saturating_sub(t) >= INPUT_LOST_MS);
        if lost(s.last_frame) {
            return paused(SwitchReason::NoStream);
        }
        if kit.hears(action) && lost(Some(self.last_audio.load(Ordering::Relaxed)).filter(|t| *t > 0)) {
            return paused(SwitchReason::NoAudio);
        }
        let tired = self.reflex.lock().unwrap().as_ref().is_some_and(|a| {
            a.engine.rules().any(|r| kit.action_of(&r.id) == Some(action) && a.engine.suspended(&r.id).is_some())
        });
        if tired {
            return paused(SwitchReason::TooManyFires);
        }
        if s.battle.as_ref().is_none_or(|(e, id)| e.lit(id) != Some(true)) {
            return paused(SwitchReason::OutOfBattle);
        }
        say(SwitchState::On, None, None)
    }
}

fn name(a: AssistAction) -> &'static str {
    match a {
        AssistAction::Dodge => "schivata",
        AssistAction::Parry => "parata",
        AssistAction::Assist => "assistenza rapida",
    }
}

fn saved_error(on: bool, saved: Result<(), String>) -> Option<String> {
    saved.err().filter(|_| !on).map(|e| format!("spenta adesso, ma non salvata: {e}"))
}

#[cfg(test)]
#[path = "switches_tests.rs"]
mod tests;
