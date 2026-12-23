//! Regole di rilettura del titolo, con un OCR che risponde quando lo decide la prova: così si sa quale richiesta
//! è in volo e a quale frame arriva la sua risposta.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use image::{GrayImage, Luma};
use ludus_sense::cascade::{ink_distance, ink_hash, ps5_settings_titles, Cascade, OcrEngine, Perception, OCR_AFTER};
use ludus_sense::screens::{screen_id, Library, ScreenChange, DEFAULT_ROIS, DEFAULT_THRESHOLD};

use crate::synthetic::{self, invert};

struct GatedOcr {
    started: Sender<()>,
    reply: Receiver<&'static str>,
}

impl OcrEngine for GatedOcr {
    fn read(&mut self, _: &GrayImage) -> Vec<String> {
        let _ = self.started.send(());
        match self.reply.recv() {
            Ok("") | Err(_) => vec![],
            Ok(t) => vec![t.to_string()],
        }
    }
}

struct Rig {
    // Prima di `cascade`: alla distruzione il canale delle risposte si chiude e il thread dell'OCR esce.
    reply: Sender<&'static str>,
    started: Receiver<()>,
    cascade: Cascade,
    /// Schermate uscite dalla cascata.
    screens: Vec<String>,
    /// Risposte del titolo uscite dalla cascata (motore o cache).
    answers: usize,
}

impl Rig {
    fn new() -> Self {
        let mut lib = Library::new(DEFAULT_ROIS.to_vec(), DEFAULT_THRESHOLD);
        for (c, im) in synthetic::samples() {
            lib.add(&screen_id(&c), &im);
        }
        let (started_tx, started) = channel();
        let (reply, reply_rx) = channel();
        let (roi, rule) = ps5_settings_titles();
        let ocr = GatedOcr { started: started_tx, reply: reply_rx };
        let cascade = Cascade::new(lib, vec![]).with_ocr(ocr, vec![roi]).with_titles(rule);
        Self { reply, started, cascade, screens: Vec::new(), answers: 0 }
    }

    fn push(&mut self, frame: &GrayImage) -> Perception {
        let p = self.cascade.push(frame);
        if let Some(ScreenChange::Changed { screen, .. }) = &p.screen {
            self.screens.push(screen.clone());
        }
        self.answers += p.ocr.len();
        p
    }

    /// Alterna i due frame (schermo che non si ferma se differiscono).
    fn run(&mut self, a: &GrayImage, b: &GrayImage, n: usize) {
        for i in 0..n {
            self.push(if i % 2 == 0 { a } else { b });
        }
    }

    /// `true` se il motore ha preso una richiesta di lettura entro `ms`.
    fn took(&self, ms: u64) -> bool {
        // ermetico: attesa del thread dell'OCR; il tempo limita solo quanto si aspetta
        self.started.recv_timeout(Duration::from_millis(ms)).is_ok()
    }

    /// Frame alternati finché il motore riceve una richiesta.
    fn until_read(&mut self, a: &GrayImage, b: &GrayImage) {
        for i in 0..25 {
            self.push(if i % 2 == 0 { a } else { b });
            if self.took(20) {
                return;
            }
        }
        panic!("nessuna lettura chiesta; schermate {:?}", self.screens);
    }

    /// Risponde alla lettura in volo e spinge frame finché la risposta esce dalla cascata.
    fn answer(&mut self, text: &'static str, a: &GrayImage, b: &GrayImage) {
        self.reply.send(text).unwrap();
        let before = self.answers;
        for i in 0..400 {
            // ermetico: lascia girare il thread dell'OCR fra una push e l'altra
            std::thread::sleep(Duration::from_millis(if i == 0 { 50 } else { 5 }));
            self.push(if i % 2 == 0 { a } else { b });
            if self.answers > before {
                return;
            }
        }
        panic!("risposta mai arrivata");
    }
}

fn page(class: &str) -> GrayImage {
    synthetic::samples().into_iter().find(|(c, _)| c == class).expect("classe sintetica").1
}

