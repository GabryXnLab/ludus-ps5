//! Dal comando ricevuto al modulo che lo esegue.

use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};

use ludus_proto::{Command, Reply, Request};

use super::Daemon;

impl Daemon {
    pub(super) fn handle(self: &Arc<Self>, request: Request, writer: &Arc<Mutex<UnixStream>>) -> Reply {
        match request.cmd {
            Command::Status => Reply { status: Some(self.status()), ..Reply::ok(request.id) },
            Command::Subscribe => self.subscribe(request.id, writer),
            Command::Act { lan, look, expect } => self.act(request.id, &lan, look, expect.as_deref()),
            Command::Pause => self.pause(request.id),
            Command::Resume => self.resume(request.id),
            Command::Goal { text } => self.set_goal(request.id, text),
            Command::Approve { ttl_ms } => self.approve(request.id, ttl_ms),
            Command::Assist { on: true, rules, shadow, ttl_s } => self.assist_on(request.id, rules, shadow, ttl_s),
            Command::Assist { on: false, .. } => self.assist_off(request.id),
            Command::AssistSet { game, action, on } => self.assist_set(request.id, &game, action, on),
            Command::ReflexList => self.reflex_list(request.id),
            Command::ReflexEnable { rule } => self.reflex_set(request.id, &rule, true),
            Command::ReflexDisable { rule } => self.reflex_set(request.id, &rule, false),
            Command::SettingsList { by, held } => self.settings_list(request.id, by, held),
            Command::SettingsSet { setting, value } => self.settings_put(request.id, &setting, Some(value)),
            Command::SettingsReset { setting } => self.settings_put(request.id, &setting, None),
            Command::Demo { scope, name } => self.start_demo(request.id, scope, name),
            Command::DemoStop => self.stop_demo(request.id),
            Command::DemoMark { text } => self.mark_demo(request.id, text),
            Command::Snap { path } => self.snap(request.id, &path),
            Command::Rec { path } => self.rec_start(request.id, &path),
            Command::RecStop => self.rec_stop(request.id),
            Command::Up => self.up(request.id),
            Command::Down => self.down(request.id),
            Command::Stop => self.stop_all(request.id),
        }
    }
}
