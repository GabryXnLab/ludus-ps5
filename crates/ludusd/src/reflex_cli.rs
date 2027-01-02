//! `ludus reflex test <regola> <sessione> [--marks t1,…]` (ARCHITETTURA §6, traccia D DB.5): passa l'audio di una
//! sessione di `ludus-rec` nel motore dei riflessi a blocchi da 10 ms, come farà ludusd, e conta gli scatti contro i
//! segni (inizi veri del suono, ms della sessione). Offline, senza demone. I frame della sessione (condizioni `color`)
//! entrano nel motore in ordine di tempo, prima del blocco audio che finisce dopo di loro.

use std::fs;
use std::path::{Path, PathBuf};

use ludus_proto::event::SuspendReason;
use ludus_rec::{Event, Replay};
use ludus_reflex::{Condition, Engine, Leaf, Outcome, Rule};
use ludus_sense::audio::{CHANNELS, CHUNK_FRAMES, RATE};

use crate::sound_cli::{load_sample, Session, MARK_TOLERANCE_MS};

/// Uno scatto conta per un segno se cade fra `MARK_TOLERANCE_MS` prima e tanto dopo l'inizio del suono.
pub const MAX_DELAY_MS: f64 = 1000.0;

pub struct Report {
    /// Istante dello scatto (fine del blocco, ms della sessione) e inizio stimato del suono.
    pub fires: Vec<(f64, Option<f64>)>,
    pub suspended: Option<(f64, SuspendReason)>,
    pub marks: usize,
    pub detected: usize,
    pub false_hits: usize,
    pub hours: f64,
    /// Segno → scatto, ms, per i segni rilevati.
    pub delays: Vec<f64>,
    /// La regola ha condizioni che una sessione non riproduce (`screen`, `event`: servono cascata e demone;
    /// `template`, `hash`, `ocr` non sono ancora nel motore). `color`, `red_cross` e `audio` sì.
    pub not_audio: bool,
}

