//! Effetto visibile di un input su coppie di fixture (F2.2: fuoco generico, conferma degli input).

use image::GrayImage;
use ludus_sense::effect::{effect, EffectKind};
use ludus_sense::screens::Roi;

use crate::support;
use crate::synthetic;

fn frame(name: &str) -> Option<GrayImage> {
    support::gray(&format!("frames/{name}"))
}

fn center_in(r: Roi, x: u32, y: u32) -> bool {
    (r[0]..r[0] + r[2]).contains(&x) && (r[1]..r[1] + r[3]).contains(&y)
}

type FocusPair = (&'static str, &'static str, (u32, u32), Option<(u32, u32)>);

/// Coppie viste a occhio (foglio della sessione 6): (prima, dopo, centro del nuovo fuoco, centro del vecchio).
const FOCUS: &[FocusPair] = &[
    // Impostazioni: Accessibilità → Rete.
    ("f23_impostazioni_01", "f23_impostazioni_02", (640, 286), Some((640, 220))),
    // Download del centro di controllo: Honkai: Star Rail → Software di sistema.
    ("f23_cc_download_04", "f23_cc_download_05", (640, 320), Some((640, 408))),
    // Barra del centro di controllo: Notifiche → Download/Caricamenti.
    ("f23_centro_controllo_02", "f23_centro_controllo_03", (602, 674), Some((378, 674))),
    // Tolta f23_impostazioni_catture_02 → 03 («Catture» da contorno a riquadro pieno nello stesso punto): le coppie
    // salvate da ludusd (bordo-*, sessione 27) mostrano che il riquadro del fuoco alterna i due aspetti senza input.
];

