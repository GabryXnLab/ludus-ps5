//! `ludus reflex test` su una sessione sintetica: la regola d'esempio `zzz_dodge` (proto/examples) con un campione
//! tagliato dalla sessione stessa. La prova su `fixtures/reflex/zzz_dodge` (audio vero) aspetta la seduta S1.

use std::process::Command;

use crate::common;

use common::{frame_session, redeclare_lines, session, tmp, FRAME_MS, START_MS};
use ludusd::reflex_cli::{format, test};
use ludusd::sound_cli::cut;

const ONSETS_MS: [f64; 5] = [1000.0, 3000.0, 5207.0, 7500.0, 11_000.0];

#[test]
fn dodge_rule_on_a_synthetic_session() {
    let dir = session("reflex", 14, &ONSETS_MS);
    let ws = tmp("reflex-ws");
    let zzz = ws.join("games/zzz");
    std::fs::create_dir_all(zzz.join("sounds")).unwrap();
    std::fs::create_dir_all(zzz.join("triggers")).unwrap();
    cut(&dir, START_MS + ONSETS_MS[0] as u64, &zzz.join("sounds/zzz_attack_cue"), 400).unwrap();
    // la regola valida di proto/examples, con la soglia dei campioni sintetici (sound_cli::DEFAULT_THRESHOLD)
    let example = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../proto/examples/valid/rule.jsonl")).unwrap();
    let mut rule: serde_json::Value =
        example.lines().map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap()).find(|r| r["id"] == "zzz_dodge").unwrap();
    rule["when"]["threshold"] = serde_json::json!(0.6);
    std::fs::write(zzz.join("triggers/dodge.json"), rule.to_string()).unwrap();

    let marks: Vec<f64> = ONSETS_MS.iter().map(|o| START_MS as f64 + o).collect();
    let r = test(&zzz.join("triggers/dodge"), &dir, &marks).unwrap();
    println!("{}", format(&r));
    assert_eq!((r.detected, r.marks, r.false_hits), (5, 5, 0));
    assert!(!r.not_audio && r.suspended.is_none());
    // prefisso di 100 ms + conferma e finestra: lo scatto arriva 100-160 ms dopo l'inizio del suono
    assert!(r.delays.iter().all(|d| (100.0..=160.0).contains(d)), "{:?}", r.delays);
    for ((_, onset), m) in r.fires.iter().zip(&marks) {
        assert!((onset.unwrap() - m).abs() <= 20.0);
    }

    // max_fires e rate_limit valgono come in ludusd: con max_fires 2 la regola si sospende al secondo scatto
    rule["max_fires"] = serde_json::json!(2);
    std::fs::write(zzz.join("triggers/dodge.json"), rule.to_string()).unwrap();
    let r = test(&zzz.join("triggers/dodge"), &dir, &marks).unwrap();
    assert_eq!((r.fires.len(), r.detected), (2, 2));
    assert!(format(&r).contains("sospesa a") && format(&r).contains("MaxFires"));

    // senza segni: solo gli scatti; una regola con condizioni non audio lo dice
    rule["max_fires"] = serde_json::json!(2000);
    std::fs::write(zzz.join("triggers/dodge.json"), rule.to_string()).unwrap();
    rule["when"] = serde_json::json!({"all": [{"audio": "zzz_attack_cue", "threshold": 0.6}, {"screen": "game.zzz.fight"}]});
    rule["assist"] = serde_json::json!(false);
    std::fs::write(zzz.join("triggers/both.json"), rule.to_string()).unwrap();
    let r = test(&zzz.join("triggers/both.json"), &dir, &[]).unwrap();
    assert!(r.not_audio && r.fires.is_empty());

    // la CLI è sottile: stessi numeri dal binario
    let marks_arg = marks.iter().map(|m| m.to_string()).collect::<Vec<_>>().join(",");
    let out = Command::new(env!("CARGO_BIN_EXE_ludus"))
        .args(["reflex", "test"])
        .arg(zzz.join("triggers/dodge"))
        .arg(&dir)
        .args(["--marks", &marks_arg])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("rilevati 5/5 (100.0 %), falsi 0"), "{text}");
    let bad = Command::new(env!("CARGO_BIN_EXE_ludus")).args(["reflex", "test"]).arg(ws.join("nessuna")).arg(&dir).output().unwrap();
    assert_eq!(bad.status.code(), Some(2));
}

