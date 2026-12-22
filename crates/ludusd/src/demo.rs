//! Modalità demo (traccia D, DA.2; formato in handoff/traccia-d/FASE-A.md §Demo): ogni fronte del proprietario
//! diventa una pseudo-azione `o<N>` che passa dallo stesso `EffectTracker` delle azioni dell'agente; ogni passo
//! è una riga di `steps.jsonl` con la LAN ricostruita, l'effetto, i keyframe prima/dopo e la sosta.
//! Puro rispetto al demone: `server.rs` gli passa campioni, frame ed effetti.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use image::GrayImage;
use ludus_pad::owner::owner_lan;
use ludus_pad::PadState;
use ludus_proto::event::{EffectEvent, VisibleEffect};
use serde::Serialize;

use crate::effect::MIN_AFTER_MS;

/// Sosta prima del passo seguente da cui il passo vale «qui si legge».
pub const READ_DWELL_MS: u64 = 1500;
/// Lato lungo dei keyframe (1280×720, la scala dell'OCR).
pub const KEY_W: u32 = 1280;
pub const KEY_H: u32 = 720;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step {
    pub n: u32,
    pub t_ms: u64,
    pub lan: Option<String>,
    pub hold_ms: Option<u64>,
    pub effect: Option<VisibleEffect>,
    pub zone: Option<[u32; 4]>,
    pub screen_pre: Option<String>,
    pub screen_post: Option<String>,
    pub pre: Option<String>,
    pub post: Option<String>,
    pub dwell_ms: Option<u64>,
    pub read: bool,
    pub mark: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fast: bool,
}

struct Open {
    step: Step,
    prev: PadState,
    next: PadState,
    released_ms: Option<u64>,
    effect_seen: bool,
}

/// Cosa deve fare il demone dopo un campione.
#[derive(Debug, PartialEq, Eq)]
pub enum Edge {
    /// Nuova pseudo-azione: `EffectTracker::on_started(id)`.
    Started(String),
    /// Fine della pseudo-azione: `EffectTracker::on_end(id, t)`.
    Ended(String),
    Nothing,
}

pub struct DemoRec {
    dir: PathBuf,
    out: BufWriter<File>,
    n: u32,
    /// Passo corrente e, al più, il precedente in attesa del suo effetto.
    cur: Option<Open>,
    waiting: Option<Open>,
    last_frame: Option<GrayImage>,
    last_post: Option<(GrayImage, String)>,
    written: u32,
}

pub fn action_id(n: u32) -> String {
    format!("o{n}")
}

fn active(s: &PadState) -> bool {
    owner_lan(&PadState::default(), s, 1).is_some()
}

