//! Riconoscimento delle schermate con dHash a 64 bit (ARCHITETTURA §5.2 livello 0, §5.4).

use image::{imageops, GrayImage};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// ROI nel frame logico 1280×720: [x, y, w, h].
pub type Roi = [u32; 4];

pub const UNKNOWN: &str = "unknown";

/// Misurato sulle fixtures (docs/MISURE.md, F1.9): 0,30 è il minimo con 50/50 in leave-one-out,
/// 0,20 scende a 0,90. Su 173 frame (2026-11-01) il leave-one-out è 165/173 con ogni soglia fra 0,30 e 0,35:
/// nessun riconoscimento giusto sta oltre 0,30, mentre la pagina Assignments di HSR (fixtures/unknown) cade sul
/// centro di controllo a 0,346. Una schermata non riconosciuta deve restare `unknown`, non la più vicina.
pub const DEFAULT_THRESHOLD: f32 = 0.32;

/// Striscia in basso (barra delle icone del centro di controllo: separa il centro dal gioco che gli
/// sta dietro) e in alto (orologio, bordo grigio di chiaki-ng nei frame di passaggio); titolo della
/// pagina in quattro tasselli e colonna di sinistra: le pagine delle Impostazioni differiscono solo lì.
/// Leave-one-out 158/163 su 31 classi contro 135/163 con le sole due strisce (docs/MISURE.md §F2.3).
pub const DEFAULT_ROIS: [Roi; 7] = [
    [0, 640, 1280, 80],
    [0, 0, 1280, 80],
    [20, 45, 100, 50],
    [120, 45, 100, 50],
    [220, 45, 100, 50],
    [320, 45, 150, 50],
    [0, 100, 440, 540],
];

/// Classificazioni uguali di fila prima di cambiare schermata: un frame di dissolvenza non fa evento.
pub const STABLE_FRAMES: u32 = 3;

/// dHash: grigio ridotto a 9×8, un bit per ogni coppia di pixel adiacenti (sinistra < destra).
pub fn dhash(img: &GrayImage) -> u64 {
    let small = imageops::resize(img, 9, 8, imageops::FilterType::Triangle);
    let mut h = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            h = (h << 1) | u64::from(small.get_pixel(x, y)[0] < small.get_pixel(x + 1, y)[0]);
        }
    }
    h
}

/// dHash di una ROI; il frame è riportato al logico 1280×720 se ha un'altra risoluzione.
pub fn dhash_roi(frame: &GrayImage, roi: Roi) -> u64 {
    let [x, y, w, h] = roi;
    let (fw, fh) = frame.dimensions();
    let (sx, sy) = (fw as f32 / 1280.0, fh as f32 / 720.0);
    let px = ((x as f32 * sx) as u32).min(fw.saturating_sub(1));
    let py = ((y as f32 * sy) as u32).min(fh.saturating_sub(1));
    let pw = ((w as f32 * sx) as u32).clamp(1, fw - px);
    let ph = ((h as f32 * sy) as u32).clamp(1, fh - py);
    dhash(&imageops::crop_imm(frame, px, py, pw, ph).to_image())
}

/// Stessa regola di `Frame::has_picture` (source.rs), sul grigio: almeno il 5% dei punti di una griglia 64x36
/// si scosta di oltre 24 livelli dalla media. Falso per le viste quasi uniformi di chiaki-ng e per il nero.
pub fn has_picture(img: &GrayImage) -> bool {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return false;
    }
    let (gx, gy) = (64.min(w), 36.min(h));
    let luma: Vec<u32> =
        (0..gy).flat_map(|j| (0..gx).map(move |i| (i, j))).map(|(i, j)| u32::from(img.get_pixel(i * w / gx, j * h / gy)[0])).collect();
    let mean = luma.iter().sum::<u32>() / luma.len() as u32;
    let off = luma.iter().filter(|&&y| y.abs_diff(mean) > 24).count();
    off * 20 >= luma.len()
}

