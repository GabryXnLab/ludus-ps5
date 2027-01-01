//! Una lettura dal vivo, dai file del gioco all'inventario salvato.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use ludus_gear::goal::GoalGuide;
use ludus_gear::labels::{Label, Wanted};
use ludus_gear::{store, Book, Catalog, Choices, GameProfile, Gear, Inventory};
use ludus_sense::cascade::ProcessOcr;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::roster::{panel, parallel};
use crate::shelf::{Page, ShelfScreens, Shot, Walk};
use crate::sheet::Item;
use crate::{merge, Ask, Console, Live, Ludusd, RoleReport, Rule, Screens, Stock, Tagged, Tour};

/// Le cartelle di un gioco: i dati del repo e quelli che non vanno in git.
#[derive(Clone, Debug)]
pub struct Files {
    pub games: PathBuf,
    pub data: PathBuf,
}

/// L'ultima lettura (`reading.json`), con ciò che non è stato capito.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Reading {
    pub seconds: f64,
    pub roles: Vec<RoleReport>,
    /// Nomi a schermo che il catalogo non conosce: non letti.
    pub skipped: Vec<String>,
    /// Perché si è fermata prima della fine.
    pub error: Option<String>,
}

impl Reading {
    pub fn doubts(&self) -> usize {
        self.roles.iter().map(|r| r.doubts.len()).sum()
    }
}

impl Files {
    pub fn screens(&self) -> Result<Screens, String> {
        Screens::parse(&text(&self.games.join("screens.json"))?)
    }

    /// Il verdetto sui pezzi liberi mai potenziati, da ciò che è già in memoria: (pezzo, etichetta, a chi serve). Non tocca il gioco.
    pub fn classify(&self) -> Result<Vec<(Gear, Label, Vec<String>)>, String> {
        let (profile, inventory, wanted) = self.wanted()?;
        let name = self.namer(&inventory)?;
        let fresh = inventory.gear.iter().filter(|g| g.equipped_by.is_none() && g.level == 0);
        Ok(fresh.map(|g| (g.clone(), wanted.fresh(&profile, g), wanted.roles(g).map(&name).collect())).collect())
    }

    /// Il nome di un personaggio, e se non è posseduto lo dice.
    fn namer(&self, inventory: &Inventory) -> Result<impl Fn(&String) -> String, String> {
        let catalog: Catalog = json(&self.data.join("catalog.json"))?;
        let others = catalog.roles.into_iter().map(|r| (r.id, format!("{} (non posseduto)", r.name)));
        let names: BTreeMap<String, String> = others.chain(inventory.roles.iter().map(|r| (r.id.clone(), r.name.clone()))).collect();
        Ok(move |id: &String| names.get(id).unwrap_or(id).clone())
    }

    /// Di un set, chi vuole cosa: (slot, principale, nomi).
    pub fn wants_of(&self, set: &str) -> Result<Vec<(String, String, Vec<String>)>, String> {
        let (_, inventory, wanted) = self.wanted()?;
        let name = self.namer(&inventory)?;
        Ok(wanted.of_set(set).map(|(slot, main, roles)| (slot.to_owned(), main.to_owned(), roles.iter().map(&name).collect())).collect())
    }

    /// Le scelte del proprietario. Se non si leggono ci si ferma: dal solo calcolo uscirebbero blocchi e scarti che non vuole.
    fn choices(&self) -> Result<Choices, String> {
        Ok(Book::load(&self.data.join("choices.json"))?.unwrap_or_default().now)
    }

    /// Il catalogo con le guide che il proprietario vuole: lo usa tutto ciò che giudica o propone.
    pub(crate) fn chosen(&self) -> Result<Catalog, String> {
        let mut catalog: Catalog = json(&self.data.join("catalog.json"))?;
        ludus_gear::floors::lend(&mut catalog.guides, &self.more()?);
        Ok(self.choices()?.apply(catalog))
    }

    /// Le guide dell'altra fonte, calcolate.
    fn more(&self) -> Result<Vec<ludus_gear::RoleGuide>, String> {
        let path = self.data.join("goal_guides.json");
        Ok(if path.exists() { json::<Vec<GoalGuide>>(&path)?.iter().map(GoalGuide::wants).collect() } else { Vec::new() })
    }

