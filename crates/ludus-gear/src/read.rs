//! Dalle righe dell'OCR ai dati, senza immagini. Chi chiama ritaglia i pannelli; qui si accoppiano i riquadri
//! per posizione e si controlla ciò che si è letto. Niente è indovinato o corretto di nascosto: ciò che manca
//! resta `None` e ogni perplessità finisce in `doubts`. Due letture dello stesso pannello si confrontano con `==`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::model::Sub;
use crate::profile::{GameProfile, Growth, Rarity, StatDef};

/// Una riga dell'OCR: testo e riquadro `[x, y, w, h]` in pixel del ritaglio.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    #[serde(rename = "box")]
    pub rect: [f64; 4],
}

/// Le zone del pannello di un pezzo.
#[derive(Clone, Copy, Debug)]
pub struct GearLines<'a> {
    /// Nome, livello e, se il gioco li scrive, set e slot.
    pub head: &'a [Line],
    /// La principale è la prima riga; le altre (statistiche fisse di certi giochi) si ignorano.
    pub main: &'a [Line],
    /// Solo secondarie: ogni riga non capita è un dubbio.
    pub subs: &'a [Line],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Name,
    Set,
    Slot,
    Rarity,
    Level,
    Main,
    Track(String),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "doubt", rename_all = "snake_case")]