/// Impronta di un frame: hash intero + hash delle ROI della libreria (nello stesso ordine).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Print {
    pub full: u64,
    pub rois: Vec<u64>,
    /// Il dHash di una vista quasi uniforme è rumore attorno a zero: ogni immagine con un terzo di bit a 1 le
    /// stava sotto soglia (Assignments di Honkai: Star Rail letta chiaki.connecting a 0,32-0,34, spazio-3).
    /// Un riferimento si confronta solo con frame dello stesso tipo. Le librerie salvate prima non lo hanno.
    #[serde(default = "picture_default")]
    pub picture: bool,
}

fn picture_default() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScreenEntry {
    pub id: String,
    pub refs: Vec<Print>,
}

/// Libreria delle schermate: ROI comuni e, per id, uno o più riferimenti.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Library {
    pub rois: Vec<Roi>,
    /// Distanza di Hamming normalizzata (0..1) oltre la quale la schermata è `unknown`.
    pub threshold: f32,
    pub screens: Vec<ScreenEntry>,
}

/// Classe di INDEX.json → id della schermata: senza punto è della PS5, con il punto è già un id
/// (es. `chiaki.idle`, viste di chiaki-ng prima che arrivi lo stream).
pub fn screen_id(class: &str) -> String {
    if class.contains('.') {
        class.to_string()
    } else {
        format!("ps5.{class}")
    }
}

impl Library {
    pub fn new(rois: Vec<Roi>, threshold: f32) -> Self {
        Self { rois, threshold, screens: Vec::new() }
    }

    pub fn print(&self, frame: &GrayImage) -> Print {
        Print {
            full: dhash(frame),
            rois: self.rois.iter().map(|r| dhash_roi(frame, *r)).collect(),
            picture: has_picture(frame),
        }
    }

    pub fn add(&mut self, id: &str, frame: &GrayImage) {
        let p = self.print(frame);
        match self.screens.iter_mut().find(|s| s.id == id) {
            Some(s) => s.refs.push(p),
            None => self.screens.push(ScreenEntry { id: id.to_string(), refs: vec![p] }),
        }
    }

    fn distance(a: &Print, b: &Print) -> f32 {
        if a.picture != b.picture {
            return 1.0;
        }
        let bits = 64 * (1 + a.rois.len()) as u32;
        let d = (a.full ^ b.full).count_ones()
            + a.rois.iter().zip(&b.rois).map(|(x, y)| (x ^ y).count_ones()).sum::<u32>();
        d as f32 / bits as f32
    }

    /// Schermata più vicina o `unknown`; conf = 1 − distanza normalizzata, in [0,1].
    pub fn classify(&self, frame: &GrayImage) -> (String, f32) {
        self.classify_print(&self.print(frame))
    }

    fn classify_print(&self, p: &Print) -> (String, f32) {
        let best = self
            .screens
            .iter()
            .flat_map(|s| s.refs.iter().map(move |r| (s, Self::distance(p, r))))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match best {
            Some((s, d)) if d <= self.threshold => (s.id.clone(), 1.0 - d),
            Some((_, d)) => (UNKNOWN.to_string(), 1.0 - d),
            None => (UNKNOWN.to_string(), 0.0),
        }
    }

    /// Distanza minima da ogni schermata, dalla più vicina.
    pub fn distances(&self, frame: &GrayImage) -> Vec<(String, f32)> {
        let p = self.print(frame);
        let mut v: Vec<(String, f32)> = self
            .screens
            .iter()
            .map(|s| (s.id.clone(), s.refs.iter().map(|r| Self::distance(&p, r)).fold(f32::INFINITY, f32::min)))
            .collect();
        v.sort_by(|a, b| a.1.total_cmp(&b.1));
        v
    }