    /// Dove calcolo e guida si contraddicono sulle secondarie, prima di combinarli.
    pub fn gaps(&self) -> Result<Vec<String>, String> {
        let catalog: Catalog = json(&self.data.join("catalog.json"))?;
        let name = |id: &str| catalog.roles.iter().find(|r| r.id == id).map_or(id.to_owned(), |r| r.name.clone());
        let all = ludus_gear::weigh::gaps(&catalog.guides, &self.more()?);
        Ok(all.iter().map(|g| format!("{}\t{}\tcalcolo {:.2}\tguida {:.2}", name(&g.role), g.stat, g.calculated, g.told)).collect())
    }

    /// Le squadre consigliate; vuoto = non ancora importate.
    pub(crate) fn teams(&self) -> Result<Vec<ludus_gear::teams::Team>, String> {
        let path = self.data.join("teams.json");
        if path.exists() { json(&path) } else { Ok(Vec::new()) }
    }

    /// Proposte e squadre, con la modalità di ognuno scelta dalla squadra dove il proprietario non l'ha scelta.
    pub(crate) fn settled(&self, profile: &GameProfile, catalog: &mut Catalog, inventory: &Inventory) -> Result<(Vec<ludus_gear::build::Proposal>, Vec<ludus_gear::teams::Squad>), String> {
        Ok(ludus_gear::teams::settle(profile, catalog, inventory, &self.teams()?, &self.choices()?.by_hand()))
    }

    fn wanted(&self) -> Result<(GameProfile, Inventory, Wanted), String> {
        let profile = GameProfile::parse(&text(&self.games.join("profile.json"))?)?;
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun inventario: prima si leggono i personaggi")?;
        let catalog = self.chosen()?;
        let others = self.choices()?.others(&catalog, &inventory);
        let mut guides = catalog.guides;
        // Vuoto = la fonte non c'è: niente guide in più, nemmeno quelle scritte solo dall'utente, che sono già sopra.
        let found = self.more()?;
        if !found.is_empty() {
            guides.extend(self.choices()?.guides(&found));
        }
        let wanted = Wanted::new(&profile, &guides, &inventory, &others);
        Ok((profile, inventory, wanted))
    }

    /// Legge dalla lista del gioco i pezzi che la guida di `role` vorrebbe negli `slots`; i liberi vanno nell'inventario.
    pub fn stock_live(&self, role: &str, slots: &[String], emit: &mut dyn FnMut(&Stock)) -> Result<(), String> {
        let catalog = self.chosen()?;
        let id = catalog.roles.iter().find(|r| r.name == role).map(|r| &r.id).ok_or_else(|| format!("«{role}» non è nel catalogo"))?;
        let guide = catalog.guides.iter().find(|g| g.role == *id).ok_or_else(|| format!("nessuna guida per {role}"))?;
        let asks: Vec<Ask> = slots.iter().map(|s| Ask::from_guide(guide, s).ok_or_else(|| format!("la guida di {role} tace su {s}"))).collect::<Result<_, _>>()?;
        self.asks_live(role, &asks, emit)
    }

    /// Lo stesso con richieste qualsiasi: la lista è uguale per tutti, `role` è solo da dove ci si entra.
    pub fn asks_live(&self, role: &str, asks: &[Ask], emit: &mut dyn FnMut(&Stock)) -> Result<(), String> {
        let screens = self.screens()?;
        let profile = GameProfile::parse(&text(&self.games.join("profile.json"))?)?;
        let catalog: Catalog = json(&self.data.join("catalog.json"))?;
        let path = self.data.join("inventory.json");
        let mut inventory = store::load(&path)?.unwrap_or_default();
        let (console, shot) = live(screens.size);
        let mut unsaved = None;
        let end = Tour { screens: &screens, profile: &profile, catalog: &catalog, console, player: None }.stock(role, asks, &mut |stock| {
            stock.merge(&mut inventory);
            unsaved = store::save(&path, &inventory).err().or(unsaved.take());
            emit(&stock);
        });
        let _ = std::fs::remove_file(&shot);
        end.and(unsaved.map_or(Ok(()), Err))
    }