pub enum Doubt {
    /// Non letto, o letto e non riconosciuto.
    Missing { field: Field },
    Ambiguous { field: Field, candidates: Vec<String> },
    /// Una riga di statistiche non capita.
    Unreadable { text: String },
    /// Il valore non è un tiro (o una somma di tiri) del profilo. Resta com'è stato letto.
    NotARoll { stat: String, value: f64 },
    /// Valore con decimali senza «%» per un nome che esiste anche in percentuale.
    Percent { stat: String, value: f64 },
    Repeated { stat: String },
    /// Secondarie lette e quante il livello ne prevede (o ne ammette la rarità).
    SubCount { read: usize, expected: usize },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct GearRead {
    pub name: Option<String>,
    pub set: Option<String>,
    pub slot: Option<String>,
    pub rarity: Option<u8>,
    pub level: Option<u32>,
    pub main: Option<String>,
    pub subs: Vec<Sub>,
    pub doubts: Vec<Doubt>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct RoleRead {
    pub id: Option<String>,
    pub name: Option<String>,
    /// Solo i percorsi letti senza dubbi.
    pub tracks: BTreeMap<String, u32>,
    pub doubts: Vec<Doubt>,
}

/// `rarity`: a schermo è un disegno, la dà chi chiama se la conosce.
pub fn gear(profile: &GameProfile, catalog: &Catalog, lines: GearLines, rarity: Option<u8>) -> GearRead {
    let mut out = GearRead::default();
    let rarity = rarity.and_then(|id| profile.rarity(id));
    out.rarity = rarity.map(|r| r.id);
    if rarity.is_none() {
        missing(&mut out.doubts, Field::Rarity);
    }

    let head = texts(lines.head);
    let top = rarity.map(Rarity::max_level).or_else(|| profile.rarities.iter().map(Rarity::max_level).max());
    out.level = level(&head, false, top.unwrap_or(0), Field::Level, &mut out.doubts);

    let names = catalog.gear_sets.keys().map(|n| (n.as_str(), n.as_str()));
    out.name = pick(&wrapped(lines.head), names, Field::Name, &mut out.doubts);
    if out.name.is_none() && !doubted(&out.doubts, &Field::Name) {
        missing(&mut out.doubts, Field::Name);
    }

    read_main(profile, lines.main, &mut out);
    read_set(catalog, &wrapped(lines.head), &mut out);
    read_slot(profile, catalog, &head, &mut out);
    read_subs(profile, rarity, lines.subs, &mut out);
    out
}

/// `tracks`: per ogni percorso di crescita il ritaglio dove se ne legge il livello («Lv.6», «+6», «6/10»).
pub fn role(catalog: &Catalog, name: &[Line], tracks: &[(&str, &[Line])]) -> RoleRead {
    let mut out = RoleRead::default();
    let names = catalog.roles.iter().map(|r| (r.name.as_str(), r.id.as_str())).chain(catalog.aliases.iter().map(|(name, id)| (name.as_str(), id.as_str())));
    out.id = pick(&wrapped(name), names, Field::Name, &mut out.doubts);
    let found = out.id.as_ref().and_then(|id| catalog.roles.iter().find(|r| &r.id == id));
    out.name = found.map(|r| r.name.clone());
    if found.is_none() && !doubted(&out.doubts, &Field::Name) {
        missing(&mut out.doubts, Field::Name);
    }
    for (track, lines) in tracks {
        let max = found.and_then(|r| r.tracks.get(*track)?.last()).map_or(u32::MAX, |s| s.to);
        if let Some(l) = level(&texts(lines), true, max, Field::Track((*track).into()), &mut out.doubts) {
            out.tracks.insert((*track).into(), l);
        }
    }
    out
}

fn missing(doubts: &mut Vec<Doubt>, field: Field) {
    doubts.push(Doubt::Missing { field });
}

fn doubted(doubts: &[Doubt], wanted: &Field) -> bool {
    doubts.iter().any(|d| matches!(d, Doubt::Missing { field } | Doubt::Ambiguous { field, .. } if field == wanted))
}

/// Le righe a schermo: i riquadri alla stessa altezza, da sinistra a destra.
pub fn rows(lines: &[Line]) -> Vec<Vec<&Line>> {
    let mid = |l: &Line| l.rect[1] + l.rect[3] / 2.0;
    let mut sorted: Vec<&Line> = lines.iter().filter(|l| !l.text.trim().is_empty()).collect();
    sorted.sort_by(|a, b| mid(a).total_cmp(&mid(b)));
    let mut rows: Vec<Vec<&Line>> = Vec::new();
    for line in sorted {
        match rows.last_mut() {
            Some(row) if (mid(line) - mid(row[0])).abs() <= line.rect[3].min(row[0].rect[3]) / 2.0 => row.push(line),
            _ => rows.push(vec![line]),
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    }
    rows
}

pub fn joined(row: &[&Line]) -> String {
    row.iter().map(|l| l.text.trim()).collect::<Vec<_>>().join(" ")
}

/// Le righe con un valore. Un nome lungo va a capo sotto il suo («Resonance Skill DMG 10.1%», «Bonus»): la riga senza cifre torna
/// prima del valore, altrimenti «DMG 10.1%» si legge anche come 0,1 (dal vivo, 2026-12-30).
fn unwrapped(rows: &[Vec<&Line>]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for text in rows.iter().map(|r| joined(r)) {
        let digits = |t: &str| t.contains(|c: char| c.is_ascii_digit());
        match out.last_mut().and_then(|above| Some((above.rfind(' ').filter(|at| digits(&above[*at..]))?, above))) {
            Some((at, above)) if !digits(&text) => above.insert_str(at, &format!(" {text}")),
            _ => out.push(text),
        }
    }
    out
}

/// Ogni riga intera e, se è fatta di più riquadri, anche ciascuno da solo.
fn texts(lines: &[Line]) -> Vec<String> {
    let mut out = Vec::new();
    for row in rows(lines) {
        out.push(joined(&row));
        if row.len() > 1 {
            out.extend(row.iter().map(|l| l.text.trim().to_owned()));
        }
    }
    out
}

/// Come [`texts`], più ogni coppia di righe vicine: un nome lungo va a capo.
fn wrapped(lines: &[Line]) -> Vec<String> {
    let mut out = texts(lines);
    out.extend(rows(lines).windows(2).map(|w| format!("{} {}", joined(&w[0]), joined(&w[1]))));
    out
}

/// Lo stesso testo, per l'OCR?
pub fn same(a: &str, b: &str) -> bool {
    key(a) == key(b)
}

/// `text` contiene `part`, con le stesse tolleranze.
pub fn contains(text: &str, part: &str) -> bool {
    let (text, part) = (key(text), key(part));
    !part.is_empty() && text.windows(part.len()).any(|w| w == part)
}

/// Chiave di confronto che ignora spazi, punteggiatura e gli scambi soliti dell'OCR (O/0, l/1/I, accenti).
fn key(text: &str) -> Vec<char> {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            '0' => 'o',
            '1' | 'i' | 'í' | '|' => 'l',
            // Un puntino dello sfondo sopra una lettera diventa un accento («Plañar Sphere», 2026-12-30).
            'à' | 'á' | 'â' | 'ä' | 'å' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            c => c,
        })
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let best = (diagonal + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            diagonal = std::mem::replace(&mut row[j + 1], best);
        }
    }
    row[b.len()]
}

