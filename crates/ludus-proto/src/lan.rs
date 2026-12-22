//! LAN, *Ludus Action Notation*: albero di `proto/schemas/lan.schema.json` e parser della
//! grammatica di `proto/lan.md` (ARCHITETTURA §4.1). Gemello Python in `harness`.

use serde::{Deserialize, Serialize};

pub const DEFAULT_HOLD_MS: u32 = 80;
pub const MAX_MS: u32 = 600_000;
/// Parentesi annidate: il parser è ricorsivo e una riga di sole «[» esaurirebbe lo stack, abbattendo il demone.
const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Press { button: Button, hold_ms: u32 },
    Trigger { side: TriggerSide, value: f64, ms: u32 },
    Stick { stick: StickSide, motion: Motion },
    Parallel { tracks: Vec<Track> },
    Sequence { steps: Vec<Action> },
    Wait { until: String, timeout_ms: u32 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Track {
    pub at_ms: u32,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Motion {
    Hold { angle: f64, intensity: f64, ms: u32 },
    Arc { from_angle: f64, to_angle: f64, intensity: f64, ms: u32 },
    Ramp { angle: f64, from_intensity: f64, to_intensity: f64, ms: u32 },
    Circle { intensity: f64, ms: u32, dir: CircleDir },
    Flick { angle: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Button {
    X,
    O,
    Q,
    T,
    L1,
    R1,
    L3,
    R3,
    UP,
    DN,
    LT,
    RT,
    OPT,
    PS,
    TP,
}

impl Button {
    pub const ALL: [Button; 15] = [
        Button::X, Button::O, Button::Q, Button::T, Button::L1, Button::R1, Button::L3, Button::R3,
        Button::UP, Button::DN, Button::LT, Button::RT, Button::OPT, Button::PS, Button::TP,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Button::X => "X",
            Button::O => "O",
            Button::Q => "Q",
            Button::T => "T",
            Button::L1 => "L1",
            Button::R1 => "R1",
            Button::L3 => "L3",
            Button::R3 => "R3",
            Button::UP => "UP",
            Button::DN => "DN",
            Button::LT => "LT",
            Button::RT => "RT",
            Button::OPT => "OPT",
            Button::PS => "PS",
            Button::TP => "TP",
        }
    }

    fn parse(s: &str) -> Option<Button> {
        Button::ALL.into_iter().find(|b| b.name() == s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TriggerSide {
    L2,
    R2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum StickSide {
    L,
    R,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CircleDir {
    Cw,
    Ccw,
}

/// Testo LAN → albero. Più righe non vuote diventano una `sequence`.
pub fn parse(text: &str) -> Result<Action, String> {
    let mut steps = Vec::new();
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let spaced = line.replace('[', " [ ").replace(']', " ] ").replace(';', " ; ");
        let tokens: Vec<&str> = spaced.split_whitespace().collect();
        let mut p = Parser { tokens: &tokens, pos: 0, depth: 0 };
        let action = p.action().map_err(|e| format!("riga {}: {e}", n + 1))?;
        if let Some(extra) = p.peek() {
            return Err(format!("riga {}: testo in più da «{extra}»", n + 1));
        }
        steps.push(action);
    }
    match steps.len() {
        0 => Err("testo LAN vuoto".into()),
        1 => Ok(steps.pop().unwrap()),
        _ => Ok(Action::Sequence { steps }),
    }
}

struct Parser<'a> {
    tokens: &'a [&'a str],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a str> {
        self.tokens.get(self.pos).copied()
    }

    fn next(&mut self, what: &str) -> Result<&'a str, String> {
        let t = self.peek().ok_or_else(|| format!("manca {what}"))?;
        self.pos += 1;
        Ok(t)
    }

    fn action(&mut self) -> Result<Action, String> {
        let head = self.next("un'azione")?;
        match head {
            "[" => self.parallel(),
            "wait" => {
                let until = self.next("la condizione di wait")?;
                if !valid_cond(until) {
                    return Err(format!("condizione di wait non valida: «{until}»"));
                }
                Ok(Action::Wait { until: until.to_string(), timeout_ms: ms(self.next("il timeout di wait")?, 1)? })
            }
            "L2" | "R2" => {
                let side = if head == "L2" { TriggerSide::L2 } else { TriggerSide::R2 };
                let value = unit(self.next("il valore del grilletto")?)?;
                Ok(Action::Trigger { side, value, ms: ms(self.next("la durata")?, 1)? })
            }
            "L" | "R" => {
                let stick = if head == "L" { StickSide::L } else { StickSide::R };
                Ok(Action::Stick { stick, motion: self.motion()? })
            }
            _ => {
                let (name, hold) = match head.split_once(':') {
                    Some((name, hold)) => (name, ms(hold, 1)?),
                    None => (head, DEFAULT_HOLD_MS),
                };
                let button = Button::parse(name).ok_or_else(|| format!("azione sconosciuta: «{head}»"))?;
                Ok(Action::Press { button, hold_ms: hold })
            }
        }
    }

    fn motion(&mut self) -> Result<Motion, String> {
        let first = self.next("il movimento della levetta")?;
        match first {
            "circle" => {
                let intensity = unit(self.next("l'intensità")?)?;
                let ms = ms(self.next("la durata")?, 1)?;
                let dir = match self.next("il verso (cw|ccw)")? {
                    "cw" => CircleDir::Cw,
                    "ccw" => CircleDir::Ccw,
                    other => return Err(format!("verso non valido: «{other}»")),
                };
                Ok(Motion::Circle { intensity, ms, dir })
            }
            "flick" => Ok(Motion::Flick { angle: angle(self.next("l'angolo")?)? }),
            _ => {
                if let Some((from, to)) = first.split_once('>') {
                    let intensity = unit(self.next("l'intensità")?)?;
                    return Ok(Motion::Arc { from_angle: angle(from)?, to_angle: angle(to)?, intensity, ms: ms(self.next("la durata")?, 1)? });
                }
                let angle = angle(first)?;
                let second = self.next("l'intensità")?;
                if let Some((from, to)) = second.split_once('>') {
                    return Ok(Motion::Ramp { angle, from_intensity: unit(from)?, to_intensity: unit(to)?, ms: ms(self.next("la durata")?, 1)? });
                }
                Ok(Motion::Hold { angle, intensity: unit(second)?, ms: ms(self.next("la durata")?, 1)? })
            }
        }
    }

    fn parallel(&mut self) -> Result<Action, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(format!("più di {MAX_DEPTH} parentesi annidate"));
        }
        let mut tracks = Vec::new();
        loop {
            let at_ms = match self.peek() {
                Some(t) if t.starts_with('+') => {
                    self.pos += 1;
                    ms(&t[1..], 0)?
                }
                _ => 0,
            };
            tracks.push(Track { at_ms, action: self.action()? });
            match self.next("«]»")? {
                ";" => continue,
                "]" => {
                    self.depth -= 1;
                    return Ok(Action::Parallel { tracks });
                }
                other => return Err(format!("atteso «;» o «]», trovato «{other}»")),
            }
        }
    }
}

fn number(s: &str) -> Result<f64, String> {
    s.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("numero non valido: «{s}»"))
}

fn angle(s: &str) -> Result<f64, String> {
    let v = number(s)?;
    if (0.0..360.0).contains(&v) { Ok(v) } else { Err(format!("angolo fuori da [0, 360): {s}")) }
}

fn unit(s: &str) -> Result<f64, String> {
    let v = number(s)?;
    if (0.0..=1.0).contains(&v) { Ok(v) } else { Err(format!("intensità fuori da [0, 1]: {s}")) }
}

fn ms(s: &str, min: u32) -> Result<u32, String> {
    match s.parse::<u32>() {
        Ok(v) if (min..=MAX_MS).contains(&v) => Ok(v),
        _ => Err(format!("durata non valida (intero in [{min}, {MAX_MS}] ms): «{s}»")),
    }
}

fn valid_cond(s: &str) -> bool {
    let Some((key, value)) = s.split_once("!=").or_else(|| s.split_once('=')) else { return false };
    !key.is_empty()
        && key.chars().all(|c| c.is_ascii_lowercase() || c == '_')
        && !value.is_empty()
        && value.chars().all(|c| c.is_ascii_alphanumeric() || "_.*:-".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Golden {
        text: String,
        ast: Action,
    }

    #[test]
    fn golden_pairs_parse_and_round_trip() {
        for line in include_str!("../../../proto/examples/valid/lan.jsonl").lines().filter(|l| !l.trim().is_empty()) {
            let golden: Golden = serde_json::from_str(line).unwrap_or_else(|e| panic!("{line}: {e}"));
            assert_eq!(parse(&golden.text).as_ref(), Ok(&golden.ast), "{}", golden.text);
            let back: Action = serde_json::from_value(serde_json::to_value(&golden.ast).unwrap()).unwrap();
            assert_eq!(back, golden.ast);
        }
    }

    #[test]
    fn invalid_trees_are_rejected() {
        #[derive(Deserialize)]
        struct Bad {
            why: String,
            doc: serde_json::Value,
        }
        // Gli intervalli numerici e le liste vuote li controlla lo schema, non serde.
        let structural = ["L2 non è un tasto: è un grilletto", "wait senza timeout", "campo sconosciuto"];
        for line in include_str!("../../../proto/examples/invalid/lan.jsonl").lines().filter(|l| !l.trim().is_empty()) {
            let bad: Bad = serde_json::from_str(line).unwrap();
            if structural.contains(&bad.why.as_str()) {
                assert!(serde_json::from_value::<Action>(bad.doc).is_err(), "{}", bad.why);
            }
        }
    }

    #[test]
    fn bad_text_is_rejected() {
        for bad in ["", "L2", "X:0", "L 360 1 100", "L 90 1.5 100", "[ X ; O", "[ X O ]", "wait screen 100", "JUMP", "X 3", "R circle 0.5 100 up", "X:600001"] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn brackets_need_no_spaces() {
        assert_eq!(parse("[X;+100 O]").unwrap(), parse("[ X ; +100 O ]").unwrap());
    }

    #[test]
    fn deep_nesting_is_an_error_not_a_stack_overflow() {
        let nested = |n: usize| format!("{}X{}", "[".repeat(n), "]".repeat(n));
        assert!(parse(&nested(MAX_DEPTH)).is_ok());
        assert!(parse(&nested(MAX_DEPTH + 1)).unwrap_err().contains("annidat"));
        assert!(parse(&nested(100_000)).is_err());
    }
}
