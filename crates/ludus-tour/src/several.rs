//! Il piano di più personaggi da riga di comando: si calcola e si mostra, si salva con un codice, e si esegue solo quello salvato.
//! `plan.json` tiene gli ordini così come sono stati mostrati; il registro di ognuno è quello di [`crate::improve`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;

use ludus_gear::cost::{add, Cost};
use ludus_gear::improve::{Order, Others, Plan, Try};
use ludus_gear::limits::{convert, NO_LIMIT};
use ludus_gear::raise::{End, Journal};
use ludus_gear::several::{guide, several, Care, Turn};
use ludus_gear::upgrade::Limits;
use ludus_gear::{read, score, store, Catalog, GameProfile, Gear, Inventory};
use serde::{Deserialize, Serialize};

use crate::{Files, Start};

/// Cosa chiede chi lancia il piano.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wish {
    /// In ordine di priorità.
    pub names: Vec<String>,
    /// Tetti comuni; una risorsa assente ha quello salvato o quello di partenza, per personaggio.
    pub caps: Cost,
    /// Risorse a cui si toglie il tetto: serve comunque un altro limite.
    pub unlimited: BTreeSet<String>,
    /// Livellamenti interi in tutto.
    pub levelings: Option<f64>,
    pub pieces: Option<usize>,
    pub min_chance: Option<f64>,
    /// Si può togliere un pezzo a chi non è nell'elenco.
    pub take: bool,
    pub care: Care,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Saved {
    code: String,
    orders: Vec<Order>,
    /// Quanti sono già finiti.
    done: usize,
    /// Quanti sono cominciati per davvero: di uno cominciato deve esserci il registro, o non si saprebbe quanto ha speso.
    #[serde(default)]
    begun: usize,
}

impl Files {
    fn plan_path(&self) -> PathBuf {
        self.data.join("plan.json")
    }

    pub(crate) fn stop_path(&self) -> PathBuf {
        self.data.join("stop")
    }

    /// Chiede di fermarsi appena finito il passo in corso.
    pub fn ask_stop(&self) -> Result<(), String> {
        std::fs::write(self.stop_path(), "").map_err(|e| format!("{}: {e}", self.stop_path().display()))
    }

    pub(crate) fn settled_catalog(&self, profile: &GameProfile, inventory: &Inventory) -> Result<Catalog, String> {
        let mut catalog = self.chosen()?;
        self.settled(profile, &mut catalog, inventory)?;
        Ok(catalog)
    }

    /// Calcola il piano, lo salva e lo racconta. Non tocca il gioco.
    pub fn plan_several(&self, wish: &Wish) -> Result<String, String> {
        let profile = self.profile()?;
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun pezzo letto: prima serve una lettura")?;
        let catalog = self.settled_catalog(&profile, &inventory)?;
        let limits = self.common_limits(&profile, wish)?;
        // Il piano di prima si butta solo se non è a metà.
        if let Some(journal) = self.journal()?.filter(crate::unsettled) {
            return Err(format!("l'ordine di prima su {} è rimasto a metà: va ripreso, o chiuso", named(&inventory, &journal.order.role)));
        }
        let (told, orders) = tell(&profile, &catalog, &inventory, wish, &limits)?;
        let code = code(&orders);
        store::write(&self.plan_path(), &Saved { code: code.clone(), orders, done: 0, begun: 0 })?;
        let age = std::fs::metadata(self.data.join("inventory.json")).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        let age = age.map_or("non so quando".into(), |a| format!("{:.1} ore fa", a.as_secs_f64() / 3600.0));
        let missing = self.missing();
        let not = |why: &Option<String>| why.as_ref().map_or("sì".into(), |w| format!("no, {w}"));
        Ok(format!(
            "{told}\nPezzi salvati l'ultima volta: {age}. Se nel gioco è cambiato qualcosa, va riletto prima.\nSi può provare senza spendere: {}. Si può eseguire: {}.\nCodice di questo piano: {code}",
            not(&missing.dry),
            not(&missing.real)
        ))
    }