/// Lo stesso frame con una zona animata sotto la striscia del titolo e fuori dalle ROI del dHash.
fn moved(f: &GrayImage) -> GrayImage {
    invert(f, 600..1000, 300..500)
}

/// Accende `n` puntini di testo nella striscia del titolo: `n` bit di firma, troppo piccoli per contare come cambio
/// dello schermo.
fn specks(f: &GrayImage, n: u32) -> GrayImage {
    let mut out = f.clone();
    for k in 0..n {
        for y in 93..98 {
            for x in 0..8 {
                out.put_pixel((10 + 3 * k) * 20 + x, y, Luma([255]));
            }
        }
    }
    let strip = |im: &GrayImage| ink_hash(&image::imageops::crop_imm(im, 0, 0, 1280, 120).to_image());
    assert_eq!(ink_distance(&strip(f), &strip(&out)), n, "premessa: {n} bit di differenza");
    out
}

#[test]
fn striscia_entro_tre_bit_conta_come_la_stessa() {
    let home = page("home");
    let mut r = Rig::new();
    r.until_read(&home, &moved(&home));
    r.answer("19:20", &home, &moved(&home));
    let before = r.answers;
    let same = specks(&home, 3);
    r.run(&same, &moved(&same), 60);
    assert!(!r.took(200), "3 bit: rumore dello stream, niente rilettura");
    assert_eq!(r.answers, before, "3 bit: nemmeno dalla cache");
    let changed = specks(&home, 4);
    r.until_read(&changed, &moved(&changed));
}

#[test]
fn pagina_nuova_con_la_stessa_striscia_si_rilegge_mentre_lo_schermo_si_muove() {
    let (audio, system) = (page("impostazioni_audio"), page("impostazioni_sistema"));
    let mut r = Rig::new();
    r.until_read(&audio, &moved(&audio));
    r.answer("Audio", &audio, &moved(&audio));
    assert_eq!(r.screens, ["ps5.impostazioni_audio"]);
    // Il dHash dirà «sistema», il titolo «Accessori»: senza rilettura uscirebbe il dHash a scadenza.
    r.until_read(&system, &moved(&system));
    r.answer("Accessori", &system, &moved(&system));
    assert_eq!(r.screens, ["ps5.impostazioni_audio", "ps5.impostazioni_accessori"]);
}

#[test]
fn a_schermo_fermo_il_titolo_non_si_rilegge_a_intervalli() {
    let home = page("home");
    let mut r = Rig::new();
    r.run(&home, &home, 8);
    assert!(r.took(2000), "lettura all'assestamento");
    r.answer("19:20", &home, &home);
    let before = r.answers;
    let touched = specks(&home, 4);
    for i in 0..60 {
        assert!(!r.push(&touched).changed, "frame {i}: premessa, lo schermo resta fermo");
    }
    assert!(!r.took(200));
    assert_eq!(r.answers, before);
}

#[test]
fn una_sola_lettura_in_volo_e_la_seguente_parte_alla_risposta() {
    // Pagina delle Impostazioni: il titolo non passa dalla cache, ogni rilettura arriva al motore.
    let audio = page("impostazioni_audio");
    let mut r = Rig::new();
    r.until_read(&audio, &moved(&audio));
    // Lo schermo si ferma con la lettura ancora in volo.
    r.run(&audio, &audio, 20);
    r.answer("Audio", &audio, &audio);
    assert!(!r.took(200), "era in coda una seconda lettura mentre la prima era in volo");
    r.push(&audio);
    assert!(r.took(2000), "lo schermo fermo va riletto appena torna la risposta");
    r.answer("Accessori", &audio, &audio);
    assert_eq!(r.screens.last().map(String::as_str), Some("ps5.impostazioni_accessori"), "{:?}", r.screens);
}

