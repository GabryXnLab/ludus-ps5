//! Livellare un pezzo solo, scelto sul totale del personaggio: si mostra con un codice in `lift.json`, si prova senza spendere, si
//! esegue. I tetti li dice chi approva, e uno che non basta nel caso peggiore si rifiuta prima: fermarsi a metà spreca la spesa.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use ludus_gear::cost::Cost;
use ludus_gear::improve::Order;
use ludus_gear::lift::{worst, Single};
use ludus_gear::raise::{End, Journal};
use ludus_gear::swaps::{Aims, Seen, Table};
use ludus_gear::upgrade::Limits;
use ludus_gear::store;
use serde::{Deserialize, Serialize};

use crate::files::{json, text};
use crate::several::{code, named};
use crate::swaps::role;
use crate::{unsettled, Files, ForgeScreens, Start};

/// Sotto questa probabilità di riuscire il pezzo si abbandona, anche a metà.
const MIN_CHANCE: f64 = 0.15;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Saved {
    code: String,
    order: Order,
    /// Partito davvero: da qui vale solo il suo registro, perché dentro c'è ciò che ha speso.
    begun: bool,
}

/// `<nome> [pezzo] [--tetto risorsa=N]…`. Un refuso non è un tetto.
fn asked<'a>(words: &[&'a str]) -> Option<(&'a str, Option<&'a str>, Cost)> {
    let (mut names, mut caps, mut words) = (Vec::new(), Cost::new(), words.iter());
    while let Some(word) = words.next() {
        match *word {
            "--tetto" => {
                let (what, most) = words.next()?.split_once('=')?;
                caps.insert(what.to_owned(), most.parse().ok()?);
            }
            w if w.starts_with('-') => return None,
            name => names.push(name),
        }
    }
    match names[..] {
        [name] => Some((name, None, caps)),
        [name, piece] => Some((name, Some(piece), caps)),
        _ => None,
    }
}

impl Files {
    fn lift_path(&self) -> PathBuf {
        self.data.join("lift.json")
    }

