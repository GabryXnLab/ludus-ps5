//! `ludus-tour <gioco> --rapporto`: il rapporto di [`ludus_gear::report`] in parole. Legge solo i dati salvati.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ludus_gear::goal::Stats;
use ludus_gear::improve::Others;
use ludus_gear::report::{after, count, judge, losses, report, Data, Judged, Losses, Means, Row};
use ludus_gear::total::Bound;
use ludus_gear::{read, store, GameProfile, Gear, Inventory};

use crate::several::named;
use crate::Files;

/// I verdetti sugli obbligatori di ognuno.
type Verdicts = BTreeMap<String, Vec<Judged>>;

/// Quanto deve rendere uno scambio, in percento, se l'utente non ha scelto, e quante volte si simula ogni pezzo.
pub(crate) const MIN_GAIN: f64 = 1.0;
pub(crate) const DRAWS: u32 = 2000;

/// `thresholds.json`: le soglie delle guide, ognuna con la sua fonte.
#[derive(Default, serde::Deserialize)]
pub(crate) struct Told {
    pub(crate) thresholds: Vec<ludus_gear::derive::Threshold>,
}

impl Files {
    /// `first`: chi sceglie i pezzi per primo.
    pub fn report(&self, first: &[&str]) -> Result<String, String> {
        let profile = self.profile()?;
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun pezzo letto: prima serve una lettura")?;
        let catalog = self.settled_catalog(&profile, &inventory)?;
        let drops: Option<ludus_gear::yields::Drops> = store::read(&self.games.join("drops.json"))?;
        let find = |name: &&str| inventory.roles.iter().find(|r| read::same(&r.name, name) || r.id == **name).map(|r| r.id.clone()).ok_or_else(|| format!("«{name}» non è fra i personaggi letti"));
        let first = first.iter().map(find).collect::<Result<Vec<_>, _>>()?;
        let (ground, choices, others) = (self.ground()?, self.choices()?, Others::default());
        let data = Data { drops: drops.as_ref(), first: &first, ..ground.data(&profile, &catalog, &inventory, &choices) };
        let report = report(&data)?;
        let (limits, today) = (self.limits(&profile)?, self.today(&profile)?);
        let mut verdicts = Verdicts::new();
        for row in &report.rows {
            let asks: Vec<Vec<Bound>> = row.aim.bounds.iter().map(|b| vec![b.clone()]).collect();
            verdicts.insert(row.role.clone(), judge(&data, &row.role, &asks, &Means { limits: &limits, today: &today, others: &others })?);
        }
        Ok(tell(&data, &report, &verdicts, &self.hunted(&data)?))
    }
}

pub(crate) fn number(profile: &GameProfile, stat: &str, v: f64) -> String {
    let (name, percent) = profile.stats.iter().find(|s| s.id == stat).map_or((stat, false), |s| (s.names.first().map_or(stat, String::as_str), s.percent));
    if percent { format!("{name} {v:.1}%") } else { format!("{name} {v:.0}") }
}

fn goal(profile: &GameProfile, b: &Bound, total: &Stats) -> String {
    let side = match (b.min, b.max) {
        (Some(m), None) => format!("almeno {m}"),
        (None, Some(m)) => format!("al più {m}"),
        (min, max) => format!("fra {} e {}", min.unwrap_or(0.0), max.unwrap_or(0.0)),
    };
    format!("{} (obiettivo {side}; fonte: {})", total.get(&b.stat).map_or(format!("{} non noto", profile.stat(&b.stat)), |v| number(profile, &b.stat, *v)), b.source)
}

