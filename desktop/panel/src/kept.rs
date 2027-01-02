//! I pezzi da tenere comunque (`kept.json`): restano senza etichetta, e il giro delle etichette toglie loro lo scarto.

use ludus_gear::Gear;
use ludus_tour::Kept;

use crate::data::Loaded;
use crate::settings::Saving;
use crate::state::{Game, Panel};

/// Un pezzo tenuto, come si mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptRow {
    /// Il posto nell'elenco: lo vuole [`Panel::drop_kept`].
    pub at: usize,
    pub name: String,
    pub set: String,
    pub slot: String,
    pub main: String,
    /// Falso = fra i pezzi letti non c'è, o ce n'è più d'uno uguale: le etichette dei soli tenuti non partono.
    pub found: bool,
}

impl Game {
    fn kept(&self) -> &[Kept] {
        self.data.kept.ready().map_or(&[], Vec::as_slice)
    }

    pub fn keeps(&self, gear: &Gear) -> bool {
        self.kept().iter().any(|k| k.is(gear))
    }

    pub fn kept_rows(&self) -> Vec<KeptRow> {
        let all = self.data.inventory.ready().map_or(&[][..], |i| &i.gear);
        let row = |(at, k): (usize, &Kept)| KeptRow {
            at,
            name: k.name.clone(),
            set: k.set.clone(),
            slot: self.label(&k.slot),
            main: self.stat_name(&k.main),
            found: all.iter().filter(|g| k.is(g)).count() == 1,
        };
        self.kept().iter().enumerate().map(row).collect()
    }
}

impl Panel {
    /// Tiene comunque un pezzo, o smette. Falso = non è cambiato niente, e `notice` dice perché.
    pub fn keep(&mut self, gear: &str, on: bool, write: impl FnOnce(Saving) -> Result<(), String>) -> bool {
        self.put_kept(
            |game, kept| {
                let gear = game.data.inventory.ready().and_then(|i| i.gear.iter().find(|g| g.id == gear)).ok_or("Questo pezzo non c'è più.")?;
                kept.retain(|k| !k.is(gear));
                if on {
                    kept.push(Kept::of(gear));
                }
                Ok(())
            },
            write,
        )
    }

    /// Toglie una riga di [`Game::kept_rows`], anche di un pezzo che non si trova più.
    pub fn drop_kept(&mut self, row: &KeptRow, write: impl FnOnce(Saving) -> Result<(), String>) -> bool {
        self.put_kept(
            |game, kept| {
                if !game.kept_rows().contains(row) {
                    return Err("L'elenco è cambiato: riprova.".into());
                }
                kept.remove(row.at);
                Ok(())
            },
            write,
        )
    }

    fn put_kept(&mut self, change: impl FnOnce(&Game, &mut Vec<Kept>) -> Result<(), String>, write: impl FnOnce(Saving) -> Result<(), String>) -> bool {
        let done = (|| {
            let game = self.game.as_mut().ok_or("Prima si apre un gioco.")?;
            if let Some(error) = game.data.kept.error() {
                return Err(format!("L'elenco dei pezzi da tenere non si legge, e non si può cambiare: {error}"));
            }
            let mut next = game.kept().to_vec();
            change(game, &mut next)?;
            write(Saving::Kept(&game.id, &next))?;
            game.data.kept = Loaded::Ready(next);
            self.unsettled();
            Ok(())
        })();
        self.told(done)
    }
}
