//! La finestra di Ludus senza grafica: cosa si vede ([`state`]), da dove viene ([`data`]) e cosa si può chiedere
//! ([`command`]). Nessun gioco è nominato: l'elenco viene dalle cartelle di `games/`.

pub mod aims;
pub mod build;
pub mod command;
pub mod compositor;
pub mod data;
pub mod demo;
pub mod edit;
pub mod farm;
pub mod need;
pub mod improve;
pub mod kept;
pub mod limits;
pub mod ludusd;
pub mod opening;
pub mod place;
pub mod quality;
pub mod settings;
pub mod sheet;
pub mod squads;
pub mod state;
pub mod teams;
pub mod verdicts;
pub mod wanted;

pub use command::{Command, Executor, Update};
pub use data::{GameEntry, Loaded, Paths};
pub use ludusd::{Daemon, Ludusd};
pub use state::Panel;
