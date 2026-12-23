//! Demone `ludusd` e client del suo socket (ARCHITETTURA §2).

pub mod client;
// `config` e `server` sono il demone (ludus-life, socket Unix, uinput): solo Linux, vedi docs/WINDOWS.md.
#[cfg(unix)]
pub mod config;
pub mod demo;
pub mod effect;
pub mod guard;
pub mod nav;
pub mod owner;
pub mod power;
pub mod reflex;
pub mod reflex_cli;
#[cfg(unix)]
pub mod server;
pub mod sound_cli;