/// Seconda automazione senza audio (DB.10): condizione `color` con `hold_frames` su una clip di frame sintetici.
#[test]
fn color_rule_on_a_synthetic_clip() {
    const RED: [(u64, u64); 3] = [(1000, 1500), (3000, 3600), (5000, 5300)];
    let dir = frame_session("reflex-color", 7, &RED);
    let ws = tmp("reflex-color-ws");
    std::fs::create_dir_all(ws.join("games/ps5/triggers")).unwrap();
    let rule = serde_json::json!({"id": "low_hp", "owner": "system", "scope": "ps5", "do": "O",
        "when": {"color": [200, 30, 30], "roi": [40, 660, 120, 20], "tolerance": 25, "hold_frames": 3}});
    let path = ws.join("games/ps5/triggers/low_hp.json");
    std::fs::write(&path, rule.to_string()).unwrap();

    let marks: Vec<f64> = RED.iter().map(|(a, _)| START_MS as f64 + *a as f64).collect();
    let r = test(&path, &dir, &marks).unwrap();
    println!("{}", format(&r));
    assert_eq!((r.detected, r.marks, r.false_hits), (3, 3, 0));
    assert!(!r.not_audio && r.suspended.is_none());
    // hold_frames 3: scatta al terzo frame rosso, 2 periodi dopo l'inizio (tolleranza di un frame)
    for (fire, m) in r.fires.iter().zip(&marks) {
        assert!((fire.0 - (m + 2.0 * FRAME_MS as f64)).abs() <= FRAME_MS as f64, "{fire:?} {m}");
    }
    let out = Command::new(env!("CARGO_BIN_EXE_ludus")).args(["reflex", "test"]).arg(&path).arg(&dir).args(["--marks", &marks.iter().map(|m| m.to_string()).collect::<Vec<_>>().join(",")]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("rilevati 3/3 (100.0 %), falsi 0"), "{text}");

    // un lampo più corto di hold_frames non scatta: nessun falso
    let short = frame_session("reflex-color-short", 3, &[(1000, 1040)]);
    assert!(test(&path, &short, &[]).unwrap().fires.is_empty());
}

/// Guardia: tempi enormi o decrescenti nei jsonl non fanno traboccare i calcoli di `reflex test`; un tempo negativo o
/// un frame fuori dalla sessione sono errori.
#[test]
fn hostile_times_in_the_session_do_not_panic() {
    let dir = frame_session("reflex-times", 2, &[(0, 500)]);
    let ws = tmp("reflex-times-ws");
    let rule = serde_json::json!({"id": "low_hp", "owner": "system", "scope": "ps5", "do": "O",
        "cooldown_ms": u64::MAX, "ttl_s": u64::MAX, "rate_limit": {"count": 1, "per_ms": u64::MAX},
        "when": {"color": [200, 30, 30], "roi": [40, 660, 120, 20], "tolerance": 25, "stable_ms": 1}});
    let path = ws.join("low_hp.json");
    std::fs::write(&path, rule.to_string()).unwrap();
    let frames = |times: &[&str]| {
        let text: String = times.iter().map(|t| format!("{{\"t_ms\":{t},\"file\":\"frames/000000.rgb\"}}\n")).collect();
        std::fs::write(dir.join("frames.jsonl"), text).unwrap();
        redeclare_lines(&dir);
    };
    let max = u64::MAX.to_string();
    frames(&[&max, "10020", "0", &max]);
    for t0 in [0, START_MS, u64::MAX] {
        std::fs::write(dir.join("audio.jsonl"), format!("{{\"t_ms\":{t0},\"offset\":0,\"len\":960}}\n")).unwrap();
        redeclare_lines(&dir);
        let r = test(&path, &dir, &[f64::MAX, -1.0, f64::NAN]).unwrap();
        assert!(format(&r).contains("scatti"), "{t0}");
    }
    frames(&["-1"]);
    assert!(test(&path, &dir, &[]).err().unwrap().contains("frames.jsonl"));
    std::fs::write(dir.join("frames.jsonl"), "{\"t_ms\":0,\"file\":\"/dev/null\"}\n").unwrap();
    redeclare_lines(&dir);
    assert!(test(&path, &dir, &[]).err().unwrap().contains("esce dalla sessione"));
}
