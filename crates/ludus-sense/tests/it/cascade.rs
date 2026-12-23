//! Cascata percettiva sulle fixtures (F2.1).

use std::path::Path;
use std::time::{Duration, Instant};

use image::GrayImage;
use ludus_sense::cascade::{match_template, Cascade, OcrEngine, OcrRoi, Template, OCR_AFTER, SETTLE_FRAMES};
use ludus_sense::screens::{screen_id, Library, ScreenChange};

use crate::support;
use crate::synthetic::{self, invert};

type Samples = [(String, GrayImage)];

/// La prova gira sulle schermate sintetiche e, se ci sono, anche sui frame veri.
fn on_every_set(check: impl Fn(&Samples)) {
    check(&synthetic::samples());
    if let Some(s) = support::set("frames") {
        check(&s);
    }
}

/// Come [`on_every_set`], con in più il frame della pagina Rete.
fn on_every_set_with_network_page(check: impl Fn(&Samples, &GrayImage)) {
    let s = synthetic::samples();
    check(&s, &synthetic::network_page(&of(&s, "impostazioni")[0]));
    if let Some(s) = support::set("frames") {
        // Con i frame veri la pagina Rete deve esserci.
        let rete = support::gray("titolo/rete_stato_connessione").expect("fixtures/titolo/rete_stato_connessione.png");
        check(&s, &rete);
    }
}

fn of(samples: &[(String, GrayImage)], class: &str) -> Vec<GrayImage> {
    samples.iter().filter(|(c, _)| c == class).map(|(_, im)| im.clone()).collect()
}

/// Libreria senza i frame usati come ingresso, così il test non riconosce sé stesso.
fn library_without(samples: &[(String, GrayImage)], skip: &[&GrayImage]) -> Library {
    let mut lib = Library::new(ludus_sense::screens::DEFAULT_ROIS.to_vec(), ludus_sense::screens::DEFAULT_THRESHOLD);
    for (c, im) in samples {
        if !skip.iter().any(|s| s.as_raw() == im.as_raw()) {
            lib.add(&screen_id(c), im);
        }
    }
    lib
}

#[test]
fn livelli_costosi_solo_quando_lo_schermo_cambia() {
    on_every_set(check_costly_levels);
}

fn check_costly_levels(s: &Samples) {
    let (home, sett) = (of(s, "home")[0].clone(), of(s, "impostazioni")[0].clone());
    let mut c = Cascade::new(library_without(s, &[&home, &sett]), vec![]);
    let mut changes = Vec::new();
    for (i, f) in std::iter::repeat_n(&home, 10).chain(std::iter::repeat_n(&sett, 10)).enumerate() {
        let p = c.push(f);
        assert_eq!(p.changed, i == 0 || i == 10, "frame {i}");
        let settling = p.stable <= SETTLE_FRAMES;
        assert_eq!(p.timings.dhash_us > 0 || settling, settling, "frame {i}: dHash fuori dall'assestamento");
        if !settling {
            assert_eq!(p.timings.dhash_us, 0, "frame {i}");
        }
        if let Some(ch) = p.screen {
            changes.push((i, ch));
        }
    }
    let ids: Vec<_> = changes
        .iter()
        .map(|(i, ch)| match ch {
            ScreenChange::Changed { screen, .. } => (*i, screen.clone()),
            ScreenChange::Unknown { .. } => (*i, "unknown".into()),
        })
        .collect();
    assert_eq!(ids, vec![(2, "ps5.home".to_string()), (12, "ps5.impostazioni".to_string())]);
}

#[test]
fn template_ritrovato_su_un_altro_frame_della_stessa_schermata() {
    let Some(s) = support::set("frames") else { return };
    let sett = of(&s, "impostazioni");
    // Titolo «Impostazioni» in alto a sinistra, cercato in una ROI più larga.
    let tpl = Template::from_frame("titolo_impostazioni", &sett[0], [60, 20, 260, 60], [0, 0, 640, 140], 0.85);
    let small = |im: &GrayImage| image::imageops::resize(im, 640, 360, image::imageops::FilterType::Triangle);
    let (score, _, _) = match_template(&small(&sett[1]), &tpl.img, tpl.roi).unwrap();
    assert!(score >= 0.85, "stessa schermata: {score}");
    for class in ["home", "libreria", "store"] {
        let (score, _, _) = match_template(&small(&of(&s, class)[0]), &tpl.img, tpl.roi).unwrap_or((0.0, 0, 0));
        assert!(score < 0.85, "{class}: {score}");
    }
}

