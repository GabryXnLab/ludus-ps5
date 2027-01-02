//! Obiettivi: il valore da raggiungere per ogni statistica finale, con l'arma posseduta e tiri realistici.
//!
//! **Tiri realistici.** Per ogni posto si immagina di aver portato al massimo [`Effort::attempts`] pezzi con set e
//! principale giusti e di tenere il migliore secondo la priorità della guida. Quante volte una secondaria compare è la
//! sua frequenza media fra i pezzi in quel miglior 1/`attempts`, calcolata su tutte le combinazioni possibili; ogni
//! comparsa vale il tiro **mediano**. Così l'ipotesi è una sola e si capisce: quanti pezzi si è disposti a provare. Il
//! tiro massimo o cinque secondarie perfette darebbero un numero che nessuno raggiunge; la media di un pezzo a caso uno
//! che si supera senza cercare.
//!
//! Contano solo i bonus che il gioco mostra sempre: quelli temporanei restano fuori sia dall'obiettivo sia dal valore
//! attuale, che così sono confrontabili fra loro e con lo schermo.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::model::Gear;
use crate::profile::{GameProfile, Growth, Rarity, SubDef};

pub type Stats = BTreeMap<String, f64>;

/// Le basi del gioco al livello massimo, generate con il catalogo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bases {
    /// Rarità dei pezzi a cui valgono `mains` e `fixed`.
    pub rarity: u8,
    /// Livello di personaggio e arma a cui valgono `roles` e `weapons`.
    pub level: u32,
    /// Statistica piatta → la percentuale che ne moltiplica la base.
    pub scaled: BTreeMap<String, String>,
    pub crit: Option<Crit>,
    pub roles: BTreeMap<String, Base>,
    pub weapons: BTreeMap<String, Base>,
    pub sets: BTreeMap<String, SetBase>,
    /// Slot → principale → valore al livello massimo del pezzo.
    pub mains: BTreeMap<String, Stats>,
    /// Slot → principale → valore a livello 0, da cui sale in linea retta. Vuoto = la fonte dà solo il livello massimo.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub starts: BTreeMap<String, Stats>,
    /// Le principali dei pezzi di altre rarità, che qualcuno può ancora indossare.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub lesser: BTreeMap<u8, Grade>,
    /// Slot → ciò che il pezzo dà sempre, qualunque sia la principale.
    #[serde(default)]
    pub fixed: BTreeMap<String, Stats>,
}

