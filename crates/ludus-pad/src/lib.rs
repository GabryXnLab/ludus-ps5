//! Controller virtuale (ARCHITETTURA §4): mixer a tracce e backend uinput.

pub mod mixer;
pub mod owner;
pub mod uinput;

pub use mixer::{Channel, Mixer, PadState, Rejection, TICK_MS};
pub use owner::{owner_lan, Activity};
#[cfg(unix)]
pub use owner::OwnerReader;
pub use uinput::{NullPad, PadSink};
#[cfg(unix)]
pub use uinput::UinputPad;