    fn nearest(&self, p: &Print) -> Option<String> {
        self.screens
            .iter()
            .flat_map(|s| s.refs.iter().map(move |r| (s, Self::distance(p, r))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(s, _)| s.id.clone())
    }

    /// Le schermate il cui id comincia con `prefix` rispondono `unknown`. Toglierle non basta: i frame che
    /// attiravano (pannelli scuri) scivolano sulla classe vicina successiva (regressione-30-2: il pannello Musica
    /// letto ps5.popup_remote_play, 23 eventi contro 0).
    pub fn unknown_prefix(mut self, prefix: &str) -> Self {
        let mut refs = Vec::new();
        self.screens.retain(|s| {
            let hit = s.id.starts_with(prefix);
            if hit {
                refs.extend(s.refs.iter().cloned());
            }
            !hit
        });
        if !refs.is_empty() {
            self.screens.push(ScreenEntry { id: UNKNOWN.to_string(), refs });
        }
        self
    }

    /// Libreria dai frame etichettati di `fixtures/frames/` (o di una cartella con lo stesso INDEX.json).
    pub fn from_fixtures(dir: &Path) -> Option<Self> {
        let mut lib = Self::new(DEFAULT_ROIS.to_vec(), DEFAULT_THRESHOLD);
        for (c, im) in load_fixtures(dir)? {
            lib.add(&screen_id(&c), &im);
        }
        Some(lib)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        std::fs::write(path, serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?)
    }

    pub fn load(path: &Path) -> std::io::Result<Self> {
        serde_json::from_slice(&std::fs::read(path)?).map_err(std::io::Error::other)
    }
}

/// Cambio di schermata deciso da [`ScreenTracker`].
#[derive(Clone, Debug, PartialEq)]
pub enum ScreenChange {
    Changed { screen: String, conf: f32, prev: Option<String> },
    Unknown { best: Option<String>, conf: f32 },
}

/// Schermata corrente da una sequenza di frame: un cambio vale solo dopo [`STABLE_FRAMES`]
/// classificazioni uguali di fila, e ogni cambio esce una volta sola.
pub struct ScreenTracker {
    lib: Library,
    current: Option<String>,
    candidate: Option<(String, u32)>,
}

impl ScreenTracker {
    pub fn new(lib: Library) -> Self {
        Self { lib, current: None, candidate: None }
    }

    pub fn current(&self) -> Option<&str> {
        self.current.as_deref().filter(|s| *s != UNKNOWN)
    }

