//! `ludus-tour <gioco> --obiettivo <nome> 'crit_rate>=70'`: il verdetto di [`ludus_gear::aim`] su una richiesta, in parole. Legge solo i
//! dati salvati e non scrive niente.

use std::fmt::Write as _;

use ludus_gear::aim::{Blocks, Conflict, Verdict};
use ludus_gear::forecast::Forecast;
use ludus_gear::goal::Bases;
use ludus_gear::limits::Bill;
use ludus_gear::improve::Others;
use ludus_gear::report::{judge, Judged, Means};
use ludus_gear::total::{Bound, Origin};
use ludus_gear::{store, GameProfile};

use crate::report::{number, piece};
use crate::several::named;
use crate::swaps::role;
use crate::Files;

/// Quanto valgono le probabilità di [`line`].
pub(crate) const RULE: &str = "Probabilità e spesa valgono potenziando un pezzo per volta, il più conveniente per primo, entro i limiti salvati o quelli di partenza";

impl Files {
    /// Il verdetto su `asks`, tutte insieme. Gli altri obiettivi obbligatori restano; i «se possibile» scelgono solo fra le build che ci arrivano.
    pub fn try_aim(&self, name: &str, asks: &[&str]) -> Result<String, String> {
        let profile = self.profile()?;
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun pezzo letto: prima serve una lettura")?;
        let catalog = self.settled_catalog(&profile, &inventory)?;
        let role = role(&inventory, name)?;
        let asked = wanted(&profile, catalog.bases.as_ref().ok_or("il catalogo non ha le basi del gioco")?, asks)?;
        let (ground, choices, others) = (self.ground()?, self.choices()?, Others::default());
        let data = ground.data(&profile, &catalog, &inventory, &choices);
        let (limits, today) = (self.limits(&profile)?, self.today(&profile)?);
        let means = Means { limits: &limits, today: &today, others: &others };
        let all = judge(&data, &role, &[asked], &means)?;
        let mut out = String::new();
        for v in &all {
            let _ = writeln!(out, "{}, {}: {}", named(&inventory, &role), request(&profile, &v.asked), line(&profile, v));
            if let Some(met) = v.answer.wishes.as_ref().filter(|all| !all.is_empty()) {
                let each = v.wishes.iter().zip(met).map(|(w, ok)| format!("{} {}", request(&profile, std::slice::from_ref(w)), if *ok { "sì" } else { "no" }));
                let _ = writeln!(out, "  se possibile: {}", each.collect::<Vec<_>>().join(", "));
            }
            let show = |id: &String| inventory.gear.iter().find(|g| g.id == *id).map_or(id.clone(), |g| piece(&profile, g));
            match &v.answer.verdict {
                Verdict::WithOwned { moves, .. } => for (old, new) in moves {
                    let _ = writeln!(out, "  via {}; entra {}", old.as_ref().map_or("posto vuoto".into(), show), show(new));
                },
                Verdict::ByUpgrading(f) | Verdict::ByFarming { without: f, .. } | Verdict::AlmostImpossible { forecast: f, .. } => {
                    if !f.pieces.is_empty() {
                        let _ = writeln!(out, "  {RULE}.");
                    }
                    f.pieces.iter().for_each(|id| _ = writeln!(out, "  da potenziare: {}", show(id)));
                }
                // I numeri vicini valgono coi pezzi perfetti: quanto è probabile arrivarci lo dice il loro verdetto.
                Verdict::Impossible { compromises, .. } => for c in judge(&data, &role, &compromises.iter().map(|c| c.asked.clone()).collect::<Vec<_>>(), &means)? {
                    let _ = writeln!(out, "  il più vicino: {}: {}", request(&profile, &c.asked), line(&profile, &c));
                },
                _ => {}
            }
        }
        Ok(out)
    }
}

