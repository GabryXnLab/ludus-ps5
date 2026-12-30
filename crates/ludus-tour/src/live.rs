//! La console vera: tasti e fotogrammi da ludusd, testo dall'OCR dell'harness.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use image::{GrayImage, RgbImage};
use ludus_gear::read::Line;
use ludus_proto::Command;
use ludus_sense::cascade::ProcessOcr;

use crate::tour::Console;
use crate::{Ludusd, Zone};

pub struct Live {
    ludusd: Ludusd,
    ocr: ProcessOcr,
    /// Dove ludusd scrive il fotogramma.
    shot: PathBuf,
    size: [u32; 2],
    /// L'ultima lettura di ogni zona: rileggere un'immagine ferma costa quanto confrontarla.
    known: HashMap<Zone, (GrayImage, Vec<Line>)>,
}

impl Live {
    pub fn new(ludusd: Ludusd, ocr: ProcessOcr, shot: PathBuf, size: [u32; 2]) -> Self {
        Self { ludusd, ocr, shot, size, known: HashMap::new() }
    }

    fn snap(&self) -> Result<u64, String> {
        let reply = self.ludusd.call(Command::Snap { path: self.shot.display().to_string() })?;
        reply.frame.ok_or_else(|| "ludusd non dice quale fotogramma ha salvato".into())
    }

    fn frame(&self) -> Result<RgbImage, String> {
        self.snap()?;
        let image = image::open(&self.shot).map_err(|e| format!("fotogramma illeggibile: {e}"))?.into_rgb8();
        if image.dimensions() != (self.size[0], self.size[1]) {
            return Err(format!("fotogramma {:?}, le schermate sono registrate a {:?}", image.dimensions(), self.size));
        }
        Ok(image)
    }
}

impl Console for Live {
    fn press(&mut self, button: &str, expect: &str) -> Result<(), String> {
        // ludusd vuole per ogni ✕ uno `snap` appena fatto e la conseguenza attesa.
        let look = if button == "X" { Some(self.snap()?) } else { None };
        let expect = look.map(|_| expect.to_owned());
        self.ludusd.call(Command::Act { lan: tap(button), look, expect })?;
        Ok(())
    }

    fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
        let gray = image::imageops::grayscale(&self.frame()?);
        zones
            .iter()
            .map(|&zone| {
                let [x, y, w, h] = zone;
                let crop = image::imageops::crop_imm(&gray, x, y, w, h).to_image();
                if let Some((_, lines)) = self.known.get(&zone).filter(|(before, _)| still(before, &crop)) {
                    return Ok(lines.clone());
                }
                let found = self.ocr.boxes(&crop).map_err(|e| format!("OCR: {e}"))?;
                let lines: Vec<Line> = found.into_iter().map(|(text, rect)| Line { text, rect }).collect();
                self.known.insert(zone, (crop, lines.clone()));
                Ok(lines)
            })
            .collect()
    }

    fn pixels(&mut self, [x, y, w, h]: Zone) -> Result<RgbImage, String> {
        Ok(image::imageops::crop_imm(&self.frame()?, x, y, w, h).to_image())
    }

    fn wait(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// Un tocco nel linguaggio delle azioni, dove L2 e R2 non sono tasti ma grilletti.
fn tap(button: &str) -> String {
    if matches!(button, "L2" | "R2") { format!("{button} 1 150") } else { format!("{button}:150") }
}

/// Stessa immagine a meno del rumore del video. Una cifra che cambia sposta decine di pixel di molto più di così.
fn still(a: &GrayImage, b: &GrayImage) -> bool {
    a.pixels().zip(b.pixels()).filter(|(a, b)| a.0[0].abs_diff(b.0[0]) > 40).take(4).count() < 4
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    /// «L2:150» ludusd lo rifiuta.
    #[test]
    fn every_button_is_a_valid_action() {
        for button in ["X", "O", "Q", "T", "L1", "R1", "L2", "R2", "L3", "R3", "UP", "DN", "LT", "RT", "OPT"] {
            assert!(ludus_proto::lan::parse(&tap(button)).is_ok(), "{button}");
        }
    }

    #[test]
    fn noise_is_still_and_a_changed_digit_is_not() {
        let a = GrayImage::from_fn(120, 24, |x, y| Luma([((x * 7 + y * 13) % 90) as u8]));
        let noisy = GrayImage::from_fn(120, 24, |x, y| Luma([a.get_pixel(x, y).0[0] + ((x + y) % 12) as u8]));
        assert!(still(&a, &noisy));
        let mut digit = noisy.clone();
        for y in 6..18 {
            digit.put_pixel(100, y, Luma([240]));
        }
        assert!(!still(&a, &digit));
    }
}