#[test]
fn template_sintetico_trovato_nel_punto_giusto() {
    // Rumore da un hash dei coordinati: niente periodicità, quindi una sola posizione combacia.
    let frame = GrayImage::from_fn(640, 360, |x, y| {
        let h = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663)).wrapping_mul(2_654_435_761);
        image::Luma([(h >> 24) as u8])
    });
    let tpl = image::imageops::crop_imm(&frame, 300, 100, 24, 16).to_image();
    let (score, x, y) = match_template(&frame, &tpl, [500, 150, 300, 120]).unwrap();
    assert!((score - 1.0).abs() < 1e-3 && (x, y) == (300, 100), "{score} {x} {y}");
    assert!(match_template(&frame, &GrayImage::new(24, 16), [0, 0, 1280, 720]).is_none(), "template uniforme");
}

struct FakeOcr;
impl OcrEngine for FakeOcr {
    fn read(&mut self, roi: &GrayImage) -> Vec<String> {
        vec![format!("{}x{}", roi.width(), roi.height())]
    }
}

#[test]
fn ocr_asincrono_una_volta_per_schermata_stabile() {
    let frame = GrayImage::from_fn(1280, 720, |x, _| image::Luma([(x / 5) as u8]));
    let rois = vec![
        OcrRoi { name: "titolo".into(), roi: [0, 0, 400, 60], screen: None },
        OcrRoi { name: "solo_store".into(), roi: [0, 0, 100, 100], screen: Some("ps5.store".into()) },
    ];
    let mut c = Cascade::new(Library::new(vec![], 0.3), vec![]).with_ocr(FakeOcr, rois);
    let mut got = Vec::new();
    for _ in 0..=OCR_AFTER {
        got.extend(c.push(&frame).ocr);
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    while got.is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
        got.extend(c.push(&frame).ocr);
    }
    for _ in 0..20 {
        got.extend(c.push(&frame).ocr);
    }
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!((got[0].name.as_str(), got[0].lines.clone(), got[0].frame), ("titolo", vec!["400x60".to_string()], u64::from(OCR_AFTER) + 1));
}

/// OCR vero sulle fixtures: gira solo dove il gruppo `ocr` dell'harness è installabile (ludus-pc).
#[test]
#[ignore = "richiede uv e rapidocr: cargo test -p ludus-sense --test it -- cascade --ignored"]
fn ocr_vero_legge_il_titolo_delle_impostazioni() {
    let Some(s) = support::set("frames") else { return };
    let harness = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../harness");
    let mut eng = ludus_sense::cascade::ProcessOcr::harness(&harness);
    let sett = &of(&s, "impostazioni")[0];
    let roi = image::imageops::crop_imm(sett, 0, 0, 640, 120).to_image();
    let t = Instant::now();
    let first = eng.read(&roi);
    let cold = t.elapsed();
    let t = Instant::now();
    let lines = eng.read(&roi);
    eprintln!("OCR: freddo {cold:?}, caldo {:?}: {lines:?}", t.elapsed());
    assert_eq!(first, lines);
    assert!(lines.iter().any(|l| l.contains("Impostazioni")), "{lines:?}");
}

#[test]
fn titoli_delle_impostazioni_letti_anche_imperfetti() {
    let (_, rule) = ludus_sense::cascade::ps5_settings_titles();
    let m = |l: &[&str]| rule.match_lines(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>()).map(str::to_string);
    assert_eq!(m(&["Audio"]).as_deref(), Some("ps5.impostazioni_audio"));
    assert_eq!(m(&["Accessibilita"]).as_deref(), Some("ps5.impostazioni_accessibilita"));
    assert_eq!(m(&["ACCESSIBILITÀ "]).as_deref(), Some("ps5.impostazioni_accessibilita"));
    assert_eq!(m(&["Guida e suggerimenti, Salute e sicurezza e altre informazioni"]).as_deref(), Some("ps5.impostazioni_guida"));
    assert_eq!(m(&["Dati salvati e impostazioni giochi/ap"]).as_deref(), Some("ps5.impostazioni_dati_salvati"));
    assert_eq!(m(&["12:40", "Impostazioni"]).as_deref(), Some("ps5.impostazioni"));
    assert_eq!(m(&["Audi"]), None, "prefisso corto: niente");
    assert_eq!(m(&["Rete mobile"]), None);
    assert_eq!(m(&[]), None);
}