    /// Una richiesta di fermarsi fatta prima non vale per ciò che parte adesso.
    pub(crate) fn clear_stop(&self) -> Result<(), String> {
        match std::fs::remove_file(self.stop_path()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {e}", self.stop_path().display())),
            _ => Ok(()),
        }
    }

    /// I limiti scelti per un personaggio, o quelli di partenza.
    pub(crate) fn limits(&self, profile: &GameProfile) -> Result<Limits, String> {
        Ok(store::read(&self.data.join("limits.json"))?.unwrap_or_else(|| Limits::usual(profile)))
    }

    fn common_limits(&self, profile: &GameProfile, wish: &Wish) -> Result<Limits, String> {
        let each = self.limits(profile)?;
        let usual = Limits::usual(profile).budget;
        let known: BTreeSet<&String> = usual.keys().chain(each.budget.keys()).chain(&each.unlimited).collect();
        if let Some(unknown) = wish.caps.keys().chain(&wish.unlimited).find(|k| !known.contains(*k)) {
            return Err(format!("risorsa ignota «{unknown}»: ci sono {}", known.into_iter().cloned().collect::<Vec<_>>().join(", ")));
        }
        let n = wish.names.len() as u64;
        let mut budget: Cost = each.budget.iter().map(|(k, v)| (k.clone(), v * n)).chain(wish.caps.clone()).collect();
        budget.retain(|k, _| !wish.unlimited.contains(k));
        let unlimited = each.unlimited.iter().filter(|k| !budget.contains_key(*k)).chain(&wish.unlimited).cloned().collect();
        let limits = Limits { budget, unlimited, levelings: wish.levelings.or(each.levelings.map(|l| l * n as f64)), day: each.day, max_pieces: wish.pieces.unwrap_or(each.max_pieces), min_chance: wish.min_chance.unwrap_or(each.min_chance), enough: each.enough };
        if limits.any(profile) { Ok(limits) } else { Err(NO_LIMIT.into()) }
    }

    /// Esegue, o prova senza spendere, proprio il piano salvato con quel codice, da dove era rimasto. Rende perché ha smesso.
    pub fn run_plan(&self, asked: &str, dry: bool, emit: &mut dyn FnMut(&Journal)) -> Result<String, String> {
        let mut plan: Saved = store::read(&self.plan_path())?.ok_or("nessun piano salvato")?;
        if plan.code != asked || code(&plan.orders) != asked {
            return Err(format!("il piano salvato non è «{asked}»: va mostrato di nuovo"));
        }
        let profile = self.profile()?;
        self.clear_stop()?;
        let stop = || self.stop_path().exists();
        let mut at = if dry { 0 } else { plan.done };
        while let Some(order) = plan.orders.get(at) {
            let order = Order { dry, ..order.clone() };
            let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun pezzo letto")?;
            let catalog = self.settled_catalog(&profile, &inventory)?;
            let last = self.journal()?;
            // Una prova metterebbe via il registro di un ordine vero ancora da finire, con ciò che ha speso.
            if dry && last.as_ref().is_some_and(|j| !j.order.dry && j.open()) {
                return Err("c'è un ordine vero ancora aperto: prima va finito o chiuso".into());
            }
            if !dry && plan.begun > at && last.as_ref().is_none_or(|j| j.order != order) {
                return Err("questo ordine era già cominciato e il suo registro non c'è più: serve un piano nuovo".into());
            }
            let start = match last {
                Some(j) if !dry && j.order == order && j.open() => Start::Resume,
                // Finito, ma morto prima di segnarlo nel piano.
                Some(j) if !dry && j.order == order && j.end.is_some() => {
                    at += 1;
                    plan.done = at;
                    store::write(&self.plan_path(), &plan)?;
                    continue;
                }
                _ => Start::New(order),
            };
            if !dry && plan.begun <= at && start != Start::Resume {
                // `improve_live` scrive il registro al primo passo; se si ferma prima, non ha speso niente e si rifà il piano.
                plan.begun = at + 1;
                store::write(&self.plan_path(), &plan)?;
            }
            let done = self.improve_live(start, catalog.guides, &stop, &mut |journal, _| emit(journal))?;
            let who = named(&done.inventory, &done.journal.order.role);
            if let Some(left) = done.left {
                return Err(format!("{who}: il lavoro è finito, ma non sono tornato indietro o non ho riletto: {left}"));
            }
            match done.end {
                End::Finished | End::Limit => {}
                End::NoMaterials => return Ok(format!("{who}: nel gioco non ci sono più materiali")),
                End::Stopped => return Ok(format!("{who}: fermato su richiesta; lo stesso comando riprende")),
                End::Doubt(why) => return Err(format!("{who}: qualcosa non torna, mi fermo: {why}")),
            }
            at += 1;
            if !dry {
                plan.done = at;
                store::write(&self.plan_path(), &plan)?;
            }
        }
        Ok(if dry { "prova finita, non ho speso niente".into() } else { "piano finito".into() })
    }
}

