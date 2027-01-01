//! Chi è in un ritratto, confrontandolo con le icone del catalogo: vale anche per un personaggio mai visto prima a schermo.

use std::path::Path;

use image::imageops::FilterType;
use image::RgbImage;
use ludus_gear::Catalog;

/// Somiglianza minima, e quante volte più lontano dev'essere il secondo. Misurato il 31/12 su 95 ritratti di 21 personaggi: i giusti
/// da 0,795 in su e 2,12 volte; tolta la persona giusta, il più simile arriva a 0,91 (Ellen per Miyabi) ma mai oltre 1,47 volte.
const ALIKE: f64 = 0.75;
const APART: f64 = 1.75;

pub struct Faces {
    /// Più di una per personaggio, se ha dei costumi.
    icons: Vec<(String, RgbImage)>,
}

impl Faces {
    /// Le icone dei personaggi del catalogo, larghe `wide` pixel come a schermo. Quelle che mancano su disco non si riconoscono.
    pub fn load(data: &Path, catalog: &Catalog, wide: u32) -> Self {
        let person = |id: &str| id.split('/').next().unwrap_or(id).to_owned();
        let open = |(id, path): (&String, &String)| Some((person(id), Self::shrunk(&image::open(data.join(path)).ok()?.into_rgba8(), wide)));
        Self { icons: catalog.icons.roles.iter().chain(&catalog.icons.role_looks).filter_map(open).collect() }
    }

    pub fn new(icons: Vec<(String, image::RgbaImage)>, wide: u32) -> Self {
        Self { icons: icons.into_iter().map(|(id, icon)| (id, Self::shrunk(&icon, wide))).collect() }
    }

    /// Sul fondo scuro del gioco.
    fn shrunk(icon: &image::RgbaImage, wide: u32) -> RgbImage {
        let over = |p: &image::Rgba<u8>| image::Rgb([0, 1, 2].map(|c| ((u32::from(p.0[c]) * u32::from(p.0[3]) + 15 * (255 - u32::from(p.0[3]))) / 255) as u8));
        let flat = RgbImage::from_fn(icon.width(), icon.height(), |x, y| over(icon.get_pixel(x, y)));
        image::imageops::resize(&flat, wide, wide, FilterType::Triangle)
    }

    /// L'id di chi c'è in `area`, un quadrato di lato dispari centrato sul ritratto. Un volto che non somiglia a nessuno, o a due, non
    /// è di nessuno.
    pub fn who(&self, area: &RgbImage) -> Option<&str> {
        let half = i64::from(area.width() / 2);
        let seen = normal(&disc(area, half, half, half)?);
        let best = |icon: &RgbImage| {
            let middle = i64::from(icon.width() / 2);
            let shifts = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)));
            shifts.filter_map(|(dx, dy)| disc(icon, middle + dx, middle + dy, half)).map(|d| dot(&seen, &normal(&d))).fold(-1.0, f64::max)
        };
        let mut all: Vec<(f64, &str)> = self.icons.iter().map(|(id, icon)| (best(icon), id.as_str())).collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let first = all.first()?;
        let next = all.iter().find(|a| a.1 != first.1).map_or(-1.0, |a| a.0);
        (first.0 >= ALIKE && 1.0 - next >= APART * (1.0 - first.0)).then_some(first.1)
    }
}

/// I pixel entro `half` dal centro; `None` se escono dall'immagine.
fn disc(image: &RgbImage, cx: i64, cy: i64, half: i64) -> Option<Vec<[f64; 3]>> {
    let near = (-half..=half).flat_map(|y| (-half..=half).map(move |x| (x, y))).filter(|(x, y)| x * x + y * y <= half * half);
    near.map(|(x, y)| Some(image.get_pixel_checked(u32::try_from(cx + x).ok()?, u32::try_from(cy + y).ok()?)?.0.map(f64::from))).collect()
}