/// I valori più vicini al testo, con la distanza: uno solo se la scelta è netta, più d'uno se sono quasi alla pari.
fn closest<'a>(text: &str, candidates: impl Iterator<Item = (&'a str, &'a str)>) -> Option<(usize, Vec<&'a str>)> {
    let wanted = key(text);
    let mut scored: Vec<(usize, usize, &str)> = candidates
        .map(|(name, value)| {
            let name = key(name);
            (distance(&wanted, &name), name.len() / 5, value)
        })
        .collect();
    scored.sort_unstable_by_key(|s| (s.0, s.2));
    let &(best, allowed, _) = scored.first()?;
    if best > allowed {
        return None;
    }
    let near = best + usize::from(best > 0);
    let mut values: Vec<&str> = scored.iter().take_while(|s| s.0 <= near).map(|s| s.2).collect();
    values.sort_unstable();
    values.dedup();
    Some((best, values))
}

/// Il nome del catalogo letto in uno dei testi (tolto l'eventuale livello che gli sta accanto).
fn pick<'a>(
    texts: &[String],
    candidates: impl Iterator<Item = (&'a str, &'a str)> + Clone,
    field: Field,
    doubts: &mut Vec<Doubt>,
) -> Option<String> {
    let hits: Vec<(usize, Vec<&str>, &str)> = texts
        .iter()
        .filter_map(|t| {
            let cut = marked_level(t).map_or(t.len(), |m| m.0);
            closest(&t[..cut], candidates.clone()).map(|(far, values)| (far, values, t[..cut].trim()))
        })
        .collect();
    let best = hits.iter().map(|h| h.0).min()?;
    // «Starlight Engine Replica» su due righe: la prima è già il nome di un altro, ma vale il nome che la comprende.
    let part = |h: &str| hits.iter().any(|o| o.0 == best && o.2.len() > h.len() && o.2.contains(h));
    let values: BTreeSet<&str> = hits.iter().filter(|h| h.0 == best && !part(h.2)).flat_map(|h| h.1.iter().copied()).collect();
    if values.len() == 1 {
        return values.first().map(|v| (*v).to_owned());
    }
    doubts.push(Doubt::Ambiguous { field, candidates: values.into_iter().map(str::to_owned).collect() });
    None
}

fn digit(c: char) -> Option<char> {
    match c {
        '0'..='9' => Some(c),
        'o' | 'O' => Some('0'),
        'l' | 'I' | '|' => Some('1'),
        _ => None,
    }
}

/// Un intero in testa al testo, con almeno una cifra vera, e ciò che resta.
fn integer(text: &str) -> Option<(u32, &str)> {
    let text = text.trim_start();
    let end = text.find(|c| digit(c).is_none()).unwrap_or(text.len());
    if !text[..end].chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let n = text[..end].chars().filter_map(digit).collect::<String>().parse().ok()?;
    Some((n, &text[end..]))
}