pub(crate) fn named(inventory: &Inventory, id: &str) -> String {
    inventory.roles.iter().find(|r| r.id == id).map_or(id.to_owned(), |r| r.name.clone())
}

pub(crate) fn code(orders: &[Order]) -> String {
    let mut h = DefaultHasher::new();
    serde_json::to_string(orders).unwrap_or_default().hash(&mut h);
    format!("{:08x}", h.finish() as u32)
}

/// Il piano in parole, e gli ordini che lo eseguono.
fn tell(profile: &GameProfile, catalog: &Catalog, inventory: &Inventory, wish: &Wish, limits: &Limits) -> Result<(String, Vec<Order>), String> {
    let mut roles: Vec<String> = Vec::new();
    for name in &wish.names {
        let role = inventory.roles.iter().find(|r| read::same(&r.name, name) || r.id == *name).ok_or_else(|| format!("«{name}» non è fra i personaggi letti"))?;
        if roles.contains(&role.id) {
            return Err(format!("«{name}» è due volte nell'elenco"));
        }
        roles.push(role.id.clone());
    }
    if roles.is_empty() {
        return Err("manca l'elenco dei personaggi".into());
    }
    let turns = several(profile, catalog, inventory, &roles, limits, &Others { take: wish.take, ..Others::default() }, &wish.care);
    let (mut out, mut orders, mut total) = (String::new(), Vec::new(), Cost::new());
    for (n, turn) in turns.iter().enumerate() {
        let name = named(inventory, &turn.role);
        match &turn.plan {
            Err(why) => drop(writeln!(out, "{}. {name}: niente da proporre, {why}\n", n + 1)),
            Ok((plan, order)) => {
                add(&mut total, &plan.most);
                one(&mut out, &format!("{}. {name}", n + 1), profile, catalog, inventory, turn, plan, order.limits.enough);
                // Un ordine che non cambia niente non si esegue.
                if !plan.tries.is_empty() || plan.free > plan.now {
                    orders.push(order.clone());
                }
            }
        }
    }
    let _ = writeln!(out, "In tutto, al massimo: {}. Tetto: {}.", costs(profile, catalog, &total), caps(profile, catalog, limits));
    let owned = |k: &String| inventory.resources.get(k).map_or("non letto".into(), u64::to_string);
    let _ = writeln!(out, "Posseduti: {}.", limits.budget.keys().chain(&limits.unlimited).map(|k| format!("{} {}", label(profile, catalog, k), owned(k))).collect::<Vec<_>>().join(", "));
    Ok((out, orders))
}

fn label(profile: &GameProfile, catalog: &Catalog, id: &str) -> String {
    catalog.resources.get(id).cloned().unwrap_or_else(|| profile.label(id).to_owned())
}

fn costs(profile: &GameProfile, catalog: &Catalog, cost: &Cost) -> String {
    let all: Vec<String> = cost.iter().map(|(k, v)| format!("{} {v}", label(profile, catalog, k))).collect();
    if all.is_empty() { "niente".into() } else { all.join(", ") }
}