/// Le richieste scritte come `crit_rate>=70`, la più importante per prima. Ciò che non si capisce è un errore, mai una richiesta diversa.
fn wanted(profile: &GameProfile, bases: &Bases, asks: &[&str]) -> Result<Vec<Bound>, String> {
    let share = |id: &str| bases.scaled.iter().find(|(flat, pct)| *pct == id && *flat != id).map(|(flat, _)| flat);
    let mut out: Vec<Bound> = Vec::new();
    for ask in asks {
        let at = ask.find(['<', '>', '=']).ok_or_else(|| format!("«{ask}» non dice quanto: si scrive 'crit_rate>=70', fra apici"))?;
        let (stat, rest) = (ask[..at].trim(), &ask[at..]);
        let (least, value) = match (rest.strip_prefix(">="), rest.strip_prefix("<=")) {
            (Some(v), _) => (true, v.trim()),
            (_, Some(v)) => (false, v.trim()),
            _ => return Err(format!("«{ask}»: si può chiedere solo >= o <=")),
        };
        if let Some(flat) = share(stat) {
            return Err(format!("«{stat}» è una percentuale dei pezzi e non un totale: si chiede «{flat}»"));
        }
        if !profile.stats.iter().any(|s| s.id == stat) {
            let known: Vec<&str> = profile.stats.iter().map(|s| s.id.as_str()).filter(|s| share(s).is_none()).collect();
            return Err(format!("statistica ignota «{stat}»: ci sono {}", known.join(", ")));
        }
        let plain = value.chars().all(|c| c.is_ascii_digit() || c == '.');
        let value: f64 = value.parse().ok().filter(|_| plain).ok_or_else(|| format!("«{ask}»: «{value}» non è un numero, si scrive come 70 o 70.5"))?;
        let at = out.iter().position(|b| b.stat == stat).unwrap_or(out.len());
        if at == out.len() {
            out.push(Bound { stat: stat.into(), min: None, max: None, origin: Origin::User, source: "richiesta".into(), firm: true });
        }
        let bound = &mut out[at];
        let end = if least { &mut bound.min } else { &mut bound.max };
        if end.replace(value).is_some() {
            return Err(format!("su «{stat}» ci sono due richieste uguali: quale vale?"));
        }
        if bound.min.zip(bound.max).is_some_and(|(min, max)| min > max) {
            return Err(format!("su «{stat}» il minimo supera il massimo"));
        }
    }
    Ok(out)
}

/// Cosa si chiede, in parole.
pub(crate) fn request(profile: &GameProfile, asked: &[Bound]) -> String {
    let ends = |b: &Bound| [("almeno", b.min), ("al più", b.max)].into_iter().filter_map(|(w, v)| Some(format!("{w} {}", v?))).collect::<Vec<_>>().join(" e ");
    let name = |id: &str| profile.stats.iter().find(|s| s.id == id).and_then(|s| s.names.first()).map_or(id.to_owned(), String::clone);
    asked.iter().map(|b| format!("{} {}", name(&b.stat), ends(b))).collect::<Vec<_>>().join(", ")
}

/// Il verdetto in una riga, col numero che lo regge.
pub(crate) fn line(profile: &GameProfile, v: &Judged) -> String {
    let totals = |from: &ludus_gear::goal::Stats| v.asked.iter().filter_map(|b| Some(number(profile, &b.stat, *from.get(&b.stat)?))).collect::<Vec<_>>().join(", ");
    let name = |id: &String| profile.stats.iter().find(|s| s.id == *id).and_then(|s| s.names.first()).unwrap_or(id).clone();
    let mut out = match &v.answer.verdict {
        Verdict::Unknown { missing } => format!("**non lo so**: {missing}"),
        Verdict::Already => format!("**{}**: {}", if v.reckoned() { "secondo i conti ce l'hai già" } else { "ce l'hai già" }, totals(&v.now)),
        Verdict::WithOwned { moves, total } => format!("**coi pezzi che hai**: {} con {}", totals(total), if moves.len() == 1 { "uno scambio".into() } else { format!("{} scambi", moves.len()) }),
        Verdict::ByUpgrading(f) => format!("**potenziando**: {}", expected(f)),
        Verdict::ByFarming { chance, without } => format!("**cercando pezzi nuovi**: {}; senza cercarne {}", percent(*chance), expected(without)),
        Verdict::AlmostImpossible { forecast, why } => format!("**quasi impossibile**: {}", why.as_ref().map_or_else(|| expected(forecast), |why| format!("si può solo in teoria; {why}"))),
        Verdict::Impossible { best, conflicts, .. } => {
            let why = |c: &Conflict| match c.blocks {
                Blocks::Pieces => "nemmeno coi pezzi perfetti".into(),
                Blocks::Sets => "lo impediscono i set voluti".into(),
                Blocks::Mains => "lo impediscono le principali della guida".into(),
                Blocks::Together if c.stats.len() == 1 => "un altro obiettivo obbligatorio chiede il contrario".into(),
                Blocks::Together => format!("{} insieme non si possono avere", c.stats.iter().map(name).collect::<Vec<_>>().join(" e ")),
            };
            // Con più richieste si dice anche di quale si parla.
            let about = |c: &Conflict| if c.stats.len() == 1 && v.asked.len() > 1 { format!("{}: {}", name(&c.stats[0]), why(c)) } else { why(c) };
            let why = conflicts.iter().map(about).collect::<Vec<_>>().join("; ");
            // Verso il basso il limite è il valore più piccolo.
            let edge = |b: &Bound| if b.min.is_none() || v.now.get(&b.stat) > b.max.as_ref() && b.max.is_some() { "non meno di" } else { "al massimo" };
            let each = v.asked.iter().filter_map(|b| Some(format!("{} {}", edge(b), number(profile, &b.stat, *best.get(&b.stat)?)))).collect::<Vec<_>>();
            format!("**impossibile**: {why}{}", if each.is_empty() { String::new() } else { format!("; {}{}", if v.asked.len() > 1 { "una per volta, " } else { "" }, each.join(", ")) })
        }
    };
    if !matches!(v.answer.verdict, Verdict::Already | Verdict::Unknown { .. }) {
        let _ = write!(out, "; oggi {}{}", totals(&v.now), if v.reckoned() { " (calcolato, non letto)" } else { "" });
    }
    if v.answer.unfinished {
        out.push_str("; **non ho finito di cercare**: può esistere di meglio, e così non si spende");
    }
    if v.answer.unsure {
        out.push_str(if !v.reckoned() { "; **non certo**: il confine cade dentro l'errore di lettura, e così non si spende" } else { "; **non certo**: il totale è calcolato e mai letto nel gioco, e così non si spende" });
    }
    out
}

