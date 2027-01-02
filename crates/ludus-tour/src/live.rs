//! La console vera: tasti e fotogrammi da ludusd, testo dall'OCR dell'harness.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use image::{GrayImage, RgbImage};
use ludus_gear::read::Line;
use ludus_proto::Command;
use ludus_sense::cascade::ProcessOcr;

use crate::tour::Console;
use crate::{Ludusd, Zone};

/// Letture ricordate per zona.
const KNOWN: usize = 8;

pub struct Live {
    ludusd: Ludusd,
    ocr: ProcessOcr,
    /// Dove ludusd scrive il fotogramma.
    shot: PathBuf,
    size: [u32; 2],
    /// Quanto si tiene premuto un tasto.
    tap_ms: u32,
    /// Le ultime letture di ogni zona: rileggere un'immagine già vista costa quanto confrontarla. Più d'una perché un titolo
    /// va e viene fra due schermate, cento volte in un giro.
    known: HashMap<Zone, VecDeque<(GrayImage, Vec<Line>)>>,
    /// Il fotogramma dell'ultima lettura.
    seen: Option<RgbImage>,
    /// `LUDUS_TEMPI` = una cartella: ogni tasto, fotogramma e OCR con quando è cominciato e quanto è durato, e i fotogrammi letti.
    times: Option<Times>,
}

struct Times {
    dir: PathBuf,
    start: Instant,
    log: File,
    frames: usize,
}

impl Times {
    fn new() -> Option<Self> {
        let dir = PathBuf::from(std::env::var_os("LUDUS_TEMPI")?);
        let log = File::create(dir.join("tempi.tsv")).ok()?;
        Some(Self { dir, start: Instant::now(), log, frames: 0 })
    }

    fn note(&mut self, from: Instant, what: &str) {
        // Una misura persa non ferma il lavoro.
        let _ = writeln!(self.log, "{}\t{}\t{what}", (from - self.start).as_millis(), from.elapsed().as_millis());
    }
}

/// Quanto dura al massimo un tocco, in millisecondi.
const LONGEST: u32 = 200;

impl Live {
    pub fn new(ludusd: Ludusd, ocr: ProcessOcr, shot: PathBuf, size: [u32; 2]) -> Self {
        Self { ludusd, ocr, shot, size, tap_ms: 150, known: HashMap::new(), seen: None, times: Times::new() }
    }

    pub fn tapping(self, tap_ms: u32) -> Self {
        Self { tap_ms, ..self }
    }

    fn snap(&self) -> Result<u64, String> {
        let reply = self.ludusd.call(Command::Snap { path: self.shot.display().to_string() })?;
        reply.frame.ok_or_else(|| "ludusd non dice quale fotogramma ha salvato".into())
    }

    fn note(&mut self, from: Instant, what: &str) {
        if let Some(times) = &mut self.times {
            times.note(from, what);
        }
    }

    fn frame(&mut self) -> Result<RgbImage, String> {
        let start = Instant::now();
        // Lo stesso numero due volte = è fermo il video, non il gioco.
        let seq = self.snap()?;
        let image = image::open(&self.shot).map_err(|e| format!("fotogramma illeggibile: {e}"))?.into_rgb8();
        if image.dimensions() != (self.size[0], self.size[1]) {
            return Err(format!("fotogramma {:?}, le schermate sono registrate a {:?}", image.dimensions(), self.size));
        }
        self.note(start, &format!("fotogramma {seq}"));
        Ok(image)
    }

    /// Le righe di una zona dell'ultimo fotogramma: dalla memoria, se da un'immagine già letta cambiano meno di `most` pixel.
    fn read(&mut self, zone: Zone, most: usize) -> Result<Vec<Line>, String> {
        let crop = image::imageops::grayscale(&self.seen(zone)?);
        if let Some((_, lines)) = self.known.get(&zone).and_then(|k| k.iter().find(|(before, _)| still(before, &crop, most))) {
            return Ok(lines.clone());
        }
        let start = Instant::now();
        let found = self.ocr.boxes(&crop).map_err(|e| format!("OCR: {e}"))?;
        self.note(start, &format!("ocr {zone:?} {} righe", found.len()));
        let lines: Vec<Line> = found.into_iter().map(|(text, rect)| Line { text, rect }).collect();
        let known = self.known.entry(zone).or_default();
        known.push_front((crop, lines.clone()));
        known.truncate(KNOWN);
        Ok(lines)
    }
}

