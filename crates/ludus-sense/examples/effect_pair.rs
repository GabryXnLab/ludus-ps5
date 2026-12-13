//! Effetto fra due png (diagnosi del rilevatore su frame veri): effect_pair <prima.png> <dopo.png>…
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    for w in a.windows(2) {
        let p = image::open(&w[0]).unwrap().to_luma8();
        let q = image::open(&w[1]).unwrap().to_luma8();
        println!("{} → {}: {:?}", w[0], w[1], ludus_sense::effect::effect(&p, &q));
        println!("  focus_box prima {:?} dopo {:?}", ludus_sense::effect::focus_box(&p), ludus_sense::effect::focus_box(&q));
    }
}
