//! La risposta di `status`.

use std::sync::atomic::Ordering;

use ludus_proto::Status;
use ludus_sense::source::FrameSource;

use super::Daemon;

impl Daemon {
    pub fn status(&self) -> Status {
        let assist = self.switches_status();
        let state = self.state.lock().unwrap();
        let owner = self.owner.lock().unwrap();
        Status {
            version: env!("CARGO_PKG_VERSION").to_string(),
            uptime_s: self.started.elapsed().as_secs_f64(),
            console: state.console,
            stream: state.stream,
            screen: state.screen.clone(),
            frames: self.sense.lock().unwrap().as_ref().map(FrameSource::count),
            rec: self.rec.lock().unwrap().as_ref().map(|r| r.path.clone()),
            paused: self.paused.load(Ordering::Relaxed),
            goal: self.goal.lock().unwrap().clone(),
            stream_error: state.stream_error.clone(),
            mode: Some(owner.mode()),
            owner: owner.presence(),
            assist,
        }
    }
}
