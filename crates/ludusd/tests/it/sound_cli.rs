//! `ludus sound cut|scan|tune` su una sessione di fixture: rumore con un campione sintetico a tempi noti,
//! scritta con ludus-rec.

use std::process::Command;

use crate::common;

use common::{redeclare_lines, session, tmp, RATE, START_MS};
use ludusd::sound_cli::{cut, format_tune, scan, tune};

/// Inizio dei suoni in ms dall'inizio dell'audio: il terzo è fuori dalla griglia dei blocchi da 10 ms.
const ONSETS_MS: [f64; 4] = [1000.0, 3000.0, 5207.0, 7500.0];

fn validate_sidecar(json: &std::path::Path, id: &str, ms: u64) {
    // proto/schemas/sound.schema.json a mano (nessun validatore JSON Schema nel workspace Rust)
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(json).unwrap()).unwrap();
    let o = v.as_object().unwrap();
    for k in ["id", "duration_ms", "prefix_ms", "threshold", "bands"] {
        assert!(o.contains_key(k), "manca {k}");
    }
    assert!(o.keys().all(|k| ["id", "duration_ms", "prefix_ms", "threshold", "bands", "calibrated"].contains(&k.as_str())));
    assert_eq!(o["id"], id);
    assert_eq!(o["duration_ms"], ms);
    assert!((40..=500).contains(&o["prefix_ms"].as_u64().unwrap()));
    assert!((0.0..=1.0).contains(&o["threshold"].as_f64().unwrap()));
    let b = o["bands"].as_array().unwrap();
    assert!(b.len() == 2 && b.iter().all(|x| (0.0..=24000.0).contains(&x.as_f64().unwrap())));
}

#[test]
fn cut_scan_tune_on_a_synthetic_session() {
    let dir = session("a", 10, &ONSETS_MS);
    let work = tmp("out");
    let name = work.join("zzz_cue");

    // taglio esatto sull'inizio del primo suono
    let t_cut = START_MS + ONSETS_MS[0] as u64;
    let (wav, json) = cut(&dir, t_cut, &name, 400).unwrap();
    assert_eq!(std::fs::metadata(&wav).unwrap().len(), 44 + 2 * RATE as u64 * 400 / 1000);
    validate_sidecar(&json, "zzz_cue", 400);
    assert!(cut(&dir, t_cut, &work.join("Bad Name"), 400).is_err());
    assert!(cut(&dir, t_cut, &name, 2001).is_err());
    assert!(cut(&dir, START_MS + 9900, &name, 400).is_err(), "oltre la fine dell'audio");

    let hits = scan(&name, &dir).unwrap();
    println!("scan: {hits:?}");
    assert_eq!(hits.len(), ONSETS_MS.len(), "{hits:?}");
    let mut worst = 0f64;
    for (h, o) in hits.iter().zip(ONSETS_MS) {
        worst = worst.max((h.onset_ms - (START_MS as f64 + o)).abs());
    }
    println!("errore massimo di scan: {worst:.1} ms");
    assert!(worst <= 20.0, "errore {worst} ms");

    let marks: Vec<f64> = ONSETS_MS.iter().map(|o| START_MS as f64 + o).collect();
    let rows = tune(&name, std::slice::from_ref(&dir), &marks).unwrap();
    let table = format_tune(&rows);
    println!("{table}");
    assert_eq!(rows.len(), 10);
    let at = |th: f32| rows.iter().find(|r| (r.threshold - th).abs() < 1e-6).unwrap();
    assert_eq!((at(0.65).detected, at(0.65).marks, at(0.65).false_hits), (4, 4, 0));
    // il rilevatore non scatta più al salire della soglia: i rilevati non crescono
    assert!(rows.windows(2).all(|w| w[1].detected <= w[0].detected));
    assert!(table.starts_with("soglia"));
    // un segno fuori posto: le occorrenze vere diventano falsi, il segno resta non rilevato
    let wrong = tune(&name, std::slice::from_ref(&dir), &[START_MS as f64 + 2000.0]).unwrap();
    assert_eq!((wrong[3].detected, wrong[3].false_hits), (0, 4));

    // la CLI è sottile: stessi risultati dal binario
    let bin = env!("CARGO_BIN_EXE_ludus");
    let out = Command::new(bin).args(["sound", "scan"]).arg(&name).arg(&dir).output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("4 scatti"));
    let out = Command::new(bin)
        .args(["sound", "cut"])
        .arg(&dir)
        .arg((START_MS + 3000).to_string())
        .arg(work.join("secondo"))
        .args(["--ms", "300"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    validate_sidecar(&work.join("secondo.json"), "secondo", 300);
    let marks_arg = marks.iter().map(|m| m.to_string()).collect::<Vec<_>>().join(",");
    let out = Command::new(bin).args(["sound", "tune"]).arg(&name).arg(&dir).args(["--marks", &marks_arg]).output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("4/4"));
}

/// Tempi enormi, dalla CLI o da `audio.jsonl`, danno «fuori dall'audio» e non un panico.
#[test]
fn enormous_times_are_errors_not_panics() {
    let dir = session("sound-huge", 2, &[500.0]);
    let work = tmp("sound-huge-out");
    let name = work.join("cue");
    for t in [u64::MAX, u64::MAX / 48, 1 << 62] {
        let e = cut(&dir, t, &name, 400).unwrap_err();
        assert!(e.contains("fuori dall'audio"), "{t}: {e}");
    }
    cut(&dir, START_MS + 500, &name, 400).unwrap();
    // primo blocco a un tempo enorme: ogni istante richiesto è prima dell'audio, scan non trabocca
    std::fs::write(dir.join("audio.jsonl"), format!("{{\"t_ms\":{},\"offset\":0,\"len\":960}}\n", u64::MAX)).unwrap();
    redeclare_lines(&dir);
    assert!(cut(&dir, START_MS, &name, 400).unwrap_err().contains("fuori dall'audio"));
    assert!(scan(&name, &dir).is_ok());
}
