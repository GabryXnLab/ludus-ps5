//! Ciò che la finestra chiede e ciò che ne torna. Chi esegue sta dietro [`Executor`]: la finestra non aspetta mai.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use ludus_gear::raise::Journal;
use ludus_gear::{Inventory, RoleGuide};
use ludus_proto::settings::Settings;
use ludus_tour::{Files, Start};
use serde_json::Value;

use crate::data::Paths;
use crate::ludusd::{Daemon, Ludusd};
use crate::state::Activity;

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Rilegge dal gioco personaggi, pezzi e risorse.
    ReadAll { game: String },
    /// Potenzia ed equipaggia un personaggio entro i limiti dell'ordine. Spende: parte solo da un comando dell'utente.
    Improve { game: String, start: Start, guides: Vec<RoleGuide> },
    /// Ferma quell'ordine quando il passo in corso è finito e riletto.
    Halt,
    /// Mette via l'ultimo ordine, anche interrotto.
    CloseOrder { game: String },
    Pause,
    Resume,
    /// Ferma tutto e non lascia ripartire niente finché non arriva `Resume`.
    Stop,
    /// Solo leggere lo stato di ludusd.
    Status,
    /// Cambia un'impostazione custodita da ludusd; `None` = torna al valore iniziale.
    Setting { setting: String, value: Option<Value> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    Daemon(Daemon),
    Activity(Activity),
    /// Pezzi letti in un gioco, che può non essere più quello aperto.
    Inventory { game: String, inventory: Box<Inventory> },
    /// Il registro delle spese di un gioco, a ogni passo. `None` = nessun ordine.
    Journal { game: String, journal: Option<Box<Journal>> },
    /// Ci si ferma appena finito il passo in corso.
    Halting,
    /// Un comando non eseguito, con il perché.
    Refused(String),
    /// Le impostazioni custodite da ludusd, o perché non si sanno.
    Settings(Result<Box<Settings>, String>),
}

/// Gira fuori dal filo della finestra, un comando per filo: uno lungo non ritarda uno stop.
pub trait Executor: Send + Sync {
    fn run(&self, command: Command, emit: &dyn Fn(Update));
}

pub const BUSY: &str = "Ludus sta già usando il gioco: prima deve finire";

/// Pausa, ripresa, stop e stato vanno a ludusd; la lettura guida il gioco con le schermate registrate.
pub struct Live {
    pub ludusd: Ludusd,
    pub paths: Paths,
    /// Due giri insieme si ruberebbero i tasti.
    pub reading: AtomicBool,
    /// Chiesto di fermare l'ordine in corso.
    pub halt: AtomicBool,
}

impl Live {
    fn files(&self, game: &str) -> Files {
        Files { games: self.paths.games.join(game), data: self.paths.data.join(game) }
    }

    fn settings(&self, order: ludus_proto::Command) -> Result<Box<Settings>, String> {
        self.ludusd.call(order)?.settings.ok_or_else(|| "ludusd ha risposto senza impostazioni".into())
    }

    fn improve(&self, game: &str, start: Start, guides: Vec<RoleGuide>, emit: &dyn Fn(Update)) {
        if self.reading.swap(true, Relaxed) {
            emit(Update::Refused(BUSY.into()));
            return;
        }
        self.halt.store(false, Relaxed);
        emit(Update::Activity(Activity::Improving { stopping: false }));
        let told = |journal: &Journal| Update::Journal { game: game.to_owned(), journal: Some(Box::new(journal.clone())) };
        let end = self.files(game).improve_live(start, guides, &|| self.halt.load(Relaxed), &mut |journal, inventory| {
            emit(told(journal));
            emit(Update::Inventory { game: game.to_owned(), inventory: Box::new(inventory.clone()) });
        });
        self.reading.store(false, Relaxed);
        emit(Update::Activity(Activity::Idle));
        match end {
            Ok(done) => {
                emit(told(&done.journal));
                if let Some(left) = done.left {
                    emit(Update::Refused(format!("Il lavoro è finito, ma non sono riuscito a tornare indietro o a rileggere: {left}")));
                }
            }
            Err(error) => emit(Update::Refused(format!("Non partito: {error}"))),
        }
    }

    fn close_order(&self, game: &str, emit: &dyn Fn(Update)) {
        if self.reading.swap(true, Relaxed) {
            emit(Update::Refused(BUSY.into()));
            return;
        }
        let closed = self.files(game).close_order();
        self.reading.store(false, Relaxed);
        emit(match closed {
            Ok(()) => Update::Journal { game: game.to_owned(), journal: None },
            Err(error) => Update::Refused(format!("Non chiuso: {error}")),
        });
    }

    fn read(&self, game: &str, emit: &dyn Fn(Update)) {
        if self.reading.swap(true, Relaxed) {
            emit(Update::Refused(BUSY.into()));
            return;
        }
        let files = self.files(game);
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
            Command::Improve { game, start, guides } => return self.improve(&game, start, guides, emit),
            Command::CloseOrder { game } => return self.close_order(&game, emit),
            Command::Halt => {
                self.halt.store(true, Relaxed);
                return emit(Update::Halting);
            }
            Command::Pause => &[Wire::Pause],
            Command::Resume => &[Wire::Resume],
            // Lo stop di ludusd cancella ciò che è in corso ma accetta l'azione dopo: la pausa, prima, chiude la porta.
            Command::Stop => {
                self.halt.store(true, Relaxed);
                &[Wire::Pause, Wire::Stop]
            }
            Command::Status => {
                let daemon = Daemon::ask(&self.ludusd);
                let settings = match &daemon {
                    Daemon::Unreachable(why) => Err(why.clone()),
                    _ => self.settings(Wire::SettingsList { by: None, held: vec![] }),
                };
                emit(Update::Settings(settings));
                return emit(Update::Daemon(daemon));
            }
            Command::Setting { setting, value } => {
                let order = match value {
                    Some(value) => Wire::SettingsSet { setting, value },
                    None => Wire::SettingsReset { setting },
                };
                return emit(match self.settings(order) {
                    Ok(settings) => Update::Settings(Ok(settings)),
                    Err(error) => Update::Refused(format!("Impostazione non cambiata: {error}")),
                });
            }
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
