//! Blocco e scarto ai pezzi liberi mai potenziati di un set, dal verdetto di [`Wanted::fresh`].
//!
//! I due tasti sono interruttori: uno di troppo toglie ciò che il primo ha messo. Ogni dubbio dopo una pressione ferma tutto.

use ludus_gear::labels::{Label, Wanted};
use ludus_gear::Gear;
use serde::Serialize;

use crate::screens::{Lamp, StockScreens, Zone};
use crate::stock::{arrow, pile, Ask, Stock};
use crate::tour::{lamp, Console, Panel, Tour, BEAT};

/// Attese prima di dire che un tasto si è perso: 8 s, oltre il ritardo peggiore misurato (6 s, `docs/MISURE.md` F2.2).
const LATE: usize = 67;

pub struct Rule<'a> {
    pub wanted: &'a Wanted,
    /// Quello dell'inventario: senza tutti i personaggi non si preme nulla, nemmeno il blocco.
    pub roles_complete: bool,
    /// Falso = si legge e si dice cosa si farebbe.
    pub apply: bool,
    /// Pezzi da toccare al più. Una pila conta per intero, perché l'etichetta può prenderla tutta.
    pub most: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Il verdetto non chiede nulla, o l'etichetta c'è già.
    Nothing,
    Would,
    /// Messa, e riletta a schermo.
    Done,
    /// Il verdetto chiede un'etichetta che non si mette: perché.
    Skipped(String),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tagged {
    pub gear: Gear,
    pub label: Label,
    pub outcome: Outcome,
}

impl<C: Console> Tour<'_, C> {
    /// Un verdetto per casella della lista di `ask`, applicato prima di passare alla seguente se `rule` lo permette.
    pub fn tag(&mut self, role: &str, ask: &Ask, rule: &Rule, seen: &mut dyn FnMut(&Tagged), emit: &mut dyn FnMut(Stock)) -> Result<(), String> {
        if rule.apply && !rule.roles_complete {
            return Err("l'elenco dei personaggi non è completo: nessuna etichetta".into());
        }
        let s = self.screens.stock.as_ref().ok_or("questo gioco non ha ancora le schermate della lista")?;
        let mut left = rule.most;
        self.list(role, std::slice::from_ref(ask), &mut |tour, zone, gear, panel| {
            let label = rule.wanted.fresh(tour.profile, gear);
            let mut outcome = verdict(&label, gear, panel);
            if outcome == Outcome::Would {
                match left.checked_sub(gear.pile.unwrap_or(u32::MAX)) {
                    Some(rest) => left = rest,
                    None => outcome = Outcome::Skipped("oltre il tetto".into()),
                }
            }
            if outcome == Outcome::Would && rule.apply {
                tour.put(s, zone, &label, gear, panel).map_err(|e| format!("«{}» {}: {e}", gear.name, gear.main))?;
                outcome = Outcome::Done;
            }
            seen(&Tagged { gear: gear.clone(), label, outcome });
            Ok(())
        }, emit)
    }

    /// Mette l'etichetta al pezzo sotto il cursore. Da quando si preme a quando si rilegge, `gear` dice «non letto».
    fn put(&mut self, s: &StockScreens, zone: Zone, label: &Label, gear: &mut Gear, panel: &mut Option<Panel>) -> Result<(), String> {
        let g = &self.screens.gear;
        let (button, icon) = if *label == Label::Lock { (&s.lock, &g.locked) } else { (&s.discard, &g.discarded) };
        let before = panel.clone();
        let mut after = panel.clone();
        if let Some(Panel::Piece { locked, discarded, .. }) = &mut after {
            *(if *label == Label::Lock { locked } else { discarded }) = Some(true);
        }
        if self.settle(None, &s.actions)? != before || !self.stays(s, zone, gear)? {
            return Err("il pannello non mostra più il pezzo appena letto: non premo".into());
        }
        for again in [false, true] {
            if self.light(icon)? != Some(false) {
                return Err("l'icona è cambiata prima della pressione: non premo".into());
            }
            (gear.locked, gear.discarded) = (None, None);
            self.console.press(button, "mette l'etichetta")?;
            // Dopo la seconda si aspetta il doppio e fino in fondo: se la prima era solo in ritardo arrivano tutte e due.
            let mut left = if again { LATE * 2 } else { LATE };
            let now = loop {
                while left > 0 {
                    left -= 1;
                    self.console.wait(BEAT);
                    if !again && self.light(icon)? == Some(true) {
                        break;
                    }
                }
                let now = self.settle(None, &s.actions)?;
                if left == 0 || now == after {
                    break now;
                }
            };
            if !self.stays(s, zone, gear)? {
                return Err("dopo l'etichetta il cursore o la pila non sono più quelli: mi fermo".into());
            }
            if now == after {
                if let Some(Panel::Piece { locked, discarded, .. }) = &after {
                    (gear.locked, gear.discarded) = (*locked, *discarded);
                }
                *panel = after;
                return Ok(());
            }
            if now != before {
                return Err(format!("dopo l'etichetta il pannello è un altro o non si legge: mi fermo ({now:?})"));
            }
        }
        Err("due pressioni e l'icona è quella di prima: mi fermo".into())
    }

    /// Il cursore è ancora sulla casella, e la pila è quella letta.
    fn stays(&mut self, s: &StockScreens, zone: Zone, gear: &Gear) -> Result<bool, String> {
        let written = self.steady(s.cells.pile_at(zone))?;
        Ok(pile(&written) == gear.pile && arrow(&self.console.pixels(zone)?).is_some())
    }

    fn light(&mut self, icon: &Lamp) -> Result<Option<bool>, String> {
        Ok(lamp(icon, &self.console.pixels(icon.zone)?))
    }
}

/// Cosa fare del verdetto, da ciò che [`Wanted::fresh`] non guarda: scarto, dubbi e numero della pila.
fn verdict(label: &Label, gear: &Gear, panel: &Option<Panel>) -> Outcome {
    let skip = |why: &str| Outcome::Skipped(why.into());
    match (label, gear.discarded) {
        (Label::Keep | Label::Leave, _) | (Label::Discard, Some(true)) => Outcome::Nothing,
        (Label::Lock, Some(true)) => skip("già segnato come scarto, ma serve: lo decide il proprietario"),
        (_, None) => skip("scarto non letto"),
        _ if !matches!(panel, Some(Panel::Piece { read, .. }) if read.doubts.is_empty()) => skip("letto con dei dubbi"),
        _ if gear.pile.is_none() => skip("numero della pila non letto"),
        _ => Outcome::Would,
    }
}
