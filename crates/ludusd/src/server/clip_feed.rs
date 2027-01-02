//! Cosa fa tenere un ritaglio (`crate::clips`): i tasti del proprietario, quelli che il mixer manda al pad, e gli scatti
//! delle regole scelte. Gli scatti si leggono dagli eventi del demone, da un'iscrizione interna in un filo a parte.

use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::thread;

use ludus_pad::PadState;
use ludus_proto::{Event, EventKind};

use crate::clips::{epoch_of, ClipConfig, Clips};
use super::Daemon;

impl Daemon {
    /// Da chiamare una volta, prima delle sorgenti.
    pub fn attach_clips(&self, cfg: ClipConfig) -> Result<(), String> {
        let clips = Arc::new(Clips::start(cfg, epoch_of(self.now_ms()), self.now_ms())?);
        let (tx, rx) = UnixStream::pair().map_err(|e| format!("ritagli: {e}"))?;
        let r = self.subscribe(0, &Arc::new(Mutex::new(tx)));
        if let Some(e) = r.error {
            return Err(format!("ritagli: {e}"));
        }
        let to = Arc::clone(&clips);
        thread::spawn(move || {
            for line in BufReader::new(rx).lines().map_while(Result::ok) {
                let Ok(e) = serde_json::from_str::<Event>(&line) else { continue };
                if let Some(why) = why(&to, &e.kind) {
                    to.fact((e.t * 1000.0) as u64, why);
                }
            }
        });
        let _ = self.clips.set(clips);
        Ok(())
    }

    /// Tasti del proprietario appena scesi.
    pub(super) fn clip_press(&self, t_ms: u64, prev: &PadState, s: &PadState) {
        let Some(clips) = self.clips.get() else { return };
        for b in clips.buttons.iter().filter(|b| s.pressed(**b) && !prev.pressed(**b)) {
            clips.fact(t_ms, format!("owner:{}", b.name()));
        }
    }

    /// Tasti del demone appena scesi sul pad: un'azione ne può premere più d'uno, e non subito.
    pub(super) fn clip_output(&self, t_ms: u64, s: &PadState) {
        let Some(clips) = self.clips.get() else { return };
        let prev = PadState { buttons: clips.output.swap(s.buttons, Ordering::Relaxed), ..PadState::default() };
        for b in clips.buttons.iter().filter(|b| s.pressed(**b) && !prev.pressed(**b)) {
            clips.fact(t_ms, format!("daemon:{}", b.name()));
        }
    }
}

