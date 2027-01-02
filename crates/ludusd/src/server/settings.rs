//! I comandi `settings_*`, e le voci che valgono subito applicate al demone vivo.

use std::sync::Arc;

use ludus_proto::settings::{Held, Reader};
use ludus_proto::Reply;
use serde_json::Value;

use super::{Daemon, RecLimits};
use crate::owner::Policy;
use crate::settings::Desk;

const ABSENT: &str = "questo ludusd è partito senza impostazioni";

impl Daemon {
    /// Da qui in poi valgono le impostazioni. Errore se il loro file non si legge: il demone parte lo stesso coi valori iniziali, ma non
    /// cancella registrazioni per un tetto che forse il proprietario ha alzato.
    pub fn attach_settings(self: &Arc<Self>, desk: Desk) -> Result<(), String> {
        let done = self.apply(&desk);
        if done.is_err() {
            self.set_rec_limits(RecLimits { total_bytes: u64::MAX, ..RecLimits::default() });
            self.owner_policy(Policy::Observe);
        }
        *self.settings.lock().unwrap() = Some(desk);
        done
    }

    fn apply(self: &Arc<Self>, desk: &Desk) -> Result<(), String> {
        let (policy, (session_bytes, total_bytes)) = (desk.policy()?, desk.rec_bytes()?);
        self.set_rec_limits(RecLimits { session_bytes, total_bytes });
        self.owner_policy(policy);
        Ok(())
    }

    pub(super) fn settings_list(&self, id: u64, by: Option<Reader>, held: Vec<Held>) -> Reply {
        let mut settings = self.settings.lock().unwrap();
        let Some(desk) = settings.as_mut() else { return Reply::err(id, ABSENT) };
        match by {
            Some(by) => desk.told(by, held),
            None if !held.is_empty() => return Reply::err(id, "settings_list: held senza by"),
            None => {}
        }
        listed(id, desk)
    }

    pub(super) fn settings_put(self: &Arc<Self>, id: u64, setting: &str, value: Option<Value>) -> Reply {
        let settings = self.settings.lock().unwrap();
        let Some(desk) = settings.as_ref() else { return Reply::err(id, ABSENT) };
        if setting == "owner.policy" && self.owner.lock().unwrap().demo().is_some() {
            return Reply::err(id, "c'è una dimostrazione in corso, che legge il tuo controller: prima va finita");
        }
        match desk.put(setting, value).and_then(|()| self.apply(desk)) {
            Ok(()) => listed(id, desk),
            Err(e) => Reply::err(id, e),
        }
    }
}

fn listed(id: u64, desk: &Desk) -> Reply {
    match desk.list() {
        Ok(settings) => Reply { settings: Some(Box::new(settings)), ..Reply::ok(id) },
        Err(e) => Reply::err(id, e),
    }
}
