//! Riapre una sessione registrata e ne stampa la linea del tempo; con `--frame-at <ms> <out.ppm>` salva
//! il frame in vigore a quell'istante (l'ultimo con `t <= ms`), per confrontarlo con gli input.
//!
//!   cargo run --release -p ludus-rec --example replay_info -- <sessione> [--frame-at <ms> <out.ppm>]...

use std::path::Path;

use ludus_rec::{Event, Replay};

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(dir) = args.first() else {
        eprintln!("uso: replay_info <sessione> [--frame-at <ms> <out.ppm>]...");
        std::process::exit(2);
    };
    let replay = Replay::open(Path::new(dir))?;
    println!("meta: {:?}", replay.meta);
    let (mut frames, mut audio) = (Vec::new(), 0usize);
    for ev in replay.events() {
        match ev? {
            Event::Input { t_ms, state } => println!("input {t_ms} ms: tasti {:#06x} lx {} ly {}", state.buttons, state.lx, state.ly),
            Event::Owner { t_ms, state } => println!("proprietario {t_ms} ms: tasti {:#06x} lx {} ly {}", state.buttons, state.lx, state.ly),
            Event::Daemon { t_ms, event } => println!("evento {t_ms} ms: {event}"),
            Event::Frame { t_ms, .. } => frames.push(t_ms),
            Event::Audio { .. } => audio += 1,
        }
    }
    let span = frames.last().zip(frames.first()).map_or(0, |(b, a)| b - a);
    println!("frame: {} in {span} ms ({:.1} fps); blocchi audio: {audio}", frames.len(), frames.len() as f64 * 1000.0 / span.max(1) as f64);

    for pair in args[1..].chunks(3) {
        let [flag, ms, out] = pair else { break };
        assert_eq!(flag, "--frame-at", "argomento sconosciuto: {flag}");
        let ms: u64 = ms.parse().expect("ms numerico");
        let i = frames.partition_point(|&t| t <= ms).checked_sub(1).expect("nessun frame prima di quell'istante");
        // Dal lettore, non dal percorso: così valgono i suoi controlli (misura, file fuori sessione).
        let rgb = replay
            .events()
            .find_map(|e| match e {
                Ok(Event::Frame { t_ms, rgb, .. }) if t_ms == frames[i] => Some(Ok(rgb)),
                Ok(_) => None,
                Err(e) => Some(Err(e)),
            })
            .expect("frame presente")?;
        let mut ppm = format!("P6\n{} {}\n255\n", replay.meta.width, replay.meta.height).into_bytes();
        ppm.extend_from_slice(&rgb);
        std::fs::write(out, ppm)?;
        println!("frame {i} (t {} ms) → {out}", frames[i]);
    }
    Ok(())
}
