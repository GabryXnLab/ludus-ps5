//! `cargo run --release -p ludus-sense --example screens_loo [cartella_frames]`
use ludus_sense::screens::*;
use std::{collections::BTreeMap, path::PathBuf, time::Instant};

fn main() {
    let dir = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/frames")
    });
    let Some(samples) = load_fixtures(&dir) else {
        eprintln!("frame non trovati in {}", dir.display());
        return;
    };
    let rois: Vec<Roi> = std::env::var("ROIS")
        .ok()
        .map(|s| serde_json::from_str(&s).unwrap())
        .unwrap_or_else(|| DEFAULT_ROIS.to_vec());
    let thr: f32 = std::env::var("THR").ok().and_then(|s| s.parse().ok()).unwrap_or(DEFAULT_THRESHOLD);
    let pred = leave_one_out(&samples, &rois, thr);
    let mut per: BTreeMap<&str, (u32, u32)> = BTreeMap::new();
    for (c, p) in &pred {
        let e = per.entry(c).or_default();
        e.1 += 1;
        e.0 += u32::from(screen_id(c) == *p);
    }
    for (c, (ok, n)) in &per {
        println!("{c:18} {ok}/{n}  {:.3}", *ok as f32 / *n as f32);
    }
    let ok: u32 = per.values().map(|v| v.0).sum();
    println!("totale {ok}/{}  {:.3}", pred.len(), ok as f32 / pred.len() as f32);
    for (c, p) in pred.iter().filter(|(c, p)| screen_id(c) != *p) {
        println!("  errore: {c} -> {p}");
    }
    let mut lib = Library::new(rois, thr);
    for (c, im) in &samples {
        lib.add(&screen_id(c), im);
    }
    let t = Instant::now();
    let n = 200;
    for i in 0..n {
        std::hint::black_box(lib.classify(&samples[i % samples.len()].1));
    }
    println!("classify: {:.3} ms/frame (libreria {} riferimenti)", t.elapsed().as_secs_f64() * 1000.0 / n as f64, samples.len());
}