/// «+25», «Lv.90/90», «Level 6»: dove comincia il segno di livello, il livello e il massimo scritto accanto.
fn marked_level(text: &str) -> Option<(usize, u32, Option<u32>)> {
    let lower = text.to_ascii_lowercase();
    lower.char_indices().find_map(|(at, c)| {
        let rest = &lower[at + c.len_utf8()..];
        let number = if c == '+' {
            rest
        } else if matches!(c, 'l' | '1' | 'i' | '|') && !lower[..at].ends_with(char::is_alphabetic) {
            let rest = rest.strip_prefix("vl").or_else(|| rest.strip_prefix("evel")).or_else(|| rest.strip_prefix('v'))?;
            rest.trim_start_matches(['.', ':', ',', ' '])
        } else {
            return None;
        };
        let (level, rest) = integer(number)?;
        let max = rest.trim_start().strip_prefix('/').and_then(integer).map(|m| m.0);
        Some((at, level, max))
    })
}

fn fraction(text: &str) -> Option<(u32, Option<u32>)> {
    let (level, rest) = integer(text)?;
    let (max, rest) = integer(rest.trim_start().strip_prefix('/')?)?;
    rest.trim().is_empty().then_some((level, Some(max)))
}

fn level(texts: &[String], bare_fraction: bool, top: u32, field: Field, doubts: &mut Vec<Doubt>) -> Option<u32> {
    let found: BTreeSet<(u32, bool)> = texts
        .iter()
        .filter_map(|t| marked_level(t).map(|m| (m.1, m.2)).or_else(|| if bare_fraction { fraction(t) } else { None }))
        .map(|(l, max)| (l, l <= top && max.is_none_or(|m| l <= m)))
        .collect();
    match found.iter().collect::<Vec<_>>()[..] {
        [&(l, true)] => return Some(l),
        [] | [_] => missing(doubts, field),
        _ => doubts.push(Doubt::Ambiguous { field, candidates: found.iter().map(|f| f.0.to_string()).collect() }),
    }
    None
}

/// Il numero di una statistica: virgola o punto, «+» davanti, migliaia nei valori piatti.
fn number(text: &str, percent: bool) -> Option<f64> {
    let text = text.trim().trim_start_matches('+').trim_start().replace(',', ".").replace(". ", ".").replace(" .", ".");
    if !text.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut clean = text.chars().map(|c| if c == '.' { Some(c) } else { digit(c) }).collect::<Option<String>>()?;
    if !percent && clean.split_once('.').is_some_and(|(_, after)| after.len() == 3) {
        clean = clean.replace('.', "");
    }
    clean.parse().ok()
}

/// «nome valore[%]», anche senza spazi: fra i tagli possibili vince quello col nome più vicino al profilo.
/// «CRIT Rate +2 7.2%» senza gli aumenti che il gioco scrive accanto al nome: con un nome corto («ATK +1 38») il numero sembra il valore.
fn unboosted(text: &str) -> String {
    let boost = |at: usize| {
        let (count, value) = text[at + 1..].split_once(' ')?;
        let is_value = value.trim_start().starts_with(|c: char| c.is_ascii_digit());
        (count.len() == 1 && count.as_bytes()[0].is_ascii_digit() && is_value).then(|| format!("{} {value}", text[..at].trim_end()))
    };
    text.find('+').and_then(boost).unwrap_or_else(|| text.to_owned())
}

fn stat_row<'a>(profile: &'a GameProfile, text: &str) -> Option<(&'a StatDef, f64)> {
    let text = unboosted(text.trim()).replace('％', "%");
    let (text, percent) = match text.strip_suffix('%') {
        Some(t) => (t.trim_end(), true),
        None => (text.as_str(), false),
    };
    let find = |label: &str, percent: bool| {
        let names = profile
            .stats
            .iter()
            .filter(move |s| s.percent == percent)
            .flat_map(|s| s.names.iter().map(move |n| (n.as_str(), s.id.as_str())));
        closest(label, names)
    };
    let mut best: Option<(usize, &str, f64)> = None;
    for (at, _) in text.char_indices().skip(1) {
        let Some(value) = number(&text[at..], percent) else { continue };
        let label = &text[..at];
        // Senza «%» vale la statistica piatta; se quel nome esiste solo in percentuale, è il segno che si è perso.
        let Some((d, ids)) = find(label, percent).or_else(|| if percent { None } else { find(label, true) }) else { continue };
        if ids.len() == 1 && best.is_none_or(|b| d < b.0) {
            best = Some((d, ids[0], value));
        }
    }
    let (_, id, value) = best?;
    Some((profile.stats.iter().find(|s| s.id == id)?, value))
}

