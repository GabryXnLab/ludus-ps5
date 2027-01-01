//! L'orologio dei giochi finti: avanza solo quando chi guarda aspetta o chiede un fotogramma. Con quello vero, a macchina carica
//! un fotogramma arrivava dopo la scadenza che il test voleva provare.

use std::time::{Duration, Instant};

/// Quanto costa un fotogramma.
const FRAME: Duration = Duration::from_millis(5);

pub struct Clock(Instant);

impl Default for Clock {
    fn default() -> Self {
        Self(Instant::now())
    }
}

impl Clock {
    pub fn now(&self) -> Instant {
        self.0
    }

    pub fn pass(&mut self, time: Duration) {
        self.0 += time;
    }

    pub fn frame(&mut self) {
        self.pass(FRAME);
    }
}
