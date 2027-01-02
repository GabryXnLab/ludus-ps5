//! Il piano imparato del capo che si ha davanti (`crate::learned`) dentro le regole armate dagli interruttori: cambia solo
//! quando preme la schivata (handoff/traccia-d/IMPARA.md, voce I7). Con `assist on --rules` non si tocca niente.

use std::sync::Arc;

use ludus_reflex::Engine;

use crate::learned::{Learned, Plan};
use crate::switches::Anchor;
use super::switches::Switches;
use super::Daemon;

impl Daemon {
    /// Un giro: se il capo o il motore sono cambiati dà alle regole i tempi di adesso, e dice al diario quali usano davvero.
    /// Si chiama col lock degli interruttori in mano, dopo `switches_apply`.
    pub(super) fn learned_apply(&self, s: &mut Switches, now: u64) {
        let Some(clips) = self.clips.get() else { return };
        // lo scrive un filo a `nice` 19: se lo tiene lui si riprova al giro dopo, perché chi porta le immagini aspetta questo
        let Ok(want) = clips.learned.try_lock().map(|l| l.clone()) else { return };
        let using = self.learned_give(s, &want);
        if using == s.taught {
            return;
        }
        match (&s.taught, &using) {
            (_, Some(new)) => clips.taught(now, new, true),
            // se il capo se n'è andato la riga la scrive chi ascolta
            (Some(old), None) if want.as_ref() == Some(old) => clips.taught(now, old, false),
            _ => {}
        }
        s.taught = using;
    }

    /// Il piano che le regole usano dopo questo giro.
    fn learned_give(&self, s: &mut Switches, want: &Option<Arc<Learned>>) -> Option<Arc<Learned>> {
        self.switches_armed()?;
        let kit = s.game.as_ref().and_then(|g| s.kits.get(g))?;
        if s.given.as_ref() == Some(want) {
            return s.taught.clone();
        }
        let mut slot = self.reflex.lock().unwrap();
        let engine = &mut slot.as_mut()?.engine;
        s.given = Some(want.clone());
        let rules: Vec<(String, Anchor)> = engine.rules().filter_map(|r| Some((r.id.clone(), *kit.learns.get(&r.id)?))).collect();
        if rules.is_empty() {
            return None;
        }
        let done = teach(engine, &rules, want.as_ref().map(|l| &l.plan));
        if let (Err(e), Some(l)) = (&done, want) {
            // tutte o nessuna: metà piano non è quello provato in ombra
            let _ = teach(engine, &rules, None);
            drop(slot);
            eprintln!("ludusd: piano {} di {}: {e}", l.n, l.enemy);
        }
        done.ok().and_then(|()| want.clone())
    }
}

fn teach(engine: &mut Engine, rules: &[(String, Anchor)], plan: Option<&Plan>) -> Result<(), String> {
    rules.iter().try_for_each(|(id, anchor)| {
        engine.teach(id, plan.map(|p| match anchor {
            Anchor::Cue => &p.cue[..],
            Anchor::Perfect => &p.perfect[..],
            Anchor::Again => &p.again[..],
        }))
    })
}
