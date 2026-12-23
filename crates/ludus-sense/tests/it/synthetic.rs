//! Schermate finte costruite nel test: fanno girare la logica della cascata anche senza `fixtures/`.

use image::{GrayImage, Luma};

/// Tasselli pseudo-casuali 40×20 scuri (20-149, sotto la soglia dell'«inchiostro»): schermate con seme diverso
/// hanno dHash lontani in ogni ROI.
pub fn screen(seed: u32) -> GrayImage {
    GrayImage::from_fn(1280, 720, |x, y| {
        let mut h = seed.wrapping_mul(2_654_435_761) ^ (x / 40).wrapping_mul(73_856_093) ^ (y / 20).wrapping_mul(19_349_663);
        h = (h ^ (h >> 15)).wrapping_mul(2_246_822_519);
        Luma([20 + ((h ^ (h >> 13)) % 130) as u8])
    })
}

/// Inverte la luminanza di un rettangolo.
pub fn invert(img: &GrayImage, xs: std::ops::Range<u32>, ys: std::ops::Range<u32>) -> GrayImage {
    let mut out = img.clone();
    for y in ys {
        for x in xs.clone() {
            let p = out.get_pixel_mut(x, y);
            p.0[0] = 255 - p.0[0];
        }
    }
    out
}

/// Due frame per classe, come le schermate vere: stessa fascia del titolo, corpo appena diverso nel secondo.
/// Le pagine delle Impostazioni hanno la fascia del titolo uguale a meno di un punto, come quelle vere per il dHash.
pub fn samples() -> Vec<(String, GrayImage)> {
    let classes = [
        "home",
        "store",
        "libreria",
        "app_tv_video",
        "hub_gioco",
        "home_app",
        "centro_controllo",
        "impostazioni",
        "impostazioni_audio",
        "impostazioni_sistema",
    ];
    let strip = screen(1000);
    let mut out = Vec::new();
    for (n, class) in classes.iter().enumerate() {
        let mut a = screen(n as u32 + 1);
        if class.starts_with("impostazioni") {
            image::imageops::replace(&mut a, &image::imageops::crop_imm(&strip, 0, 0, 1280, 120).to_image(), 0, 0);
            a.put_pixel(20 * n as u32, 10, Luma([150]));
        }
        let b = invert(&a, 700..760, 300..340);
        out.push((class.to_string(), a));
        out.push((class.to_string(), b));
    }
    out
}

/// Pagina Rete: la stessa fascia del titolo delle Impostazioni (un punto diverso) su un corpo diverso.
pub fn network_page(settings: &GrayImage) -> GrayImage {
    let mut out = invert(settings, 500..1200, 200..600);
    out.put_pixel(900, 10, Luma([150]));
    out
}
