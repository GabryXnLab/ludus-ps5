//! Riflessi: regole e motore (ARCHITETTURA §6). Le regole si validano con `Rule::parse` (come
//! `proto/schemas/rule.schema.json`) e si caricano in `Engine`, puro e deterministico: lo innesta `ludusd` (DB.6) e lo
//! usa `ludus reflex test` su una sessione registrata.

mod cross;
pub mod engine;
pub mod rule;
pub mod taught;

pub use engine::{Engine, Fire, Outcome, SoundResolver};
pub use rule::{Condition, Do, Leaf, Owner, Rule};

#[cfg(test)]
mod tests {
    use super::*;
    use ludus_proto::event::{Priority, SuspendReason};
    use ludus_sense::sound::SoundParams;

    fn examples(kind: &str) -> Vec<serde_json::Value> {
        let p = format!("{}/../../proto/examples/{kind}/rule.jsonl", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&p).unwrap().lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn no_sounds(name: &str) -> Result<(Vec<i16>, SoundParams), String> {
        Err(format!("nessun campione «{name}»"))
    }

    fn engine(rules: &[&str]) -> Engine {
        let mut e = Engine::new();
        for r in rules {
            e.add(Rule::parse(r).unwrap(), 0, &mut no_sounds).unwrap();
        }
        e
    }

    fn fired(out: &[Outcome]) -> Vec<(String, u64)> {
        out.iter().filter_map(|o| if let Outcome::Fired(f) = o { Some((f.rule.clone(), f.t_ms)) } else { None }).collect()
    }

    fn suspended(out: &[Outcome]) -> Vec<SuspendReason> {
        out.iter().filter_map(|o| if let Outcome::Suspended { reason, .. } = o { Some(*reason) } else { None }).collect()
    }

    #[test]
    fn examples_follow_the_schema() {
        let valid = examples("valid");
        assert_eq!(valid.len(), 10);
        for v in &valid {
            Rule::from_value(v).unwrap_or_else(|e| panic!("{v}: {e}"));
        }
        let invalid = examples("invalid");
        assert_eq!(invalid.len(), 20);
        for v in &invalid {
            assert!(Rule::from_value(&v["doc"]).is_err(), "accettato: {}", v["why"]);
        }
        let r = Rule::from_value(&valid[1]).unwrap();
        assert_eq!(r.priority, Priority::Reflex, "predefinito");
        assert!(matches!(r.when, Condition::All(ref c, _) if c.len() == 2));
        let dodge = Rule::from_value(&valid[6]).unwrap();
        assert!(dodge.assist && dodge.owner == Owner::Owner && dodge.act == Do::Lan("R1".into()));
    }

    #[test]
    fn schema_corners() {
        let base = |when: &str, extra: &str| format!(r#"{{"id":"r","owner":"system","scope":"ps5","when":{when},"do":"X"{extra}}}"#);
        let ok = [
            base(r#"{"event":"goal.failed:stuck"}"#, ""),
            base(r#"{"screen":"!game.*","stable_ms":100}"#, ""),
            base(r#"{"not":{"all":[{"screen":"a"},{"audio":"c","threshold":1}]}}"#, ""),
            base(r#"{"color":[1,2,3],"roi":[0,0,1280,720],"tolerance":0}"#, r#","cooldown_ms":0,"version":2"#),
            base(r#"{"screen":"a"}"#, r#","max_fires":3.0"#),
        ];
        for r in &ok {
            Rule::parse(r).unwrap_or_else(|e| panic!("{r}: {e}"));
        }
        let ko = [
            base(r#"{"event":"goal.failed","stable_ms":10}"#, ""),
            base(r#"{"not":{"screen":"a"},"hold_frames":2}"#, ""),
            base(r#"{"color":[1,2],"roi":[0,0,1,1]}"#, ""),
            base(r#"{"color":[1,2,3],"roi":[0,0,1,1],"min_share":0}"#, ""),
            base(r#"{"color":[1,2,3],"roi":[0,0,1,1],"min_share":1.01}"#, ""),
            base(r#"{"color":[1,2,3],"roi":[0,0,1,1],"min_share":"0.2"}"#, ""),
            base(r#"{"screen":"a","min_share":0.2}"#, ""),
            base(r#"{"hash":"F0E1D2C3B4A59687","roi":[0,0,1,1]}"#, ""),
            base(r#"{"screen":"Game"}"#, ""),
            base(r#"{"all":[]}"#, ""),
            base(r#"{"screen":"a","hold_frames":0}"#, ""),
            base(r#"{"audio":"c","threshold":1.5}"#, ""),
            base(r#"{"template":"t","roi":[0,0,1281,1]}"#, ""),
            base(r#"{"screen":"a"}"#, r#","max_fires":0"#),
            base(r#"{"screen":"a"}"#, r#","rate_limit":{"count":1}"#),
            base(r#"{"screen":"a"}"#, r#","extra":1"#),
            base(r#"{"screen":"a"}"#, r#","priority":"urgent""#),
            r#"{"id":"r","owner":"system","scope":"ps5","when":{"screen":"a"},"do":{"emit":"Bad"}}"#.into(),
            r#"{"id":"r","owner":"system","scope":"game","when":{"screen":"a"},"do":"X"}"#.into(),
            r#"{"id":"R","owner":"system","scope":"ps5","when":{"screen":"a"},"do":"X"}"#.into(),
        ];
        for r in &ko {
            assert!(Rule::parse(r).is_err(), "accettato: {r}");
        }
    }

    const EV: &str = r#"{"id":"ev","owner":"system","scope":"ps5","when":{"event":"goal.failed"},"do":{"emit":"x"}"#;

    #[test]
    fn cooldown_drops_triggers_in_between() {
        let mut e = engine(&[&format!(r#"{EV},"cooldown_ms":500}}"#)]);
        assert_eq!(fired(&e.on_event(0, "goal.failed:stuck")).len(), 1, "il dettaglio non conta se la regola non lo dice");
        assert!(fired(&e.on_event(100, "goal.failed")).is_empty(), "in cooldown");
        assert!(fired(&e.on_event(450, "goal.done")).is_empty(), "altro evento");
        assert_eq!(fired(&e.on_event(600, "goal.failed")), [("ev".into(), 600)]);
        assert_eq!(e.fires("ev"), Some(2));
    }

    #[test]
    fn max_fires_suspends_after_the_last_fire() {
        let mut e = engine(&[&format!(r#"{EV},"max_fires":2}}"#)]);
        assert_eq!(fired(&e.on_event(0, "goal.failed")).len(), 1);
        let out = e.on_event(10, "goal.failed");
        assert_eq!((fired(&out).len(), suspended(&out)), (1, vec![SuspendReason::MaxFires]));
        let out = e.on_event(20, "goal.failed");
        assert!(out.is_empty(), "sospesa, e rule_suspended una volta sola: {out:?}");
        assert_eq!(e.suspended("ev"), Some(SuspendReason::MaxFires));
    }

    #[test]
    fn ttl_expires_the_rule() {
        let agent = r#"{"id":"a","owner":"agent","scope":"ps5","when":{"event":"x"},"do":"O","ttl_s":1,"max_fires":100}"#;
        let mut e = Engine::new();
        e.add(Rule::parse(agent).unwrap(), 5_000, &mut no_sounds).unwrap();
        assert_eq!(fired(&e.on_event(5_999, "x")).len(), 1);
        let out = e.on_event(6_000, "x");
        assert_eq!((fired(&out).len(), suspended(&out)), (0, vec![SuspendReason::Ttl]));
        assert!(e.tick(7_000).is_empty());
        // tick da solo scade anche senza ingressi
        let mut e = Engine::new();
        e.add(Rule::parse(agent).unwrap(), 0, &mut no_sounds).unwrap();
        assert!(e.tick(999).is_empty());
        assert_eq!(suspended(&e.tick(1_000)), [SuspendReason::Ttl]);
    }

    #[test]
    fn rate_limit_burst_suspends() {
        let mut e = engine(&[&format!(r#"{EV},"rate_limit":{{"count":2,"per_ms":1000}}}}"#)]);
        assert_eq!(fired(&e.on_event(0, "goal.failed")).len(), 1);
        assert_eq!(fired(&e.on_event(100, "goal.failed")).len(), 1);
        let out = e.on_event(200, "goal.failed");
        assert_eq!((fired(&out).len(), suspended(&out)), (0, vec![SuspendReason::Burst]));
        // la finestra scorre: a ritmo lento non scatta mai il limite
        let mut e = engine(&[&format!(r#"{EV},"rate_limit":{{"count":2,"per_ms":1000}}}}"#)]);
        for t in (0..5_000).step_by(500) {
            assert_eq!(fired(&e.on_event(t, "goal.failed")).len(), 1, "t {t}");
        }
    }

    fn frame(red: bool) -> Vec<u8> {
        // 128×72: un decimo del frame logico; la roi [40,660,120,20] diventa [4,66,12,2]
        let mut f = vec![0u8; 128 * 72 * 4];
        if red {
            for y in 66..68 {
                for x in 4..16 {
                    let i = (y * 128 + x) * 4;
                    f[i..i + 3].copy_from_slice(&[25, 35, 205]); // BGR
                }
            }
        }
        f
    }

    #[test]
    fn all_with_hold_frames_and_rearm() {
        let r = r#"{"id":"hp","owner":"system","scope":"game.a","when":{"all":[{"screen":"game.a.play"},
            {"color":[200,30,30],"roi":[40,660,120,20],"tolerance":25,"hold_frames":3}]},"do":"O"}"#;
        let mut e = engine(&[r]);
        let (red, dark) = (frame(true), frame(false));
        let f = |e: &mut Engine, t, img: &[u8]| fired(&e.on_frame(t, 128, 72, img)).len();
        assert_eq!(f(&mut e, 0, &red) + f(&mut e, 16, &red) + f(&mut e, 33, &red), 0, "schermata sconosciuta");
        assert_eq!(fired(&e.on_screen(40, Some("game.a.play"))).len(), 1, "il colore era già acceso da 3 frame");
        assert_eq!(f(&mut e, 50, &red) + f(&mut e, 66, &red), 0, "resta acceso: niente nuovo fronte");
        assert_eq!(f(&mut e, 116, &dark), 0);
        assert_eq!((f(&mut e, 133, &red), f(&mut e, 150, &red), f(&mut e, 166, &red)), (0, 0, 1), "riarmata, hold 3");
        e.on_screen(170, Some("game.a.menu"));
        assert_eq!(f(&mut e, 183, &dark) + f(&mut e, 200, &red), 0);
    }

    #[test]
    fn disabled_rule_does_not_fire_and_rearms() {
        let mut e = engine(&[&format!(r#"{EV}}}"#)]);
        assert_eq!(e.enabled("r"), None);
        assert!(!e.set_enabled("nessuna", false));
        let id = e.rules().next().unwrap().id.clone();
        assert!(e.set_enabled(&id, false) && e.enabled(&id) == Some(false));
        assert_eq!(fired(&e.on_event(0, "goal.failed")).len(), 0);
        assert!(e.set_enabled(&id, true));
        assert_eq!(fired(&e.on_event(10, "goal.failed")).len(), 1);
        assert_eq!(e.fires(&id), Some(1));
    }

    #[test]
    fn any_not_and_stable_ms() {
        let any = r#"{"id":"any","owner":"system","scope":"ps5","when":{"any":[{"event":"notif"},{"screen":"ps5.home"}]},"do":{"emit":"y"}}"#;
        let not = r#"{"id":"not","owner":"owner","scope":"shared","when":{"not":{"screen":"game.*"}},"do":{"goal":"goal g"},"priority":"owner"}"#;
        let st = r#"{"id":"st","owner":"system","scope":"ps5","when":{"screen":"ps5.store","stable_ms":100},"do":"O"}"#;
        let mut e = engine(&[any, not, st]);
        assert_eq!(fired(&e.on_event(0, "notif")), [("any".into(), 0)]);
        assert_eq!(fired(&e.on_screen(10, Some("game.zzz"))), [], "notif era un impulso; game.* nega not");
        assert_eq!(fired(&e.on_screen(20, Some("ps5.home"))), [("any".into(), 20), ("not".into(), 20)]);
        assert_eq!(fired(&e.on_screen(30, Some("ps5.store"))), [], "not resta acceso, any si spegne");
        assert_eq!(fired(&e.on_screen(80, Some("ps5.store"))), [], "stabile da 50 ms");
        assert_eq!(fired(&e.on_screen(130, Some("ps5.store"))), [("st".into(), 130)]);
        assert_eq!(fired(&e.on_screen(140, None)), [], "sconosciuta: not era già acceso");
    }

    #[test]
    fn add_rejects_what_the_schema_cannot() {
        let mut e = Engine::new();
        let assist = |d: &str| {
            format!(r#"{{"id":"d","owner":"owner","assist":true,"scope":"game.zzz","when":{{"event":"x"}},"do":"{d}","cooldown_ms":400,"max_fires":20}}"#)
        };
        for d in ["PS", "L 90 1 200", "R1:1200", "[R1;+900 X:200]", "wait screen=x 100", "ZZ"] {
            assert!(e.add(Rule::parse(&assist(d)).unwrap(), 0, &mut no_sounds).is_err(), "accettato {d}");
        }
        e.add(Rule::parse(&assist("[R1;+100 R2 1 200]")).unwrap(), 0, &mut no_sounds).unwrap();
        assert!(e.add(Rule::parse(&assist("R1")).unwrap(), 0, &mut no_sounds).is_err(), "id doppio");
        let tpl = r#"{"id":"t","owner":"system","scope":"ps5","when":{"template":"t","roi":[0,0,10,10]},"do":"X"}"#;
        assert!(e.add(Rule::parse(tpl).unwrap(), 0, &mut no_sounds).unwrap_err().contains("F3.3"));
        let au = r#"{"id":"au","owner":"system","scope":"ps5","when":{"audio":"nope"},"do":"X"}"#;
        assert!(e.add(Rule::parse(au).unwrap(), 0, &mut no_sounds).unwrap_err().contains("nope"));
        assert!(e.remove("d") && !e.remove("d"));
    }

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        }
    }

    fn chirp() -> Vec<i16> {
        let n = 48_000 * 300 / 1000;
        (0..n)
            .map(|i| {
                let t = i as f64 / 48_000.0;
                let env = (t / 0.005).min(1.0) * ((0.3 - t) / 0.03).min(1.0);
                (9000.0 * env * (2.0 * std::f64::consts::PI * (600.0 * t + 4000.0 * t * t)).sin()) as i16
            })
            .collect()
    }

    #[test]
    fn audio_fires_on_the_sample_with_threshold_override() {
        let sample = chirp();
        let mut sounds = |name: &str| {
            assert_eq!(name, "cue");
            Ok((sample.clone(), SoundParams { prefix_ms: 100, threshold: 0.99, bands: [200.0, 8000.0], method: ludus_sense::sound::Method::Mel }))
        };
        let rule = r#"{"id":"dodge","owner":"owner","assist":true,"scope":"game.zzz","when":{"audio":"cue","threshold":0.6},"do":"R1","cooldown_ms":400,"max_fires":10}"#;
        let mut e = Engine::new();
        e.add(Rule::parse(rule).unwrap(), 0, &mut sounds).unwrap();
        let mut rng = Rng(7);
        let mut mono: Vec<i16> = (0..48_000 * 3).map(|_| (rng.next() * 200.0) as i16).collect();
        let onset = 48_000;
        mono[onset..onset + sample.len()].iter_mut().zip(&sample).for_each(|(a, b)| *a = a.saturating_add(*b));
        let mut fires = Vec::new();
        for (b, chunk) in mono.chunks(480).enumerate() {
            let pcm: Vec<i16> = chunk.iter().flat_map(|&x| [x, x]).collect();
            for o in e.on_audio((b as u64 + 1) * 10, &pcm) {
                if let Outcome::Fired(f) = o {
                    fires.push(f);
                }
            }
        }
        assert_eq!(fires.len(), 1, "{fires:?}");
        let f = &fires[0];
        assert!(f.lan.is_some() && f.priority == Priority::Reflex);
        let onset_est = f.t_ms as f64 - f.signal_ago_ms.unwrap() as f64;
        assert!((onset_est - 1000.0).abs() <= 20.0, "inizio stimato {onset_est} ms, scatto a {} ms", f.t_ms);
        assert!(f.t_ms >= 1100 && f.t_ms <= 1160, "scatto a {} ms", f.t_ms);
    }

    #[test]
    fn assist_duration_counts_the_gaps_between_steps() {
        let assist = |d: &str| {
            format!(r#"{{"id":"d","owner":"owner","assist":true,"scope":"game.zzz","when":{{"event":"x"}},"do":"{d}","cooldown_ms":400,"max_fires":20}}"#)
        };
        let add = |d: &str| Engine::new().add(Rule::parse(&assist(d)).unwrap(), 0, &mut no_sounds);
        assert!(add("R1:480\\nR1:480").is_ok(), "480 + 40 + 480 = 1000 ms");
        assert!(add("R1:500\\nR1:500").is_err(), "sul pad dura 1040 ms");
        // La somma non deve traboccare e tornare sotto il tetto.
        assert!(add(&vec!["R1:600000"; 7159].join("\\n")).is_err());
    }

    #[test]
    fn huge_ttl_does_not_overflow() {
        let mut e = engine(&[r#"{"id":"t","owner":"agent","scope":"shared","when":{"event":"x"},"do":"O","ttl_s":18446744073709551615,"max_fires":5}"#]);
        assert_eq!(fired(&e.on_event(1000, "x")).len(), 1);
    }

    /// Frame 1920×1080 nero con un quadrato `side`×`side` rosso in (`x`, `y`).
    fn flash(x: usize, y: usize, side: usize) -> Vec<u8> {
        let mut f = vec![0u8; 1920 * 1080 * 4];
        for row in y..y + side {
            f[(row * 1920 + x) * 4..(row * 1920 + x + side) * 4].copy_from_slice(&[30, 30, 200, 255].repeat(side));
        }
        f
    }

    fn red_rule(extra: &str) -> Engine {
        engine(&[&format!(
            r#"{{"id":"c","owner":"system","scope":"ps5","when":{{"color":[200,30,30],"roi":[0,0,1280,720]{extra}}},"do":"O"}}"#
        )])
    }

    #[test]
    fn min_share_finds_a_small_flash_anywhere() {
        // 24×24 su 1920×1080 = 0,028% dello schermo, fuori dalla griglia rada di passo 23.
        for (x, y) in [(1, 1), (967, 541), (1890, 1050)] {
            let frame = flash(x, y, 24);
            assert!(fired(&red_rule("").on_frame(0, 1920, 1080, &frame)).is_empty(), "senza min_share serve metà roi");
            assert_eq!(fired(&red_rule(r#","min_share":0.0002"#).on_frame(0, 1920, 1080, &frame)).len(), 1, "({x}, {y})");
            assert!(fired(&red_rule(r#","min_share":0.001"#).on_frame(0, 1920, 1080, &frame)).is_empty(), "quota sotto soglia");
        }
    }

    #[test]
    fn min_share_is_inclusive_and_defaults_to_half() {
        // 2 pixel su 4.
        let half = [[30, 30, 200, 255], [30, 30, 200, 255], [0; 4], [0; 4]].concat();
        for (extra, n) in [("", 1), (r#","min_share":0.5"#, 1), (r#","min_share":0.51"#, 0), (r#","min_share":1"#, 0)] {
            let mut e = engine(&[&format!(r#"{{"id":"c","owner":"system","scope":"ps5","when":{{"color":[200,30,30],"roi":[0,0,1280,720]{extra}}},"do":"O"}}"#)]);
            assert_eq!(fired(&e.on_frame(0, 4, 1, &half)).len(), n, "{extra}");
        }
    }

    #[test]
    fn frame_with_huge_declared_size_does_not_overflow() {
        let mut e = engine(&[r#"{"id":"c","owner":"system","scope":"ps5","when":{"color":[200,30,30],"roi":[40,660,120,20],"tolerance":25},"do":"O"}"#]);
        assert!(fired(&e.on_frame(0, u32::MAX, u32::MAX, &[0; 16])).is_empty());
    }
}