/// I limiti come li ha scelti l'utente, coi livellamenti tradotti in risorse.
fn caps(profile: &GameProfile, catalog: &Catalog, limits: &Limits) -> String {
    let whole = |n: f64| format!("{n} livellamenti interi (almeno {})", costs(profile, catalog, &convert(profile, n)));
    let mut all: Vec<String> = limits.budget.iter().map(|(k, v)| format!("{} {v}", label(profile, catalog, k))).collect();
    all.extend(limits.unlimited.iter().map(|k| format!("{} senza limite", label(profile, catalog, k))));
    all.extend(limits.levelings.map(whole));
    if let Some(day) = &limits.day {
        let costs = (!day.budget.is_empty()).then(|| costs(profile, catalog, &day.budget));
        all.push(format!("nelle ultime 24 ore {}", costs.into_iter().chain(day.levelings.map(whole)).collect::<Vec<_>>().join(", ")));
    }
    all.join(", ")
}

fn one(out: &mut String, title: &str, profile: &GameProfile, catalog: &Catalog, inventory: &Inventory, turn: &Turn, plan: &Plan, enough: Option<f64>) {
    let guide = guide(catalog, &turn.role);
    let find = |id: &str| inventory.gear.iter().find(|g| g.id == id);
    let points = |g: &Gear| guide.and_then(|x| score::gear(profile, x, g)).map_or("—".into(), |s| format!("{s:.0}"));
    let piece = |g: &Gear| format!("{} +{} [{} · {} · {}] punti {}", g.name, g.level, profile.label(&g.slot), g.set, g.main, points(g));
    // Il guadagno per ciò che costa di più, di cui il gioco chiede sempre migliaia.
    let yields = |t: &Try| t.cost.iter().max_by_key(|(_, v)| **v).map_or(String::new(), |(k, v)| format!("; rende {:.1} punti ogni 10.000 di {}", t.gain * 10_000.0 / *v as f64, label(profile, catalog, k)));
    // Il pezzo migliore di ogni posto, se riesce: una stima, perché due posti possono contendersi lo stesso materiale.
    let mut best: BTreeMap<usize, f64> = BTreeMap::new();
    for t in &plan.tries {
        let b = best.entry(t.post).or_default();
        *b = b.max(t.gain);
    }
    let hoped = plan.free + best.values().sum::<f64>() / profile.pieces as f64;
    let _ = writeln!(out, "{title}: equipaggiamento {:.0} su 100; {:.0} coi soli scambi; circa {hoped:.0} in media dopo i potenziamenti (stima)", plan.now, plan.free);
    if let Some(enough) = enough {
        let _ = writeln!(out, "   basta un pezzo da {enough:.0} punti in su: quelli non si toccano");
    }
    for (n, post) in plan.posts.iter().enumerate() {
        let worn = post.worn.as_deref().and_then(find);
        let short = enough.is_some_and(|e| worn.and_then(|g| score::gear(profile, guide?, g)).unwrap_or(0.0) < e);
        let _ = writeln!(out, "   posto {}, set {}: {}{}", n + 1, post.set, worn.map_or("vuoto".into(), piece), if short { " — sotto la soglia" } else { "" });
        for m in turn.moves.iter().filter(|m| m.role == turn.role && m.slot == post.slot && m.replaces == post.worn) {
            let _ = writeln!(out, "      SCAMBIO a costo zero: mette {}", find(&m.gear).map_or(m.gear.clone(), piece));
        }
        for t in plan.takes.iter().filter(|t| t.post == n) {
            let loses = t.loses.map_or("non so quanto perde".into(), |l| format!("perde {l:.0} punti"));
            let _ = writeln!(out, "      prende {} a {}, che {loses}", find(&t.gear).map_or(t.gear.clone(), piece), named(inventory, &t.from));
        }
        for t in plan.tries.iter().filter(|t| t.post == n) {
            let Some(g) = find(&t.gear) else { continue };
            let why = if post.worn.as_ref() == Some(&g.id) { "finire il suo" } else { "proverebbe a sostituirlo" };
            let _ = writeln!(out, "      {} — {why}: riesce {:.0} volte su 100, in media +{:.1} punti sul pezzo; finirlo costa {}{}", piece(g), t.chance * 100.0, t.gain, costs(profile, catalog, &t.cost), yields(t));
        }
    }
    let _ = writeln!(out, "   al massimo: {}", costs(profile, catalog, &plan.most));
    if plan.unread > 0 {
        let _ = writeln!(out, "   {} pezzi adatti lasciati fuori: non si sa se sono bloccati o a scarto", plan.unread);
    }
    out.push('\n');
}