    /// Il livellamento di un pezzo (il migliore, o quello nominato), coi tetti detti. Non tocca il gioco.
    pub fn plan_lift(&self, words: &[&str]) -> Result<String, String> {
        let (name, piece, caps) = asked(words).ok_or("uso: ludus-tour <gioco> --livella <nome> [pezzo] --tetto risorsa=N…")?;
        let profile = self.profile()?;
        let forge = ForgeScreens::parse(&text(&self.games.join("forge.json"))?)?;
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun pezzo letto: prima serve una lettura")?;
        let catalog = self.settled_catalog(&profile, &inventory)?;
        let bases = catalog.bases.as_ref().ok_or("il catalogo non ha le basi del gioco")?;
        let (aims, seen): (Aims, BTreeMap<String, Seen>) = (self.aims(&profile, &catalog)?, json(&self.data.join("totals.json"))?);
        if let Some(journal) = self.journal()?.filter(|j| unsettled(j) || !j.order.dry && j.open()) {
            return Err(format!("l'ordine di prima su {} è rimasto a metà: va ripreso, o chiuso", named(&inventory, &journal.order.role)));
        }
        let role = role(&inventory, name)?;
        let table = Table { profile: &profile, bases, guides: &catalog.guides, inventory: &inventory, aims: &aims, seen: &seen, exact: &ludus_gear::pins::imposed(&catalog.guides, &inventory.gear) };
        let swap = table.all(std::slice::from_ref(&role)).remove(0).1?;
        if !swap.moves.is_empty() {
            return Err(format!("{name}: prima i suoi scambi gratuiti ({:+.1}%, `--scambi`), poi si livella", swap.gain));
        }
        let lifts = table.lifts(&role, &swap)?;
        let lift = lifts.iter().find(|l| piece.is_none_or(|p| p == l.gear)).ok_or_else(|| format!("{name}: {} non può migliorarlo", piece.unwrap_or("nessun pezzo")))?;
        if lift.chance < MIN_CHANCE {
            return Err(format!("{name}: riesce solo nel {:.0}% dei casi, sotto il {:.0}% non si comincia", 100.0 * lift.chance, 100.0 * MIN_CHANCE));
        }
        let find = |id: &str| inventory.gear.iter().find(|g| g.id == id).ok_or_else(|| format!("il pezzo «{id}» non c'è"));
        let (gear, old) = (find(&lift.gear)?, find(&lift.replaces)?);
        let rarity = profile.rarity(gear.rarity).ok_or("rarità sconosciuta")?;
        let whole = forge.whole().ok_or("non ancora registrato: quanto vale il materiale più grande")?;
        let most = worst(rarity, &lift.cost, gear.level, &whole);
        let amount = |cost: &Cost| cost.iter().map(|(k, v)| format!("{} {v}", profile.label(k))).collect::<Vec<_>>().join(", ");
        let about = format!(
            "{name}: livella {} {} [{} {}] +{}, al posto di {} {}\n   riesce nel {:.0}% dei casi, e allora {:+.1}%; si abbandona sotto il {:.0}%\n   costo {}; coi materiali interi fino a {}",
            gear.id, gear.name, gear.slot, gear.main, gear.level, old.id, old.name, 100.0 * lift.chance, lift.gain, 100.0 * MIN_CHANCE, amount(&lift.cost), amount(&most)
        );
        if let Some(what) = caps.keys().find(|k| !most.contains_key(*k)) {
            return Err(format!("{about}\n«{what}» non è una risorsa che questo pezzo chiede: {}", most.keys().cloned().collect::<Vec<_>>().join(", ")));
        }
        let low: Vec<String> = most.iter().filter(|(k, v)| caps.get(*k).is_none_or(|c| c < *v)).map(|(k, v)| format!("--tetto {k}={v}")).collect();
        if !low.is_empty() {
            return Err(format!("{about}\nIl tetto manca o può fermarlo a metà, non salvo niente. Basterebbe: {}", low.join(" ")));
        }
        let guide = catalog.guides.iter().find(|g| g.role == role).ok_or("manca la sua guida")?;
        let order = Order {
            game: profile.id.clone(),
            role: role.clone(),
            mode: guide.mode.clone(),
            posts: Vec::new(),
            limits: Limits { budget: caps.clone(), max_pieces: 1, min_chance: MIN_CHANCE, ..Default::default() },
            takes: Vec::new(),
            only: Some(BTreeSet::from([gear.id.clone()])),
            dry: false,
            wear: None,
            lift: Some(Single { gear: gear.id.clone(), aim: aims.roles[&role].clone(), min_gain: aims.min_gain, seen: seen[&role].clone() }),
        };
        let code = code(std::slice::from_ref(&order));
        store::write(&self.lift_path(), &Saved { code: code.clone(), order, begun: false })?;
        Ok(format!("{about}\n   tetto {}\nCodice di questo livellamento: {code}", amount(&caps)))
    }