/// `<regola>` o `<regola>.json`; i campioni stanno in `<scope>/sounds/` accanto a `<scope>/triggers/`.
pub fn load_rule(path: &Path) -> Result<(Rule, PathBuf), String> {
    let file = if path.is_file() { path.to_path_buf() } else { path.with_extension("json") };
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let rule = Rule::parse(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    let dir = file.parent().unwrap_or(Path::new("."));
    let scope_dir = if dir.file_name().is_some_and(|n| n == "triggers") { dir.parent().unwrap_or(dir) } else { dir };
    Ok((rule, scope_dir.join("sounds")))
}

fn not_audio(c: &Condition) -> bool {
    match c {
        Condition::Leaf(Leaf::Audio { .. } | Leaf::Color { .. } | Leaf::RedCross { .. }, _) => false,
        Condition::Leaf(..) => true,
        Condition::All(cs, _) | Condition::Any(cs, _) => cs.iter().any(not_audio),
        Condition::Not(inner) => not_audio(inner),
    }
}

fn record(outcomes: Vec<Outcome>, t: f64, fires: &mut Vec<(f64, Option<f64>)>, suspended: &mut Option<(f64, SuspendReason)>) {
    for o in outcomes {
        match o {
            Outcome::Fired(f) => fires.push((t, f.signal_ago_ms.map(|a| t - a as f64))),
            Outcome::Suspended { reason, .. } => *suspended = Some((t, reason)),
        }
    }
}

/// Un frame della sessione: tempo, larghezza, altezza, BGRx.
pub(crate) type SessionFrame = (u64, u32, u32, Vec<u8>);

/// Frame della sessione in ordine di tempo, letti uno alla volta: una sessione da un'ora non sta in memoria.
pub(crate) fn frames<'a>(replay: &'a Replay, session: &'a Path) -> impl Iterator<Item = Result<SessionFrame, String>> + 'a {
    replay.events().filter_map(move |ev| match ev {
        Ok(Event::Frame { t_ms, width, height, rgb }) => {
            Some(Ok((t_ms, width, height, rgb.as_chunks::<3>().0.iter().flat_map(|p| [p[2], p[1], p[0], 255]).collect())))
        }
        Ok(_) => None,
        Err(e) => Some(Err(format!("{}: {e}", session.display()))),
    })
}

pub fn test(rule: &Path, session: &Path, marks: &[f64]) -> Result<Report, String> {
    let (rule, sounds) = load_rule(rule)?;
    let s = Session::open(session)?;
    let not_audio = not_audio(&rule.when);
    let mut engine = Engine::new();
    let mut resolve = |name: &str| load_sample(&sounds.join(name)).map(|x| (x.pcm, x.params));
    engine.add(rule, s.t0_ms as u64, &mut resolve)?;

    let (mut fires, mut suspended) = (Vec::new(), None);
    let replay = Replay::open(session).map_err(|e| format!("{}: {e}", session.display()))?;
    let mut frames = frames(&replay, session).peekable();
    let mut feed_frames = |until: f64, engine: &mut Engine, fires: &mut Vec<(f64, Option<f64>)>, suspended: &mut Option<(f64, SuspendReason)>| {
        while let Some(f) = frames.next_if(|f| f.as_ref().map_or(true, |f| f.0 as f64 <= until)) {
            let (t, w, h, bgrx) = f?;
            record(engine.on_frame(t, w, h, &bgrx), t as f64, fires, suspended);
        }
        Ok::<(), String>(())
    };
    let mut block = Vec::with_capacity(CHUNK_FRAMES * CHANNELS as usize);
    for (b, chunk) in s.mono.chunks(CHUNK_FRAMES).enumerate() {
        block.clear();
        chunk.iter().for_each(|&x| block.extend(std::iter::repeat_n(x, CHANNELS as usize)));
        let t = s.t0_ms + (b * CHUNK_FRAMES + chunk.len()) as f64 * 1000.0 / RATE as f64;
        feed_frames(t, &mut engine, &mut fires, &mut suspended)?;
        record(engine.on_audio(t.round() as u64, &block), t, &mut fires, &mut suspended);
    }
    feed_frames(f64::MAX, &mut engine, &mut fires, &mut suspended)?;

    let mut used = vec![false; fires.len()];
    let mut delays = Vec::new();
    for &m in marks {
        let hit = fires.iter().enumerate().position(|(i, (t, _))| !used[i] && (-MARK_TOLERANCE_MS..=MAX_DELAY_MS).contains(&(t - m)));
        if let Some(i) = hit {
            used[i] = true;
            delays.push(fires[i].0 - m);
        }
    }
    delays.sort_by(f64::total_cmp);
    Ok(Report {
        marks: marks.len(),
        detected: delays.len(),
        false_hits: used.iter().filter(|u| !**u).count(),
        hours: s.duration_ms() / 3_600_000.0,
        fires,
        suspended,
        delays,
        not_audio,
    })
}

/// Rango più vicino su valori già ordinati.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((p / 100.0 * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len()) - 1]
}

pub fn format(r: &Report) -> String {
    let mut out = String::new();
    if r.not_audio {
        out += "attenzione: la regola ha condizioni non riproducibili da una sessione (screen, event), ignorate\n";
    }
    for (t, onset) in &r.fires {
        out += &match onset {
            Some(o) => format!("{t:.0} ms  (inizio stimato {o:.0} ms)\n"),
            None => format!("{t:.0} ms\n"),
        };
    }
    out += &format!("{} scatti\n", r.fires.len());
    if let Some((t, reason)) = r.suspended {
        out += &format!("sospesa a {t:.0} ms: {reason:?}\n");
    }
    if r.marks > 0 {
        out += &format!(
            "rilevati {}/{} ({:.1} %), falsi {} ({:.1}/ora)",
            r.detected,
            r.marks,
            100.0 * r.detected as f64 / r.marks as f64,
            r.false_hits,
            r.false_hits as f64 / r.hours.max(1e-9)
        );
        if !r.delays.is_empty() {
            out += &format!(", ritardo inizio→scatto p50 {:.0} ms, p95 {:.0} ms", percentile(&r.delays, 50.0), percentile(&r.delays, 95.0));
        }
        out += "\n";
    }
    out
}