impl Console for Live {
    fn press(&mut self, button: &str, expect: &str) -> Result<(), String> {
        let start = Instant::now();
        // ludusd vuole per ogni ✕ uno `snap` appena fatto e la conseguenza attesa.
        let look = if button == "X" { Some(self.snap()?) } else { None };
        let expect = look.map(|_| expect.to_owned());
        self.ludusd.call(Command::Act { lan: tap(button, self.tap_ms), look, expect })?;
        self.note(start, &format!("tasto {button}"));
        Ok(())
    }

    fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
        self.seen = Some(self.frame()?);
        if let Some(times) = &mut self.times {
            let _ = std::fs::copy(&self.shot, times.dir.join(format!("{:05}.png", times.frames)));
            let n = times.frames;
            times.frames += 1;
            times.note(Instant::now(), &format!("lettura {n:05}"));
        }
        zones.iter().map(|&zone| self.read(zone, 4)).collect()
    }

    fn names(&mut self, zone: Zone) -> Result<Vec<Line>, String> {
        // Dal vivo il 30/12, su 250×290: sfondo al più 60 pixel, un altro pezzo almeno 6400.
        self.read(zone, (zone[2] * zone[3] / 600) as usize)
    }

    fn pixels(&mut self, [x, y, w, h]: Zone) -> Result<RgbImage, String> {
        Ok(image::imageops::crop_imm(&self.frame()?, x, y, w, h).to_image())
    }

    fn seen(&mut self, [x, y, w, h]: Zone) -> Result<RgbImage, String> {
        let frame = self.seen.as_ref().ok_or("nessuna lettura prima di queste icone")?;
        Ok(image::imageops::crop_imm(frame, x, y, w, h).to_image())
    }

    fn wait(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// Un tocco nel linguaggio delle azioni, dove L2 e R2 non sono tasti ma grilletti.
/// Mai più di [`LONGEST`]: in Wuthering Waves □ tenuto sulla lista apre Data Merge, che distrugge i pezzi.
fn tap(button: &str, ms: u32) -> String {
    let ms = ms.min(LONGEST);
    if matches!(button, "L2" | "R2") { format!("{button} 1 {ms}") } else { format!("{button}:{ms}") }
}

/// Stessa immagine a meno del rumore del video. Una cifra che cambia sposta decine di pixel di molto più di così.
fn still(a: &GrayImage, b: &GrayImage, most: usize) -> bool {
    a.pixels().zip(b.pixels()).filter(|(a, b)| a.0[0].abs_diff(b.0[0]) > 40).take(most).count() < most
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    /// «L2:150» ludusd lo rifiuta.
    #[test]
    fn every_button_is_a_valid_action() {
        for button in ["X", "O", "Q", "T", "L1", "R1", "L2", "R2", "L3", "R3", "UP", "DN", "LT", "RT", "OPT"] {
            assert!(ludus_proto::lan::parse(&tap(button, 60)).is_ok(), "{button}");
            assert_eq!(tap(button, 5000), tap(button, LONGEST), "{button} non si tiene premuto");
        }
    }

    #[test]
    fn noise_is_still_and_a_changed_digit_is_not() {
        let a = GrayImage::from_fn(120, 24, |x, y| Luma([((x * 7 + y * 13) % 90) as u8]));
        let noisy = GrayImage::from_fn(120, 24, |x, y| Luma([a.get_pixel(x, y).0[0] + ((x + y) % 12) as u8]));
        assert!(still(&a, &noisy, 4));
        let mut digit = noisy.clone();
        for y in 6..18 {
            digit.put_pixel(100, y, Luma([240]));
        }
        assert!(!still(&a, &digit, 4));
    }
}
