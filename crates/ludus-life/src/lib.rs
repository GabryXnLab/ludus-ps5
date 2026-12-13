//! Ciclo di vita (ARCHITETTURA §3): console PS5 (F1.5) e supervisore dello stream chiaki-ng (F1.6).

pub mod console;
pub mod stream;

pub use console::{Console, ConsoleConfig, LifeError};
pub use stream::{is_in_use, Clock, FrameProbe, SharedFrames, StreamConfig, Supervisor, SystemClock};