    pub fn push(&mut self, frame: &GrayImage) -> Option<ScreenChange> {
        let p = self.lib.print(frame);
        let (id, conf) = self.lib.classify_print(&p);
        let n = match &mut self.candidate {
            Some((c, n)) if *c == id => {
                *n += 1;
                *n
            }
            _ => {
                self.candidate = Some((id.clone(), 1));
                1
            }
        };
        if n != STABLE_FRAMES || self.current.as_deref() == Some(id.as_str()) {
            return None;
        }
        let prev = self.current().map(str::to_string);
        self.current = Some(id.clone());
        Some(if id == UNKNOWN {
            ScreenChange::Unknown { best: self.lib.nearest(&p), conf }
        } else {
            ScreenChange::Changed { screen: id, conf, prev }
        })
    }
}

/// Leave-one-out: per ogni campione la libreria è costruita sugli altri. Restituisce (classe, id previsto).
pub fn leave_one_out(samples: &[(String, GrayImage)], rois: &[Roi], threshold: f32) -> Vec<(String, String)> {
    let prints: Vec<Print> = {
        let l = Library::new(rois.to_vec(), threshold);
        samples.iter().map(|(_, im)| l.print(im)).collect()
    };
    (0..samples.len())
        .map(|i| {
            let mut lib = Library::new(rois.to_vec(), threshold);
            for (j, (c, _)) in samples.iter().enumerate() {
                if j == i {
                    continue;
                }
                let id = screen_id(c);
                match lib.screens.iter_mut().find(|s| s.id == id) {
                    Some(s) => s.refs.push(prints[j].clone()),
                    None => lib.screens.push(ScreenEntry { id, refs: vec![prints[j].clone()] }),
                }
            }
            (samples[i].0.clone(), lib.classify_print(&prints[i]).0)
        })
        .collect()
}

/// Aggiunge `png` alla cartella-libreria `dir` (`INDEX.json` e PNG, come `fixtures/frames/`) con l'etichetta
/// `class` (senza punto diventa `ps5.<class>`): copia il file come `<class>_NN.png` e lo registra nell'indice.
/// La cartella e l'indice nascono se mancano; un indice illeggibile è un errore, mai una libreria vuota.
pub fn learn(dir: &Path, class: &str, png: &Path) -> Result<String, String> {
    if class.is_empty() || !class.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.') {
        return Err(format!("etichetta «{class}»: solo minuscole, cifre, _ e ."));
    }
    let bytes = std::fs::read(png).map_err(|e| format!("{}: {e}", png.display()))?;
    let im = image::load_from_memory(&bytes).map_err(|e| format!("{}: {e}", png.display()))?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let index = dir.join("INDEX.json");
    let mut idx: serde_json::Value = match std::fs::read(&index) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", index.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            serde_json::json!({"origine": "ludus screen learn", "classi": [], "frame": []})
        }
        Err(e) => return Err(format!("{}: {e}", index.display())),
    };
    let (Some(_), Some(_)) = (idx["classi"].as_array(), idx["frame"].as_array()) else {
        return Err(format!("{}: mancano «classi» o «frame»", index.display()));
    };
    let stem = class.replace('.', "_");
    let name = (0..)
        .map(|n| format!("{stem}_{n:02}.png"))
        .find(|n| !dir.join(n).exists())
        .expect("un nome libero esiste sempre");
    std::fs::write(dir.join(&name), &bytes).map_err(|e| format!("{name}: {e}"))?;
    if !idx["classi"].as_array().unwrap().iter().any(|c| c == class) {
        idx["classi"].as_array_mut().unwrap().push(class.into());
    }
    idx["frame"].as_array_mut().unwrap().push(serde_json::json!({
        "file": name, "schermata": class, "w": im.width(), "h": im.height(),
    }));
    let text = serde_json::to_string_pretty(&idx).expect("json") + "\n";
    std::fs::write(&index, text).map_err(|e| format!("{}: {e}", index.display()))?;
    Ok(name)
}