    /// Esegue, riprende o prova senza spendere (`dry`) proprio il livellamento mostrato con quel codice.
    pub fn run_lift(&self, asked: &str, dry: bool, emit: &mut dyn FnMut(&Journal)) -> Result<String, String> {
        let mut plan: Saved = store::read(&self.lift_path())?.ok_or("nessun livellamento salvato")?;
        if plan.code != asked || code(std::slice::from_ref(&plan.order)) != asked {
            return Err(format!("il livellamento salvato non è «{asked}»: va mostrato di nuovo"));
        }
        let order = Order { dry, ..plan.order.clone() };
        let start = match self.journal()? {
            Some(j) if dry && !j.order.dry && j.open() => return Err("c'è un ordine vero ancora aperto: prima va finito o chiuso".into()),
            Some(j) if !dry && j.order == order && j.open() => Start::Resume,
            _ if !dry && plan.begun => return Err("questo livellamento è già finito, o il suo registro non c'è più: serve un piano nuovo".into()),
            _ => Start::New(order.clone()),
        };
        self.clear_stop()?;
        if !dry && !plan.begun {
            crate::improve::allowed(&order)?;
            plan.begun = true;
            store::write(&self.lift_path(), &plan)?;
        }
        let profile = self.profile()?;
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun pezzo letto")?;
        let catalog = self.settled_catalog(&profile, &inventory)?;
        let done = self.improve_live(start, catalog.guides, &|| self.stop_path().exists(), &mut |journal, _| emit(journal))?;
        let name = named(&done.inventory, &order.role);
        let spent = format!("speso {:?}", done.journal.spent);
        match (&done.end, &done.journal.then) {
            (End::Stopped, _) => Ok(format!("{name}: fermato su richiesta, {spent}; lo stesso comando riprende")),
            (End::Doubt(why), _) => Err(format!("{name}: qualcosa non torna, mi fermo, {spent}: {why}")),
            _ if done.left.is_some() => Err(format!("{name}: {spent}, ma non sono tornato indietro o non ho riletto: {}", done.left.unwrap_or_default())),
            _ if dry => Ok(format!("{name}: prova finita, non ho speso niente; il primo passo chiederebbe {:?}", done.journal.would.first().map(|w| &w.cost))),
            (End::Limit, _) => Err(format!("{name}: il tetto l'ha fermato a metà, {spent}")),
            (End::NoMaterials, _) => Err(format!("{name}: nel gioco non ci sono più materiali, {spent}")),
            (End::Finished, None) => Ok(format!("{name}: abbandonato, non poteva più riuscire abbastanza spesso; {spent}, e resta vestito com'era")),
            (End::Finished, Some(then)) => {
                let wrong = self.confirm(&profile, &order.role, then, &done)?;
                if wrong.is_empty() { Ok(format!("{name}: riuscito e messo, il totale è quello calcolato; {spent}")) } else { Err(format!("{name}: messo, {spent}, ma il totale non torna: {}", wrong.join("; "))) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typo_is_never_a_limit() {
        let caps = Cost::from([("exp".to_owned(), 5)]);
        assert_eq!(asked(&["Ann", "--tetto", "exp=5"]), Some(("Ann", None, caps.clone())));
        assert_eq!(asked(&["Ann", "g#1", "--tetto", "exp=5"]), Some(("Ann", Some("g#1"), caps)));
        for bad in [&["--tetto", "exp=5"][..], &["Ann", "--teto", "exp=5"], &["Ann", "--tetto", "exp"], &["Ann", "--tetto", "exp=x"], &["Ann", "a", "b"]] {
            assert_eq!(asked(bad), None, "{bad:?}");
        }
    }

    /// Codice sbagliato, file cambiato a mano, già partito, o una spesa non ancora permessa: ci si ferma prima di toccare il gioco.
    #[test]
    fn only_the_shown_lift_runs_once_and_spending_is_still_refused() {
        let dir = std::env::temp_dir().join(format!("ludus-lift-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files = Files { games: dir.clone(), data: dir.clone() };
        let run = |code: &str, dry| files.run_lift(code, dry, &mut |_| {}).unwrap_err();
        assert!(run("x", false).contains("nessun livellamento"));
        let limits = Limits { budget: Cost::from([("exp".into(), 5)]), max_pieces: 1, min_chance: MIN_CHANCE, ..Default::default() };
        let single: Single = serde_json::from_value(serde_json::json!({
            "gear": "g", "min_gain": 1.0, "aim": {"bounds": [], "sets": [], "metric": {"scale": "atk"}},
            "seen": {"read": 1, "shown": {"total": {"atk": 2_224.123_456_789_012_3}, "base": {}}, "worn": []}
        })).unwrap();
        let order = Order { game: "g".into(), role: "r".into(), mode: String::new(), posts: vec![], limits, takes: vec![], only: None, dry: false, wear: None, lift: Some(single) };
        let shown = code(std::slice::from_ref(&order));
        let mut saved = Saved { code: shown.clone(), order: order.clone(), begun: false };
        let write = |saved: &Saved| store::write(&files.lift_path(), saved).unwrap();
        write(&saved);
        assert!(run("00000000", false).contains("mostrato di nuovo"));
        assert!(run(&shown, false).contains("non ancora disponibile"));
        assert_eq!(store::read::<Saved>(&files.lift_path()).unwrap().unwrap(), saved, "rifiutato prima di partire");
        // Una prova metterebbe via il registro di una spesa a metà.
        store::write(&dir.join("improve.json"), &Journal::new(order, 0.0)).unwrap();
        assert!(run(&shown, true).contains("ancora aperto"));
        std::fs::remove_file(dir.join("improve.json")).unwrap();
        saved.begun = true;
        write(&saved);
        assert!(run(&shown, false).contains("serve un piano nuovo"));
        saved.order.limits.budget.insert("exp".into(), 500);
        write(&saved);
        assert!(run(&shown, false).contains("mostrato di nuovo"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
