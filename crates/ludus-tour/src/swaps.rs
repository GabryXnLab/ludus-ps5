//! Gli scambi sul totale del personaggio da riga di comando: si mostrano, si salvano con un codice in `swaps.json`, e si esegue un
//! personaggio per volta. Dopo ognuno si rilegge il totale: se non è quello calcolato, di quel piano non si esegue altro.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use ludus_gear::goal::Stats;
use ludus_gear::improve::Order;
use ludus_gear::pins::imposed;
use ludus_gear::raise::{End, Journal};
use ludus_gear::swaps::{differences, Aim, Aims, Seen, Swap, Table};
use ludus_gear::{read, store, Book, Catalog, GameProfile, Gear, Inventory};
use serde::{Deserialize, Serialize};

use crate::files::json;
use crate::several::{code, named};
use crate::{unsettled, Carried, Files, Start};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Saved {
    code: String,
    orders: Vec<Order>,
    /// I personaggi già fatti e col totale confermato.
    done: BTreeSet<String>,
    /// Perché di questo piano non si esegue altro.
    halted: Option<String>,
}

impl Files {
    fn swaps_path(&self) -> PathBuf {
        self.data.join("swaps.json")
    }

    fn totals_path(&self) -> PathBuf {
        self.data.join("totals.json")
    }

    pub(crate) fn aims_path(&self) -> PathBuf {
        self.data.join("aims.json")
    }

    /// Gli obiettivi di partenza scritti, per personaggio. Il file può mancare; uno illeggibile è un errore.
    pub(crate) fn start_aims(&self) -> Result<BTreeMap<String, Aim>, String> {
        Ok(store::read::<Aims>(&self.aims_path())?.map_or_else(BTreeMap::new, |a| a.roles))
    }

    /// Gli obiettivi dopo le scelte dell'utente.
    pub(crate) fn aims(&self, profile: &GameProfile, catalog: &Catalog) -> Result<Aims, String> {
        Ok(self.choices()?.aims(&json(&self.aims_path())?, &catalog.guides, profile.pieces))
    }

    /// Porta in `choices.json` gli obiettivi dell'utente scritti in `aims.json`. È un passo solo, e si annulla dalla finestra.
    pub fn adopt_aims(&self) -> Result<String, String> {
        let path = self.data.join("choices.json");
        let mut book = Book::load(&path)?.unwrap_or_default();
        let mut next = book.now.clone();
        let roles = next.adopt(&json(&self.aims_path())?);
        if !book.commit(next) {
            return Ok("nessun obiettivo da portare: sono già fra le scelte".into());
        }
        book.save(&path)?;
        Ok(format!("obiettivi portati fra le scelte per {}: un minimo può cambiare anche le etichette dei pezzi", roles.join(", ")))
    }

    /// Calcola gli scambi, li salva e li racconta. Non tocca il gioco. `nome=id,id…` = proprio quei pezzi, per un sì già dato. Senza
    /// nomi, tutti quelli ordinati nelle scelte.
    pub fn plan_swaps(&self, names: &[&str]) -> Result<String, String> {
        let profile = self.profile()?;
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun pezzo letto: prima serve una lettura")?;
        let catalog = self.settled_catalog(&profile, &inventory)?;
        let bases = catalog.bases.as_ref().ok_or("il catalogo non ha le basi del gioco")?;
        let (aims, seen): (Aims, BTreeMap<String, Seen>) = (self.aims(&profile, &catalog)?, json(&self.totals_path())?);
        if let Some(journal) = self.journal()?.filter(unsettled) {
            return Err(format!("l'ordine di prima su {} è rimasto a metà: va ripreso, o chiuso", named(&inventory, &journal.order.role)));
        }
        let choices = self.choices()?;
        let (mut roles, mut exact) = (Vec::new(), imposed(&catalog.guides, &inventory.gear));
        if names.is_empty() {
            roles.extend(choices.role_order.iter().filter(|r| aims.roles.contains_key(*r)).cloned());
            if roles.is_empty() {
                return Err("nessun nome, e fra le scelte non c'è un ordine dei personaggi".into());
            }
        }
        for name in names {
            let (name, only) = name.split_once('=').map_or((*name, None), |(name, ids)| (name, Some(ids)));
            let role = role(&inventory, name)?;
            exact.extend(only.map(|ids| (role.clone(), ids.split(',').map(str::to_owned).collect())));
            roles.push(role);
        }
        let table = Table { profile: &profile, bases, guides: &catalog.guides, inventory: &inventory, aims: &aims, seen: &seen, exact: &exact };
        let (mut out, mut orders) = (String::new(), Vec::new());
        for (role, swap) in table.all(&roles) {
            let name = named(&inventory, &role);
            match swap {
                Err(why) => drop(writeln!(out, "{name}: niente da proporre, {why}")),
                Ok(swap) => {
                    tell(&mut out, &name, &swap, &inventory, &seen[&role].computed);
                    orders.extend(table.order(&role, &swap));
                }
            }
        }
        let code = code(&orders);
        store::write(&self.swaps_path(), &Saved { code: code.clone(), orders, done: BTreeSet::new(), halted: None })?;
        Ok(format!("{out}\nCodice di questi scambi: {code}"))
    }