/// Carica i frame etichettati da `fixtures/frames/INDEX.json`; `None` se i PNG mancano.
pub fn load_fixtures(dir: &Path) -> Option<Vec<(String, GrayImage)>> {
    let idx: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("INDEX.json")).ok()?).ok()?;
    idx["frame"]
        .as_array()?
        .iter()
        .map(|f| {
            let im = image::open(dir.join(f["file"].as_str()?)).ok()?.to_luma8();
            Some((f["schermata"].as_str()?.to_string(), im))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_fixtures;

    fn gradient(flip: bool) -> GrayImage {
        GrayImage::from_fn(1280, 720, |x, _| image::Luma([if flip { 255 - (x / 5) as u8 } else { (x / 5) as u8 }]))
    }

    #[test]
    fn classifica_e_unknown() {
        let mut lib = Library::new(vec![[0, 0, 1280, 100]], 0.2);
        lib.add("ps5.home", &gradient(false));
        assert_eq!(lib.classify(&gradient(false)).0, "ps5.home");
        let (id, conf) = lib.classify(&gradient(true));
        assert_eq!(id, UNKNOWN);
        assert!((0.0..=1.0).contains(&conf));
        assert_eq!(Library::new(vec![], 0.2).classify(&gradient(false)).0, UNKNOWN);
    }

    #[test]
    fn vista_uniforme_non_assorbe_le_immagini() {
        // Vista di chiaki-ng in connessione: nero con uno spinner. Il suo dHash è quasi tutto a zero, come quello
        // di un'immagine che scurisce verso destra.
        let spinner = GrayImage::from_fn(1280, 720, |x, y| image::Luma([if (630..650).contains(&x) && (350..370).contains(&y) { 90 } else { 2 }]));
        let mut lib = Library::new(DEFAULT_ROIS.to_vec(), DEFAULT_THRESHOLD);
        lib.add("chiaki.connecting", &spinner);
        assert_eq!(lib.classify(&gradient(true)).0, UNKNOWN);
        assert_eq!(lib.classify(&GrayImage::from_pixel(1280, 720, image::Luma([1]))).0, "chiaki.connecting");
    }

    #[test]
    fn schermate_sconosciute_restano_unknown() {
        let (Some(frames), Some(unknown)) = (test_fixtures::set("frames"), test_fixtures::set("unknown")) else { return };
        let mut lib = Library::new(DEFAULT_ROIS.to_vec(), DEFAULT_THRESHOLD);
        for (c, im) in &frames {
            lib.add(&screen_id(c), im);
        }
        // Corsa spazio-3: la pagina Assignments di HSR letta chiaki.connecting (0,32-0,34), poi centro_controllo.
        // regressione-30-1/t14: i pannelli Download e Musica che si aprono letti chiaki.idle; senza le viste chiaki.*
        // il pannello Musica scivolava su popup_remote_play (0,318). Libreria come la usa ludusd con chiaki-tap.
        let lib = lib.unknown_prefix("chiaki.");
        for (truth, im) in &unknown {
            let got = lib.classify(im).0;
            assert!(got == UNKNOWN || got == *truth, "{truth}: {got} {:?}", lib.distances(im).first());
        }
    }

    #[test]
    fn json_roundtrip() {
        let mut lib = Library::new(vec![[0, 0, 640, 100]], 0.2);
        lib.add("ps5.home", &gradient(false));
        let p = std::env::temp_dir().join(format!("ludus-lib-{}.json", std::process::id()));
        lib.save(&p).unwrap();
        let back = Library::load(&p).unwrap();
        std::fs::remove_file(&p).ok();
        assert_eq!(back.screens[0].refs, lib.screens[0].refs);
        assert_eq!(back.classify(&gradient(false)).0, "ps5.home");
    }

    #[test]
    fn precisione_sulle_fixtures() {
        let Some(samples) = test_fixtures::set("frames") else { return };
        let pred = leave_one_out(&samples, &DEFAULT_ROIS, DEFAULT_THRESHOLD);
        let ok = pred.iter().filter(|(c, p)| screen_id(c) == *p).count();
        let prec = ok as f32 / pred.len() as f32;
        assert!(prec >= 0.95, "precisione {prec}");
        // F2.3: una classe è riconosciuta se la maggioranza dei suoi frame lo è (con almeno 2 frame).
        let mut per: std::collections::BTreeMap<&str, (u32, u32)> = Default::default();
        for (c, p) in &pred {
            let e = per.entry(c).or_default();
            e.0 += u32::from(screen_id(c) == *p);
            e.1 += 1;
        }
        let recognised = per.values().filter(|(ok, n)| *n >= 2 && 2 * ok > *n).count();
        println!("schermate riconosciute {recognised}/{}, precisione {prec:.3}", per.len());
        assert!(recognised >= 30, "schermate riconosciute {recognised}");
    }

    #[test]
    fn titolo_di_zzz_col_televisore_animato_resta_game_zzz() {
        // Schermate finte sempre, i frame veri se ci sono.
        let mut lib = Library::new(DEFAULT_ROIS.to_vec(), DEFAULT_THRESHOLD);
        lib.add("game.zzz", &blocks(1));
        lib.add("ps5.centro_controllo", &blocks(2));
        assert_animated_screen_stays(&lib, blocks(1));
        if let (Some(frames), Some(png)) = (test_fixtures::set("frames"), test_fixtures::gray("frames/f213_game_zzz_titolo_00")) {
            let mut lib = Library::new(DEFAULT_ROIS.to_vec(), DEFAULT_THRESHOLD);
            for (c, im) in &frames {
                lib.add(&screen_id(c), im);
            }
            assert_animated_screen_stays(&lib, png);
        }
    }

    fn blocks(seed: u32) -> GrayImage {
        GrayImage::from_fn(1280, 720, |x, y| image::Luma([(((x / 40 + seed * 7) * 37 + (y / 20) * 91 + seed * (x / 40) * (y / 20)) % 200) as u8]))
    }

    /// Corse 8-9: letta ps5.centro_controllo, il reset del corridore non usciva dal gioco. Il televisore al
    /// centro è un video: un altro frame della stessa schermata cambia solo lì.
    fn assert_animated_screen_stays(lib: &Library, mut frame: GrayImage) {
        for y in 100..500 {
            for x in 380..920 {
                let p = frame.get_pixel_mut(x, y);
                p.0[0] = 255 - p.0[0];
            }
        }
        assert_eq!(lib.classify(&frame).0, "game.zzz");
    }

    #[test]
    fn learn_aggiunge_alla_cartella_senza_cancellare() {
        let dir = std::env::temp_dir().join(format!("ludus-learn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (a, b) = (dir.join("a.png"), dir.join("b.png"));
        std::fs::create_dir_all(&dir).unwrap();
        gradient(false).save(&a).unwrap();
        gradient(true).save(&b).unwrap();
        let lib_dir = dir.join("screens");
        assert_eq!(learn(&lib_dir, "home", &a).unwrap(), "home_00.png");
        assert_eq!(learn(&lib_dir, "chiaki.idle", &b).unwrap(), "chiaki_idle_00.png");
        assert_eq!(learn(&lib_dir, "home", &a).unwrap(), "home_01.png");
        let lib = Library::from_fixtures(&lib_dir).unwrap();
        assert_eq!(lib.screens.len(), 2);
        assert_eq!(lib.classify(&gradient(true)).0, "chiaki.idle");
        assert!(learn(&lib_dir, "Home!", &a).is_err());
        std::fs::write(lib_dir.join("INDEX.json"), "{rotto").unwrap();
        assert!(learn(&lib_dir, "home", &a).is_err());
        assert_eq!(std::fs::read_to_string(lib_dir.join("INDEX.json")).unwrap(), "{rotto", "indice illeggibile mai riscritto");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tracker_cambia_solo_su_frame_stabili() {
        let mut lib = Library::new(vec![], 0.2);
        lib.add("ps5.home", &gradient(false));
        lib.add("chiaki.idle", &gradient(true));
        let mut t = ScreenTracker::new(lib);
        let (a, b) = (gradient(false), gradient(true));
        assert_eq!(t.push(&a), None);
        assert_eq!(t.push(&b), None, "un frame isolato non conta");
        assert_eq!(t.push(&a), None);
        assert_eq!(t.push(&a), None);
        assert!(matches!(t.push(&a), Some(ScreenChange::Changed { ref screen, prev: None, .. }) if screen == "ps5.home"));
        assert_eq!(t.push(&a), None, "la stessa schermata esce una volta sola");
        assert_eq!(t.current(), Some("ps5.home"));
        for _ in 0..2 {
            assert_eq!(t.push(&b), None);
        }
        let c = t.push(&b);
        assert!(matches!(c, Some(ScreenChange::Changed { ref screen, prev: Some(ref p), .. }) if screen == "chiaki.idle" && p == "ps5.home"), "{c:?}");
        let noise = GrayImage::from_fn(1280, 720, |x, _| image::Luma([if (x * 9 / 1280) % 2 == 0 { 30 } else { 220 }]));
        for _ in 0..2 {
            assert_eq!(t.push(&noise), None);
        }
        let u = t.push(&noise);
        assert!(matches!(u, Some(ScreenChange::Unknown { best: Some(_), .. })), "{u:?}");
        assert_eq!(t.current(), None);
    }

}
