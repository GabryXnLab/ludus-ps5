//! `cargo run --release -p ludus-sense --example screens_classify <cartella_frames> <frame.png>…`
//! Classifica frame sciolti con la libreria della cartella e stampa le tre classi più vicine.
use ludus_sense::screens::*;
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("cartella"));
    let samples = load_fixtures(&dir).expect("frame etichettati");
    let mut lib = Library::new(DEFAULT_ROIS.to_vec(), DEFAULT_THRESHOLD);
    for (c, im) in &samples {
        lib.add(&screen_id(c), im);
    }
    for f in args {
        let im = image::open(&f).expect("png").to_luma8();
        let (id, conf) = lib.classify(&im);
        let mut near: Vec<(String, f32)> = lib.distances(&im);
        near.truncate(3);
        println!("{f}: {id} ({conf:.3})  {near:?}");
    }
}