/// Le parole dopo `--migliora`: nomi e opzioni. `None` = non si capisce, e non si parte.
pub fn wish(words: &[&str]) -> Option<Wish> {
    let (mut out, mut words) = (Wish::default(), words.iter());
    while let Some(word) = words.next() {
        match *word {
            "--tetto" => {
                let (what, most) = words.next()?.split_once('=')?;
                if most == "nessuno" {
                    out.unlimited.insert(what.to_owned());
                } else {
                    out.caps.insert(what.to_owned(), most.parse().ok()?);
                }
            }
            "--interi" => out.levelings = Some(words.next()?.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0)?),
            "--pezzi" => out.pieces = Some(words.next()?.parse().ok()?),
            "--minimo" => out.min_chance = Some(words.next()?.parse::<f64>().ok().filter(|p| (0.0..=100.0).contains(p))? / 100.0),
            "--prove" => out.care.per_post = words.next()?.parse().ok()?,
            "--guadagno" => out.care.min_gain = words.next()?.parse().ok()?,
            "--fortuna" => out.care.luck = words.next()?.parse::<f64>().ok().filter(|p| (1.0..=100.0).contains(p))? / 100.0,
            "--anche-dagli-altri" => out.take = true,
            w if w.starts_with('-') => return None,
            name => out.names.push(name.to_owned()),
        }
    }
    (!out.names.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wish_with_a_typo_is_not_a_plan() {
        let all = wish(&["Ann", "Bo", "--tetto", "exp=100", "--pezzi", "4", "--minimo", "20"]).unwrap();
        assert_eq!((all.names.len(), all.caps["exp"], all.pieces, all.min_chance, all.take), (2, 100, Some(4), Some(0.2), false));
        let free = wish(&["Ann", "--tetto", "exp=nessuno", "--interi", "3"]).unwrap();
        assert_eq!((free.caps.len(), free.unlimited.contains("exp"), free.levelings), (0, true, Some(3.0)));
        for bad in [&["--tetto", "exp=100"][..], &["Ann", "--interi", "-1"], &["Ann", "--interi", "NaN"], &["Ann", "--tetto", "exp"], &["Ann", "--teto", "exp=1"], &["Ann", "--minimo", "200"], &["Ann", "--pezzi"]] {
            assert_eq!(wish(bad), None, "{bad:?}");
        }
    }

    /// Solo il piano mostrato si esegue: un altro codice, o un file cambiato a mano, si rifiutano prima di toccare il gioco.
    #[test]
    fn only_the_plan_that_was_shown_runs() {
        let dir = std::env::temp_dir().join(format!("ludus-several-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files = Files { games: dir.clone(), data: dir };
        let run = |code: &str| files.run_plan(code, false, &mut |_| {}).unwrap_err();
        assert!(run("x").contains("nessun piano"));
        let limits = Limits { budget: Cost::from([("exp".into(), 5)]), max_pieces: 1, min_chance: 0.1, ..Default::default() };
        let order = Order { game: "g".into(), role: "r".into(), mode: String::new(), posts: vec![], limits, takes: vec![], only: None, dry: false, wear: None, lift: None };
        let code = code(std::slice::from_ref(&order));
        let mut saved = Saved { code: code.clone(), orders: vec![order], done: 0, begun: 0 };
        store::write(&files.plan_path(), &saved).unwrap();
        assert!(run("00000000").contains("mostrato di nuovo"));
        saved.orders[0].limits.budget.insert("exp".into(), 50);
        store::write(&files.plan_path(), &saved).unwrap();
        let changed = run(&code);
        assert!(changed.contains("mostrato di nuovo"), "il tetto è cambiato dopo che il piano è stato visto");
    }
}