    /// Le liste (set, slot) dove per l'inventario c'è un'etichetta da cambiare: dopo un'interruzione restano solo quelle da finire.
    pub fn to_tag(&self) -> Result<Vec<Ask>, String> {
        let (profile, inventory, wanted) = self.wanted()?;
        let wrong = |g: &&Gear| match wanted.fresh(&profile, g) {
            Label::Lock => true,
            Label::Discard => g.discarded == Some(false),
            Label::Keep | Label::Leave => false,
        };
        let lists: BTreeSet<(&String, &String)> = inventory.gear.iter().filter(wrong).map(|g| (&g.set, &g.slot)).collect();
        Ok(lists.into_iter().map(|(set, slot)| Ask { slot: slot.clone(), set: set.clone(), mains: vec![], subs: vec![] }).collect())
    }

    /// Le etichette ai pezzi di `asks` (senza `apply` dice solo quali). Nell'inventario va ciò che si è riletto a schermo.
    pub fn tag_live(&self, role: &str, asks: &[Ask], apply: bool, most: u32, seen: &mut dyn FnMut(&Tagged)) -> Result<(), String> {
        let screens = self.screens()?;
        let (profile, mut inventory, wanted) = self.wanted()?;
        let catalog: Catalog = json(&self.data.join("catalog.json"))?;
        let rule = Rule { wanted: &wanted, roles_complete: inventory.roles_complete, apply, most };
        let (console, shot) = live(screens.size);
        let mut saved = Ok(());
        let end = Tour { screens: &screens, profile: &profile, catalog: &catalog, console, player: None }.tag(role, asks, &rule, seen, &mut |stock| {
            stock.merge(&mut inventory);
            saved = std::mem::replace(&mut saved, Ok(())).and(store::save(&self.data.join("inventory.json"), &inventory));
        });
        let _ = std::fs::remove_file(&shot);
        end.and(saved)
    }

    /// I piani da impostare nel gioco, e i pezzi dei set senza piano. Non tocca il gioco.
    pub fn plans(&self) -> Result<(Vec<crate::SetPlan>, usize), String> {
        let (profile, inventory, wanted) = self.wanted()?;
        Ok(crate::plans(&profile, &wanted, &inventory))
    }

    /// I piani già impostati nel gioco. Sola lettura.
    pub fn survey_live(&self) -> Result<crate::Survey, String> {
        let screens = crate::PlanScreens::parse(&text(&self.games.join("plans.json"))?)?;
        let (console, shot) = live(screens.size);
        let end = screens.survey(&mut console.tapping(screens.tap_ms));
        let _ = std::fs::remove_file(&shot);
        end
    }

    /// Compila il piano di un set e lascia l'editor aperto, senza salvare.
    pub fn fill_live(&self, set: &str) -> Result<Vec<crate::Cell>, String> {
        let screens = crate::PlanScreens::parse(&text(&self.games.join("plans.json"))?)?;
        let (profile, inventory, wanted) = self.wanted()?;
        let (plans, _) = crate::plans(&profile, &wanted, &inventory);
        let plan = plans.iter().find(|p| p.set == set).ok_or_else(|| format!("nessun piano calcolato per «{set}»"))?;
        if plan.count.wrong > 0 {
            return Err(format!("il piano di «{set}» scarterebbe {} caselle che servono", plan.count.wrong));
        }
        let (console, shot) = live(screens.size);
        let end = screens.fill(&mut console.tapping(screens.tap_ms), &profile, plan);
        let _ = std::fs::remove_file(&shot);
        end
    }

    /// Compila, attiva e salva i piani calcolati non ancora attivi (solo quelli di `only`, se c'è). Rende i set che il gioco non elenca.
    pub fn fill_all_live(&self, only: &[&str], seen: &mut dyn FnMut(&str, &[crate::Cell])) -> Result<Vec<String>, String> {
        let screens = crate::PlanScreens::parse(&text(&self.games.join("plans.json"))?)?;
        let (profile, inventory, wanted) = self.wanted()?;
        let (mut plans, _) = crate::plans(&profile, &wanted, &inventory);
        if let Some(set) = only.iter().find(|set| !plans.iter().any(|p| p.set == **set)) {
            return Err(format!("nessun piano calcolato per «{set}»"));
        }
        plans.retain(|p| only.is_empty() || only.contains(&p.set.as_str()));
        if let Some(p) = plans.iter().find(|p| p.count.wrong > 0) {
            return Err(format!("il piano di «{}» scarterebbe {} caselle che servono", p.set, p.count.wrong));
        }
        let (console, shot) = live(screens.size);
        let end = screens.fill_all(&mut console.tapping(screens.tap_ms), &profile, &plans, seen);
        let _ = std::fs::remove_file(&shot);
        end
    }