#[test]
fn risposta_chiesta_prima_del_cambio_scartata() {
    let (audio, system) = (page("impostazioni_audio"), page("impostazioni_sistema"));
    let mut r = Rig::new();
    r.until_read(&audio, &moved(&audio));
    // La pagina cambia con la lettura di «audio» ancora in volo.
    r.run(&system, &moved(&system), 6);
    r.answer("Rete", &system, &moved(&system));
    assert!(r.screens.is_empty(), "il titolo di prima del cambio è passato: {:?}", r.screens);
    r.until_read(&system, &moved(&system));
    r.answer("Accessori", &system, &moved(&system));
    assert_eq!(r.screens, ["ps5.impostazioni_accessori"]);
}

#[test]
fn lettura_vuota_del_titolo_fuori_famiglia_non_resta_in_cache() {
    let video = page("app_tv_video");
    // RapidOCR dà `[]` anche su un titolo presente; una riga di soli spazi vale lo stesso.
    for empty in ["", " "] {
        let mut r = Rig::new();
        r.run(&video, &video, 8);
        assert!(r.took(2000));
        r.answer(empty, &video, &video);
        // Un movimento e di nuovo lo stesso ritaglio: va richiesto al motore, non ripreso dalla cache.
        r.push(&moved(&video));
        r.run(&video, &video, 8);
        assert!(r.took(2000), "{empty:?}: lettura vuota ripresa dalla cache");
        r.answer("PlayStation Store", &video, &video);
        assert_eq!(r.screens, ["ps5.app_tv_video", "ps5.store"], "{empty:?}");
    }
}

#[test]
fn su_pagina_ferma_tre_riletture_e_si_ricomincia_al_cambio() {
    let (audio, system) = (page("impostazioni_audio"), page("impostazioni_sistema"));
    let mut r = Rig::new();
    r.run(&audio, &audio, 8);
    assert!(r.took(2000), "lettura all'assestamento");
    r.answer("", &audio, &audio);
    for _ in 0..3 {
        r.until_read(&audio, &audio);
        r.answer("", &audio, &audio);
    }
    r.run(&audio, &audio, 60);
    assert!(!r.took(200), "più di tre riletture sulla stessa pagina ferma");
    // Pagina nuova: le riletture ripartono.
    r.run(&system, &system, 8);
    assert!(r.took(2000), "lettura all'assestamento della pagina nuova");
    r.answer("", &system, &system);
    // Senza l'azzeramento ne resterebbero al più due (assestamento e richiesta in sospeso): ne servono quattro.
    for text in ["", "", "Accessori"] {
        r.until_read(&system, &system);
        r.answer(text, &system, &system);
    }
    assert_eq!(r.screens.last().map(String::as_str), Some("ps5.impostazioni_accessori"), "{:?}", r.screens);
}

#[test]
fn titolo_riletto_a_pagina_ferma_non_invecchia_le_altre_letture() {
    // Il dialogo si legge all'assestamento; il titolo esce vuoto e si rilegge frame dopo. La schermata che ne nasce è la
    // stessa pagina ferma: `screen_from` deve comprendere il frame del dialogo, o ludusd ne scarta il testo.
    let audio = page("impostazioni_audio");
    let mut r = Rig::new();
    r.run(&audio, &audio, 8);
    assert!(r.took(2000), "lettura all'assestamento");
    r.answer("", &audio, &audio);
    r.until_read(&audio, &audio);
    r.reply.send("Accessori").unwrap();
    for _ in 0..400 {
        // ermetico: lascia girare il thread dell'OCR fra una push e l'altra
        std::thread::sleep(Duration::from_millis(5));
        let p = r.push(&audio);
        if let Some(ScreenChange::Changed { screen, .. }) = &p.screen {
            assert_eq!(screen, "ps5.impostazioni_accessori");
            assert!(p.screen_from <= u64::from(OCR_AFTER) + 1, "schermata nuova dal frame {}", p.screen_from);
            return;
        }
    }
    panic!("titolo mai emesso: {:?}", r.screens);
}