fn stats(data: &Data, row: &Row, total: &Stats) -> String {
    let m = &row.aim.metric;
    let mut ids: Vec<&String> = [&m.scale].into_iter().chain(m.bonus.keys()).chain(row.aim.bounds.iter().map(|b| &b.stat)).collect();
    let crit = data.catalog.bases.as_ref().and_then(|b| b.crit.as_ref()).filter(|_| m.crit_from.is_some());
    ids.extend(crit.iter().flat_map(|c| [&c.rate, &c.dmg]));
    let mut seen = std::collections::BTreeSet::new();
    ids.into_iter().filter(|s| seen.insert(*s)).filter_map(|s| Some(number(data.profile, s, *total.get(s)?) + if row.read && row.computed.contains(s) { " (calcolato, non letto)" } else { "" })).collect::<Vec<_>>().join(", ")
}

/// Tutto ciò che peggiora, in parole.
fn worse(data: &Data, lost: &Result<Losses, String>) -> String {
    let show = |s: &str, v: f64| number(data.profile, s, v);
    let lost = match lost {
        Ok(l) => l,
        Err(why) => return format!("non so: {why}"),
    };
    let sets = lost.sets.iter().map(|l| {
        let gave = l.gave.iter().map(|(s, v)| show(s, *v)).collect::<Vec<_>>().join(", ");
        let gave = if gave.is_empty() { gave } else { format!(" ({gave}, già nei totali)") };
        format!("si perde il bonus di {} da {} pezzi{gave}{}", l.set, l.pieces, if l.hidden { ", col suo effetto di battaglia, che la scheda non mostra" } else { "" })
    });
    let stats = lost.stats.iter().map(|(s, a, b)| format!("{} → {}", show(s, *a), show(s, *b)));
    let unknown = lost.unknown.iter().map(|s| format!("{s}: non so, nel totale manca"));
    let all: Vec<String> = stats.chain(unknown).chain(sets).collect();
    if all.is_empty() { "niente".into() } else { all.join("; ") }
}

/// Il conto in chiaro, cosa peggiora e le soglie toccate, passando da `now` a `then`.
fn change(p: &mut String, data: &Data, row: &Row, (now, before): (&Stats, &[&Gear]), (then, after): (&Stats, &[&Gear])) {
    let Some(bases) = data.catalog.bases.as_ref() else { return };
    let m = &row.aim.metric;
    let show = |s: &str, v: f64| number(data.profile, s, v);
    if let (Some(a), Some(b)) = (count(m, bases, now), count(m, bases, then)) {
        let weights = m.bonus.iter().map(|(s, w)| format!("{} × {w:.2}", show(s, 0.0).trim_end_matches(|c: char| !c.is_alphabetic()))).collect::<Vec<_>>().join(" + ");
        let _ = writeln!(p, "  - conto: {} × critico {:.3} × bonus {:.3} = {:.0} → {} × {:.3} × {:.3} = {:.0} ({:+.1}%)", show(&m.scale, a.scale), a.crit, a.bonus, a.worth(), show(&m.scale, b.scale), b.crit, b.bonus, b.worth(), (b.worth() / a.worth() - 1.0) * 100.0);
        if !weights.is_empty() {
            let _ = writeln!(p, "    - bonus = 1 + ({weights}) / 100");
        }
    }
    let _ = match row.hit(bases, now, then) {
        Some(hit) => writeln!(p, "  - è un punteggio di scheda; la sola parte di danno per colpo cambia del {hit:+.1}% (stima: scala × critico × elemento)"),
        None => writeln!(p, "  - è un punteggio di scheda, non un danno"),
    };
    let _ = writeln!(p, "  - peggiora: {}", worse(data, &losses(data.profile, bases, (now, before), (then, after))));
    for c in row.crossed(now, then) {
        let kind = if c.aim { "l'obiettivo" } else { "il minimo indicativo" };
        let _ = writeln!(p, "  - **{} {kind}** di {}: {} → {}", if c.held { "scende sotto" } else { "era già sotto e scende ancora:" }, show(&c.stat, c.min), show(&c.stat, now[&c.stat]), show(&c.stat, then[&c.stat]));
    }
}