    /// Le etichette dalla pagina `page` dell'inventario, riconoscendo i pezzi dalle foto dell'ultimo `--inventario`. Rende perché
    /// ognuno di quelli senza etichetta ne è rimasto senza.
    pub fn relabel_live(&self, page: &str, (apply, most): (bool, u32), (undoubt, only_kept): (bool, bool), seen: &mut dyn FnMut(&crate::Visit)) -> Result<BTreeMap<String, usize>, String> {
        let screens = self.shelf()?;
        let page = screens.pages.iter().find(|p| p.id == page).ok_or_else(|| format!("pagina ignota «{page}»"))?;
        let (profile, mut inventory, wanted) = self.wanted()?;
        let sheets: Vec<Sheet> = json(&self.data.join("shelf.json"))?;
        let (mut places, mut known) = (Vec::new(), Vec::new());
        for sheet in sheets.iter().filter(|s| s.page == page.id) {
            let Some(Item::Gear { gear, worn, .. }) = &sheet.item else { continue };
            let equipped_by = (*worn != Some(false)).then(|| crate::SOMEONE.to_owned());
            known.push(crate::Known { gear: Gear { equipped_by, ..gear.clone() }, clear: sheet.doubts.is_empty() });
            places.push(self.data.join("shelf").join(&page.id).join(format!("{:04}.png", sheet.n)));
        }
        let path = self.data.join("kept.json");
        let kept: Vec<crate::Kept> = if path.exists() { json(&path)? } else { Vec::new() };
        let lost = crate::astray(&kept, known.iter().map(|k| &k.gear));
        if only_kept && (kept.is_empty() || !lost.is_empty()) {
            return Err(format!("{}: {}", path.display(), if kept.is_empty() { "nessun pezzo da tenere".into() } else { lost.join("; ") }));
        }
        let photo = |at: usize| image::open(&places[at]).map(image::DynamicImage::into_rgb8).map_err(|e| format!("{}: {e}", places[at].display()));
        let lap = crate::Lap { profile: &profile, wanted: &wanted, roles_complete: inventory.roles_complete, known: &known, photo: &photo, apply, most, undoubt, kept: &kept, only_kept };
        let (console, shot) = live(screens.size);
        let mut console = console.tapping(screens.tap_ms);
        let mut visits = Vec::new();
        let end = (|| {
            screens.follow(&mut console, &screens.enter)?;
            screens.open(&mut console, page)?;
            console.wait(Duration::from_millis(700));
            Walk::new(&mut console, &screens, page)?.relabel(&lap, &mut |visit| {
                seen(&visit);
                visits.push(visit);
            })?;
            screens.follow(&mut console, &screens.leave)
        })();
        if end.is_err() {
            let _ = std::fs::copy(&shot, self.data.join("shelf").join("fermo.png"));
        }
        let _ = std::fs::remove_file(&shot);
        crate::absorb(&mut inventory, &visits);
        store::save(&self.data.join("inventory.json"), &inventory)?;
        end.map(|()| crate::unlabeled(&wanted, &visits))
    }

