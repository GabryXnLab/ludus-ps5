//! Blocco e scarto ai pezzi liberi mai potenziati di un set, dal verdetto di [`Wanted::fresh`].
//!
//! I due tasti sono interruttori: uno di troppo toglie ciò che il primo ha messo. Ogni dubbio dopo una pressione ferma tutto.

use std::ops::ControlFlow;

use image::RgbImage;
use ludus_gear::labels::{Label, Wanted};
use ludus_gear::Gear;
use serde::Serialize;

use crate::screens::{Lamp, StockScreens, Zone};
use crate::shelf::differing;
use crate::stock::{arrow, pile, Ask, Stock};
use crate::tour::{lamp, Console, Panel, Tour, BEAT};

/// Attese prima di dire che un tasto si è perso: 8 s, oltre il ritardo peggiore misurato (6 s, `docs/MISURE.md` F2.2).
pub(crate) const LATE: usize = 67;
/// Pixel cambiati nei testi del pannello entro cui il pezzo è lo stesso. Su una lista vera (30/12, 36 caselle): al più 27 prima
/// del tasto e 133 dopo, quando la testata si illumina; un'altra casella almeno 506.
pub(crate) const SAME: usize = 200;
/// Lo stesso per il numero della pila: 91 numeri veri a coppie, sotto 11 sempre uguali. Oltre non vuol dire diverso: si legge.
const SAME_PILE: usize = 8;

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
    /// Un verdetto per casella delle liste di `asks`, applicato prima di passare alla seguente se `rule` lo permette.
    pub fn tag(&mut self, role: &str, asks: &[Ask], rule: &Rule, seen: &mut dyn FnMut(&Tagged), emit: &mut dyn FnMut(Stock)) -> Result<(), String> {
        if rule.apply && !rule.roles_complete {
            return Err("l'elenco dei personaggi non è completo: nessuna etichetta".into());
        }
        let s = self.screens.stock.as_ref().ok_or("questo gioco non ha ancora le schermate della lista")?;
        let mut left = rule.most;
        self.list(role, asks, &mut |tour, zone, gear, panel, photo| {
            let label = rule.wanted.fresh(tour.profile, gear);
            let clear = matches!(panel, Some(Panel::Piece { read, .. }) if read.doubts.is_empty());
            let mut outcome = verdict(&label, gear, clear);
            if outcome == Outcome::Would {
                match left.checked_sub(gear.pile.unwrap_or(u32::MAX)) {
                    Some(rest) => left = rest,
                    None => outcome = Outcome::Skipped("oltre il tetto".into()),
                }
            }
            if outcome == Outcome::Would && rule.apply {
                tour.put(s, zone, &label, (&mut *gear, &mut *panel), photo).map_err(|e| format!("«{}» {}: {e}", gear.name, gear.main))?;
                outcome = Outcome::Done;
            }
            seen(&Tagged { gear: gear.clone(), label, outcome });
            Ok(ControlFlow::Continue(()))
        }, emit)
    }

    /// Mette l'etichetta al pezzo sotto il cursore; il gioco toglie da sé quella opposta (dal vivo, 30/12). Da quando si preme a quando si rilegge, `gear` dice «non letto».
    fn put(&mut self, s: &StockScreens, zone: Zone, label: &Label, (gear, panel): (&mut Gear, &mut Option<Panel>), photo: &RgbImage) -> Result<(), String> {
        let g = &self.screens.gear;
        let (button, icon) = if *label == Label::Lock { (&s.lock, &g.locked) } else { (&s.discard, &g.discarded) };
        let before = panel.clone();
        let mut after = panel.clone();
        if let Some(Panel::Piece { locked, discarded, .. }) = &mut after {
            (*locked, *discarded) = (Some(*label == Label::Lock), Some(*label == Label::Discard));
        }
        let states = |panel: &Option<Panel>| match panel {
            Some(Panel::Piece { locked, discarded, .. }) => [*locked, *discarded],
            _ => [None, None],
        };
        // Rileggere tutto costa più di un secondo: si fa solo se i pixel non bastano a dire che nulla è cambiato.
        if !self.unmoved(s, zone, gear, photo, states(&before))? && (self.settle(None, &s.actions, true)? != before || !self.stays(s, zone, gear)?) {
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
                if !again && self.kept(s, zone, gear, photo, states(&after))? {
                    [gear.locked, gear.discarded] = states(&after);
                    *panel = after;
                    return Ok(());
                }
                let now = self.settle(None, &s.actions, true)?;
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

    /// Dai soli pixel di un fotogramma: stesso pezzo di `photo`, stesso posto, stessa pila, e le icone in questo stato. `false` = non
    /// basta a dirlo.
    fn unmoved(&mut self, s: &StockScreens, zone: Zone, gear: &Gear, photo: &RgbImage, states: [Option<bool>; 2]) -> Result<bool, String> {
        let g = &self.screens.gear;
        let now = self.console.pixels(self.whole())?;
        let part = |[x, y, w, h]: Zone| image::imageops::crop_imm(&now, x, y, w, h).to_image();
        let texts: usize = [g.head, g.main, g.action, g.owner].iter().map(|z| differing(*z, photo, &now)).sum();
        let icons = [&g.locked, &g.discarded].map(|l| lamp(l, &part(l.zone)));
        if texts > SAME || icons != states || states.contains(&None) || arrow(&part(zone)).is_none() {
            return Ok(false);
        }
        Ok(differing(s.cells.pile_at(zone), photo, &now) <= SAME_PILE || pile(&self.steady(s.cells.pile_at(zone))?) == gear.pile)
    }

    /// [`Tour::unmoved`] due volte di fila: ciò che il gioco ridisegna dopo l'icona si vede nella seconda.
    fn kept(&mut self, s: &StockScreens, zone: Zone, gear: &Gear, photo: &RgbImage, states: [Option<bool>; 2]) -> Result<bool, String> {
        if !self.unmoved(s, zone, gear, photo, states)? {
            return Ok(false);
        }
        self.console.wait(BEAT);
        self.unmoved(s, zone, gear, photo, states)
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
pub(crate) fn verdict(label: &Label, gear: &Gear, clear: bool) -> Outcome {
    let skip = |why: &str| Outcome::Skipped(why.into());
    match (label, gear.discarded) {
        (Label::Leave, _) if gear.level == 0 && (gear.locked.is_none() || gear.pile.is_none()) => skip("non letto per intero: da rileggere"),
        (Label::Keep | Label::Leave, _) | (Label::Discard, Some(true)) => Outcome::Nothing,
        (_, None) => skip("scarto non letto"),
        _ if !clear => skip("letto con dei dubbi"),
        _ if gear.pile.is_none() => skip("numero della pila non letto"),
        _ => Outcome::Would,
    }
}