    /// I livellamenti che converrebbero a ognuno, i primi tre, partendo dai suoi scambi gratuiti. Non tocca il gioco e non salva.
    pub fn tell_lifts(&self, names: &[&str]) -> Result<String, String> {
        let profile = self.profile()?;
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun pezzo letto: prima serve una lettura")?;
        let catalog = self.settled_catalog(&profile, &inventory)?;
        let bases = catalog.bases.as_ref().ok_or("il catalogo non ha le basi del gioco")?;
        let (aims, seen): (Aims, BTreeMap<String, Seen>) = (self.aims(&profile, &catalog)?, json(&self.totals_path())?);
        let exact = imposed(&catalog.guides, &inventory.gear);
        let roles = names.iter().map(|n| role(&inventory, n)).collect::<Result<Vec<_>, _>>()?;
        let table = Table { profile: &profile, bases, guides: &catalog.guides, inventory: &inventory, aims: &aims, seen: &seen, exact: &exact };
        let piece = |id: &String| inventory.gear.iter().find(|g| g.id == *id).map_or(id.clone(), |g| format!("{} {} [{} {}]{}", g.id, g.name, g.slot, g.main, if g.locked == Some(true) { " bloccato" } else { "" }));
        let mut out = String::new();
        for (role, swap) in table.all(&roles) {
            let name = named(&inventory, &role);
            let lifts = swap.and_then(|swap| table.lifts(&role, &swap));
            match lifts {
                Err(why) => drop(writeln!(out, "{name}: niente da livellare, {why}")),
                Ok(all) if all.is_empty() => drop(writeln!(out, "{name}: nessun pezzo può migliorarlo")),
                Ok(all) => for l in all.iter().take(3) {
                    let _ = writeln!(out, "{name}: riesce {:.0}%, se riesce {:+.1}%, in media {:+.2}%  {} al posto di {}", 100.0 * l.chance, l.gain, l.mean(), piece(&l.gear), piece(&l.replaces));
                },
            }
        }
        Ok(out.trim_end().into())
    }

    /// Fa gli scambi di un personaggio solo, proprio quelli mostrati con quel codice.
    pub fn run_swap(&self, asked: &str, name: &str, emit: &mut dyn FnMut(&Journal)) -> Result<String, String> {
        let mut plan: Saved = store::read(&self.swaps_path())?.ok_or("nessuno scambio salvato")?;
        if plan.code != asked || code(&plan.orders) != asked {
            return Err(format!("gli scambi salvati non sono «{asked}»: vanno mostrati di nuovo"));
        }
        if let Some(why) = &plan.halted {
            return Err(format!("questi scambi si sono fermati ({why}): serve un piano nuovo"));
        }
        let profile = self.profile()?;
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun pezzo letto")?;
        let role = role(&inventory, name)?;
        let order = plan.orders.iter().find(|o| o.role == role).filter(|_| !plan.done.contains(&role)).cloned();
        let order = order.ok_or_else(|| format!("«{name}» non ha scambi da fare in questo piano"))?;
        let then = order.wear.as_ref().ok_or("quest'ordine non è di soli scambi")?.then.clone();
        let start = match self.journal()? {
            Some(j) if j.order == order && j.open() => Start::Resume,
            _ => Start::New(order),
        };
        self.clear_stop()?;
        let catalog = self.settled_catalog(&profile, &inventory)?;
        let done = self.improve_live(start, catalog.guides, &|| self.stop_path().exists(), &mut |journal, _| emit(journal))?;
        let wrong = match (&done.end, &done.left) {
            (End::Stopped, _) => return Ok(format!("{name}: fermato su richiesta; lo stesso comando riprende")),
            (End::Finished, None) => self.confirm(&profile, &role, &then, &done)?,
            (End::Finished, Some(left)) => vec![format!("gli scambi sono fatti, ma non ho riletto: {left}")],
            (end, _) => vec![format!("{end:?}")],
        };
        if !wrong.is_empty() {
            plan.halted = Some(wrong.join("; "));
            store::write(&self.swaps_path(), &plan)?;
            return Err(format!("{name}: qualcosa non torna, mi fermo: {}", wrong.join("; ")));
        }
        plan.done.insert(role);
        store::write(&self.swaps_path(), &plan)?;
        Ok(format!("{name}: fatto, il gioco mostra {} come calcolato", stats(&done.total.unwrap_or_default(), &BTreeSet::new())))
    }