    /// Legge i personaggi di `wanted` (tutti, se vuoto) e salva dopo ognuno: un'interruzione non perde i precedenti.
    /// Con `resume` si finisce un giro interrotto: chi è già in `reading.json` non si rilegge.
    pub fn read_live(&self, wanted: &[String], resume: bool, emit: &mut dyn FnMut(&RoleReport, &Inventory)) -> Result<Reading, String> {
        let screens = self.screens()?;
        let profile = GameProfile::parse(&text(&self.games.join("profile.json"))?)?;
        let catalog: Catalog = json(&self.data.join("catalog.json"))?;
        let path = self.data.join("inventory.json");
        // Un inventario illeggibile ferma tutto qui: salvarci sopra cancellerebbe ciò che conteneva.
        let mut inventory = store::load(&path)?.unwrap_or_default();
        let (console, shot) = live(screens.size);
        let (start, mut reading, mut unsaved) = (Instant::now(), Reading::default(), None);
        if resume {
            let before: Reading = json(&self.data.join("reading.json"))?;
            if before.error.is_none() {
                return Err("l'ultima lettura era finita: non c'è nulla da riprendere".into());
            }
            reading.roles = before.roles;
        }
        let done: Vec<String> = reading.roles.iter().map(|r| r.role.id.clone()).collect();
        let mut tour = Tour { screens: &screens, profile: &profile, catalog: &catalog, console, player: None };
        let mut keep = |report: RoleReport| {
            merge(&mut inventory, &report);
            unsaved = store::save(&path, &inventory).err().or(unsaved.take());
            emit(&report, &inventory);
            reading.roles.push(report);
        };
        let end = if resume { tour.resume(&done, &mut keep) } else { tour.run(wanted, &mut keep) };
        let _ = std::fs::remove_file(&shot);
        reading.seconds = start.elapsed().as_secs_f64();
        match end {
            Ok(skipped) => {
                (reading.skipped, reading.error) = (skipped, unsaved);
                if wanted.is_empty() {
                    inventory.roles_complete = reading.skipped.is_empty();
                    reading.error = store::save(&path, &inventory).err().or(reading.error.take());
                }
            }
            Err(error) => reading.error = Some(error),
        }
        let written = serde_json::to_vec_pretty(&reading).map_err(|e| e.to_string());
        let written = written.and_then(|w| std::fs::write(self.data.join("reading.json"), w).map_err(|e| e.to_string()));
        match reading.error.clone().or(written.err()) {
            Some(error) => Err(error),
            None => Ok(reading),
        }
    }
}

impl Files {
    pub(crate) fn shelf(&self) -> Result<ShelfScreens, String> {
        ShelfScreens::parse(&text(&self.games.join("shelf.json"))?)
    }

    /// Fino a `most` battaglie in `domain`, entro l'energia che si ricarica in un giorno. Rende perché ha smesso.
    pub fn battle_live(&self, domain: &str, most: usize, emit: &mut dyn FnMut(&crate::Fight)) -> Result<String, String> {
        let screens = crate::BattleScreens::parse(&text(&self.games.join("battle.json"))?)?;
        let profile = GameProfile::parse(&text(&self.games.join("profile.json"))?)?;
        let path = self.data.join("battles.json");
        let mut book: Vec<crate::Fight> = store::read(&path)?.unwrap_or_default();
        let (console, shot) = live(screens.size);
        let mut console = console.tapping(screens.tap_ms);
        let now = || SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let mut battle = crate::Battle { console: &mut console, screens: &screens, per_day: profile.stamina.per_day, now: &now };
        let end = battle.run(domain, most, &mut book, &mut |book| {
            book.last().into_iter().for_each(&mut *emit);
            store::write(&path, &book)
        });
        let _ = std::fs::remove_file(shot);
        end
    }