impl DemoRec {
    /// Crea `dir/steps.jsonl` e `dir/key/`.
    pub fn create(dir: &Path) -> io::Result<DemoRec> {
        fs::create_dir_all(dir.join("key"))?;
        let out = BufWriter::new(File::create(dir.join("steps.jsonl"))?);
        Ok(DemoRec { dir: dir.to_path_buf(), out, n: 0, cur: None, waiting: None, last_frame: None, last_post: None, written: 0 })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Ultimo frame visto (1280×720 grigio): è il «prima» della prossima pressione.
    pub fn on_frame(&mut self, gray: &GrayImage) {
        self.last_frame = Some(gray.clone());
    }

    /// Campione del DualSense: `prev` → `next` al tempo `t_ms`, con la schermata attuale.
    pub fn edge(&mut self, t_ms: u64, prev: &PadState, next: &PadState, screen: Option<&str>) -> io::Result<Edge> {
        if owner_lan(prev, next, 1).is_some() {
            // L'effetto arriva subito dopo il fronte che chiude il passo, o mai (nessun frame): il passo resta comunque.
            if let Some(w) = self.waiting.take() {
                self.write(w.step)?;
            }
            if let Some(mut old) = self.cur.take() {
                old.step.dwell_ms = Some(t_ms.saturating_sub(old.released_ms.unwrap_or(old.step.t_ms)));
                old.step.read |= old.step.dwell_ms >= Some(READ_DWELL_MS);
                if old.released_ms.is_none() {
                    old.step.hold_ms = Some(t_ms.saturating_sub(old.step.t_ms));
                    old.step.lan = owner_lan(&old.prev, &old.next, old.step.hold_ms.unwrap() as u32);
                }
                if old.effect_seen {
                    self.write(old.step)?;
                } else {
                    // l'effetto arriva dalla chiusura di `on_started`; dopo meno di MIN_AFTER_MS è sporco
                    old.step.fast = old.released_ms.is_none_or(|r| t_ms.saturating_sub(r) < MIN_AFTER_MS);
                    self.waiting = Some(old);
                }
            }
            self.n += 1;
            let n = self.n;
            let pre = self.save_pre(n)?;
            let step = Step {
                n,
                t_ms,
                lan: None,
                hold_ms: None,
                effect: None,
                zone: None,
                screen_pre: screen.map(str::to_string),
                screen_post: None,
                pre,
                post: None,
                dwell_ms: None,
                read: false,
                mark: None,
                fast: false,
            };
            self.cur = Some(Open { step, prev: *prev, next: *next, released_ms: None, effect_seen: false });
            return Ok(Edge::Started(action_id(n)));
        }
        if let Some(c) = self.cur.as_mut().filter(|c| c.released_ms.is_none() && !active(next)) {
            let hold = t_ms.saturating_sub(c.step.t_ms);
            c.released_ms = Some(t_ms);
            c.step.hold_ms = Some(hold);
            c.step.lan = owner_lan(&c.prev, &c.next, hold.max(1) as u32);
            return Ok(Edge::Ended(action_id(c.step.n)));
        }
        Ok(Edge::Nothing)
    }

    /// `action.effect` di una pseudo-azione: il frame attuale è il «dopo».
    pub fn on_effect(&mut self, e: &EffectEvent, screen: Option<&str>) -> io::Result<()> {
        let post = match self.last_frame.clone() {
            Some(img) => {
                let n = e.action_id.trim_start_matches('o');
                let rel = format!("key/{:0>4}-post.png", n);
                img.save(self.dir.join(&rel)).map_err(io::Error::other)?;
                self.last_post = Some((img, rel.clone()));
                Some(rel)
            }
            None => None,
        };
        let fill = |o: &mut Open| {
            o.step.effect = Some(e.effect);
            o.step.zone = e.to;
            o.step.screen_post = screen.map(str::to_string);
            o.step.post = post.clone();
            o.effect_seen = true;
        };
        if let Some(w) = self.waiting.take() {
            if action_id(w.step.n) == e.action_id {
                let mut w = w;
                fill(&mut w);
                return self.write(w.step);
            }
            self.waiting = Some(w);
        }
        if let Some(c) = self.cur.as_mut().filter(|c| action_id(c.step.n) == e.action_id) {
            fill(c);
        }
        Ok(())
    }

    /// `ludus demo mark`: il passo corrente (o l'ultimo) è un punto in cui si legge.
    pub fn mark(&mut self, text: &str) {
        if let Some(c) = self.cur.as_mut() {
            c.step.mark = Some(text.to_string());
            c.step.read = true;
        }
    }

    /// Chiude la demo: scrive i passi rimasti; restituisce quanti passi ha scritto in tutto.
    pub fn finish(mut self) -> io::Result<u32> {
        for o in [self.waiting.take(), self.cur.take()].into_iter().flatten() {
            self.write(o.step)?;
        }
        self.out.flush()?;
        Ok(self.written)
    }

    fn save_pre(&mut self, n: u32) -> io::Result<Option<String>> {
        let Some(img) = &self.last_frame else { return Ok(None) };
        if let Some((post, rel)) = &self.last_post {
            if post == img {
                return Ok(Some(rel.clone()));
            }
        }
        let rel = format!("key/{n:04}-pre.png");
        img.save(self.dir.join(&rel)).map_err(io::Error::other)?;
        Ok(Some(rel))
    }

    fn write(&mut self, step: Step) -> io::Result<()> {
        serde_json::to_writer(&mut self.out, &step)?;
        self.out.write_all(b"\n")?;
        self.out.flush()?;
        self.written += 1;
        Ok(())
    }
}