/// I totali di un personaggio, una statistica per riga. Una riga che non si capisce o letta due volte manca.
pub fn totals(profile: &GameProfile, lines: &[Line]) -> crate::goal::Stats {
    let (mut out, mut twice) = (crate::goal::Stats::new(), Vec::new());
    for (stat, value) in rows(lines).iter().filter_map(|row| stat_row(profile, &joined(row))) {
        if lost_percent(profile, stat, value).is_some() || out.insert(stat.id.clone(), value).is_some() {
            twice.push(stat.id.clone());
        }
    }
    out.retain(|id, _| !twice.contains(id));
    out
}

/// Valore frazionario letto senza «%» come statistica piatta, quando lo stesso nome esiste in percentuale.
fn lost_percent(profile: &GameProfile, stat: &StatDef, value: f64) -> Option<Doubt> {
    let twin = profile.stats.iter().any(|s| s.percent && s.names.iter().any(|n| stat.names.iter().any(|m| key(n) == key(m))));
    (!stat.percent && twin && value.fract() != 0.0).then(|| Doubt::Percent { stat: stat.id.clone(), value })
}

fn read_main(profile: &GameProfile, lines: &[Line], out: &mut GearRead) {
    if let Some(row) = rows(lines).first() {
        let text = joined(row);
        match stat_row(profile, &text) {
            Some((stat, value)) if profile.slots.iter().any(|s| s.mains.contains(&stat.id)) => {
                out.main = Some(stat.id.clone());
                out.doubts.extend(lost_percent(profile, stat, value));
                return;
            }
            _ => out.doubts.push(Doubt::Unreadable { text }),
        }
    }
    missing(&mut out.doubts, Field::Main);
}

fn read_set(catalog: &Catalog, head: &[String], out: &mut GearRead) {
    let all = catalog.gear_sets.values().flatten().map(|s| (s.as_str(), s.as_str()));
    let written = pick(head, all, Field::Set, &mut out.doubts);
    if doubted(&out.doubts, &Field::Set) {
        return;
    }
    let possible = out.name.as_ref().and_then(|n| catalog.gear_sets.get(n));
    match (written, possible) {
        (Some(s), Some(p)) if !p.contains(&s) => {
            let candidates = std::iter::once(s).chain(p.iter().cloned()).collect();
            out.doubts.push(Doubt::Ambiguous { field: Field::Set, candidates });
        }
        (Some(s), _) => out.set = Some(s),
        (None, Some(p)) if p.len() == 1 => out.set = Some(p[0].clone()),
        (None, Some(p)) if !p.is_empty() => out.doubts.push(Doubt::Ambiguous { field: Field::Set, candidates: p.clone() }),
        _ => missing(&mut out.doubts, Field::Set),
    }
}

/// Lo slot scritto (senza tolleranza: «cost3» e «cost4» distano una lettera), quello che dice il nome del pezzo, o il solo che
/// ammette la principale.
fn read_slot(profile: &GameProfile, catalog: &Catalog, head: &[String], out: &mut GearRead) {
    let allows: Vec<&str> = profile
        .slots
        .iter()
        .filter(|s| out.main.as_ref().is_some_and(|m| s.mains.contains(m)))
        .map(|s| s.id.as_str())
        .collect();
    let named = out.name.as_ref().and_then(|n| catalog.gear_slots.get(n));
    let written: BTreeSet<&str> =
        profile.slots.iter().filter(|s| named == Some(&s.id) || head.iter().any(|t| key(t) == key(&s.id))).map(|s| s.id.as_str()).collect();
    let candidates: Vec<&str> = match written.len() {
        0 => allows,
        1 if out.main.is_none() || written.iter().all(|w| allows.contains(w)) => written.into_iter().collect(),
        _ => written.into_iter().chain(allows).collect::<BTreeSet<_>>().into_iter().collect(),
    };
    match candidates[..] {
        [one] => out.slot = Some(one.to_owned()),
        [] => missing(&mut out.doubts, Field::Slot),
        _ => {
            let candidates = candidates.into_iter().map(str::to_owned).collect();
            out.doubts.push(Doubt::Ambiguous { field: Field::Slot, candidates });
        }
    }
}

