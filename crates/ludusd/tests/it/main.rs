// I moduli `cfg(unix)` provano il demone in-process (socket Unix, `sh`, /proc), che è solo Linux.
mod cli;
mod common;
#[cfg(unix)]
mod demo;
#[cfg(unix)]
mod life;
#[cfg(unix)]
mod nav;
#[cfg(unix)]
mod owner;
#[cfg(unix)]
mod rec;
#[cfg(unix)]
mod reflex;
mod reflex_cli;
#[cfg(unix)]
mod screens;
#[cfg(unix)]
mod settings;
#[cfg(unix)]
mod socket;
mod sound_cli;
mod sound_find;