/// Il critico pesa solo in coppia, e la probabilità oltre 100 è sprecata.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Crit {
    pub rate: String,
    pub dmg: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Base {
    /// Una statistica che parte da zero va scritta: assente = la fonte non la dà.
    pub base: Stats,
    /// Origine → percentuali e valori piatti che si sommano.
    pub bonus: BTreeMap<String, Stats>,
    /// Ciò che la fonte dà ma non si è saputo leggere.
    #[serde(default)]
    pub unknown: Vec<String>,
    /// Solo per un'arma: lo stesso coi gradi dal 2 in su. Vuoto = la fonte dà solo il grado 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ranks: Vec<Base>,
    /// Le statistiche che crescono col livello, un passo per ascensione. Vuoto = la fonte dà solo il livello massimo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub climb: Vec<Climb>,
    /// Solo per un'arma: la seconda statistica dal livello scritto in su. È già in `bonus` col valore del livello massimo.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub second: BTreeMap<u32, Stats>,
    /// I nodi dell'albero uno per uno: sono già in `bonus`, tutti insieme. Vuoto = la fonte non dice quando si possono prendere.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<Node>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    /// Sotto questo livello del personaggio il gioco non lo lascia prendere.
    pub level: u32,
    pub gives: Stats,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grade {
    pub mains: BTreeMap<String, Stats>,
    pub starts: BTreeMap<String, Stats>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Climb {
    /// Ultimo livello di questo passo.
    pub to: u32,
    /// Il valore che il passo avrebbe al livello 1.
    pub first: Stats,
    pub each: Stats,
}

impl Base {
    pub(crate) fn at(&self, rank: u32) -> &Self {
        (rank as usize).checked_sub(2).and_then(|n| self.ranks.get(n)).unwrap_or(self)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetBase {
    pub steps: Vec<SetStep>,
    #[serde(default)]
    pub unknown: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetStep {
    pub pieces: usize,
    pub bonus: Stats,
}

/// Cosa chiede la guida di un personaggio.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalGuide {
    pub role: String,
    pub source: String,
    /// Lo slot di ogni pezzo da indossare.
    pub slots: Vec<String>,
    pub sets: Vec<(String, usize)>,
    /// Slot → combinazioni di principali dei suoi pezzi, la migliore per prima.
    pub mains: BTreeMap<String, Vec<Vec<String>>>,
    /// Le statistiche accettate a gradini, la più importante per prima; nello stesso gradino valgono uguale.
    pub priority: Vec<Vec<String>>,
    /// Minimi da raggiungere: oltre il minimo la statistica non serve più.
    #[serde(default)]
    pub floors: Stats,
    #[serde(default)]
    pub missing: Vec<String>,
    /// Pezzi per il posto principale, il consigliato per primo.
    #[serde(default)]
    pub leads: Vec<String>,
    /// Il loro slot.
    #[serde(default)]
    pub lead_slot: String,
    /// Id nel catalogo delle armi consigliate, la migliore per prima.
    #[serde(default)]
    pub weapons: Vec<String>,
}

impl GoalGuide {
    /// Set e principali come li vuole [`crate::labels::Wanted`]; i pesi vengono dall'ordine ([`crate::weigh`]).
    pub fn wants(&self, tuning: &crate::tuning::Tuning) -> crate::RoleGuide {
        let mains = self.mains.iter().map(|(slot, options)| {
            let mut all: Vec<String> = options.iter().flatten().cloned().collect();
            all.sort();
            all.dedup();
            (slot.clone(), all)
        });
        crate::RoleGuide {
            role: self.role.clone(),
            source: self.source.clone(),
            sets: self.sets.iter().map(|s| s.0.clone()).collect(),
            pieces: self.sets.iter().cloned().collect(),
            mains: mains.collect(),
            weights: crate::weigh::ranked(tuning, &self.priority),
            floors: self.floors.clone(),
            weapons: self.weapons.clone(),
            leads: self.leads.clone(),
            lead_slot: self.lead_slot.clone(),
            lead_doubled: self.slots.iter().filter(|s| **s == self.lead_slot).count() > 1,
            ..Default::default()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effort {
    pub attempts: u32,
}

impl Default for Effort {
    /// Venti pezzi per posto. Con due secondarie indispensabili su tredici (uno su otto le ha entrambe) è quanto basta
    /// per averle quasi sempre insieme a una terza utile; per averne quattro ne servirebbero circa 140.
    fn default() -> Self {
        Self { attempts: 20 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Part {
    pub from: String,
    /// La statistica che la parte alza: per un valore con percentuale può essere la percentuale.
    pub stat: String,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Target {
    pub stat: String,
    /// `Err` = non calcolabile, col motivo.
    pub value: Result<f64, String>,
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Goal {
    pub role: String,
    pub weapon: String,
    /// (slot, principale) scelti fra quelli della guida.
    pub mains: Vec<(String, String)>,
    /// Statistiche finali, nell'ordine della guida.
    pub targets: Vec<Target>,
    /// Tiri attesi per secondaria sull'intero equipaggiamento.
    pub rolls: Stats,
    /// Ciò che non torna: soglie fuori portata, dati mancanti che non bloccano.
    pub notes: Vec<String>,
}

/// Un'arma e il suo grado.
pub(crate) type Held<'a> = (&'a str, u32);

/// Le parti che compongono le statistiche, e ciò che manca per dire di conoscerle.
pub(crate) struct Sheet<'a> {
    profile: &'a GameProfile,
    base: Stats,
    parts: Vec<Part>,
    /// Statistica (o `None` = qualunque) → motivo.
    holes: Vec<(Option<String>, String)>,
}

impl<'a> Sheet<'a> {
    pub(crate) fn new(profile: &'a GameProfile, bases: &Bases, role: &str, (weapon, rank): Held) -> Self {
        let mut sheet = Self { profile, base: Stats::new(), parts: Vec::new(), holes: Vec::new() };
        for (kind, found) in [("personaggio", bases.roles.get(role)), ("arma", bases.weapons.get(weapon).map(|w| w.at(rank)))] {
            let Some(entry) = found else {
                sheet.holes.push((None, format!("{kind} senza basi nel catalogo")));
                continue;
            };
            for (stat, value) in &entry.base {
                *sheet.base.entry(stat.clone()).or_default() += value;
                sheet.parts.push(Part { from: format!("base {kind}"), stat: stat.clone(), value: *value });
            }
            for (from, stats) in &entry.bonus {
                sheet.add(&format!("{kind}: {from}"), stats);
            }
            sheet.holes.extend(entry.unknown.iter().map(|u| (None, format!("{kind}: {u}"))));
        }
        sheet
    }

    pub(crate) fn add(&mut self, from: &str, stats: &Stats) {
        self.parts.extend(stats.iter().map(|(stat, value)| Part { from: from.into(), stat: stat.clone(), value: *value }));
    }

    pub(crate) fn sets(&mut self, bases: &Bases, worn: &[(String, usize)]) {
        for (name, pieces) in worn {
            let Some(set) = bases.sets.get(name) else {
                self.holes.push((None, format!("set «{name}» assente dal catalogo")));
                continue;
            };
            for step in set.steps.iter().filter(|s| s.pieces <= *pieces) {
                self.add(&format!("set {name} ({})", step.pieces), &step.bonus);
            }
            self.holes.extend(set.unknown.iter().map(|u| (None, format!("set {name}: {u}"))));
        }
    }

    pub(crate) fn piece(&mut self, bases: &Bases, slot: &str, main: &str) {
        match bases.mains.get(slot).and_then(|m| m.get(main)) {
            Some(value) => self.add(&format!("principale {}", self.profile.label(slot)), &Stats::from([(main.into(), *value)])),
            None => self.holes.push((Some(main.into()), format!("valore della principale {} di {} assente dal catalogo", self.profile.stat(main), self.profile.label(slot)))),
        }
        if let Some(fixed) = bases.fixed.get(slot) {
            self.add(&format!("fissa {}", self.profile.label(slot)), fixed);
        }
    }

    pub(crate) fn target(&self, bases: &Bases, stat: &str) -> Target {
        let percent = bases.scaled.get(stat).map(String::as_str);
        let parts: Vec<Part> = self.parts.iter().filter(|p| p.stat == stat || Some(p.stat.as_str()) == percent).cloned().collect();
        let hole = self.holes.iter().find(|(s, _)| s.as_deref().is_none_or(|s| s == stat || Some(s) == percent));
        let value = match (hole, self.base.get(stat)) {
            (Some((_, why)), _) => Err(why.clone()),
            (None, None) => Err(format!("il catalogo non dà il valore di partenza di {}", self.profile.stat(stat))),
            (None, Some(base)) => {
                let sum = |s: &str| parts.iter().filter(|p| p.stat == s).map(|p| p.value).sum::<f64>();
                Ok(sum(stat) + base * percent.map_or(0.0, sum) / 100.0)
            }
        };
        Target { stat: stat.into(), value, parts }
    }

    fn value(&self, bases: &Bases, stat: &str) -> Option<f64> {
        self.target(bases, stat).value.ok()
    }
}

/// Le statistiche finali che la guida nomina, nell'ordine in cui contano. Una percentuale di scala diventa la
/// statistica che scala.
pub fn wanted(bases: &Bases, guide: &GoalGuide) -> Vec<String> {
    let shown = |s: &String| bases.scaled.iter().find(|(_, pct)| *pct == s).map_or(s, |(flat, _)| flat).clone();
    let mains = guide.slots.iter().filter_map(|s| guide.mains.get(s)).flatten().flatten();
    let mut list: Vec<String> = Vec::new();
    for stat in guide.priority.iter().flatten().chain(guide.floors.keys()).chain(mains).map(shown) {
        if !list.contains(&stat) {
            list.push(stat);
        }
    }
    list
}

/// Il tiro mediano: metà dei tiri veri lo raggiunge.
fn median(sub: &SubDef) -> f64 {
    let mut tiers = sub.tiers.clone();
    tiers.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (half, mut seen) = (tiers.iter().map(|t| t.1).sum::<f64>() / 2.0, 0.0);
    tiers.iter().find(|t| { seen += t.1; seen >= half }).map_or(0.0, |t| t.0)
}

/// Tiri attesi per secondaria su un pezzo, scelto come il migliore di `attempts` secondo `priority`.
fn expected_rolls(profile: &GameProfile, rarity: &Rarity, main: &str, priority: &[&[String]], effort: Effort) -> Stats {
    let pool: Vec<&SubDef> = profile.subs.iter().filter(|d| !(profile.main_excludes_sub && d.stat == main)).collect();
    let tier: Vec<usize> = pool.iter().map(|d| priority.iter().position(|t| t.contains(&d.stat)).unwrap_or(priority.len())).collect();
    // Quante secondarie di ogni gradino, dal più importante → (peso, peso di chi contiene ogni secondaria).
    let mut classes: BTreeMap<Vec<usize>, (f64, Vec<f64>)> = BTreeMap::new();
    let lines = rarity.max_subs.min(pool.len());
    let mut pick: Vec<usize> = (0..lines).collect();
    loop {
        // Prodotto dei pesi: esatto quando le secondarie sono equiprobabili, come nei profili attuali.
        let weight: f64 = pick.iter().map(|i| pool[*i].weight).product();
        let mut counts = vec![0; priority.len()];
        for i in pick.iter().filter(|i| tier[**i] < priority.len()) {
            counts[tier[*i]] += 1;
        }
        let class = classes.entry(counts).or_insert_with(|| (0.0, vec![0.0; pool.len()]));
        class.0 += weight;
        pick.iter().for_each(|i| class.1[*i] += weight);
        let Some(at) = (0..lines).rev().find(|at| pick[*at] < pool.len() - lines + at) else { break };
        pick[at] += 1;
        for next in at + 1..lines {
            pick[next] = pick[next - 1] + 1;
        }
    }
    let mut left = classes.values().map(|c| c.0).sum::<f64>() / f64::from(effort.attempts.max(1));
    let quota = left;
    let mut present = vec![0.0; pool.len()];
    for (weight, with) in classes.values().rev() {
        let share = (left / weight).min(1.0);
        with.iter().zip(&mut present).for_each(|(w, p)| *p += w * share / quota);
        left -= weight * share;
        if left <= quota * 1e-9 {
            break;
        }
    }
    // Con la crescita a potenziamenti i passi in più cadono a caso sulle righe presenti.
    let boosts = match profile.growth {
        Growth::Reveal => 0,
        Growth::RevealThenBoost => (rarity.initial_subs + rarity.steps.len()).saturating_sub(rarity.max_subs),
    };
    let each = 1.0 + boosts as f64 / lines.max(1) as f64;
    pool.iter().zip(present).filter(|(_, p)| *p > 1e-9).map(|(d, p)| (d.stat.clone(), p * each)).collect()
}

/// L'obiettivo. `Err` quando la guida non basta a comporre un equipaggiamento.
pub fn goal(profile: &GameProfile, bases: &Bases, guide: &GoalGuide, weapon: &str, effort: Effort) -> Result<Goal, String> {
    let rarity = profile.rarity(bases.rarity).ok_or_else(|| format!("rarità {} assente dal profilo", bases.rarity))?;
    if guide.slots.is_empty() || guide.priority.is_empty() || guide.sets.is_empty() {
        return Err(format!("guida incompleta: {}", guide.missing.join("; ")));
    }
    let mut builds: Vec<Vec<(String, String)>> = vec![Vec::new()];
    for slot in guide.slots.iter().collect::<BTreeSet<_>>() {
        let options = guide.mains.get(slot).filter(|o| !o.is_empty()).ok_or_else(|| format!("la guida non dà le principali di {}", profile.label(slot)))?;
        builds = builds
            .iter()
            .flat_map(|b| options.iter().map(|o| b.iter().cloned().chain(o.iter().map(|m| (slot.clone(), m.clone()))).collect()))
            .collect();
    }
    let mut best: Option<(bool, f64, Goal)> = None;
    for mains in builds {
        let (goal, met, worth) = build(profile, bases, guide, weapon, rarity, mains, effort);
        // A pari merito resta la prima della guida.
        if best.as_ref().is_none_or(|(m, w, _)| (met && !m) || (met == *m && worth > w * (1.0 + 1e-9))) {
            best = Some((met, worth, goal));
        }
    }
    best.map(|b| b.2).ok_or_else(|| "nessuna combinazione di principali".into())
}

/// Un equipaggiamento con principali date: l'obiettivo, se rispetta le soglie, e quanto vale.
fn build(
    profile: &GameProfile,
    bases: &Bases,
    guide: &GoalGuide,
    weapon: &str,
    rarity: &Rarity,
    mains: Vec<(String, String)>,
    effort: Effort,
) -> (Goal, bool, f64) {
    let compose = |subs: &Stats| {
        let mut sheet = Sheet::new(profile, bases, &guide.role, (weapon, 1));
        sheet.sets(bases, &guide.sets);
        mains.iter().for_each(|(slot, main)| sheet.piece(bases, slot, main));
        let gained = subs.iter().filter_map(|(s, n)| Some((s.clone(), n * median(profile.sub(s)?)))).collect();
        sheet.add("secondarie", &gained);
        sheet
    };
    // Una statistica con una soglia si cerca solo finché manca, e allora prima di tutto il resto.
    let ranked: Vec<Vec<String>> = guide
        .priority
        .iter()
        .map(|t| t.iter().filter(|s| !guide.floors.contains_key(*s)).cloned().collect::<Vec<_>>())
        .filter(|t| !t.is_empty())
        .collect();
    let floors: Vec<Vec<String>> = guide.floors.keys().map(|s| vec![s.clone()]).collect();
    let short = |sheet: &Sheet| -> Vec<String> {
        let under = |(s, min): (&String, &f64)| sheet.value(bases, s).filter(|v| v + 1e-9 < *min).map(|v| format!("{} {} sotto la soglia {}", profile.stat(s), profile.amount(s, v), profile.amount(s, *min)));
        guide.floors.iter().filter_map(under).collect()
    };
    let rolls_with = |forced: usize, capped: usize| {
        let mut rolls = Stats::new();
        for (i, (_, main)) in mains.iter().enumerate() {
            let mut order: Vec<&[String]> = if i < forced { floors.iter().map(Vec::as_slice).collect() } else { Vec::new() };
            let without_rate: Vec<Vec<String>>;
            if i + capped >= mains.len() {
                let rate = bases.crit.as_ref().map(|c| c.rate.as_str());
                without_rate = ranked.iter().map(|t| t.iter().filter(|s| Some(s.as_str()) != rate).cloned().collect()).collect();
                order.extend(without_rate.iter().map(Vec::as_slice));
            } else {
                order.extend(ranked.iter().map(Vec::as_slice));
            }
            for (stat, n) in expected_rolls(profile, rarity, main, &order, effort) {
                *rolls.entry(stat).or_default() += n;
            }
        }
        rolls
    };
    let pieces = mains.len();
    let forced = (0..=pieces).find(|n| short(&compose(&rolls_with(*n, 0))).is_empty()).unwrap_or(pieces);
    let over = |sheet: &Sheet| bases.crit.as_ref().and_then(|c| sheet.value(bases, &c.rate)).is_some_and(|v| v > 100.0);
    let capped = (0..=pieces).find(|n| !over(&compose(&rolls_with(forced, *n)))).unwrap_or(pieces);
    let rolls = rolls_with(forced, capped);
    let sheet = compose(&rolls);

    let list = wanted(bases, guide);
    let mut notes = short(&sheet);
    let met = notes.is_empty();
    if capped > 0 {
        notes.push(format!("probabilità di critico al tetto: su {capped} pezzi si cerca altro"));
    }
    let mut targets: Vec<Target> = list.iter().map(|s| sheet.target(bases, s)).collect();
    if let Some(crit) = &bases.crit {
        for t in targets.iter_mut().filter(|t| t.stat == crit.rate) {
            t.value = t.value.clone().map(|v| v.min(100.0));
        }
    }
    // Oltre la soglia non c'è niente da inseguire: i tiri in più sono caso.
    for t in &mut targets {
        if let (Ok(v), Some(min)) = (&mut t.value, guide.floors.get(&t.stat)) {
            *v = v.min(*min);
        }
    }
    let worth = worth(bases, guide, &list, &sheet);
    (Goal { role: guide.role.clone(), weapon: weapon.into(), mains, targets, rolls, notes }, met, worth)
}

/// Quanto vale una combinazione, solo per scegliere fra le principali che la guida dà alla pari: valore di scala ×
/// critico medio × (1 + bonus), la forma comune del danno. Le statistiche con una soglia non contano.
fn worth(bases: &Bases, guide: &GoalGuide, list: &[String], sheet: &Sheet) -> f64 {
    let get = |s: &str| sheet.value(bases, s).unwrap_or(0.0);
    let crit = bases.crit.as_ref().filter(|c| list.contains(&c.rate) && list.contains(&c.dmg));
    let (mut scale, mut bonus) = (1.0, 0.0);
    for stat in list.iter().filter(|s| !guide.floors.contains_key(*s)) {
        if crit.is_some_and(|c| c.rate == *stat || c.dmg == *stat) {
            continue;
        }
        if bases.scaled.contains_key(stat) {
            scale *= get(stat).max(1.0);
        } else {
            bonus += get(stat);
        }
    }
    // Il danno critico a schermo comprende o no il 100 % del colpo normale secondo il gioco: si toglie se c'è.
    let extra = |c: &Crit| {
        let start = sheet.base.get(&c.dmg).copied().unwrap_or(0.0);
        get(&c.dmg) - if start >= 100.0 { 100.0 } else { 0.0 }
    };
    scale * crit.map_or(1.0, |c| 1.0 + get(&c.rate).min(100.0) * extra(c) / 1e4) * (1.0 + bonus / 100.0)
}

/// Le statistiche finali con i pezzi indossati davvero **e tutti i nodi dell'albero presi**: se ne manca qualcuno lo schermo dice
/// meno (1/1/2027: mancavano a 8 personaggi su 8). Per il totale vero si parte da quello letto, [`crate::total`]. Vale se
/// personaggio e arma sono al livello di `Bases::level`: chi chiama lo controlla.
pub fn current(profile: &GameProfile, bases: &Bases, role: &str, weapon: &str, worn: &[&Gear], stats: &[String]) -> Vec<Target> {
    let mut sheet = Sheet::new(profile, bases, role, (weapon, 1));
    let mut sets: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let full = profile.rarity(bases.rarity).map(Rarity::max_level);
    for g in worn {
        // Due pezzi con lo stesso nome contano una volta sola per il set.
        sets.entry(&g.set).or_default().insert(&g.name);
        if g.rarity == bases.rarity && Some(g.level) == full {
            sheet.piece(bases, &g.slot, &g.main);
        } else {
            sheet.holes.push((None, format!("«{}» non è al massimo: il valore della principale non è nel catalogo", g.name)));
        }
        for s in &g.subs {
            sheet.add(&format!("secondarie di {}", g.name), &Stats::from([(s.stat.clone(), s.value)]));
        }
    }
    sheet.sets(bases, &sets.iter().map(|(s, names)| (s.to_string(), names.len())).collect::<Vec<_>>());
    stats.iter().map(|s| sheet.target(bases, s)).collect()
}
