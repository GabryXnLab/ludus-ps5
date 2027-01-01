use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use ludus_proto::ConsoleState;

#[derive(Debug)]
pub enum LifeError {
    /// Il file della chiave non è leggibile o è vuoto; mai il suo contenuto.
    Key(PathBuf, String),
    Spawn(String),
    /// La console non è diventata `ready` entro il tempo dato.
    Timeout(ConsoleState),
}

impl std::fmt::Display for LifeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LifeError::Key(p, why) => write!(f, "chiave di registrazione {}: {why}", p.display()),
            LifeError::Spawn(why) => write!(f, "comando chiaki-ng non avviabile: {why}"),
            LifeError::Timeout(last) => write!(f, "console non pronta, ultimo stato {last:?}"),
        }
    }
}

impl std::error::Error for LifeError {}

#[derive(Debug, Clone)]
pub struct ConsoleConfig {
    /// Comando base di chiaki-ng, a cui si accodano `discover …` / `wakeup …`.
    pub base_cmd: Vec<String>,
    pub host: String,
    pub key_file: PathBuf,
    pub discover_timeout: Duration,
    pub poll_interval: Duration,
}

impl ConsoleConfig {
    pub fn new(host: impl Into<String>, key_file: impl Into<PathBuf>) -> Self {
        Self {
            base_cmd: vec!["flatpak".into(), "run".into(), "io.github.streetpea.Chiaki4deck".into()],
            host: host.into(),
            key_file: key_file.into(),
            discover_timeout: Duration::from_secs(3),
            poll_interval: Duration::from_secs(1),
        }
    }
}

pub struct Console {
    cfg: ConsoleConfig,
}

impl Console {
    pub fn new(cfg: ConsoleConfig) -> Self {
        Self { cfg }
    }

    fn command(&self) -> Result<Command, LifeError> {
        let (prog, args) = self.cfg.base_cmd.split_first().ok_or_else(|| LifeError::Spawn("comando base vuoto".into()))?;
        let mut c = Command::new(prog);
        c.args(args);
        Ok(c)
    }

    /// `Absent` se il comando non risponde entro il timeout, esce con errore o non stampa `State:`.
    pub fn discover(&self) -> ConsoleState {
        let Ok(mut cmd) = self.command() else { return ConsoleState::Absent };
        cmd.args(["discover", "-h", &self.cfg.host]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let Ok(mut child) = cmd.spawn() else { return ConsoleState::Absent };
        let out = child.stdout.take().expect("stdout piped");
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut s = Vec::new();
            // Con un tetto: `discover` stampa poche righe, un comando guasto non deve riempire la memoria.
            let _ = out.take(1 << 20).read_to_end(&mut s);
            let _ = tx.send(String::from_utf8_lossy(&s).into_owned());
        });
        match rx.recv_timeout(self.cfg.discover_timeout) {
            Ok(text) => {
                let _ = child.wait();
                parse_state(&text)
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                ConsoleState::Absent
            }
        }
    }

    pub fn wakeup(&self) -> Result<(), LifeError> {
        self.wakeup_within(self.cfg.discover_timeout)
    }

    /// Un comando che non torna entro `limit` si chiude: il giro seguente lo rimanda se la console dorme ancora.
    fn wakeup_within(&self, limit: Duration) -> Result<(), LifeError> {
        let key = std::fs::read_to_string(&self.cfg.key_file)
            .map_err(|e| LifeError::Key(self.cfg.key_file.clone(), e.kind().to_string()))?;
        let key = key.trim();
        if key.is_empty() {
            return Err(LifeError::Key(self.cfg.key_file.clone(), "vuota".into()));
        }
        let mut cmd = self.command()?;
        let mut child = cmd
            .args(["wakeup", "-5", "-h", &self.cfg.host, "-r", key])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| LifeError::Spawn(e.kind().to_string()))?;
        let deadline = Instant::now() + limit;
        while matches!(child.try_wait(), Ok(None)) {
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }

    /// Polling di `discover`; `wakeup` a ogni giro finché è `standby`, fino a `ready`.
    pub fn wake_until_ready(&self, timeout: Duration) -> Result<(), LifeError> {
        let deadline = Instant::now() + timeout;
        loop {
            let state = self.discover();
            match state {
                ConsoleState::Ready => return Ok(()),
                ConsoleState::Standby => self.wakeup_within(deadline.saturating_duration_since(Instant::now()))?,
                _ => {}
            }
            if Instant::now() + self.cfg.poll_interval > deadline {
                return Err(LifeError::Timeout(state));
            }
            std::thread::sleep(self.cfg.poll_interval);
        }
    }

    /// Polling di `discover` dopo una richiesta di riposo, fino a `standby`. Mentre si addormenta la
    /// PS5 non risponde per qualche secondo (visto su ludus-pc): `absent` lì non è un errore.
    pub fn wait_standby(&self, timeout: Duration) -> Result<(), LifeError> {
        let deadline = Instant::now() + timeout;
        loop {
            let state = self.discover();
            if state == ConsoleState::Standby {
                return Ok(());
            }
            if Instant::now() + self.cfg.poll_interval > deadline {
                return Err(LifeError::Timeout(state));
            }
            std::thread::sleep(self.cfg.poll_interval);
        }
    }
}

pub fn parse_state(text: &str) -> ConsoleState {
    for line in text.lines() {
        let Some((k, v)) = line.split_once(':') else { continue };
        // chiaki-ng 1.10 antepone il livello di log: «[I] State: ready».
        let k = k.trim();
        let k = k.strip_prefix('[').and_then(|r| r.split_once(']')).map_or(k, |(_, r)| r.trim());
        if !k.eq_ignore_ascii_case("state") {
            continue;
        }
        let v = v.trim().to_ascii_lowercase();
        return if v.starts_with("ready") {
            ConsoleState::Ready
        } else if v.starts_with("standby") {
            ConsoleState::Standby
        } else {
            ConsoleState::Absent
        };
    }
    ConsoleState::Absent
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_tollerante() {
        assert_eq!(parse_state("Discovered Host:\n  State: ready\n"), ConsoleState::Ready);
        assert_eq!(parse_state("state:  STANDBY \n"), ConsoleState::Standby);
        assert_eq!(parse_state("State: Ready"), ConsoleState::Ready);
        assert_eq!(parse_state(""), ConsoleState::Absent);
    }

    #[test]
    fn parse_uscita_vera_chiaki_1_10() {
        let out = "[I] --\n[I] Discovered Host:\n[I] State:                             ready\n[I] System Version:                    14200007\n[I] Host Name:                         PS5-563\n";
        assert_eq!(parse_state(out), ConsoleState::Ready);
        assert_eq!(parse_state("[I] State:   standby\n"), ConsoleState::Standby);
        assert_eq!(parse_state("State: boh"), ConsoleState::Absent);
    }
}
