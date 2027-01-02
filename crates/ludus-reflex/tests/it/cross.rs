//! `red_cross` su immagini disegnate: la fotografia di un mirino vero non va in git (contenuti del gioco).

use crate::support::*;

const WHEN: &str = r#"{"red_cross":[640,460],"roi":[8,90,1264,510],"threshold":0.57"#;

const W: usize = 960;
const H: usize = 540;

/// Frame `W`×`H` grigio con rette larghe `thick` per (640, 460) logico, agli angoli dati.
fn lines(degs: &[f64], thick: f64, bgr: [u8; 3]) -> Vec<u8> {
    let normals: Vec<_> = degs.iter().map(|d| d.to_radians().sin_cos()).collect();
    let mut f = [90u8, 90, 90, 255].repeat(W * H);
    for (i, px) in f.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i % W) as f64 - 480.0, (i / W) as f64 - 345.0);
        if normals.iter().any(|(sin, cos)| (y * cos - x * sin).abs() <= thick / 2.0) {
            px[..3].copy_from_slice(&bgr);
        }
    }
    f
}

fn seen(tilt: &str, f: &[u8]) -> bool {
    !fires(engine(&format!("{WHEN}{tilt}}}")).on_frame(0, W as u32, H as u32, f)).is_empty()
}

const RED_BGR: [u8; 3] = [60, 50, 230];

#[test]
fn two_thin_red_lines_crossing_on_the_point_match() {
    assert!(seen("", &lines(&[25.0, 140.0], 3.0, RED_BGR)));
    assert!(seen("", &lines(&[0.0, 90.0], 3.0, RED_BGR)));
}

#[test]
fn one_line_wide_bands_or_another_colour_do_not() {
    for (why, f) in [
        ("una sola", lines(&[25.0], 3.0, RED_BGR)),
        ("quasi parallele", lines(&[25.0, 31.0], 3.0, RED_BGR)),
        ("quasi parallele a cavallo di 180", lines(&[177.0, 3.0], 3.0, RED_BGR)),
        ("fasce larghe", lines(&[25.0, 140.0], 30.0, RED_BGR)),
        ("bianche", lines(&[25.0, 140.0], 3.0, [240; 3])),
        ("tutto rosso", RED_BGR.iter().copied().chain([255]).collect::<Vec<_>>().repeat(W * H)),
    ] {
        assert!(!seen("", &f), "{why}");
    }
}

#[test]
fn lines_far_from_the_point_do_not_match() {
    // le stesse rette, spostate di 300 px logici a destra: lì non c'è il personaggio
    let mut f = lines(&[45.0, 135.0], 3.0, RED_BGR);
    for row in f.chunks_mut(W * 4) {
        row.rotate_right(225 * 4);
    }
    assert!(!seen("", &f));
}

#[test]
fn tilt_tells_oblique_lines_from_straight_ones() {
    let (oblique, straight) = (lines(&[25.0, 140.0], 3.0, RED_BGR), lines(&[0.0, 90.0], 3.0, RED_BGR));
    assert!(seen(r#","tilt":[10,45]"#, &oblique) && !seen(r#","tilt":[10,45]"#, &straight));
    assert!(!seen(r#","tilt":[0,5]"#, &oblique) && seen(r#","tilt":[0,5]"#, &straight));
}

#[test]
fn wrong_sizes_and_edge_rois_do_not_panic() {
    for when in [r#"{"red_cross":[0,0],"roi":[0,0,1280,720],"threshold":0.5}"#, r#"{"red_cross":[1279,719],"roi":[1279,719,1280,720],"threshold":1}"#] {
        let mut e = engine(when);
        assert!(fires(e.on_frame(0, 64, 36, &[200; 64 * 36 * 4])).is_empty());
        assert!(fires(e.on_frame(0, 3, 2, &[9; 24])).is_empty());
        assert!(fires(e.on_frame(0, u32::MAX, u32::MAX, &[0; 16])).is_empty());
        assert!(fires(e.on_frame(0, 0, 0, &[])).is_empty());
    }
}

/// Da `W`×`H` a 1920×1080, la misura dello stream vero.
fn double(f: &[u8]) -> Vec<u8> {
    (0..1080).flat_map(|y| (0..1920).flat_map(move |x| f[(y / 2 * W + x / 2) * 4..][..4].to_vec())).collect()
}

/// Costo per immagine: `cargo test --release -p ludus-reflex --test it -- --ignored --nocapture cost`.
#[test]
#[ignore = "misura, non prova"]
fn cost_per_frame() {
    for (name, tilt) in [("tutte", ""), ("oblique", r#","tilt":[10,45]"#), ("dritte", r#","tilt":[0,8]"#)] {
        let mut e = engine(&format!("{WHEN}{tilt}}}"));
        let noise: Vec<u8> = (0..1920u32 * 1080 * 4).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
        for (what, f) in [("mirino", double(&lines(&[25.0, 140.0], 3.0, RED_BGR))), ("rumore", noise)] {
            // il minimo: su una macchina carica la media misura gli altri
            let one = |t| {
                let t0 = std::time::Instant::now();
                drop(e.on_frame(t, 1920, 1080, &f));
                t0.elapsed().as_secs_f64() * 1000.0
            };
            let mut ms: Vec<f64> = (0..200).map(one).collect();
            ms.sort_by(f64::total_cmp);
            println!("{name}, {what}: minimo {:.2} ms, mediana {:.2} ms", ms[0], ms[100]);
        }
    }
}