    /// Fotografa ogni pezzo delle pagine di `wanted` (tutte, se vuoto) in `shelf/<pagina>/`. Una pagina finita ha `done` e non si
    /// rifà senza `again`. Rende (pagina, pezzi, secondi).
    pub fn shoot_live(&self, wanted: &[String], again: bool, emit: &mut dyn FnMut(&str, usize, f64)) -> Result<(), String> {
        let screens = self.shelf()?;
        if let Some(unknown) = wanted.iter().find(|w| !screens.pages.iter().any(|p| p.id == **w)) {
            return Err(format!("pagina ignota «{unknown}»"));
        }
        let (console, shot) = live(screens.size);
        let mut console = console.tapping(screens.tap_ms);
        let end = (|| {
            let folder = |page: &Page| self.data.join("shelf").join(&page.id);
            let mut pages: Vec<&Page> = screens.pages.iter().filter(|p| wanted.is_empty() || wanted.contains(&p.id)).collect();
            pages.retain(|p| again || !folder(p).join("done").exists());
            // Un giro che si è fermato lascia l'inventario aperto e il cursore sull'ultimo pezzo: quella pagina prosegue da lì.
            let entered = screens.entered(&mut console)?;
            let mut halfway = None;
            for (at, page) in pages.iter().enumerate().filter(|_| entered && !again) {
                if screens.shown(&mut console, page)? {
                    halfway = unfinished(&folder(page))?.map(|(shots, photo)| (at, shots, photo));
                    break;
                }
            }
            if let Some((at, shots, photo)) = halfway {
                let walk = Walk::new(&mut console, &screens, pages[at]);
                if walk.is_ok_and(|w| shots.last().is_some_and(|last| w.stands_on(last, &photo))) {
                    self.shoot(&mut console, &screens, pages.remove(at), &shots, emit)?;
                }
            }
            if pages.is_empty() {
                return screens.follow(&mut console, &screens.leave);
            }
            // Prima di ogni tasto: riaprendo si perderebbe anche la posizione da cui riprendere.
            pages.iter().try_for_each(|p| disposable(&folder(p), again))?;
            // Riaprirlo riporta il cursore alla prima casella.
            if screens.entered(&mut console)? {
                screens.follow(&mut console, &screens.leave)?;
            }
            screens.follow(&mut console, &screens.enter)?;
            for (at, page) in pages.into_iter().enumerate() {
                let dir = folder(page);
                if at > 0 {
                    screens.follow(&mut console, &screens.leave[..screens.release])?;
                }
                screens.open(&mut console, page)?;
                // Il titolo compare prima della lista.
                console.wait(Duration::from_millis(700));
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                self.shoot(&mut console, &screens, page, &[], emit)?;
            }
            screens.follow(&mut console, &screens.leave)
        })();
        if end.is_err() {
            // Ciò che si vedeva quando si è fermato: senza, la causa si può solo supporre.
            let _ = std::fs::copy(&shot, self.data.join("shelf").join("fermo.png"));
        }
        let _ = std::fs::remove_file(&shot);
        end
    }

    /// Il giro di una pagina già aperta, dopo i pezzi di `before`.
    fn shoot(&self, console: &mut Live, screens: &ShelfScreens, page: &Page, before: &[Shot], emit: &mut dyn FnMut(&str, usize, f64)) -> Result<(), String> {
        let dir = self.data.join("shelf").join(&page.id);
        let start = Instant::now();
        let mut log = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("shots.jsonl")).map_err(|e| e.to_string())?;
        let n = Walk::new(console, screens, page)?.resume(before, &mut |shot, panel| {
            panel.save(dir.join(format!("{:04}.png", shot.n))).map_err(|e| e.to_string())?;
            writeln!(log, "{}", serde_json::to_string(&shot).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
        })?;
        std::fs::write(dir.join("done"), n.to_string()).map_err(|e| e.to_string())?;
        emit(&page.id, n - before.len(), start.elapsed().as_secs_f64());
        Ok(())
    }