/// Un pezzo in parole.
pub(crate) fn piece(profile: &GameProfile, g: &Gear) -> String {
    let percent = |s: &str| profile.stats.iter().any(|d| d.id == s && d.percent);
    let label = |s: &str| profile.stats.iter().find(|d| d.id == s).and_then(|d| d.names.first()).map_or(s.to_owned(), |n| if percent(s) { format!("{n}%") } else { n.clone() });
    let subs = g.subs.iter().map(|s| format!("{} {}", label(&s.stat), s.value)).collect::<Vec<_>>().join(", ");
    format!("{} +{} [{} · {} · {}] {subs}", g.name, g.level, profile.label(&g.slot), g.set, label(&g.main))
}

fn tell(data: &Data, r: &ludus_gear::report::Report, verdicts: &Verdicts, needs: &ludus_gear::wanted::Wanted) -> String {
    let (profile, inventory): (&GameProfile, &Inventory) = (data.profile, data.inventory);
    let gear: BTreeMap<&str, &Gear> = inventory.gear.iter().map(|g| (g.id.as_str(), g)).collect();
    let name = |id: &String| named(inventory, id);
    let piece = |id: &String| gear.get(id.as_str()).map_or(id.clone(), |g| piece(profile, g));
    let mut out = String::new();
    let p = &mut out;
    let read = r.rows.iter().filter(|r| r.read).count();
    let _ = writeln!(p, "# {}: rapporto sull'equipaggiamento\n", profile.name);
    let _ = writeln!(p, "Dai soli dati salvati: {} pezzi, {} personaggi. Totali letti nel gioco: {read} su {}{}.", inventory.gear.len(), inventory.roles.len(), r.rows.len(), if read < r.rows.len() { "; gli altri sono calcolati e mai confrontati col gioco, quindi la proposta è provvisoria" } else { "" });
    let _ = writeln!(p, "Il verdetto su ogni obiettivo sta accanto al personaggio, ognuno per conto suo: due persone possono contare sullo stesso pezzo. {}.\nIl guadagno è una stima sul totale della scheda: non conta gli effetti di battaglia. Chi sta prima sceglie i pezzi prima; fra gli scambi nessun pezzo va a due persone.\n", crate::aim::RULE);

    let mut moves: Vec<&Row> = r.rows.iter().filter(|r| !r.moves.is_empty()).collect();
    moves.sort_by(|a, b| b.gain.unwrap_or(f64::INFINITY).total_cmp(&a.gain.unwrap_or(f64::INFINITY)));
    let swap = |p: &mut String, row: &Row, gain: Option<f64>, then: &Stats, moves: &[(Option<String>, String)]| {
        let gain = gain.map_or("riempie i posti vuoti e completa un set".into(), |g| format!("{g:+.1}%"));
        let _ = writeln!(p, "- **{}** ({}): {gain}\n  - oggi {}\n  - dopo {}", name(&row.role), if row.read { "totale letto" } else { "totale calcolato" }, stats(data, row, &row.now), stats(data, row, then));
        let worn = row.worn(inventory);
        change(p, data, row, (&row.now, &worn), (then, &after(inventory, &worn, moves)));
        for (old, new) in moves {
            let _ = writeln!(p, "  - via {}; entra {}", old.as_ref().map_or("posto vuoto".into(), piece), piece(new));
        }
    };
    let safe = |row: &Row| {
        let worn = row.worn(inventory);
        let lost = data.catalog.bases.as_ref().map(|b| losses(profile, b, (&row.now, &worn), (&row.then, &after(inventory, &worn, &row.moves))));
        matches!(lost, Some(Ok(l)) if l.none())
    };
    let (safe, others): (Vec<&Row>, Vec<&Row>) = moves.into_iter().partition(|row| safe(row));
    let _ = writeln!(p, "## Scambi a costo zero in cui nessuna statistica scende\n\nNessuna statistica del totale scende, nemmeno quelle che la guida non conta, e non si perde l'effetto di battaglia di un set. Totale letto nel gioco: {} su {}; per gli altri è calcolato.\n", safe.iter().filter(|r| r.read).count(), safe.len());
    for (title, rows) in [(None, &safe), (Some("Altri scambi a costo zero"), &others)] {
        if let Some(title) = title {
            let _ = writeln!(p, "\n## {title}\n\nRendono, ma qualcosa scende: è scritto in «peggiora».\n");
        }
        for row in rows {
            swap(p, row, row.gain, &row.then, &row.moves);
        }
        if rows.is_empty() {
            let _ = writeln!(p, "Nessuno.");
        }
    }

    let _ = writeln!(p, "\n## Da valutare\n\nRendono di più, ma fanno perdere un minimo della guida o ne allontanano chi è già sotto. Non sono consigliati: gli scambi qui sopra tengono fermi i minimi.\n");
    let risky: Vec<_> = r.rows.iter().filter_map(|row| row.risky.as_ref().map(|k| (row, k))).collect();
    for (row, k) in &risky {
        swap(p, row, k.gain, &k.then, &k.moves);
        let _ = match row.gain.filter(|_| !row.moves.is_empty()) {
            Some(g) => writeln!(p, "  - alternativa che tiene fermi i minimi: {g:+.1}%, è fra gli scambi a costo zero"),
            None if !row.moves.is_empty() => writeln!(p, "  - alternativa che tiene fermi i minimi: è fra gli scambi a costo zero"),
            None => writeln!(p, "  - alternativa che tiene fermi i minimi: nessuna, coi pezzi liberi"),
        };
        for (other, id) in r.rows.iter().filter(|o| o.role != row.role).flat_map(|o| o.moves.iter().map(move |m| (o, &m.1))).filter(|(_, id)| k.moves.iter().any(|m| m.1 == **id)) {
            let _ = writeln!(p, "  - conteso: {} è anche nella proposta di {}", piece(id), name(&other.role));
        }
    }
    if risky.is_empty() {
        let _ = writeln!(p, "Nessuno.");
    }

    let _ = writeln!(p, "\n## Pezzi che vale la pena provare\n\nOgni probabilità vale per quel pezzo da solo: non si sommano. Migliorare vuol dire almeno {}% in più sul totale, con gli altri pezzi fermi. Prima chi sceglie per primo, e di ogni posto il pezzo più promettente. Lo stesso pezzo può comparire per più persone: andrà a una sola.\n", data.min_gain);
    let trials = r.rows.iter().flat_map(|row| row.trials.iter().map(move |t| (row, t)));
    for (row, t) in trials {
        let cost = t.cost.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ");
        let _ = writeln!(p, "- **{}**: {:.0}% (±{:.0}) di migliorare, in media {:+.1}%; {}; spesa {cost}", name(&row.role), t.odds.chance * 100.0, (t.odds.margin * 100.0).ceil(), t.odds.gain, piece(&t.gear));
        if let Some(then) = &t.then {
            let _ = writeln!(p, "  - con fortuna media, rispetto a dopo gli scambi: {} → {}", stats(data, row, &row.then), stats(data, row, then));
            let worn = after(inventory, &row.worn(inventory), &row.moves);
            let Some(new) = gear.get(t.gear.as_str()) else { continue };
            let with: Vec<&Gear> = worn.iter().map(|g| if g.slot == new.slot { *new } else { *g }).collect();
            change(p, data, row, (&row.then, &worn), (then, &with));
        }
    }

    let _ = writeln!(p, "\n## Da farmare\n\nI pezzi che la guida vuole e che nessuno possiede, e quelli nuovi che servono a chi non ha altro da provare. Chi è fermo per un limite o per i materiali non ha bisogno di farmare.\n");
    if needs.queue.rows.is_empty() && needs.queue.unsure.is_empty() {
        let _ = writeln!(p, "Niente.");
    }
    crate::needs::tell(p, profile, inventory, needs);

    let _ = writeln!(p, "\n## Dove cercare altri pezzi\n");
    match &r.places {
        None => drop(writeln!(p, "Non so: nei dati mancano i domini o le loro rese.")),
        Some(places) if places.iter().all(|d| d.value <= 0.0) => drop(writeln!(p, "Nessun dominio dà un pezzo che migliora chi ha già un set intero.")),
        Some(places) => {
            let _ = writeln!(p, "Rese non verificate nel gioco. Il valore serve solo a confrontare i domini. Un pezzo nuovo deve battere ciò che si ottiene, con fortuna media, finendo quelli che ci sono già. Conta chi ha già un set intero: chi deve ancora farne uno non entra nel conto.\n");
            for d in places.iter().filter(|d| d.value > 0.0) {
                let who = d.roles.iter().take(5).map(|(r, p, g)| format!("{} {:.1}% a battaglia ({g:+.1}%)", name(r), p * 100.0)).collect::<Vec<_>>().join("; ");
                let squad = d.squad.as_ref().map_or_else(|why| format!("squadra: {why}"), |s| format!("squadra: {}", s.iter().map(&name).collect::<Vec<_>>().join(", ")));
                let _ = writeln!(p, "- **{}**: valore {:.2} per {} di energia. {who}. {squad}", d.name, d.value, d.energy);
            }
        }
    }

    let _ = writeln!(p, "\n## Opzione a parte: pezzi scambiati fra due personaggi\n");
    for t in &r.trades {
        let _ = writeln!(p, "- **{}** {:+.1}%, **{}** {:+.1}%: {} passa al primo, {} al secondo", name(&t.role), t.gain, name(&t.from), t.loss, piece(&t.gear), piece(&t.gives));
    }
    if r.trades.is_empty() {
        let _ = writeln!(p, "Nessuno conviene.");
    }

    let _ = writeln!(p, "\n## Ogni personaggio\n");
    for row in &r.rows {
        let _ = writeln!(p, "### {}\n\n- totale {}: {}", name(&row.role), if row.read { "letto" } else { "calcolato" }, stats(data, row, &row.now));
        let sets = row.aim.sets.iter().map(|(s, n)| format!("{s} {n}")).collect::<Vec<_>>().join(" + ");
        let _ = writeln!(p, "- set: {}", match (sets.as_str(), row.whole) { ("", _) => "nessuno della guida".into(), (s, true) => s.to_owned(), (s, false) => format!("{s}, solo dopo gli scambi") });
        for b in &row.short {
            let _ = writeln!(p, "- manca oggi: {}{}", goal(profile, b, &row.now), if row.still.iter().any(|s| s == b) { "" } else { "; raggiunto con gli scambi" });
        }
        if row.short.is_empty() && !row.aim.bounds.is_empty() {
            let _ = writeln!(p, "- obiettivi {}: {}", if row.aim.bounds.iter().any(|b| row.computed.contains(&b.stat)) { "raggiunti secondo i conti, mai letti nel gioco" } else { "sulla scheda raggiunti" }, row.aim.bounds.iter().map(|b| goal(profile, b, &row.now)).collect::<Vec<_>>().join("; "));
        }
        for v in verdicts.get(&row.role).into_iter().flatten() {
            let _ = writeln!(p, "- verdetto su {}: {}", crate::aim::request(profile, &v.asked), crate::aim::line(profile, v));
        }
        for t in &row.battle {
            let side = t.min.map(|m| format!("almeno {m}")).into_iter().chain(t.max.map(|m| format!("al più {m}"))).collect::<Vec<_>>().join(", ");
            let _ = writeln!(p, "- solo indicativo: {} {side}; oggi {}; {}", t.stat, row.now.get(&t.stat).map_or("non noto".into(), |v| number(profile, &t.stat, *v)), t.source);
        }
        if !row.finished {
            let _ = writeln!(p, "- ricerca non finita: può esistere di meglio");
        }
        for d in &row.doubts {
            let _ = writeln!(p, "- incerto: {d}");
        }
        let _ = writeln!(p);
    }
    if !r.skipped.is_empty() {
        let _ = writeln!(p, "## Senza risposta\n");
        for (id, why) in &r.skipped {
            let _ = writeln!(p, "- {}: {why}", name(id));
        }
    }
    out
}
