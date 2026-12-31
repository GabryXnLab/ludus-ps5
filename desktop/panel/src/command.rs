//! Ciò che la finestra chiede e ciò che ne torna. Chi esegue sta dietro [`Executor`]: la finestra non aspetta mai.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use ludus_gear::Inventory;
use ludus_gear::upgrade::Limits;
use ludus_tour::Files;

use crate::data::Paths;
use crate::ludusd::{Daemon, Ludusd};
use crate::state::Activity;

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Rilegge dal gioco personaggi, pezzi e risorse.
    ReadAll { game: String },
    /// Potenzia i pezzi promettenti per (personaggio, slot) finché uno supera `target` o si arriva a un limite.
    Search { game: String, role: String, slot: String, target: f64, limits: Limits },
    Pause,
    Resume,
    /// Ferma tutto e non lascia ripartire niente finché non arriva `Resume`.
    Stop,
    /// Solo leggere lo stato di ludusd.
    Status,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    Daemon(Daemon),
    Activity(Activity),
    /// Pezzi letti in un gioco, che può non essere più quello aperto.
    Inventory { game: String, inventory: Box<Inventory> },
    /// Un comando non eseguito, con il perché.
    Refused(String),
}

/// Gira fuori dal filo della finestra, un comando per filo: uno lungo non ritarda uno stop.
pub trait Executor: Send + Sync {
    fn run(&self, command: Command, emit: &dyn Fn(Update));
}

pub const NOT_BUILT: &str = "La ricerca di pezzi migliori non è ancora collegata al gioco";
pub const BUSY: &str = "Una lettura è già in corso";

/// Pausa, ripresa, stop e stato vanno a ludusd; la lettura guida il gioco con le schermate registrate.
pub struct Live {
    pub ludusd: Ludusd,
    pub paths: Paths,
    /// Due giri insieme si ruberebbero i tasti.
    pub reading: AtomicBool,
}

impl Live {
    fn read(&self, game: &str, emit: &dyn Fn(Update)) {
        if self.reading.swap(true, Relaxed) {
            emit(Update::Refused(BUSY.into()));
            return;
        }
        let files = Files { games: self.paths.games.join(game), data: self.paths.data.join(game) };
        let mut done = 0;
        emit(Update::Activity(Activity::Reading { done, total: None }));
        let end = files.read_live(&[], false, &mut |_, inventory| {
            done += 1;
            emit(Update::Inventory { game: game.to_owned(), inventory: Box::new(inventory.clone()) });
            emit(Update::Activity(Activity::Reading { done, total: None }));
        });
        self.reading.store(false, Relaxed);
        emit(Update::Activity(Activity::Idle));
        match end {
            Ok(reading) if reading.doubts() == 0 => {}
            Ok(reading) => emit(Update::Refused(format!("Lettura finita con {} dubbi: ciò che non è chiaro resta com'era", reading.doubts()))),
            Err(error) => emit(Update::Refused(format!("Lettura interrotta: {error}"))),
        }
    }
}

impl Executor for Live {
    fn run(&self, command: Command, emit: &dyn Fn(Update)) {
        use ludus_proto::Command as Wire;
        let orders: &[Wire] = match command {
            Command::ReadAll { game } => return self.read(&game, emit),
            Command::Search { .. } => return emit(Update::Refused(NOT_BUILT.into())),
            Command::Pause => &[Wire::Pause],
            Command::Resume => &[Wire::Resume],
            // Lo stop di ludusd cancella ciò che è in corso ma accetta l'azione dopo: la pausa, prima, chiude la porta.
            Command::Stop => &[Wire::Pause, Wire::Stop],
            Command::Status => &[],
        };
        // Ognuno parte comunque: una pausa fallita non deve trattenere lo stop.
        for order in orders {
            if let Err(error) = self.ludusd.call(order.clone()) {
                emit(Update::Refused(format!("{}: {error}", name(order))));
            }
        }
        emit(Update::Daemon(Daemon::ask(&self.ludusd)));
    }
}

fn name(order: &ludus_proto::Command) -> &'static str {
    match order {
        ludus_proto::Command::Pause => "Pausa non riuscita",
        ludus_proto::Command::Resume => "Ripresa non riuscita",
        _ => "Stop non riuscito",
    }
}