    /// Il totale riletto dopo uno scambio contro quello calcolato: se coincide diventa quello da cui si riparte, altrimenti dice dove no.
    pub(crate) fn confirm(&self, profile: &GameProfile, role: &str, then: &Stats, done: &Carried) -> Result<Vec<String>, String> {
        let mut totals: BTreeMap<String, Seen> = json(&self.totals_path())?;
        let seen = totals.get_mut(role).ok_or("il suo totale non è mai stato letto")?;
        let got = done.total.clone().unwrap_or_default();
        let shows: Vec<String> = seen.shown.total.keys().filter(|s| !seen.computed.contains(*s)).cloned().collect();
        let wrong = differences(profile, then, &got, &shows);
        if wrong.is_empty() {
            seen.shown.total.clone_from(then);
            seen.shown.total.extend(got);
            seen.read = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
            seen.worn = done.inventory.gear.iter().filter(|g| g.equipped_by.as_deref() == Some(role)).cloned().collect();
            store::write(&self.totals_path(), &totals)?;
        }
        Ok(wrong)
    }
}

pub(crate) fn role(inventory: &Inventory, name: &str) -> Result<String, String> {
    let found = inventory.roles.iter().find(|r| read::same(&r.name, name) || r.id == name);
    found.map(|r| r.id.clone()).ok_or_else(|| format!("«{name}» non è fra i personaggi letti"))
}

fn stats(total: &Stats, hide: &BTreeSet<String>) -> String {
    total.iter().filter(|(s, _)| !hide.contains(*s)).map(|(s, v)| format!("{s} {v:.1}")).collect::<Vec<_>>().join(", ")
}

fn tell(out: &mut String, name: &str, swap: &Swap, inventory: &Inventory, hide: &BTreeSet<String>) {
    let piece = |g: &Gear| format!("{} {} [{} · {} · {}] {}", g.id, g.name, g.slot, g.set, g.main, g.subs.iter().map(|s| format!("{} {}", s.stat, s.value)).collect::<Vec<_>>().join(", "));
    let find = |id: &String| inventory.gear.iter().find(|g| g.id == *id).map_or(id.clone(), piece);
    let _ = writeln!(out, "{name}: {}\n   oggi {}", if swap.moves.is_empty() { "resta com'è".into() } else { format!("{:+.1}%", swap.gain) }, stats(&swap.now, hide));
    for m in &swap.moves {
        let _ = writeln!(out, "   via   {}\n   entra {}", m.replaces.as_ref().map_or("posto vuoto".into(), find), find(&m.gear));
    }
    if let Some(missing) = &swap.missing {
        let _ = writeln!(out, "   {missing}: quel posto resta com'è");
    }
    if !swap.moves.is_empty() {
        let _ = writeln!(out, "   dopo {}", stats(&swap.then, hide));
    }
    let _ = writeln!(out, "   per numero di scambi: {}", swap.by_count.iter().map(|(n, g)| format!("{n} → {g:+.1}%")).collect::<Vec<_>>().join(", "));
}

#[cfg(test)]
mod tests {
    use super::*;
    use ludus_gear::improve::Wear;
    use ludus_gear::upgrade::Limits;

    /// Chi legge `aims.json` da sé perde gli obiettivi scelti dall'utente: si passa da [`Files::aims`].
    #[test]
    fn the_aims_are_read_in_one_place() {
        for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
            let path = file.unwrap().path();
            if path.is_file() && !path.ends_with("swaps.rs") {
                assert!(!std::fs::read_to_string(&path).unwrap().contains("join(\"aims.json\")"), "{}", path.display());
            }
        }
    }

    /// Codice sbagliato, piano cambiato a mano o già fermato: ci si ferma prima di leggere altro e di toccare il gioco.
    #[test]
    fn only_the_swaps_that_were_shown_run_and_never_after_a_surprise() {
        let dir = std::env::temp_dir().join(format!("ludus-swaps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files = Files { games: dir.clone(), data: dir.clone() };
        let run = |code: &str| files.run_swap(code, "Ann", &mut |_| {}).unwrap_err();
        assert!(run("x").contains("nessuno scambio"));
        let limits = Limits { budget: Default::default(), max_pieces: 0, min_chance: 1.0, ..Default::default() };
        let wear = Some(Wear { moves: vec![], then: Stats::new() });
        let order = Order { game: "g".into(), role: "r".into(), mode: String::new(), posts: vec![], limits, takes: vec![], only: None, dry: false, wear, lift: None };
        let shown = code(std::slice::from_ref(&order));
        let mut saved = Saved { code: shown.clone(), orders: vec![order], done: BTreeSet::new(), halted: None };
        store::write(&files.swaps_path(), &saved).unwrap();
        assert!(run("00000000").contains("mostrati di nuovo"));
        saved.halted = Some("il totale è un altro".into());
        store::write(&files.swaps_path(), &saved).unwrap();
        assert!(run(&shown).contains("serve un piano nuovo"));
        (saved.halted, saved.orders[0].role) = (None, "altro".into());
        store::write(&files.swaps_path(), &saved).unwrap();
        assert!(run(&shown).contains("mostrati di nuovo"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