#[test]
fn regole_di_testo_per_store_libreria_e_home() {
    let (_, rule) = ludus_sense::cascade::ps5_settings_titles();
    let m = |l: &[&str], cur: &str| rule.match_text(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>(), Some(cur)).map(str::to_string);
    let tv = "ps5.app_tv_video";
    assert_eq!(m(&["PlayStation Store", "Novità"], tv).as_deref(), Some("ps5.store"));
    assert_eq!(m(&["Raccolta giochi", "Installati", "La tua raccolta"], "ps5.app_tv_menu").as_deref(), Some("ps5.libreria"));
    // Home col fuoco su un'icona: la fascia alta ha le due schede, qualunque cosa dica il dHash.
    assert_eq!(m(&["Giochi", "Contenuti multimediali", "15:39"], "ps5.libreria").as_deref(), Some("ps5.home"));
    assert_eq!(m(&["Giochi Contenuti multimediali", "Raccolta giochi"], "ps5.store").as_deref(), Some("ps5.home"));
    // Sovrapposizioni e scheda Contenuti multimediali: decide il dHash.
    assert_eq!(m(&["Giochi", "Contenuti multimediali"], "ps5.home_media"), None);
    assert_eq!(m(&["PlayStation Store"], "ps5.centro_controllo"), None);
    assert_eq!(m(&["Giochi", "Contenuti multimediali"], "ps5.hub_gioco").as_deref(), Some("ps5.home"));
    assert_eq!(m(&["Impostazioni"], "ps5.home"), None);
    assert_eq!(m(&[], tv), None);
    // Pannello Download aperto dalla home (OCR vero di reg30-36b, t14): il dHash dava ps5.home o niente.
    assert_eq!(m(&["Giochi", "12:32", "Download/Copie"], "ps5.home").as_deref(), Some("ps5.cc_download"));
    let none = rule.match_text(&["12:31".to_string(), "Download/Copie".to_string()], None).map(str::to_string);
    assert_eq!(none.as_deref(), Some("ps5.cc_download"));
    assert_eq!(m(&["Download/Copie"], "ps5.cc_download_dettaglio"), None);
}

#[test]
fn il_testo_del_titolo_corregge_il_dhash_fuori_dalla_famiglia() {
    on_every_set(check_text_outside_family);
}

fn check_text_outside_family(s: &Samples) {
    let video = &of(s, "app_tv_video")[0];
    let (roi, rule) = ludus_sense::cascade::ps5_settings_titles();
    let mut c = Cascade::new(library_without(s, &[]), vec![]).with_ocr(TitleOcr("PlayStation Store"), vec![roi]).with_titles(rule);
    // Prima il dHash (app_tv_video), poi la correzione dal titolo appena l'OCR risponde.
    assert_eq!(changes(&mut c, video, 40), vec!["ps5.app_tv_video", "ps5.store"]);
}

#[test]
fn sfondo_animato_della_home_letto_dal_titolo_senza_sfarfallio() {
    on_every_set(check_animated_home);
}

