//! Budget della cascata (F2.1): flusso a 30 Hz simulato dalle fixtures, ogni schermata tenuta 1 s
//! (30 frame uguali), due template, tempo per frame dei livelli 0-1 in grigio 640×360.
//! Uso: cargo run --release -p ludus-sense --example cascade_bench [fixtures/frames]

use std::path::PathBuf;

use ludus_sense::cascade::{Cascade, Template};
use ludus_sense::screens::{load_fixtures, Library};

fn main() {
    let dir = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| "fixtures/frames".into());
    let samples = load_fixtures(&dir).expect("fixtures");
    let lib = Library::from_fixtures(&dir).expect("libreria");
    let work: Vec<_> = samples
        .iter()
        .map(|(_, im)| image::imageops::resize(im, 640, 360, image::imageops::FilterType::Triangle))
        .collect();
    let tpls = vec![
        Template::from_frame("titolo", &samples[0].1, [60, 20, 260, 60], [0, 0, 640, 140], 0.85),
        Template::from_frame("icona", &samples[1].1, [1180, 20, 60, 50], [1080, 0, 200, 120], 0.85),
    ];
    let mut c = Cascade::new(lib, tpls);
    let mut t = Vec::new();
    for _ in 0..3 {
        for f in &work {
            for _ in 0..30 {
                t.push(c.push(f).timings.total_us);
            }
        }
    }
    t.sort_unstable();
    let mean = t.iter().map(|&v| f64::from(v)).sum::<f64>() / t.len() as f64;
    let pct = |p: f64| t[((t.len() - 1) as f64 * p) as usize];
    println!(
        "{{\"frame\":{},\"media_us\":{:.0},\"p50_us\":{},\"p95_us\":{},\"max_us\":{},\"core_a_30hz\":{:.3}}}",
        t.len(),
        mean,
        pct(0.5),
        pct(0.95),
        t[t.len() - 1],
        mean * 30.0 / 1e6
    );
}
