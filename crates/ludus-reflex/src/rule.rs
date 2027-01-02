//! Regola di riflesso (ARCHITETTURA §6, `proto/schemas/rule.schema.json`): tipi e validazione a mano, campo per campo
//! come lo schema (nel workspace Rust non c'è un validatore JSON Schema). I vincoli che lo schema non esprime (LAN valida,
//! `do` di un'assistenza) li controlla `Engine::add`.

use ludus_proto::event::Priority;
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Agent,
    Owner,
    System,
}

/// Coordinate nel frame logico 1280×720: x, y, larghezza, altezza.
pub type Roi = [u32; 4];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hysteresis {
    pub stable_ms: Option<u64>,
    pub hold_frames: Option<u32>,
    pub release_frames: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Leaf {
    Template { name: String, roi: Roi, threshold: Option<f64> },
    Color { rgb: [u8; 3], roi: Roi, tolerance: Option<u8>, min_share: Option<f64> },
    /// Rette rosse che si incrociano attorno ad `at`; `tilt`: gradi minimi e massimi dall'asse più vicino.
    RedCross { at: [u32; 2], roi: Roi, threshold: f64, tilt: [u32; 2] },
    Hash { hash: u64, roi: Roi, max_distance: Option<u32> },
    Ocr { regex: String, roi: Roi },
    Audio { sample: String, threshold: Option<f64> },
    /// Id o glob (`*`); `negate` se il testo iniziava con `!`.
    Screen { pattern: String, negate: bool },
    Event(String),
    /// La regola `rule` è scattata da meno di `within_ms`. Da sola non fa scattare niente: accompagna un altro segnale.
    Fired { rule: String, within_ms: u64 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    Leaf(Leaf, Hysteresis),
    All(Vec<Condition>, Hysteresis),
    Any(Vec<Condition>, Hysteresis),
    Not(Box<Condition>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Lan(String),
    Macro { name: String, args: Option<Map<String, Value>> },
    Skill { name: String, args: Option<Map<String, Value>> },
    Goal(String),
    Emit(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateLimit {
    pub count: u32,
    pub per_ms: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub id: String,
    pub owner: Owner,
    pub scope: String,
    pub when: Condition,
    pub act: Do,
    pub cooldown_ms: Option<u64>,
    pub max_fires: Option<u32>,
    pub ttl_s: Option<u64>,
    pub rate_limit: Option<RateLimit>,
    pub priority: Priority,
    pub wake_agent: bool,
    pub assist: bool,
    /// Uno scatto annulla ciò che resta da premere dello scatto precedente dello stesso gruppo.
    pub group: Option<String>,
    pub version: Option<u64>,
}

type R<T> = Result<T, String>;

impl Rule {
    pub fn parse(text: &str) -> R<Rule> {
        Rule::from_value(&serde_json::from_str(text).map_err(|e| format!("JSON: {e}"))?)
    }

    pub fn from_value(v: &Value) -> R<Rule> {
        let o = obj(v, "regola")?;
        only(o, "regola", &[
            "id", "owner", "scope", "when", "do", "cooldown_ms", "max_fires", "ttl_s", "rate_limit", "priority", "wake_agent",
            "assist", "group", "version",
        ])?;
        let get = |k: &str| o.get(k).ok_or_else(|| format!("manca «{k}»"));
        let id = string(get("id")?, "id")?;
        if !is_ident(&id) {
            return Err(format!("id «{id}»: servono minuscole, cifre e «_»"));
        }
        let owner = match get("owner")?.as_str() {
            Some("agent") => Owner::Agent,
            Some("owner") => Owner::Owner,
            Some("system") => Owner::System,
            _ => return Err("owner: agent|owner|system".into()),
        };
        let scope = string(get("scope")?, "scope")?;
        if !is_scope(&scope) {
            return Err(format!("scope «{scope}»: ps5, shared o game.<id>, con sotto-parti «.x»"));
        }
        let when = condition(get("when")?)?;
        let act = action(get("do")?)?;
        let opt_int = |k: &str, min: u64| o.get(k).map(|v| int(v, k, min, u64::MAX)).transpose();
        let cooldown_ms = opt_int("cooldown_ms", 0)?;
        let max_fires = opt_int("max_fires", 1)?.map(|n| n.min(u32::MAX as u64) as u32);
        let ttl_s = opt_int("ttl_s", 1)?;
        let version = opt_int("version", 1)?;
        let rate_limit = o
            .get("rate_limit")
            .map(|v| {
                let r = obj(v, "rate_limit")?;
                only(r, "rate_limit", &["count", "per_ms"])?;
                let count = int(r.get("count").ok_or("rate_limit: manca count")?, "rate_limit.count", 1, u32::MAX as u64)? as u32;
                let per_ms = int(r.get("per_ms").ok_or("rate_limit: manca per_ms")?, "rate_limit.per_ms", 1, u64::MAX)?;
                Ok::<_, String>(RateLimit { count, per_ms })
            })
            .transpose()?;
        let priority = match o.get("priority").map(|v| v.as_str()) {
            None | Some(Some("reflex")) => Priority::Reflex,
            Some(Some("safety")) => Priority::Safety,
            Some(Some("owner")) => Priority::Owner,
            Some(Some("skill")) => Priority::Skill,
            Some(Some("plan")) => Priority::Plan,
            _ => return Err("priority: safety|owner|reflex|skill|plan".into()),
        };
        let group = o.get("group").map(|v| string(v, "group")).transpose()?;
        if group.as_deref().is_some_and(|g| !is_ident(g)) {
            return Err("group: minuscole, cifre e «_»".into());
        }
        let flag = |k: &str| o.get(k).map(|v| v.as_bool().ok_or_else(|| format!("{k}: booleano"))).transpose();
        let wake_agent = flag("wake_agent")?.unwrap_or(false);
        let assist = flag("assist")?.unwrap_or(false);

        // allOf dello schema
        if owner == Owner::Agent {
            if ttl_s.is_none() || max_fires.is_none() {
                return Err("le regole dell'agente devono avere ttl_s e max_fires".into());
            }
            if matches!(priority, Priority::Safety | Priority::Owner) {
                return Err("solo il sistema usa le priorità sopra reflex".into());
            }
        }
        if assist {
            if max_fires.is_none() || cooldown_ms.is_none() {
                return Err("una regola di assistenza ha max_fires e cooldown_ms".into());
            }
            if owner != Owner::Owner {
                return Err("una regola di assistenza è del proprietario (owner: owner)".into());
            }
            if !matches!(act, Do::Lan(_)) {
                return Err("una regola di assistenza preme solo testo LAN".into());
            }
        }
        Ok(Rule { id, owner, scope, when, act, cooldown_ms, max_fires, ttl_s, rate_limit, priority, wake_agent, assist, group, version })
    }
}

const KINDS: [&str; 12] = ["template", "color", "red_cross", "hash", "ocr", "audio", "screen", "event", "fired", "all", "any", "not"];
const HYST: [&str; 3] = ["stable_ms", "hold_frames", "release_frames"];

fn leaf_condition(v: &Value) -> R<Condition> {
    let o = obj(v, "condizione")?;
    let kinds: Vec<&str> = KINDS.iter().copied().filter(|k| o.contains_key(*k)).collect();
    let [kind] = kinds[..] else {
        return Err(format!("una condizione ha esattamente un tipo fra {KINDS:?}, trovati {kinds:?}"));
    };
    let fields: &[&str] = match kind {
        "template" => &["template", "roi", "threshold"],
        "color" => &["color", "roi", "tolerance", "min_share"],
        "red_cross" => &["red_cross", "roi", "threshold", "tilt"],
        "hash" => &["hash", "roi", "max_distance"],
        "ocr" => &["ocr", "roi"],
        "audio" => &["audio", "threshold"],
        "screen" => &["screen"],
        "fired" => &["fired", "within_ms"],
        _ => &[],
    };
    let hyst_ok = !matches!(kind, "event" | "fired" | "not");
    for k in o.keys() {
        if k != kind && !fields.contains(&k.as_str()) && !(hyst_ok && HYST.contains(&k.as_str())) {
            return Err(format!("condizione «{kind}»: campo «{k}» non ammesso"));
        }
    }
    let h = if hyst_ok { hysteresis(o)? } else { Hysteresis::default() };
    let roi = || roi(o.get("roi").ok_or_else(|| format!("condizione «{kind}» senza roi"))?);
    let unit = |k: &str| {
        o.get(k)
            .map(|v| v.as_f64().filter(|x| (0.0..=1.0).contains(x)).ok_or_else(|| format!("{k}: numero in [0, 1]")))
            .transpose()
    };
    let text = if matches!(kind, "color" | "red_cross") { String::new() } else { string(&o[kind], kind)? };
    let leaf = match kind {
        "template" => {
            nonempty(&text, kind)?;
            Leaf::Template { name: text, roi: roi()?, threshold: unit("threshold")? }
        }
        "color" => {
            let c = o["color"].as_array().filter(|a| a.len() == 3).ok_or("color: tre interi 0-255")?;
            let mut rgb = [0u8; 3];
            for (d, s) in rgb.iter_mut().zip(c) {
                *d = int(s, "color", 0, 255)? as u8;
            }
            let tolerance = o.get("tolerance").map(|v| int(v, "tolerance", 0, 255).map(|t| t as u8)).transpose()?;
            let min_share = o
                .get("min_share")
                .map(|v| v.as_f64().filter(|x| *x > 0.0 && *x <= 1.0).ok_or("min_share: numero in (0, 1]"))
                .transpose()?;
            Leaf::Color { rgb, roi: roi()?, tolerance, min_share }
        }
        "red_cross" => {
            let pair = |v: &Value, k: &str, max: [u64; 2]| -> R<[u32; 2]> {
                let a = v.as_array().filter(|a| a.len() == 2).ok_or_else(|| format!("{k}: due interi"))?;
                Ok([int(&a[0], k, 0, max[0])? as u32, int(&a[1], k, 0, max[1])? as u32])
            };
            let tilt = o.get("tilt").map_or(Ok([0, 45]), |v| pair(v, "tilt", [45, 45]))?;
            if tilt[0] > tilt[1] {
                return Err("tilt: minimo e massimo in quest'ordine".into());
            }
            let threshold = o.get("threshold").and_then(Value::as_f64).filter(|x| *x > 0.0 && *x <= 1.0).ok_or("red_cross: threshold in (0, 1]")?;
            Leaf::RedCross { at: pair(&o["red_cross"], "red_cross", [1279, 719])?, roi: roi()?, threshold, tilt }
        }
        "hash" => {
            if text.len() != 16 || !text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
                return Err(format!("hash «{text}»: 16 cifre esadecimali minuscole"));
            }
            let max_distance = o.get("max_distance").map(|v| int(v, "max_distance", 0, 64).map(|d| d as u32)).transpose()?;
            Leaf::Hash { hash: u64::from_str_radix(&text, 16).unwrap(), roi: roi()?, max_distance }
        }
        "ocr" => {
            nonempty(&text, kind)?;
            Leaf::Ocr { regex: text, roi: roi()? }
        }
        "audio" => {
            nonempty(&text, kind)?;
            Leaf::Audio { sample: text, threshold: unit("threshold")? }
        }
        "screen" => {
            let (negate, body) = text.strip_prefix('!').map_or((false, text.as_str()), |b| (true, b));
            let ok = body.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
                && body.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_.*-".contains(c));
            if !ok {
                return Err(format!("screen «{text}»: id o glob, «!» per negare"));
            }
            Leaf::Screen { pattern: body.to_string(), negate }
        }
        "event" => {
            if !is_event(&text) {
                return Err(format!("event «{text}»: tipo[.sotto][:dettaglio]"));
            }
            Leaf::Event(text)
        }
        "fired" => {
            if !is_ident(&text) {
                return Err(format!("fired «{text}»: l'id di una regola"));
            }
            Leaf::Fired { rule: text, within_ms: int(o.get("within_ms").ok_or("fired senza within_ms")?, "within_ms", 1, 60_000)? }
        }
        _ => unreachable!(),
    };
    Ok(Condition::Leaf(leaf, h))
}

/// `all`/`any`/`not` sono a parte perché il loro valore non è una stringa.
fn condition(v: &Value) -> R<Condition> {
    let o = obj(v, "condizione")?;
    for (kind, all) in [("all", true), ("any", false)] {
        if let Some(list) = o.get(kind) {
            if KINDS.iter().filter(|k| o.contains_key(**k)).count() != 1 {
                return Err(format!("una condizione ha esattamente un tipo, «{kind}» con altri"));
            }
            if let Some(k) = o.keys().find(|k| *k != kind && !HYST.contains(&k.as_str())) {
                return Err(format!("condizione «{kind}»: campo «{k}» non ammesso"));
            }
            let items = list.as_array().filter(|a| !a.is_empty()).ok_or_else(|| format!("{kind}: lista non vuota"))?;
            let children = items.iter().map(condition).collect::<R<Vec<_>>>()?;
            let h = hysteresis(o)?;
            return Ok(if all { Condition::All(children, h) } else { Condition::Any(children, h) });
        }
    }
    if let Some(inner) = o.get("not") {
        if o.len() != 1 {
            return Err("condizione «not»: nessun altro campo".into());
        }
        return Ok(Condition::Not(Box::new(condition(inner)?)));
    }
    leaf_condition(v)
}

fn hysteresis(o: &Map<String, Value>) -> R<Hysteresis> {
    let get = |k: &str, min: u64| o.get(k).map(|v| int(v, k, min, u32::MAX as u64)).transpose();
    Ok(Hysteresis {
        stable_ms: get("stable_ms", 0)?,
        hold_frames: get("hold_frames", 1)?.map(|n| n as u32),
        release_frames: get("release_frames", 1)?.map(|n| n as u32),
    })
}

fn action(v: &Value) -> R<Do> {
    if let Some(s) = v.as_str() {
        nonempty(s, "do")?;
        return Ok(Do::Lan(s.to_string()));
    }
    let o = obj(v, "do")?;
    let args = || {
        o.get("args").map(|a| a.as_object().cloned().ok_or_else(|| "do.args: oggetto".to_string())).transpose()
    };
    let kinds: Vec<&str> = ["macro", "skill", "goal", "emit"].into_iter().filter(|k| o.contains_key(*k)).collect();
    let [kind] = kinds[..] else {
        return Err(format!("do: esattamente uno fra macro, skill, goal, emit; trovati {kinds:?}"));
    };
    let allowed: &[&str] = if matches!(kind, "macro" | "skill") { &["args"] } else { &[] };
    if let Some(k) = o.keys().find(|k| *k != kind && !allowed.contains(&k.as_str())) {
        return Err(format!("do «{kind}»: campo «{k}» non ammesso"));
    }
    let name = string(&o[kind], kind)?;
    Ok(match kind {
        "macro" => Do::Macro { name, args: args()? },
        "skill" => Do::Skill { name, args: args()? },
        "goal" => Do::Goal(name),
        _ => {
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_.".contains(c)) {
                return Err(format!("emit «{name}»: minuscole, cifre, «_» e «.»"));
            }
            Do::Emit(name)
        }
    })
}

fn roi(v: &Value) -> R<Roi> {
    let a = v.as_array().filter(|a| a.len() == 4).ok_or("roi: [x, y, larghezza, altezza]")?;
    let lim = [(0, 1279), (0, 719), (1, 1280), (1, 720)];
    let mut r = [0u32; 4];
    for ((d, s), (lo, hi)) in r.iter_mut().zip(a).zip(lim) {
        *d = int(s, "roi", lo, hi)? as u32;
    }
    Ok(r)
}

fn obj<'a>(v: &'a Value, what: &str) -> R<&'a Map<String, Value>> {
    v.as_object().ok_or_else(|| format!("{what}: serve un oggetto"))
}

fn only(o: &Map<String, Value>, what: &str, keys: &[&str]) -> R<()> {
    match o.keys().find(|k| !keys.contains(&k.as_str())) {
        Some(k) => Err(format!("{what}: campo «{k}» non ammesso")),
        None => Ok(()),
    }
}

fn string(v: &Value, what: &str) -> R<String> {
    v.as_str().map(String::from).ok_or_else(|| format!("{what}: serve una stringa"))
}

fn nonempty(s: &str, what: &str) -> R<()> {
    if s.is_empty() { Err(format!("{what}: stringa vuota")) } else { Ok(()) }
}

/// Intero JSON (anche `3.0`, come in JSON Schema) in [min, max].
fn int(v: &Value, what: &str, min: u64, max: u64) -> R<u64> {
    v.as_u64()
        .or_else(|| v.as_f64().filter(|x| *x >= 0.0 && x.fract() == 0.0).map(|x| x as u64))
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| format!("{what}: intero in [{min}, {max}]"))
}

fn is_ident(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// `^(ps5|shared|game\.[a-z0-9_-]+)(\.[a-z0-9_-]+)*$`
fn is_scope(s: &str) -> bool {
    let part = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-".contains(c));
    let parts: Vec<&str> = s.split('.').collect();
    let rest = match parts[0] {
        "ps5" | "shared" => &parts[1..],
        "game" if parts.len() >= 2 => &parts[1..],
        _ => return false,
    };
    rest.iter().all(|p| part(p))
}

/// `^[a-z_]+(\.[a-z_]+)?(:[A-Za-z0-9_.-]+)?$`
fn is_event(s: &str) -> bool {
    let (name, detail) = s.split_once(':').map_or((s, None), |(n, d)| (n, Some(d)));
    let word = |w: &str| !w.is_empty() && w.chars().all(|c| c.is_ascii_lowercase() || c == '_');
    let name_ok = match name.split_once('.') {
        Some((a, b)) => word(a) && word(b),
        None => word(name),
    };
    name_ok && detail.is_none_or(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c)))
}