fn check_animated_home(s: &Samples) {
    let (roi, rule) = ludus_sense::cascade::ps5_settings_titles();
    let anim: Vec<GrayImage> = of(s, "hub_gioco").into_iter().take(3).chain(of(s, "home_app").into_iter().take(2)).collect();
    let cc = &of(s, "centro_controllo")[0];
    let mut c = Cascade::new(library_without(s, &[]), vec![])
        .with_ocr(TitleOcr("Giochi Contenuti multimediali"), vec![roi])
        .with_titles(rule);
    // Lo sfondo non si ferma mai: senza rilettura periodica il titolo non arriverebbe.
    let mut got = Vec::new();
    for i in 0..200 {
        if let Some(ScreenChange::Changed { screen, .. }) = c.push(&anim[(i / 4) % anim.len()]).screen {
            got.push(screen);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let first_home = got.iter().position(|s| s == "ps5.home").unwrap_or_else(|| panic!("mai ps5.home: {got:?}"));
    assert_eq!(got.len(), first_home + 1, "sfarfallio dopo la home: {got:?}");
    // Un cambio vero verso una sovrapposizione esce dopo la lettura del titolo.
    assert_eq!(changes(&mut c, cc, 40), vec!["ps5.centro_controllo"]);
}

#[test]
fn copertina_animata_dello_store_non_esce_come_unknown() {
    on_every_set(check_animated_store);
}

fn check_animated_store(s: &Samples) {
    let (roi, rule) = ludus_sense::cascade::ps5_settings_titles();
    let store = &of(s, "store")[0];
    // Negativo della copertina: dHash rovesciato, lontano da ogni classe (unknown); il rumore puro sembra chiaki.idle.
    let noise = GrayImage::from_fn(store.width(), store.height(), |x, y| image::Luma([255 - store.get_pixel(x, y)[0]]));
    // Soglia 0,2: il negativo (distanza ~0,33 da tutto) risulta unknown come le copertine vere dello Store (corsa 8).
    let mut lib = Library::new(ludus_sense::screens::DEFAULT_ROIS.to_vec(), 0.2);
    for (c, im) in s {
        lib.add(&screen_id(c), im);
    }
    let mut c = Cascade::new(lib, vec![]).with_ocr(TitleOcr("PlayStation Store"), vec![roi]).with_titles(rule);
    assert_eq!(changes(&mut c, store, 40), vec!["ps5.store"]);
    // La copertina cambia di continuo e il dHash esce dalla soglia: il titolo dice ancora Store, nessun evento.
    let mut got = Vec::new();
    for i in 0..200 {
        if let Some(ch) = c.push(if (i / 12) % 2 == 0 { &noise } else { store }).screen {
            got.push(ch);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(got.is_empty(), "{got:?}");
}

struct TitleOcr(&'static str);
impl OcrEngine for TitleOcr {
    fn read(&mut self, _: &GrayImage) -> Vec<String> {
        if self.0.is_empty() { vec![] } else { vec![self.0.to_string()] }
    }
}

/// Cambi usciti dalla cascata su `n` copie del frame, aspettando l'OCR asincrono.
fn changes(c: &mut Cascade, frame: &GrayImage, n: usize) -> Vec<String> {
    let mut out = Vec::new();
    for _ in 0..n {
        if let Some(ScreenChange::Changed { screen, .. }) = c.push(frame).screen {
            out.push(screen);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    out
}

#[test]
fn il_titolo_decide_la_pagina_delle_impostazioni() {
    on_every_set(check_settings_page);
}

fn check_settings_page(s: &Samples) {
    let audio = &of(s, "impostazioni_audio")[0];
    let home = &of(s, "home")[0];
    let lib = || library_without(s, &[audio, home]);
    let (roi, rule) = ludus_sense::cascade::ps5_settings_titles();

    // Il dHash direbbe una pagina, il titolo un'altra: esce solo quella del titolo.
    let mut c = Cascade::new(lib(), vec![]).with_ocr(TitleOcr("Accessori"), vec![roi.clone()]).with_titles(rule.clone());
    assert_eq!(changes(&mut c, audio, 40), vec!["ps5.impostazioni_accessori"]);
    // Fuori dalla famiglia nessuna attesa: la home esce subito col dHash.
    let mut c = Cascade::new(lib(), vec![]).with_ocr(TitleOcr("Accessori"), vec![roi.clone()]).with_titles(rule.clone());
    let mut got = Vec::new();
    for i in 0..SETTLE_FRAMES {
        if let Some(ScreenChange::Changed { screen, .. }) = c.push(home).screen {
            got.push((i, screen));
        }
    }
    assert_eq!(got.iter().map(|(_, s)| s.as_str()).collect::<Vec<_>>(), vec!["ps5.home"], "{got:?}");

    // Titolo illeggibile: vale il dHash, dopo la risposta dell'OCR.
    let mut c = Cascade::new(lib(), vec![]).with_ocr(TitleOcr(""), vec![roi.clone()]).with_titles(rule.clone());
    let got = changes(&mut c, audio, 40);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].starts_with("ps5.impostazioni"), "{got:?}");

    // Senza OCR la regola non trattiene nulla.
    let mut c = Cascade::new(lib(), vec![]).with_titles(rule);
    let got = changes(&mut c, audio, SETTLE_FRAMES as usize);
    assert_eq!(got.len(), 1, "{got:?}");
}

/// OCR vero sul titolo di ogni fixture delle Impostazioni (ludus-pc): la pagina letta è l'etichetta.
#[test]
#[ignore = "richiede uv e rapidocr: cargo test -p ludus-sense --test it -- cascade --ignored"]
fn ocr_vero_riconosce_tutte_le_pagine_delle_impostazioni() {
    let Some(s) = support::set("frames") else { return };
    let harness = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../harness");
    let mut eng = ludus_sense::cascade::ProcessOcr::harness(&harness);
    let (roi, rule) = ludus_sense::cascade::ps5_settings_titles();
    let (mut ok, mut n, mut wrong) = (0, 0, Vec::new());
    for (class, im) in s.iter().filter(|(c, _)| c.starts_with("impostazioni")) {
        let [x, y, w, h] = roi.roi;
        let lines = eng.read(&image::imageops::crop_imm(im, x, y, w.min(im.width()), h).to_image());
        let got = rule.match_lines(&lines).map(str::to_string);
        n += 1;
        if got.as_deref() == Some(screen_id(class).as_str()) {
            ok += 1;
        } else {
            wrong.push(format!("{class}: {lines:?} → {got:?}"));
        }
    }
    eprintln!("titolo OCR: {ok}/{n}\n{}", wrong.join("\n"));
    assert_eq!(ok, n, "{wrong:#?}");
}

/// OCR vero sulla fascia del titolo di home, Store e Raccolta giochi (ludus-pc): la regola di testo dà l'etichetta,
/// qualunque sia lo sfondo (la home col fuoco su Store o PS Plus, lo Store con la copertina del giorno).
#[test]
#[ignore = "richiede uv e rapidocr: cargo test -p ludus-sense --test it -- cascade --ignored"]
fn ocr_vero_regole_di_testo_su_home_store_e_libreria() {
    let Some(s) = support::set("frames") else { return };
    let harness = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../harness");
    let mut eng = ludus_sense::cascade::ProcessOcr::harness(&harness);
    let (roi, rule) = ludus_sense::cascade::ps5_settings_titles();
    let (mut ok, mut n, mut wrong) = (0, 0, Vec::new());
    for (class, im) in s.iter().filter(|(c, _)| ["home", "store", "libreria"].contains(&c.as_str())) {
        let [x, y, w, h] = roi.roi;
        let lines = eng.read(&image::imageops::crop_imm(im, x, y, w.min(im.width()), h).to_image());
        let got = rule.match_text(&lines, None).map(str::to_string);
        n += 1;
        if got.as_deref() == Some(screen_id(class).as_str()) {
            ok += 1;
        } else {
            wrong.push(format!("{class}: {lines:?} → {got:?}"));
        }
    }
    eprintln!("regole di testo: {ok}/{n}\n{}", wrong.join("\n"));
    assert_eq!(ok, n, "{wrong:#?}");
}

struct SlowOcr(&'static str, u64);
impl OcrEngine for SlowOcr {
    fn read(&mut self, _: &GrayImage) -> Vec<String> {
        std::thread::sleep(Duration::from_millis(self.1));
        vec![self.0.to_string()]
    }
}

#[test]
fn ocr_lento_su_sfondo_animato_il_titolo_arriva_lo_stesso() {
    on_every_set(check_slow_ocr);
}

fn check_slow_ocr(s: &Samples) {
    let audio = of(s, "impostazioni_audio")[0].clone();
    let lib = library_without(s, &[&audio]);
    let (roi, rule) = ludus_sense::cascade::ps5_settings_titles();
    // Corsa 10: OCR a 0,5-0,8 s su ludus-pc carico, sfondo delle Impostazioni con la luce che si muove. Una zona
    // fuori dalle ROI del dHash cambia a ogni frame: lo schermo non si ferma mai e il titolo si rilegge di continuo.
    let mut moving = audio.clone();
    for y in 300..500 {
        for x in 600..1000 {
            let p = moving.get_pixel_mut(x, y);
            p.0[0] = 255 - p.0[0];
        }
    }
    // Il tempo di una push dipende dalla macchina: l'OCR finto dura quanto 30 push misurate, il doppio della
    // finestra di rilettura (TITLE_REFRESH_FRAMES).
    let mut probe = Cascade::new(library_without(s, &[&audio]), vec![]);
    let t = std::time::Instant::now();
    for i in 0..10 {
        probe.push(if i % 2 == 0 { &audio } else { &moving });
    }
    let ocr_ms = (t.elapsed().as_millis() as u64 / 10 + 1) * 2 * ludus_sense::cascade::TITLE_REFRESH_FRAMES;
    let mut c = Cascade::new(lib, vec![]).with_ocr(SlowOcr("Sistema", ocr_ms), vec![roi]).with_titles(rule);
    let mut got = Vec::new();
    for i in 0..(8 * ludus_sense::cascade::TITLE_REFRESH_FRAMES) {
        if let Some(ScreenChange::Changed { screen, .. }) = c.push(if i % 2 == 0 { &audio } else { &moving }).screen {
            got.push(screen);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(got.last().map(String::as_str), Some("ps5.impostazioni_sistema"), "{got:?}");
}

struct CountOcr(std::sync::Arc<std::sync::atomic::AtomicU64>, u64);
impl OcrEngine for CountOcr {
    fn read(&mut self, _: &GrayImage) -> Vec<String> {
        std::thread::sleep(Duration::from_millis(self.1));
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        vec!["Giochi Contenuti multimediali".into()]
    }
}

/// Letture del titolo su `frames` frame che alternano `a` e `b`, con un OCR lento quanto la finestra di rilettura:
/// (chiamate al motore, risposte uscite dalla cascata). Le risposte contano anche quelle servite dalla cache.
fn title_reads(s: &[(String, GrayImage)], a: &GrayImage, b: &GrayImage, frames: u64) -> (u64, usize) {
    let (roi, rule) = ludus_sense::cascade::ps5_settings_titles();
    let every = ludus_sense::cascade::TITLE_REFRESH_FRAMES;
    let mut probe = Cascade::new(library_without(s, &[a]), vec![]);
    let t = std::time::Instant::now();
    for i in 0..10 {
        probe.push(if i % 2 == 0 { a } else { b });
        std::thread::sleep(Duration::from_millis(3));
    }
    // OCR lento quanto la finestra di rilettura, come su ludus-pc carico (0,5-0,8 s).
    let ocr_ms = t.elapsed().as_millis() as u64 / 10 * every;
    let n = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let mut c =
        Cascade::new(library_without(s, &[a]), vec![]).with_ocr(CountOcr(n.clone(), ocr_ms), vec![roi]).with_titles(rule);
    let mut answers = 0;
    for i in 0..frames {
        answers += c.push(if i % 2 == 0 { a } else { b }).ocr.iter().filter(|r| r.name == "titolo").count();
        std::thread::sleep(Duration::from_millis(3));
    }
    (n.load(std::sync::atomic::Ordering::Relaxed), answers)
}

#[test]
fn su_schermo_animato_il_titolo_si_rilegge_al_piu_ogni_15_frame() {
    on_every_set(check_reread_rate);
}

fn check_reread_rate(s: &Samples) {
    let home = of(s, "home")[0].clone();
    let every = ludus_sense::cascade::TITLE_REFRESH_FRAMES;
    // La striscia del titolo cambia a ogni frame: si rilegge, ma al più una volta ogni `every` dopo la risposta.
    // Sessione 6: con la lettura seguente chiesta appena tornava la precedente, l'OCR di ludusd girava senza sosta.
    // Una lettura dura `every` frame e la seguente ne aspetta altri `every`: circa 12·every / (2·every) = 6; il ciclo
    // continuo ne faceva una per durata, circa 12.
    let (reads, _) = title_reads(s, &home, &invert(&home, 0..1280, 0..120), 12 * every);
    assert!((2..=8).contains(&reads), "{reads} letture in {} frame", 12 * every);
}

#[test]
fn sfondo_animato_fuori_dalla_striscia_del_titolo_non_la_fa_rileggere() {
    on_every_set(check_no_reread);
}

fn check_no_reread(s: &Samples) {
    let every = ludus_sense::cascade::TITLE_REFRESH_FRAMES;
    // Anteprima animata sotto la striscia (sessione 6 punto 4): il testo del titolo non cambia, basta la prima
    // lettura. Prima di questa regola: 5 letture in 12·every frame. Sulla home una rilettura di troppo la
    // servirebbe la cache senza chiamare il motore, quindi contano anche le risposte; sulle pagine delle
    // Impostazioni il titolo non passa dalla cache e ogni rilettura di troppo arriva al motore.
    for class in ["home", "impostazioni_audio"] {
        let a = of(s, class)[0].clone();
        let got = title_reads(s, &a, &invert(&a, 600..1000, 300..500), 12 * every);
        assert_eq!(got, (1, 1), "{class}: (letture del motore, risposte) in {} frame", 12 * every);
    }
}

#[test]
fn schermo_che_torna_uguale_dopo_un_movimento_non_rilegge_ma_ridà_le_righe() {
    // Home con sfondo animato (sessione 13): `stable` torna a zero ogni ~20 s e l'OCR rileggeva dialogo e titolo
    // a ogni assestamento (~7 letture al minuto su un testo che non cambia).
    let still = GrayImage::from_fn(1280, 720, |x, _| image::Luma([(x / 5) as u8]));
    let moved = invert(&still, 0..1280, 0..720);
    let other = GrayImage::from_fn(1280, 720, |_, y| image::Luma([(y / 3) as u8]));
    let n = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let rois = vec![OcrRoi { name: "dialogo".into(), roi: [240, 120, 800, 480], screen: None }];
    let mut c = Cascade::new(Library::new(vec![], 0.3), vec![]).with_ocr(CountOcr(n.clone(), 0), rois);
    let settle = |c: &mut Cascade, f: &GrayImage| {
        let mut got = Vec::new();
        for _ in 0..=OCR_AFTER {
            got.extend(c.push(f).ocr);
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while got.is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
            got.extend(c.push(f).ocr);
        }
        got
    };
    for _ in 0..4 {
        let got = settle(&mut c, &still);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].lines, vec!["Giochi Contenuti multimediali".to_string()]);
        c.push(&moved);
    }
    assert_eq!(n.load(std::sync::atomic::Ordering::Relaxed), 1, "il motore rilegge un ritaglio uguale");
    settle(&mut c, &other);
    assert_eq!(n.load(std::sync::atomic::Ordering::Relaxed), 2, "un ritaglio diverso va riletto");
}

struct SharedOcr(std::sync::Arc<std::sync::Mutex<&'static str>>);
impl OcrEngine for SharedOcr {
    fn read(&mut self, _: &GrayImage) -> Vec<String> {
        let t = *self.0.lock().unwrap();
        if t.is_empty() { vec![] } else { vec![t.to_string()] }
    }
}

/// Corsa cancello2-2 (chiaki-tap, home con sfondo «eroe» di Fortnite): il dHash dava unknown già sulla home, il
/// titolo «Giochi Contenuti multimediali» lo copriva, e il centro di controllo aperto dopo (unknown anche lui)
/// non cambiava più il tracker: la schermata restava `ps5.home` per tutta la corsa.
#[test]
fn unknown_coperto_dal_titolo_esce_quando_il_titolo_cambia() {
    on_every_set(check_held_unknown);
}

fn check_held_unknown(s: &Samples) {
    let (roi, rule) = ludus_sense::cascade::ps5_settings_titles();
    let home = &of(s, "home")[0];
    let store = &of(s, "store")[0];
    let neg = |im: &GrayImage| GrayImage::from_fn(im.width(), im.height(), |x, y| image::Luma([255 - im.get_pixel(x, y)[0]]));
    let (a, b) = (neg(home), neg(store));
    let mut lib = Library::new(ludus_sense::screens::DEFAULT_ROIS.to_vec(), 0.2);
    for (c, im) in s {
        lib.add(&screen_id(c), im);
    }
    let text = std::sync::Arc::new(std::sync::Mutex::new("Giochi Contenuti multimediali"));
    let mut c = Cascade::new(lib, vec![]).with_ocr(SharedOcr(text.clone()), vec![roi]).with_titles(rule);
    assert_eq!(changes(&mut c, home, 40), vec!["ps5.home"]);
    let run = |c: &mut Cascade| {
        let mut got = Vec::new();
        for i in 0..200 {
            if let Some(ch) = c.push(if (i / 12) % 2 == 0 { &a } else { &b }).screen {
                got.push(ch);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        got
    };
    assert!(run(&mut c).is_empty(), "il titolo dice ancora home");
    *text.lock().unwrap() = "19:20";
    let got = run(&mut c);
    assert!(matches!(got.as_slice(), [ScreenChange::Unknown { .. }]), "{got:?}");
    assert_eq!(c.current_screen(), None);
}

/// Risponde alle letture in ordine: se la cascata riusa una lettura vecchia non arriva mai la seconda. Finita la
/// sequenza ripete l'ultima risposta, come l'OCR vero sulla stessa pagina ferma (il titolo nella famiglia non passa
/// più dalla cache e si rilegge all'assestamento).
struct SeqOcr(std::collections::VecDeque<&'static str>);
impl OcrEngine for SeqOcr {
    fn read(&mut self, _: &GrayImage) -> Vec<String> {
        let t = if self.0.len() > 1 { self.0.pop_front() } else { self.0.front().copied() };
        t.filter(|t| !t.is_empty()).map(|t| vec![t.to_string()]).unwrap_or_default()
    }
}

#[test]
fn titolo_rete_letto_dopo_la_pagina_impostazioni_con_la_stessa_striscia_dhash() {
    on_every_set_with_network_page(check_network_read);
}

fn check_network_read(s: &Samples, rete: &GrayImage) {
    let sett = &of(s, "impostazioni")[0];
    let (roi, rule) = ludus_sense::cascade::ps5_settings_titles();
    // Le due strisce del titolo hanno dHash identico (0 bit su 64): il testo è piccolo e lo sfondo domina.
    let strip = |f: &GrayImage| image::imageops::crop_imm(f, 0, 0, 1280, 120).to_image();
    assert_eq!(ludus_sense::screens::dhash(&strip(sett)) ^ ludus_sense::screens::dhash(&strip(rete)), 0);
    let mut c = Cascade::new(library_without(s, &[sett]), vec![])
        .with_ocr(SeqOcr(["Impostazioni", "Rete"].into()), vec![roi])
        .with_titles(rule);
    assert_eq!(changes(&mut c, sett, 40), vec!["ps5.impostazioni"]);
    assert_eq!(changes(&mut c, rete, 60), vec!["ps5.impostazioni_rete"]);
}

#[test]
fn lettura_vuota_del_titolo_su_pagina_ferma_viene_ritentata() {
    on_every_set_with_network_page(check_network_retried);
}

fn check_network_retried(s: &Samples, rete: &GrayImage) {
    let sett = &of(s, "impostazioni")[0];
    let (roi, rule) = ludus_sense::cascade::ps5_settings_titles();
    // RapidOCR risponde `[]` («text detection result is empty») sulla prima lettura della pagina ferma.
    let mut c = Cascade::new(library_without(s, &[sett]), vec![])
        .with_ocr(SeqOcr(["Impostazioni", "", "Rete"].into()), vec![roi])
        .with_titles(rule);
    assert_eq!(changes(&mut c, sett, 40), vec!["ps5.impostazioni"]);
    assert_eq!(changes(&mut c, rete, 150), vec!["ps5.impostazioni_rete"]);
}

/// OCR che legge il titolo vero di ogni fixture: risponde col titolo del ritaglio identico a uno noto.
struct LookupOcr(Vec<(GrayImage, String)>);
impl OcrEngine for LookupOcr {
    fn read(&mut self, roi: &GrayImage) -> Vec<String> {
        self.0.iter().find(|(c, _)| c.as_raw() == roi.as_raw()).map(|(_, t)| vec![t.clone()]).unwrap_or_default()
    }
}

#[test]
fn pagina_con_firma_vicina_alla_precedente_rilegge_il_titolo() {
    on_every_set(check_near_signature);
}

fn check_near_signature(s: &Samples) {
    use ludus_sense::cascade::{ink_distance, ink_hash, TITLE_SAME_BITS};
    let (roi, rule) = ludus_sense::cascade::ps5_settings_titles();
    let title_of = |class: &str| rule.titles.iter().find(|(_, sc)| *sc == screen_id(class)).map(|(t, _)| t.clone());
    let strip = |im: &GrayImage| image::imageops::crop_imm(im, 0, 0, 1280, 120).to_image();
    let pages: Vec<_> = s
        .iter()
        .filter(|(c, im)| im.width() == 1280 && title_of(c).is_some())
        .map(|(c, im)| (c.clone(), im.clone(), ink_hash(&strip(im))))
        .collect();
    // Due pagine diverse delle Impostazioni con la stessa firma della striscia del titolo (misura sulle fixtures).
    let (a, b) = pages
        .iter()
        .flat_map(|a| pages.iter().map(move |b| (a, b)))
        .filter(|(a, b)| a.0 != b.0)
        .min_by_key(|(a, b)| ink_distance(&a.2, &b.2))
        .expect("almeno due pagine");
    assert!(ink_distance(&a.2, &b.2) <= TITLE_SAME_BITS, "{} / {}: firme già distinte", a.0, b.0);
    let ocr = LookupOcr(pages.iter().map(|(c, im, _)| (strip(im), title_of(c).unwrap())).collect());
    let mut c = Cascade::new(library_without(s, &[&a.1, &b.1]), vec![]).with_ocr(ocr, vec![roi]).with_titles(rule.clone());
    changes(&mut c, &a.1, 40);
    assert_eq!(c.current_screen(), Some(screen_id(&a.0).as_str()));
    changes(&mut c, &b.1, 40);
    assert_eq!(c.current_screen(), Some(screen_id(&b.0).as_str()), "da {} a {}", a.0, b.0);
}