fn percent(p: f64) -> String {
    format!("{:.1}%", p * 100.0)
}

fn expected(f: &Forecast) -> String {
    let bill = |b: &Bill| b.cost.iter().map(|(k, v)| format!("{k} {v}")).chain([format!("{:.1} livellamenti", b.levelings)]).collect::<Vec<_>>().join(", ");
    let mut out = format!("riesce {} (±{:.1}), in media con {}; una volta su dieci almeno {}", percent(f.chance), f.margin * 100.0, bill(&f.mean), bill(&f.unlucky));
    if let Some(w) = f.whole.filter(|w| w.chance > f.chance + f.margin + w.margin) {
        let _ = write!(out, "; senza mai fermarsi {}", percent(w.chance));
    }
    if f.sources.is_empty() && !f.pieces.is_empty() {
        out.push_str("; le probabilità delle secondarie non sono note, sono supposte");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};

    use ludus_gear::aims::{AimValue, Range};
    use ludus_gear::choices::Value;
    use ludus_gear::goal::{Base, Crit, SetBase, Stats};
    use ludus_gear::pins::Pin;
    use ludus_gear::swaps::{Aim, Aims, Metric, Seen};
    use ludus_gear::total::Shown;
    use ludus_gear::{Book, Catalog, Choices, Gear, Inventory, Role, RoleGuide, Sub};

    fn stats(list: &[(&str, f64)]) -> Stats {
        list.iter().map(|(s, v)| (s.to_string(), *v)).collect()
    }

    fn bases() -> Bases {
        let profile = GameProfile::parse(include_str!("../../../games/wuwa/profile.json")).unwrap();
        // Le principali che nessuna prova guarda.
        let other = |s: &ludus_gear::profile::SlotDef| (s.id.clone(), s.mains.iter().map(|m| (m.clone(), 20.0)).collect::<Stats>());
        let mut mains: BTreeMap<String, Stats> = profile.slots.iter().map(other).collect();
        let own = Base { base: stats(&[("atk", 774.0), ("crit_rate", 13.0), ("crit_dmg", 150.0)]), ..Default::default() };
        let slot = |s: &str, v: &[(&str, f64)]| (s.to_owned(), stats(v));
        for (slot, known) in [slot("cost4", &[("crit_rate", 22.0), ("crit_dmg", 44.0)]), slot("cost3", &[("spectro", 30.0)]), slot("cost1", &[("atk_pct", 18.0)])] {
            mains.entry(slot).or_default().extend(known);
        }
        Bases {
            rarity: 5,
            level: 90,
            scaled: [("atk".into(), "atk_pct".into())].into(),
            crit: Some(Crit { rate: "crit_rate".into(), dmg: "crit_dmg".into() }),
            roles: ["a", "b", "c"].map(|r| (r.to_owned(), own.clone())).into(),
            sets: [("S".into(), SetBase::default())].into(),
            mains,
            ..Default::default()
        }
    }

    /// Cinque pezzi che stanno insieme. `rate` = la loro Crit Rate, una per pezzo; zero = non ce l'hanno.
    fn five(by: Option<&str>, tag: &str, main: &str, level: u32, rate: [f64; 5]) -> Vec<Gear> {
        let posts = [("cost4", main), ("cost3", "spectro"), ("cost3", "spectro"), ("cost1", "atk_pct"), ("cost1", "atk_pct")];
        let one = |(n, (slot, main)): (usize, (&str, &str))| {
            let junk = [("def", 40.0), ("hp", 320.0), ("def_pct", 8.1), ("heavy", 6.4), ("skill", 6.4)];
            let subs = [("crit_rate", rate[n])].into_iter().filter(|s| s.1 > 0.0).chain(junk).take(if level > 0 { 5 } else { 0 });
            Gear {
                id: format!("{tag}{n}"), name: format!("{tag}{n}"), set: "S".into(), slot: slot.into(), rarity: 5, level, main: main.into(),
                subs: subs.map(|(s, v)| Sub { stat: s.into(), value: v }).collect(), locked: Some(false), discarded: Some(false), equipped_by: by.map(Into::into), pile: None,
            }
        };
        posts.into_iter().enumerate().map(one).collect()
    }

    /// Ann ha letto 73,7. Bea 13, con cinque pezzi nuovi liberi e uno finito. Di Cleo il totale è solo calcolato: 13.
    fn files(tag: &str) -> Files {
        let root = std::env::temp_dir().join(format!("ludus-aim-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let files = Files { games: root.join("games"), data: root.join("data") };
        std::fs::create_dir_all(&files.games).unwrap();
        std::fs::write(files.games.join("profile.json"), include_str!("../../../games/wuwa/profile.json")).unwrap();
        let guide = |role: &str| RoleGuide {
            role: role.into(),
            sets: vec!["S".into()],
            pieces: [("S".to_owned(), 5)].into(),
            mains: [("cost4", vec!["crit_rate", "crit_dmg"]), ("cost3", vec!["spectro"]), ("cost1", vec!["atk_pct"])].map(|(s, m)| (s.to_owned(), m.into_iter().map(String::from).collect())).into(),
            weights: stats(&[("crit_rate", 1.0), ("crit_dmg", 0.9), ("atk_pct", 0.7)]),
            ..Default::default()
        };
        let role = |id: &str, name: &str| Role { id: id.into(), name: name.into(), tracks: [("level".to_owned(), 90)].into(), weapon: None, filled: None };
        let (ann, bea) = (five(Some("a"), "ann", "crit_rate", 25, [7.5, 8.1, 8.7, 6.9, 7.5]), five(Some("b"), "bea", "crit_dmg", 25, [0.0; 5]));
        let ready = Gear { id: "ready".into(), name: "ready".into(), ..five(None, "x", "crit_rate", 25, [7.5; 5]).remove(0) };
        let total = |rate, dmg| Shown { total: stats(&[("atk", 1052.0), ("crit_rate", rate), ("crit_dmg", dmg)]), base: stats(&[("atk", 774.0)]) };
        let seen = |shown, worn: &[Gear]| Seen { read: 1, shown, computed: BTreeSet::new(), worn: worn.to_vec() };
        let totals: BTreeMap<_, _> = [("a", seen(total(73.7, 150.0), &ann)), ("b", seen(total(13.0, 194.0), &bea))].into();
        store::write(&files.data.join("totals.json"), &totals).unwrap();
        store::write(&files.data.join("catalog.json"), &Catalog { guides: ["a", "b", "c"].map(guide).into(), bases: Some(bases()), ..Default::default() }).unwrap();
        let gear = [ann, bea, five(Some("c"), "cleo", "crit_dmg", 25, [0.0; 5]), five(None, "new", "crit_dmg", 0, [0.0; 5]), vec![ready]].concat();
        let inventory = Inventory { roles: vec![role("a", "Ann"), role("b", "Bea"), role("c", "Cleo")], roles_complete: true, gear, ..Default::default() };
        store::save(&files.data.join("inventory.json"), &inventory).unwrap();
        files
    }

    /// I casi in cui rifare gli obiettivi dalla guida cambierebbe qualcosa: un massimo con fonte su una statistica di cui la guida ha anche un
    /// minimo, due limiti della stessa statistica lontani fra loro, una soglia di battaglia.
    fn with_thresholds(files: &Files) {
        let told = |role: &str, stat: &str, min: Option<f64>, max: Option<f64>, battle| serde_json::json!({"role": role, "stat": stat, "min": min, "max": max, "source": "sito", "battle": battle});
        let all = [
            told("a", "crit_rate", None, Some(80.0), false), told("a", "crit_dmg", Some(160.0), None, false),
            told("b", "crit_dmg", Some(120.0), None, false), told("b", "atk", None, Some(3000.0), false),
            told("c", "atk", Some(5000.0), None, true),
        ];
        store::write(&files.games.join("thresholds.json"), &serde_json::json!({ "thresholds": all })).unwrap();
        let mut catalog: Catalog = store::read(&files.data.join("catalog.json")).unwrap().unwrap();
        catalog.guides[1].floors = [("atk".to_owned(), 900.0)].into();
        store::write(&files.data.join("catalog.json"), &catalog).unwrap();
    }

    fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut out: Vec<_> = std::fs::read_dir(dir).unwrap().flat_map(|f| {
            let path = f.unwrap().path();
            if path.is_dir() { tree(&path) } else { vec![(path.clone(), std::fs::read(&path).unwrap())] }
        }).collect();
        out.sort();
        out
    }

    #[test]
    fn a_request_gets_its_verdict_and_nothing_is_written() {
        let files = files("ask");
        let root = files.data.parent().unwrap().to_owned();
        let before = tree(&root);
        let ask = |who: &str, asks: &[&str]| files.try_aim(who, asks).unwrap();
        for x in ["crit_rate>=50", "crit_rate>=70"] {
            assert!(ask("Ann", &[x]).contains("**ce l'hai già**: Crit. Rate 73.7%"), "{}", ask("Ann", &[x]));
        }
        assert!(ask("Ann", &["crit_rate>=70", "crit_dmg<=150"]).contains("ce l'hai già"));
        // 13 + 22 + 22 con due pezzi da 4, e cinque volte 10,5.
        assert!(ask("Ann", &["crit_rate>=150"]).contains("**impossibile**: nemmeno coi pezzi perfetti; al massimo Crit. Rate 109.5%"), "{}", ask("Ann", &["crit_rate>=150"]));
        assert!(ask("Ann", &["crit_rate>=105"]).contains("**quasi impossibile**"), "{}", ask("Ann", &["crit_rate>=105"]));
        // Coi due pezzi da 4 e i due da 1 che ha: 86,4. Basta che uno dei due nuovi da 1 dia Crit Rate, 5 volte su 13 l'uno: 62,1 %.
        let more = ask("Ann", &["crit_rate>=90"]);
        let chance: f64 = more.split("**potenziando**: riesce ").nth(1).and_then(|t| t.split('%').next()).unwrap().parse().unwrap();
        assert!((chance - 62.1).abs() < 5.0 && more.contains("in media con ") && more.contains("da potenziare: new3") && more.contains("da potenziare: new4"), "{more}");
        // Un pezzo finito: 13 + 22 + 7,5.
        let owned = ask("Bea", &["crit_rate>=42"]);
        assert!(owned.contains("**coi pezzi che hai**: Crit. Rate 42.5% con uno scambio") && owned.contains("via bea0") && owned.contains("entra ready"), "{owned}");
        // Chi attacca deve stare sopra 50; senza nessun pezzo resta 13.
        assert!(ask("Ann", &["crit_rate<=45"]).contains("**impossibile**: un altro obiettivo obbligatorio chiede il contrario"));
        assert!(ask("Ann", &["crit_dmg<=140"]).contains("**impossibile**: nemmeno coi pezzi perfetti; non meno di Crit. DMG 150.0%"), "{}", ask("Ann", &["crit_dmg<=140"]));
        // Due richieste che si escludono: resta com'è la prima scritta, poi l'altra, e ognuna col suo verdetto.
        let both = ask("Ann", &["crit_rate>=100", "crit_dmg>=300"]);
        assert!(both.contains("**impossibile**: Crit. Rate e Crit. DMG insieme non si possono avere; una per volta, al massimo"), "{both}");
        let near: Vec<&str> = both.lines().filter(|l| l.starts_with("  il più vicino: ")).collect();
        assert!(near.len() == 2 && near[0].contains("Crit. Rate almeno 100, ") && near[1].contains(", Crit. DMG almeno 300: ") && near.iter().all(|l| l.contains("**quasi impossibile**")), "{both}");
        // Ciò che è solo calcolato lo dice, e non si spende.
        let guess = ask("Cleo", &["crit_rate>=10"]);
        assert!(guess.contains("ce l'hai già") && guess.contains("**non certo**: il totale è calcolato"), "{guess}");
        assert!(ask("Ann", &["energy>=100"]).contains("**non lo so**"), "un totale che nessuno ha letto");
        assert_eq!(tree(&root), before);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Un obbligatorio dell'utente conta anche per le altre richieste; lo stesso come «se possibile» no.
    #[test]
    fn what_the_user_imposed_counts_and_a_wish_does_not() {
        let files = files("imposed");
        let damage = Bound { stat: "crit_dmg".into(), min: Some(180.0), max: None, origin: Origin::User, source: "io".into(), firm: false };
        let save = |bounds: &[Bound], wishes: &[Bound]| {
            let aim = Aim { bounds: bounds.to_vec(), wishes: wishes.to_vec(), sets: vec![], metric: Metric { scale: "atk".into(), crit_from: Some(100.0), bonus: Stats::new(), battle: 0.0 }, tie: None };
            store::write(&files.aims_path(), &Aims { min_gain: 1.0, roles: [("b".to_owned(), aim)].into() }).unwrap();
            files.try_aim("Bea", &["crit_rate>=42"]).unwrap()
        };
        let wish = save(&[], std::slice::from_ref(&damage));
        assert!(wish.contains("coi pezzi che hai") && wish.contains("  se possibile: Crit. DMG almeno 180 no\n"), "{wish}");
        let kept = save(&[damage], &[]);
        assert!(!kept.contains("coi pezzi che hai"), "scambiando, il danno critico scende a 150: {kept}");
        std::fs::remove_file(files.aims_path()).unwrap();
        // Il pezzo che basterebbe è imposto a un altro.
        let bag = store::load(&files.data.join("inventory.json")).unwrap().unwrap();
        let ready = bag.gear.iter().find(|g| g.id == "ready").unwrap();
        let (mut book, mut next) = (Book::default(), Choices::default());
        next.set_aim("c", "", AimValue::Gear(vec![Pin::of(ready)]), None).unwrap();
        book.commit(next);
        book.save(&files.data.join("choices.json")).unwrap();
        let other = files.try_aim("Bea", &["crit_rate>=42"]).unwrap();
        assert!(!other.contains("ready"), "{other}");
        std::fs::remove_dir_all(files.data.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_report_has_a_verdict_for_every_mandatory_aim() {
        let files = files("report");
        let text = files.report(&[]).unwrap();
        let lines: Vec<&str> = text.lines().filter(|l| l.starts_with("- verdetto su Crit. Rate almeno 50.05: ")).collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert_eq!(lines.iter().filter(|l| l.ends_with("**ce l'hai già**: Crit. Rate 73.7%")).count(), 1, "{lines:?}");
        assert!(!text.contains("non ancora calcolato") && text.contains(RULE));
        std::fs::remove_dir_all(files.data.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_typo_is_an_error_and_never_another_request() {
        let profile = GameProfile::parse(include_str!("../../../games/wuwa/profile.json")).unwrap();
        let read = |asks: &[&str]| wanted(&profile, &bases(), asks).map(|all| all.into_iter().map(|b| (b.stat, b.min, b.max)).collect::<Vec<_>>());
        assert_eq!(read(&["crit_rate>=70"]), Ok(vec![("crit_rate".into(), Some(70.0), None)]));
        assert_eq!(read(&["crit_rate <= 70.5"]), Ok(vec![("crit_rate".into(), None, Some(70.5))]));
        assert_eq!(read(&["crit_rate>=60", "atk>=2000", "crit_rate<=70"]), Ok(vec![("crit_rate".into(), Some(60.0), Some(70.0)), ("atk".into(), Some(2000.0), None)]), "l'ordine è l'importanza");
        for bad in [
            &["crit_rate"][..], &["crit_rate>70"], &["crit_rate=70"], &["crit_rate=>70"], &["crit_rate==70"], &["crit_rat>=70"], &["Crit_rate>=70"], &[">=70"], &["crit_rate>="], &["crit_rate>=7O"],
            &["crit_rate>=70%"], &["crit_rate>=70,5"], &["crit_rate>=-70"], &["crit_rate>=nan"], &["crit_rate>=inf"], &["crit_rate>=1e3"], &["crit_rate>=>=70"], &["crit_rate>=70", "crit_rate>=80"],
            &["crit_rate>=80", "crit_rate<=70"], &["crit_rate>=70", "crit_dmg"], &["atk_pct>=20"],
        ] {
            assert!(read(bad).is_err(), "{bad:?}");
        }
        assert!(read(&["atk_pct>=20"]).unwrap_err().contains("si chiede «atk»"));
        let files = files("typo");
        assert!(files.try_aim("Anna", &["crit_rate>=70"]).unwrap_err().contains("non è fra i personaggi"));
        std::fs::remove_dir_all(files.data.parent().unwrap()).unwrap();
    }

    fn choose(files: &Files, edit: impl FnOnce(&mut Choices)) {
        let (mut book, mut next) = (Book::default(), Choices::default());
        edit(&mut next);
        book.commit(next);
        book.save(&files.data.join("choices.json")).unwrap();
    }

    /// La parte del rapporto su un personaggio.
    fn about(files: &Files, name: &str) -> String {
        let text = files.report(&[]).unwrap();
        let start = text.find(&format!("### {name}\n")).unwrap_or_else(|| panic!("{name} manca: {text}"));
        let end = text[start + 3..].find("\n### ").map_or(text.len(), |n| start + 3 + n);
        text[start..end].to_owned()
    }

    /// Il rapporto consiglia a Bea uno scambio gratuito.
    fn advised(files: &Files) -> bool {
        files.report(&[]).unwrap().contains("- **Bea** (totale letto): +")
    }

    fn floor(stat: &str, min: Option<f64>) -> Value {
        Value::Floor(stat.into(), min)
    }

    /// Il testo è quello che il programma scriveva sugli stessi dati prima di guardare le scelte (69e1949), più «Da farmare» coi tentativi (O30, O32)
    /// e «calcolato, non letto» accanto a un totale che non viene dallo schermo (O3).
    #[test]
    fn without_choices_the_report_is_the_one_of_before_line_by_line() {
        let files = files("same");
        with_thresholds(&files);
        let before = include_str!("../tests/fixtures/report_without_choices.md");
        let now = files.report(&[]).unwrap();
        for (n, (a, b)) in before.lines().zip(now.lines()).enumerate() {
            assert_eq!(a, b, "riga {}", n + 1);
        }
        assert_eq!(before, now);
        // Una scelta che non è un obiettivo non cambia niente.
        choose(&files, |c| c.set("a", "", Value::Weapons(vec!["w".into()]), None).unwrap());
        assert_eq!(files.report(&[]).unwrap(), before);
        std::fs::remove_dir_all(files.data.parent().unwrap()).unwrap();
    }

    /// Lo scambio di Bea rende l'8,0 %.
    #[test]
    fn a_swap_below_the_gain_the_user_wants_is_not_advised() {
        let files = files("gain");
        with_thresholds(&files);
        let told = |least| {
            choose(&files, |c| c.min_gain = Some(least));
            (advised(&files), files.report(&[]).unwrap().contains(&format!("Migliorare vuol dire almeno {least}% in più")))
        };
        assert_eq!(told(5.0), (true, true));
        assert_eq!(told(9.0), (false, true));
        std::fs::remove_dir_all(files.data.parent().unwrap()).unwrap();
    }

    /// `aims.json` non c'è: il minimo sta solo in `choices.json`, e la guida ne ha uno più basso sulla stessa statistica.
    #[test]
    fn a_minimum_of_the_user_counts_without_written_aims() {
        let files = files("floor");
        with_thresholds(&files);
        let ask = || files.try_aim("Bea", &["crit_rate>=42"]).unwrap();
        assert!(ask().contains("coi pezzi che hai"), "{}", ask());
        let before = about(&files, "Bea");
        assert!(advised(&files) && !before.contains("manca oggi: Crit. DMG"), "{before}");
        choose(&files, |c| c.set("b", "", floor("crit_dmg", Some(200.0)), None).unwrap());
        assert!(!ask().contains("coi pezzi che hai"), "scambiando, il danno critico scende a 150: {}", ask());
        let after = about(&files, "Bea");
        assert!(after.contains("manca oggi: Crit. DMG 194.0% (obiettivo almeno 200; fonte: tuo)") && !advised(&files), "{after}");
        assert!(after.contains("verdetto su Crit. DMG almeno 200") && !after.contains("almeno 120"), "{after}");
        // Lo stesso numero come «se possibile» non impone niente.
        choose(&files, |c| c.set_aim("b", "", AimValue::Wish("crit_dmg".into(), Some(Range { min: Some(200.0), max: None })), None).unwrap());
        assert!(ask().contains("coi pezzi che hai"));
        assert!(about(&files, "Bea") == before && advised(&files));
        // Un massimo scelto è obbligatorio anche lui.
        choose(&files, |c| c.set_aim("b", "", AimValue::Cap("crit_dmg".into(), Some(190.0)), None).unwrap());
        assert!(about(&files, "Bea").contains("manca oggi: Crit. DMG 194.0% (obiettivo al più 190; fonte: tuo)"));
        std::fs::remove_dir_all(files.data.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_minimum_the_user_removed_does_not_come_back() {
        let files = files("removed");
        with_thresholds(&files);
        let ask = || files.try_aim("Ann", &["crit_rate<=45"]).unwrap();
        assert!(ask().contains("un altro obiettivo obbligatorio chiede il contrario"), "{}", ask());
        assert!(about(&files, "Ann").contains("Crit. Rate almeno 50.05") && about(&files, "Cleo").contains("solo indicativo: atk almeno 5000"));
        choose(&files, |c| {
            for (role, stat) in [("a", "crit_rate"), ("a", "crit_dmg"), ("b", "crit_dmg"), ("c", "atk")] {
                c.set(role, "", floor(stat, None), Some(&RoleGuide { floors: [(stat.to_owned(), 1.0)].into(), ..Default::default() })).unwrap();
            }
        });
        assert!(!ask().contains("chiede il contrario"), "{}", ask());
        let ann = about(&files, "Ann");
        assert!(!ann.contains("almeno 50.05") && !ann.contains("almeno 160") && ann.contains("Crit. Rate al più 80"), "il massimo della fonte resta: {ann}");
        // Il minimo di attacco della guida non c'era, perché una fonte dà già un limite: non entra per un'altra scelta.
        assert!(!about(&files, "Bea").contains("almeno 900") && !about(&files, "Bea").contains("almeno 120"), "{}", about(&files, "Bea"));
        assert!(!about(&files, "Cleo").contains("almeno 5000"), "{}", about(&files, "Cleo"));
        std::fs::remove_dir_all(files.data.parent().unwrap()).unwrap();
    }

    /// Bea ha intero il set della guida, due pezzi di S e tre di T. Il pezzo che la porterebbe a 42 romperebbe T.
    #[test]
    fn a_whole_set_stays_unless_the_user_chose_the_sets() {
        let files = files("whole");
        let mut inventory = store::load(&files.data.join("inventory.json")).unwrap().unwrap();
        inventory.gear.iter_mut().filter(|g| ["bea0", "bea1", "bea3"].contains(&g.id.as_str())).for_each(|g| g.set = "T".into());
        store::save(&files.data.join("inventory.json"), &inventory).unwrap();
        let mut totals: BTreeMap<String, Seen> = store::read(&files.data.join("totals.json")).unwrap().unwrap();
        totals.get_mut("b").unwrap().worn = inventory.gear.iter().filter(|g| g.equipped_by.as_deref() == Some("b")).cloned().collect();
        store::write(&files.data.join("totals.json"), &totals).unwrap();
        let mut catalog: Catalog = store::read(&files.data.join("catalog.json")).unwrap().unwrap();
        catalog.guides[1].pieces = [("S".to_owned(), 2), ("T".to_owned(), 3)].into();
        catalog.bases.as_mut().unwrap().sets.insert("T".into(), SetBase::default());
        store::write(&files.data.join("catalog.json"), &catalog).unwrap();
        let swaps = || (files.try_aim("Bea", &["crit_rate>=42"]).unwrap().contains("coi pezzi che hai"), advised(&files));
        assert_eq!(swaps(), (false, false));
        choose(&files, |c| c.set("b", "", floor("crit_dmg", Some(100.0)), None).unwrap());
        assert_eq!(swaps(), (false, false), "ha scelto solo un minimo");
        choose(&files, |c| c.set("b", "", Value::Pieces("S".into(), 1), None).unwrap());
        assert_eq!(swaps(), (true, true), "ha scelto lui quanti pezzi");
        std::fs::remove_dir_all(files.data.parent().unwrap()).unwrap();
    }

    /// La guida preferisce T e ammette S, che Bea ha intero. Cinque pezzi liberi di T la porterebbero a 72,5.
    #[test]
    fn a_whole_set_of_the_guide_is_not_traded_for_the_preferred_one() {
        let files = files("traded");
        let mut inventory = store::load(&files.data.join("inventory.json")).unwrap().unwrap();
        inventory.gear.retain(|g| g.id != "ready");
        inventory.gear.extend(five(None, "tee", "crit_rate", 25, [7.5; 5]).into_iter().map(|g| Gear { set: "T".into(), ..g }));
        store::save(&files.data.join("inventory.json"), &inventory).unwrap();
        let mut catalog: Catalog = store::read(&files.data.join("catalog.json")).unwrap().unwrap();
        (catalog.guides[1].sets, catalog.guides[1].pieces) = (vec!["T".into(), "S".into()], BTreeMap::new());
        catalog.bases.as_mut().unwrap().sets.insert("T".into(), SetBase::default());
        store::write(&files.data.join("catalog.json"), &catalog).unwrap();
        let swaps = || (files.try_aim("Bea", &["crit_rate>=42"]).unwrap().contains("coi pezzi che hai"), advised(&files));
        choose(&files, |c| c.set("b", "", floor("crit_dmg", Some(100.0)), None).unwrap());
        assert_eq!(swaps(), (false, false), "ha scelto solo un minimo");
        choose(&files, |c| c.set("b", "", Value::Sets(vec!["T".into()]), None).unwrap());
        assert_eq!(swaps(), (true, true), "ha scelto lui il set");
        std::fs::remove_dir_all(files.data.parent().unwrap()).unwrap();
    }

    /// Chi è in `aims.json` parte da lì, gli altri dalla guida, e le scelte valgono per tutti. Un file illeggibile non è «manca».
    #[test]
    fn written_aims_are_only_the_start_and_an_unreadable_file_is_an_error() {
        let files = files("start");
        let bound = Bound { stat: "crit_dmg".into(), min: Some(170.0), max: None, origin: Origin::Guide, source: "scritto".into(), firm: false };
        let aim = Aim { bounds: vec![bound], wishes: vec![], sets: vec![], metric: Metric { scale: "atk".into(), crit_from: Some(100.0), bonus: Stats::new(), battle: 0.0 }, tie: None };
        store::write(&files.aims_path(), &Aims { min_gain: 1.0, roles: [("b".to_owned(), aim)].into() }).unwrap();
        let bea = about(&files, "Bea");
        assert!(bea.contains("verdetto su Crit. DMG almeno 170") && !bea.contains("almeno 50.05"), "{bea}");
        assert!(about(&files, "Ann").contains("verdetto su Crit. Rate almeno 50.05"));
        choose(&files, |c| ["a", "b"].iter().for_each(|r| c.set(r, "", floor("crit_dmg", Some(180.0)), None).unwrap()));
        for name in ["Ann", "Bea"] {
            assert!(about(&files, name).contains("verdetto su Crit. DMG almeno 180") && !about(&files, name).contains("almeno 170"), "{}", about(&files, name));
        }
        std::fs::write(files.aims_path(), "{").unwrap();
        assert!(files.report(&[]).is_err() && files.try_aim("Ann", &["crit_rate>=42"]).is_err());
        std::fs::remove_dir_all(files.data.parent().unwrap()).unwrap();
    }
}