fn why(clips: &Clips, kind: &EventKind) -> Option<String> {
    match kind {
        EventKind::ReflexFired { rule, .. } => clips.rules.contains(rule).then(|| format!("rule:{rule}")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use ludus_sense::source::SourceConfig;

    use super::super::test_support::{act, call, wait_until};

    fn with_clips(tag: &str) -> (Arc<Daemon>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("ludus-test-{}-clipfeed-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let d = Daemon::new();
        d.set_owner_policy(crate::owner::Policy::Observe);
        let cfg = serde_json::json!({"dir": dir, "buttons": ["R1"], "rules": ["suono"], "keep_free_bytes": 0});
        d.attach_clips(serde_json::from_value(cfg).unwrap()).unwrap();
        // un'immagine ogni 20 ms, per sempre
        let script = "while :; do printf '%8s' ''; sleep 0.02; done";
        d.attach_sense(SourceConfig { command: ["sh", "-c", script].map(String::from).to_vec(), width: 2, height: 1 });
        (d, dir)
    }

    fn headers(dir: &Path) -> Vec<serde_json::Value> {
        let files = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "clip"));
        files.map(|p| serde_json::from_slice(std::fs::read(p).unwrap().split(|&b| b == b'\n').next().unwrap()).unwrap()).collect()
    }

    /// Un fatto per ogni strada: il ritaglio deve nominarlo.
    #[test]
    fn each_source_of_facts_leaves_a_clip() {
        type Do = fn(&Arc<Daemon>);
        let cases: [(&str, Do); 3] = [
            ("owner:R1", |d| {
                let mut pad = ludus_pad::Mixer::new();
                let action = ludus_proto::lan::parse("R1:80").unwrap();
                pad.submit("a", ludus_proto::Priority::Owner, &action, None, 0).unwrap();
                let (pressed, _) = pad.tick(0);
                d.owner_sample(d.now_ms(), &pressed);
            }),
            ("daemon:R1", |d| assert!(call(d, act("R1:80")).ok)),
            ("rule:suono", |d| d.emit(crate::reflex::fired("suono".into(), 1, 0.0, true), false)),
        ];
        thread::scope(|s| {
            for (i, (name, go)) in cases.into_iter().enumerate() {
                s.spawn(move || {
                    let (d, dir) = with_clips(&i.to_string());
                    wait_until("nessuna immagine", || d.sense.lock().unwrap().as_ref().is_some_and(|s| s.latest().is_some()));
                    thread::sleep(Duration::from_millis(100));
                    go(&d);
                    wait_until(name, || !headers(&dir).is_empty());
                    let h = &headers(&dir)[0];
                    assert_eq!(h["why"][0][1], name);
                    assert!(h["t"].as_array().unwrap().len() > 3, "{h}");
                    let _ = std::fs::remove_dir_all(&dir);
                });
            }
        });
    }

    /// Ad assistenza spenta l'ascolto vede lo stesso le immagini, e il suo scatto vale un ritaglio.
    #[test]
    fn listening_needs_no_assistance() {
        let dir = std::env::temp_dir().join(format!("ludus-test-{}-clipfeed-listen", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rule = dir.with_extension("json");
        // lo script sotto manda spazi: grigio 32
        let text = r#"{"id":"grigio","owner":"owner","scope":"game.x","when":{"color":[32,32,32],"roi":[0,0,1280,720]},"do":{"emit":"visto"}}"#;
        std::fs::write(&rule, text).unwrap();
        let d = Daemon::new();
        let cfg = serde_json::json!({"dir": dir, "rules": ["grigio"], "keep_free_bytes": 0, "listen": {"rules": [rule]}});
        d.attach_clips(serde_json::from_value(cfg).unwrap()).unwrap();
        let script = "while :; do printf '%8s' ''; sleep 0.02; done";
        d.attach_sense(SourceConfig { command: ["sh", "-c", script].map(String::from).to_vec(), width: 2, height: 1 });
        wait_until("nessun ritaglio", || !headers(&dir).is_empty());
        assert_eq!(headers(&dir)[0]["why"][0][1], "rule:grigio");
        let diary = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).find(|p| p.to_str().unwrap().ends_with(".facts.part")).unwrap();
        assert!(std::fs::read_to_string(diary).unwrap().contains(r#""rule":"grigio""#));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&rule);
    }

    /// Una regola come `[R1; +350 R1]` preme due volte: servono tutte e due, quando arrivano al pad.
    #[test]
    fn every_press_of_a_sequence_is_a_fact() {
        let (d, dir) = with_clips("sequenza");
        wait_until("nessuna immagine", || d.sense.lock().unwrap().as_ref().is_some_and(|s| s.latest().is_some()));
        let sent = d.now_ms();
        assert!(call(&d, act("[+100 R1; +500 R1]")).ok);
        let presses = || -> Vec<u64> {
            let all = headers(&dir).into_iter().flat_map(|h| h["why"].as_array().unwrap().clone());
            all.filter(|w| w[1] == "daemon:R1").map(|w| w[0].as_u64().unwrap()).collect()
        };
        wait_until("due pressioni", || presses().len() == 2);
        let mut p = presses();
        p.sort_unstable();
        assert!(p[0] >= sent + 100 && p[1] >= p[0] + 400, "{sent} {p:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn off_without_configuration() {
        assert!(crate::clips::load(Path::new("/nonesiste/clips.json")).unwrap().is_none()); // ermetico: un file che non c'è
        assert!(Daemon::new().clips.get().is_none());
    }
}