#[test]
fn il_fuoco_spostato_si_trova_senza_conoscere_la_schermata() {
    let mut n = 0;
    for &(a, b, to, from) in FOCUS {
        let (Some(fa), Some(fb)) = (frame(a), frame(b)) else { continue };
        n += 1;
        let t = std::time::Instant::now();
        let e = effect(&fa, &fb);
        eprintln!("{a} → {b}: {e:?} in {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(e.kind, EffectKind::Focus, "{a} → {b}: {e:?}");
        assert!(center_in(e.to.unwrap(), to.0, to.1), "{a} → {b}: arrivo {:?} non contiene {to:?}", e.to);
        if let Some(f) = from {
            // La partenza può uscire parziale (Impostazioni: metà destra del vecchio riquadro, la sinistra scurisce
            // meno sotto la luce dello sfondo): basta la riga giusta e una x vicina.
            let near = |r: Roi| (r[1]..r[1] + r[3]).contains(&f.1) && (r[0].saturating_sub(300)..r[0] + r[2] + 300).contains(&f.0);
            assert!(e.from.is_some_and(near), "{a} → {b}: partenza {:?} lontana da {f:?}", e.from);
        }
    }
    if n == 0 {
        eprintln!("fixtures assenti: saltato");
    }
}

#[test]
fn stesso_frame_nessun_effetto_e_altra_schermata_cambio() {
    let (a, b) = (synthetic::screen(1), synthetic::screen(2));
    assert_eq!(effect(&a, &a).kind, EffectKind::None);
    assert_eq!(effect(&a, &b).kind, EffectKind::Screen, "{:?}", effect(&a, &b));
    let (Some(home), Some(store)) = (frame("ps5_01"), frame("ps5_11")) else { return eprintln!("fixtures assenti: saltato") };
    assert_eq!(effect(&home, &home).kind, EffectKind::None);
    let e = effect(&home, &store);
    assert_eq!(e.kind, EffectKind::Screen, "{e:?}");
    // Due frame consecutivi senza input (centro di controllo fermo, cambia solo un'icona di pochi punti).
    if let (Some(a), Some(b)) = (frame("f23_centro_controllo_03"), frame("f23_centro_controllo_04")) {
        assert_eq!(effect(&a, &b).kind, EffectKind::None, "{:?}", effect(&a, &b));
    }
}

#[test]
fn riquadro_sintetico_ritrovato_in_coordinate_logiche() {
    let mut a = GrayImage::from_pixel(1280, 720, image::Luma([40]));
    let mut b = a.clone();
    // Bordo chiaro di 2 px: prima intorno a (100,100)-(500,160), dopo intorno a (100,180)-(500,240).
    for (img, y0) in [(&mut a, 100u32), (&mut b, 180u32)] {
        for x in 100..500 {
            for t in 0..2 {
                img.put_pixel(x, y0 + t, image::Luma([230]));
                img.put_pixel(x, y0 + 60 - t, image::Luma([230]));
            }
        }
        for y in y0..y0 + 60 {
            for t in 0..2 {
                img.put_pixel(100 + t, y, image::Luma([230]));
                img.put_pixel(499 - t, y, image::Luma([230]));
            }
        }
    }
    let e = effect(&a, &b);
    assert_eq!(e.kind, EffectKind::Focus, "{e:?}");
    let to = e.to.unwrap();
    assert!(to[0].abs_diff(100) <= 4 && to[1].abs_diff(180) <= 4 && to[2].abs_diff(400) <= 6 && to[3].abs_diff(62) <= 6, "{to:?}");
    let from = e.from.unwrap();
    assert!(from[1].abs_diff(100) <= 4, "{from:?}");
}

fn kbd(name: &str) -> Option<GrayImage> {
    support::gray(&format!("effect/{name}"))
}

/// Tastiera a schermo della PS5 (sessione 11, dal vivo, 1,5-4 s dopo LT/RT): il riquadro del tasto è ~44×44 e il
/// bordo sottile si spezza in frammenti da 30-40 punti a 640×360, sotto MIN_ZONE.
#[test]
fn il_fuoco_fra_i_tasti_della_tastiera_si_trova() {
    // (prima, dopo, tasto che perde il fuoco, tasto che lo riceve): centri x in coordinate logiche, riga y=278.
    // kbd-left-*: tastiera a sinistra dopo un campo svuotato con □ (sessione 12), riga delle cifre a y=192.
    for (a, b, to_x, y) in [
        ("kbd-lt-a", "kbd-lt-b", 442, 278),
        ("kbd-rt-a", "kbd-rt-b", 486, 278),
        ("kbd-left-a", "kbd-left-b", 487, 192),
        ("kbd-left-b", "kbd-left-c", 442, 192),
    ] {
        let (Some(fa), Some(fb)) = (kbd(a), kbd(b)) else { return eprintln!("fixtures assenti: saltato") };
        let e = effect(&fa, &fb);
        assert_eq!(e.kind, EffectKind::Focus, "{a}: {e:?}");
        let to = e.to.unwrap();
        assert!(center_in(to, to_x, y), "{a}: arrivo {to:?} non contiene ({to_x}, {y})");
    }
}

#[test]
fn zone_piccole_senza_una_zona_piena_di_fronte_restano_rumore() {
    let a = GrayImage::from_pixel(1280, 720, image::Luma([40]));
    let mut b = a.clone();
    // Sparso: nessuna zona piena e frammenti da pochi punti.
    for (x0, y0) in [(100u32, 100u32), (400, 300), (900, 500)] {
        for x in 0..8 {
            for y in 0..4 {
                b.put_pixel(x0 + x, y0 + y, image::Luma([230]));
            }
        }
    }
    assert_ne!(effect(&a, &b).kind, EffectKind::Focus);
    // Una zona piena che scurisce (un'icona che sparisce) con solo pochi punti che schiariscono altrove.
    let mut c = GrayImage::from_pixel(1280, 720, image::Luma([40]));
    for x in 200..244 {
        for y in 200..244 {
            c.put_pixel(x, y, image::Luma([230]));
        }
    }
    for x in 800..806 {
        for y in 400..404 {
            c.put_pixel(x, y, image::Luma([230]));
        }
    }
    let e = effect(&c, &GrayImage::from_pixel(1280, 720, image::Luma([40])));
    assert_eq!((e.kind, e.to), (EffectKind::Other, None), "{e:?}");
}

/// Impostazioni da Audio in giù (varianza-10 c03, snap 9-12): a ogni ↓ la lista scorre di una voce e il riquadro del
/// fuoco resta alla stessa altezza; la zona del cambio fra i frame erano le righe di testo spostate («zona 198,558
/// 882×24», «372,448 118×16»). L'arrivo deve essere il riquadro intero della voce (y 554-620).
#[test]
fn nella_lista_che_scorre_il_fuoco_e_il_riquadro_fermo() {
    for (a, b) in [("lista-scorre-a", "lista-scorre-b"), ("lista-scorre-c", "lista-scorre-d")] {
        let (Some(fa), Some(fb)) = (kbd(a), kbd(b)) else { return eprintln!("fixtures assenti: saltato") };
        let e = effect(&fa, &fb);
        assert_eq!(e.kind, EffectKind::Focus, "{a}: {e:?}");
        let to = e.to.unwrap();
        assert!(to[1].abs_diff(554) <= 6 && to[3].abs_diff(66) <= 6 && to[2] >= 800, "{a}: arrivo {to:?}");
    }
}

/// ↓ sull'ultima voce (varianza-16/17 c03): il riquadro del fuoco resta dov'era con l'interno uguale e cambia solo
/// qualcosa altrove; prima usciva «fuoco spostato» nella zona del cambio, ora nessun effetto (fuoco al bordo).
#[test]
fn riquadro_fermo_con_interno_uguale_e_nessun_effetto() {
    let mut a = GrayImage::from_pixel(1280, 720, image::Luma([40]));
    for x in 200..1080 {
        for t in 0..2 {
            a.put_pixel(x, 554 + t, image::Luma([200]));
            a.put_pixel(x, 620 - t, image::Luma([200]));
        }
    }
    for y in 554..621 {
        for t in 0..2 {
            a.put_pixel(200 + t, y, image::Luma([200]));
            a.put_pixel(1079 - t, y, image::Luma([200]));
        }
    }
    let mut b = a.clone();
    for x in 820..1080 {
        for y in 640..660 {
            b.put_pixel(x, y, image::Luma([120]));
        }
    }
    let e = effect(&a, &b);
    assert_eq!((e.kind, e.to), (EffectKind::None, None), "{e:?}");
}

/// ↓ su «Catture e trasmissioni», ultima voce delle Impostazioni (sessione 27, coppie salvate da ludusd con
/// `LUDUS_EFFECT_DUMP`): il fuoco non si muove, ma il riquadro pulsa e i cambi stanno tutti dentro di esso
/// (y 593-661). Prima uscivano «altro» e «fuoco spostato» in zone spurie in 6 coppie su 8.
#[test]
fn al_bordo_della_lista_il_riquadro_che_pulsa_e_nessun_effetto() {
    let (mut seen, mut bad) = (0, vec![]);
    // b35: stessa prova rifatta dopo la prima correzione (bordo in basso sotto il fascio di luce).
    let names = (13..=20).map(|a| format!("bordo-a{a}")).chain(["bordo-b35".into()]);
    for a in names {
        let (Some(fa), Some(fb)) = (kbd(&format!("{a}-prima")), kbd(&format!("{a}-dopo"))) else { continue };
        seen += 1;
        let e = effect(&fa, &fb);
        eprintln!("{a}: {e:?} prima {:?} dopo {:?}", ludus_sense::effect::focus_box(&fa), ludus_sense::effect::focus_box(&fb));
        if e.kind != EffectKind::None {
            bad.push(a);
        }
    }
    assert!(bad.is_empty(), "coppie con effetto: {bad:?}");
    if seen == 0 {
        eprintln!("fixtures assenti: saltato");
    }
}

/// Aperto (sessione 27): ↓ sull'ultimo widget di Benvenuto («Livello batteria»). Nel frame di prima il riquadro non ha
/// nessun lato oltre `BOX_T` (riga alta 9 punti su 180) e in quello di dopo il riempimento cambia l'interno: esce
/// «fuoco» sul widget stesso. Cercarlo nello stesso punto con soglia bassa faceva tornare «fuoco» bordo-a20.
#[test]
#[ignore = "aperto: riquadro del widget troppo debole nel frame di prima"]
fn al_bordo_dei_widget_nessun_effetto() {
    let (Some(fa), Some(fb)) = (kbd("widget-bordo-prima"), kbd("widget-bordo-dopo")) else { return };
    assert_eq!(effect(&fa, &fb).kind, EffectKind::None);
}

/// Aperto (sessione 27): ↓ da «Notifiche» a «Catture e trasmissioni» (sessione 27, dal vivo): la lista non scorre più e il riquadro scende
/// da y 552 a 592; ludusd dava un arrivo alto 4 punti (il bordo di sopra) invece della voce.
#[test]
#[ignore = "aperto: riquadro di arrivo non trovato nel frame di dopo"]
fn in_fondo_alla_lista_il_riquadro_scende_sull_ultima_voce() {
    let (Some(fa), Some(fb)) = (kbd("arrivo-catture-prima"), kbd("arrivo-catture-dopo")) else { return eprintln!("fixtures assenti: saltato") };
    let e = effect(&fa, &fb);
    eprintln!("{e:?} prima {:?} dopo {:?}", ludus_sense::effect::focus_box(&fa), ludus_sense::effect::focus_box(&fb));
    assert_eq!(e.kind, EffectKind::Focus, "{e:?}");
    let to = e.to.unwrap();
    assert!(to[1].abs_diff(592) <= 6 && to[3].abs_diff(68) <= 6, "arrivo {to:?}");
}

/// Barra delle schede della home (f22-dump-36b, coppie salvate da ludusd): → da «Giochi» a «Contenuti multimediali»
/// accende il contorno attorno a un testo già chiaro mentre il carosello sotto scorre (usciva un pezzo del carosello,
/// 116,226 38×276); ↓ da «Giochi» sulla prima icona dei contenuti usciva «nessun effetto».
#[test]
fn il_fuoco_che_lascia_la_scheda_si_trova() {
    // (coppia, centro del vecchio fuoco, centro del nuovo)
    let cases = [("scheda-rt", (96, 42), (311, 42)), ("scheda-dn", (96, 42), (171, 140))];
    for (name, from, to) in cases {
        let (Some(fa), Some(fb)) = (kbd(&format!("{name}-prima")), kbd(&format!("{name}-dopo"))) else {
            eprintln!("fixtures assenti: saltato");
            continue;
        };
        let e = effect(&fa, &fb);
        assert_eq!(e.kind, EffectKind::Focus, "{name}: {e:?}");
        assert!(center_in(e.to.unwrap(), to.0, to.1), "{name}: arrivo {:?}", e.to);
        assert!(center_in(e.from.unwrap(), from.0, from.1), "{name}: partenza {:?}", e.from);
    }
}
