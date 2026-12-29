//! La finestra di Ludus senza grafica: cosa si vede ([`state`]), da dove viene ([`data`]) e cosa si può chiedere
//! ([`command`]). Nessun gioco è nominato: l'elenco viene dalle cartelle di `games/`.

pub mod command;
pub mod data;
pub mod demo;
pub mod ludusd;
pub mod place;
pub mod state;

pub use command::{Command, Executor, Update};
pub use data::{GameEntry, Loaded, Paths};
pub use ludusd::{Daemon, Ludusd};
pub use state::Panel;