/// Senza la luce media di ogni canale né il contrasto: il gioco può scurire il ritratto.
fn normal(pixels: &[[f64; 3]]) -> Vec<f64> {
    let mean = [0, 1, 2].map(|c| pixels.iter().map(|p| p[c]).sum::<f64>() / pixels.len() as f64);
    let flat: Vec<f64> = pixels.iter().flat_map(|p| [p[0] - mean[0], p[1] - mean[1], p[2] - mean[2]]).collect();
    let length = dot(&flat, &flat).sqrt().max(1e-9);
    flat.into_iter().map(|v| v / length).collect()
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon(seed: u32) -> image::RgbaImage {
        image::RgbaImage::from_fn(80, 80, |x, y| image::Rgba([(x / 16 * seed * 37 % 256) as u8, (y / 16 * seed * 91 % 256) as u8, ((x / 16 + y / 16) * seed * 53 % 256) as u8, 255]))
    }

    /// Jane Doe col costume (31/12): somigliava più a un'altra che a sé stessa senza.
    #[test]
    fn a_costume_is_the_same_person() {
        let folder = std::env::temp_dir().join(format!("ludus-faces-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        (1..=3).for_each(|n| icon(n).save(folder.join(format!("{n}.png"))).unwrap());
        let mut catalog = Catalog::default();
        catalog.icons.roles = [("ann", "1.png"), ("eve", "2.png")].map(|(id, path)| (id.to_owned(), path.to_owned())).into();
        let screen = |seed: u32| image::imageops::crop_imm(&Faces::shrunk(&icon(seed), 20), 2, 2, 17, 17).to_image();
        assert_eq!(Faces::load(&folder, &catalog, 20).who(&screen(3)), None);
        // Un secondo costume con lo stesso volto non è un'altra persona che le somiglia.
        catalog.icons.role_looks = [("ann/7", "3.png"), ("ann/8", "3.png")].map(|(id, path)| (id.to_owned(), path.to_owned())).into();
        let faces = Faces::load(&folder, &catalog, 20);
        assert_eq!([1, 2, 3].map(|n| faces.who(&screen(n)).map(str::to_owned)), ["ann", "eve", "ann"].map(|s| Some(s.to_owned())));
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Miyabi ed Ellen (31/12): 0,955 e 0,905. Chi somiglia quasi del tutto è lui, anche con un altro vicino; uno a metà strada no.
    #[test]
    fn a_near_perfect_likeness_wins_over_a_close_second() {
        let (one, two) = (icon(1), icon(2));
        let mix = |t: f64| image::RgbaImage::from_fn(80, 80, |x, y| image::Rgba([0, 1, 2, 3].map(|c| (f64::from(one.get_pixel(x, y).0[c]) * (1.0 - t) + f64::from(two.get_pixel(x, y).0[c]) * t) as u8)));
        let faces = Faces::new(vec![("ann".into(), mix(0.0)), ("eve".into(), mix(0.3))], 20);
        let who = |t| faces.who(&image::imageops::crop_imm(&Faces::shrunk(&mix(t), 20), 2, 2, 17, 17).to_image()).map(str::to_owned);
        assert_eq!((who(0.05).as_deref(), who(0.15), who(0.28).as_deref()), (Some("ann"), None, Some("eve")));
    }

    #[test]
    fn a_portrait_is_recognised_darker_and_a_little_off_and_a_stranger_is_nobody() {
        let faces = Faces::new((1..=3).map(|n| (n.to_string(), icon(n))).collect(), 20);
        let screen = |seed: u32| {
            let small = Faces::shrunk(&icon(seed), 20);
            RgbImage::from_fn(17, 17, |x, y| image::Rgb(small.get_pixel(x + 3, y + 2).0.map(|c| c / 2 + 9)))
        };
        assert_eq!([1, 2, 3].map(|n| faces.who(&screen(n)).map(str::to_owned)), ["1", "2", "3"].map(|s| Some(s.to_owned())));
        assert_eq!(faces.who(&screen(7)), None);
        assert_eq!(faces.who(&RgbImage::from_pixel(17, 17, image::Rgb([20; 3]))), None);
    }
}