    /// Legge le foto con `workers` OCR in parallelo e scrive `shelf.json`: ogni pezzo coi suoi dubbi, nell'ordine del gioco.
    pub fn sheets(&self, workers: usize, again: bool) -> Result<Vec<Sheet>, String> {
        let screens = self.shelf()?;
        let profile = GameProfile::parse(&text(&self.games.join("profile.json"))?)?;
        let catalog: Catalog = json(&self.data.join("catalog.json"))?;
        let mut jobs = Vec::new();
        for page in &screens.pages {
            let dir = self.data.join("shelf").join(&page.id);
            let Ok(log) = std::fs::read_to_string(dir.join("shots.jsonl")) else { continue };
            for line in log.lines() {
                let shot: Shot = serde_json::from_str(line).map_err(|e| format!("{}: {e}", dir.display()))?;
                if shot.rarity.is_none_or(|r| r >= page.least_rarity) {
                    jobs.push((page, dir.join(format!("{:04}.png", shot.n)), shot));
                }
            }
        }
        // Ciò che è già stato letto da una foto che non è cambiata non si rilegge: 2662 foto erano 32 minuti.
        let (out, start) = (self.data.join("shelf.json"), SystemTime::now());
        let read_at = std::fs::metadata(&out).and_then(|m| m.modified()).ok().filter(|_| !again);
        let known: Vec<Sheet> = if read_at.is_some() { json(&out)? } else { Vec::new() };
        let known: BTreeMap<(String, usize), Sheet> = known.into_iter().map(|s| ((s.page.clone(), s.n), s)).collect();
        let all = parallel(&jobs, workers, |ocr, (page, path, shot)| {
            let taken = std::fs::metadata(path).and_then(|m| m.modified()).ok();
            let before = known.get(&(page.id.clone(), shot.n)).filter(|s| s.doubts.is_empty() && taken < read_at);
            if let Some(before) = before {
                return Ok(Sheet { same: shot.same, ..before.clone() });
            }
            let image = image::open(path).map_err(|e| format!("{}: {e}", path.display()))?.into_rgb8();
            let (item, doubts) = panel(ocr, page.kind, &page.panel, (&profile, &catalog), format!("{}#{}", page.id, shot.n), &image)?;
            Ok(Sheet { page: page.id.clone(), n: shot.n, item, doubts, same: shot.same })
        })?;
        let written = serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?;
        // La data è quella d'inizio: una foto fatta durante la lettura è più nuova.
        std::fs::write(&out, written).and_then(|()| std::fs::File::options().write(true).open(&out)?.set_modified(start)).map_err(|e| e.to_string())?;
        Ok(all)
    }
}

/// Un pezzo dell'inventario come è stato letto.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sheet {
    pub page: String,
    pub n: usize,
    /// Assente = non letto per intero: c'è, e i dubbi dicono cosa manca.
    pub item: Option<Item>,
    pub doubts: Vec<String>,
    /// La foto è uguale a quella del pezzo prima: una copia, o un pannello in ritardo.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub same: bool,
}

/// Una pagina a metà si butta solo se lo si chiede: il 2026-12-30 una ripresa col cursore altrove ha cancellato 898 foto.
fn disposable(dir: &Path, again: bool) -> Result<(), String> {
    if again || dir.join("done").exists() || !std::fs::metadata(dir.join("shots.jsonl")).is_ok_and(|m| m.len() > 0) {
        return Ok(());
    }
    Err(format!("{}: a metà, e il cursore non è sull'ultimo pezzo fotografato: riportarcelo, o --rifai", dir.display()))
}

/// I pezzi di una pagina interrotta e la foto dell'ultimo.
fn unfinished(dir: &Path) -> Result<Option<(Vec<Shot>, image::RgbImage)>, String> {
    let Ok(log) = std::fs::read_to_string(dir.join("shots.jsonl")) else { return Ok(None) };
    let shots: Vec<Shot> = log.lines().map(serde_json::from_str).collect::<Result<_, _>>().map_err(|e| format!("{}: {e}", dir.display()))?;
    let Some(last) = shots.last() else { return Ok(None) };
    let path = dir.join(format!("{:04}.png", last.n));
    let photo = image::open(&path).map_err(|e| format!("{}: {e}", path.display()))?.into_rgb8();
    Ok(Some((shots, photo)))
}

/// La console vera, e il file dove passano i fotogrammi.
pub(crate) fn live(size: [u32; 2]) -> (Live, PathBuf) {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let shot = runtime.join(format!("ludus-tour-{}.png", std::process::id()));
    let console = Live::new(Ludusd { socket: ludus_proto::socket_path() }, ocr(), shot.clone(), size);
    (console, shot)
}

/// L'OCR dell'harness (`LUDUS_OCR`, `LUDUS_UV`, come per ludusd). `LD_LIBRARY_PATH` è quello della finestra: a Python
/// darebbe librerie sbagliate.
pub(crate) fn ocr() -> ProcessOcr {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let dir = std::env::var("LUDUS_OCR").unwrap_or_else(|_| home.join(".local/share/ludus/ocr-harness").display().to_string());
    let uv = std::env::var("LUDUS_UV").unwrap_or_else(|_| "uv".into());
    let cmd = ["env", "-u", "LD_LIBRARY_PATH", &uv, "run", "-q", "--group", "ocr", "--directory", &dir, "python", "-m", "ludus.ocr_server"];
    ProcessOcr::new(cmd.map(String::from).to_vec())
}

