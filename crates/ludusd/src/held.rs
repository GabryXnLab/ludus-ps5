//! Scatti con ✕ che aspettano la lettura della schermata: cosa si trattiene. Quando partono o cadono lo decide
//! `server/held.rs`.

use std::time::Instant;

use ludus_reflex::{Fire, Outcome};

use crate::guard::count_x;
use crate::reflex::Armed;

pub struct Held {
    pub fire: Fire,
    /// Numero del cambio di schermata allo scatto; `None` = la schermata dello scatto era già passata.
    pub screen: Option<u64>,
    pub at_ms: u64,
    pub arrived: Instant,
}

impl Armed {
    /// Trattiene gli scatti con ✕ di regole che guardano lo schermo e ridà gli altri esiti. Va chiamata sotto lo stesso
    /// lock del motore: uno scatto non deve finire nell'armamento successivo.
    pub fn hold(&mut self, outcomes: Vec<Outcome>, at_ms: u64, screen: Option<u64>, arrived: Instant) -> Vec<Outcome> {
        let mut rest = Vec::new();
        for o in outcomes {
            match o {
                Outcome::Fired(fire) if !self.shadow && fire.visual && fire.lan.as_ref().is_some_and(|a| count_x(a) > 0) => {
                    self.held.push(Held { fire, screen, at_ms, arrived });
                }
                o => rest.push(o),
            }
        }
        rest
    }
}
