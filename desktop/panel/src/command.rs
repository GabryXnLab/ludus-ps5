//! Ciò che la finestra chiede e ciò che ne torna. Chi esegue sta dietro [`Executor`]: la finestra non aspetta mai.

use ludus_gear::Inventory;
use ludus_gear::upgrade::Limits;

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
    Inventory(Box<Inventory>),
    /// Un comando non eseguito, con il perché.
    Refused(String),
}

/// Gira fuori dal filo della finestra, un comando per filo: uno lungo non ritarda uno stop.
pub trait Executor: Send + Sync {
    fn run(&self, command: Command, emit: &dyn Fn(Update));
}

pub const NOT_RECORDED: &str = "Schermate del gioco non ancora registrate";

/// L'esecutore di oggi: pausa, ripresa, stop e stato vanno a ludusd; ciò che legge o tocca il gioco aspetta le
/// schermate registrate.
pub struct Live {
    pub ludusd: Ludusd,
}

impl Executor for Live {
    fn run(&self, command: Command, emit: &dyn Fn(Update)) {
        use ludus_proto::Command as Wire;
        let orders: &[Wire] = match command {
            Command::ReadAll { .. } | Command::Search { .. } => {
                emit(Update::Refused(NOT_RECORDED.into()));
                return;
            }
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
        emit(Update::Daemon(self.ludusd.status()));
    }
}

fn name(order: &ludus_proto::Command) -> &'static str {
    match order {
        ludus_proto::Command::Pause => "Pausa non riuscita",
        ludus_proto::Command::Resume => "Ripresa non riuscita",
        _ => "Stop non riuscito",
    }
}