pub(crate) fn text(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

pub(crate) fn json<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    serde_json::from_str(&text(path)?).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_changes_the_verdict_and_an_unreadable_one_stops_it() {
        let root = std::env::temp_dir().join(format!("ludus-files-{}", std::process::id()));
        let files = Files { games: root.join("games"), data: root.join("data") };
        std::fs::create_dir_all(&files.games).unwrap();
        let profile = include_str!("../../ludus-gear/tests/fixtures/wuwa.json");
        std::fs::write(files.games.join("profile.json"), profile).unwrap();
        let guide = ludus_gear::RoleGuide { role: "a".into(), sets: vec!["S".into()], mains: [("cost4".to_owned(), vec!["crit_rate".to_owned()])].into(), ..Default::default() };
        // La seconda fonte dice lo stesso: la scelta deve vincere su tutte e due.
        let goal = GoalGuide { role: "a".into(), sets: vec![("S".into(), 5)], mains: [("cost4".to_owned(), vec![vec!["crit_rate".to_owned()]])].into(), ..Default::default() };
        store::write(&files.data.join("goal_guides.json"), &vec![goal]).unwrap();
        store::write(&files.data.join("catalog.json"), &Catalog { guides: vec![guide.clone()], ..Default::default() }).unwrap();
        let role = ludus_gear::Role { id: "a".into(), name: "A".into(), tracks: Default::default(), weapon: None, filled: None };
        let piece = Gear { id: "1".into(), name: "N".into(), set: "S".into(), slot: "cost4".into(), rarity: 5, level: 0, main: "crit_rate".into(), subs: vec![], locked: Some(false), discarded: Some(false), equipped_by: None, pile: None };
        store::save(&files.data.join("inventory.json"), &Inventory { roles: vec![role], roles_complete: true, gear: vec![piece], ..Default::default() }).unwrap();
        let label = || files.classify().map(|all| all[0].1.clone());
        assert_eq!(label(), Ok(Label::Lock));
        let to_tag = || files.to_tag().map(|all| all.into_iter().map(|a| (a.set, a.slot)).collect::<Vec<_>>());
        assert_eq!(to_tag().unwrap().len(), 1, "la lista del pezzo da bloccare");

        let mut book = Book::default();
        let mut next = Choices::default();
        let value = ludus_gear::choices::Value::Mains("cost4".into(), vec!["hp_pct".into()]);
        next.set("a", "", value, Some(&guide)).unwrap();
        book.commit(next);
        book.save(&files.data.join("choices.json")).unwrap();
        assert_eq!(label(), Ok(Label::Discard));

        // Un altro, non posseduto, lo vuole: si tiene, se la scelta non è «solo i miei».
        let other = |id: &str| ludus_gear::catalog::CatalogRole { id: id.into(), name: "B".into(), ..Default::default() };
        let guides = vec![guide.clone(), ludus_gear::RoleGuide { role: "b".into(), ..guide.clone() }];
        store::write(&files.data.join("catalog.json"), &Catalog { roles: vec![other("b")], guides, ..Default::default() }).unwrap();
        assert_eq!(files.classify().unwrap()[0].2, ["B (non posseduto)"]);
        assert_eq!(label(), Ok(Label::Lock));
        let mut next = book.now.clone();
        next.scope = ludus_gear::choices::Scope::Owned;
        book.commit(next);
        book.save(&files.data.join("choices.json")).unwrap();
        assert_eq!(label(), Ok(Label::Discard));
        std::fs::write(files.data.join("choices.json"), "{").unwrap();
        assert!(label().is_err() && files.proposals().is_err() && files.farm().is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn half_a_page_is_thrown_away_only_on_request() {
        let dir = std::env::temp_dir().join(format!("ludus-tour-half-{}", std::process::id()));
        assert!(disposable(&dir, false).is_ok(), "mai cominciata");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("shots.jsonl"), "{}").unwrap();
        assert!(disposable(&dir, false).is_err());
        assert!(disposable(&dir, true).is_ok());
        std::fs::write(dir.join("done"), "1").unwrap();
        assert!(disposable(&dir, false).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
