//! Percezione di video e audio (ARCHITETTURA §5).

pub mod audio;
pub mod cascade;
pub mod effect;
mod outage;
pub mod screens;
pub mod sound;
pub mod source;
pub mod face;
pub mod spots;
pub mod wave;

#[cfg(test)]
extern crate self as ludus_sense;
#[cfg(test)]
#[path = "../tests/support/fixtures.rs"]
mod test_fixtures;