/// Il valore è la somma di al più `rolls` tiri? Ogni tiro può essere arrotondato di mezzo decimo; con `cut` è invece la
/// somma a essere tagliata, e ne manca meno di `cut`.
fn rollable(tiers: &[(f64, f64)], value: f64, rolls: usize, cut: Option<f64>) -> bool {
    let milli = |v: f64| (v * 1000.0).round() as i64;
    let mut sums = BTreeSet::from([0]);
    for n in 1..=rolls {
        sums = sums.iter().flat_map(|s| tiers.iter().map(move |t| s + milli(t.0))).collect();
        let near = |s: &i64| match cut {
            Some(cut) => (-1..milli(cut) + 1).contains(&(s - milli(value))),
            None => (s - milli(value)).abs() <= 50 * n as i64,
        };
        if sums.iter().any(near) {
            return true;
        }
    }
    false
}

fn read_subs(profile: &GameProfile, rarity: Option<&Rarity>, lines: &[Line], out: &mut GearRead) {
    let passed = |r: &Rarity| r.steps.iter().filter(|s| out.level.is_none_or(|l| s.to <= l)).count();
    let rolls = match profile.growth {
        Growth::Reveal => 1,
        Growth::RevealThenBoost => 1 + rarity.map_or_else(|| profile.rarities.iter().map(passed).max().unwrap_or(0), passed),
    };
    for text in unwrapped(&rows(lines)) {
        let Some((stat, value)) = stat_row(profile, &text) else {
            out.doubts.push(Doubt::Unreadable { text });
            continue;
        };
        out.doubts.extend(lost_percent(profile, stat, value));
        let cut = profile.truncated.then_some(if stat.percent { 0.1 } else { 1.0 });
        let own = rarity.and_then(|r| r.tiers.get(&stat.id));
        if !own.or(profile.sub(&stat.id).map(|d| &d.tiers)).is_some_and(|t| rollable(t, value, rolls, cut)) {
            out.doubts.push(Doubt::NotARoll { stat: stat.id.clone(), value });
        }
        let repeats_main = profile.main_excludes_sub && out.main.as_ref() == Some(&stat.id);
        if repeats_main || out.subs.iter().any(|s| s.stat == stat.id) {
            out.doubts.push(Doubt::Repeated { stat: stat.id.clone() });
        }
        out.subs.push(Sub { stat: stat.id.clone(), value });
    }
    let read = out.subs.len();
    let most = rarity.map(|r| r.max_subs).or_else(|| profile.rarities.iter().map(|r| r.max_subs).max()).unwrap_or(0);
    // Solo dove le secondarie non cambiano il livello dice quante sono; una in meno può essere una riga persa.
    let due = match (profile.growth, rarity, out.level) {
        (Growth::Reveal, Some(r), Some(_)) => Some((r.initial_subs + passed(r)).min(r.max_subs)),
        _ => None,
    };
    // Dove crescono, il livello dice solo quante sono almeno.
    let least = match (profile.growth, rarity, out.level) {
        (Growth::RevealThenBoost, Some(r), Some(_)) => r.least_subs.map_or(0, |least| (least + passed(r)).min(r.max_subs)),
        _ => 0,
    };
    if read > most {
        out.doubts.push(Doubt::SubCount { read, expected: most });
    } else if read < least {
        out.doubts.push(Doubt::SubCount { read, expected: least });
    } else if let Some(expected) = due.filter(|d| *d != read) {
        out.doubts.push(Doubt::SubCount { read, expected });
    }
}
