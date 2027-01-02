//! Demone `ludusd` e client del suo socket (ARCHITETTURA §2).

pub mod client;
#[cfg(unix)]
pub mod clips;
// `config` e `server` sono il demone (ludus-life, socket Unix, uinput): solo Linux, vedi docs/WINDOWS.md.
#[cfg(unix)]
pub mod config;
pub mod demo;
pub mod effect;
pub mod guard;
pub mod held;
#[cfg(unix)]
pub mod learned;
#[cfg(unix)]
pub mod listen;
pub mod nav;
pub mod owner;
pub mod power;
pub mod reflex;
pub mod reflex_cli;
#[cfg(unix)]
pub mod server;
#[cfg(unix)]
pub mod settings;
pub mod sound_cli;
pub mod sound_find;
#[cfg(unix)]
pub mod switches;
