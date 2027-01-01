//! Tutto ciò che Ludus vuole da un personaggio in una modalità, e da dove viene ogni valore.

use std::collections::BTreeMap;

use ludus_gear::RoleGuide;
use ludus_gear::choices::{BASE, Field, Mode};
use ludus_gear::effect::Rebuild;
use ludus_gear::labels::Label;

use crate::edit::Kind;
use crate::state::{Game, Panel, points};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Consigliato dal gioco o dalla fonte della guida.
    Guide,
    /// Ricavato dal software.
    Calculated,
    /// Scelto dall'utente.
    Yours,
    /// Nessuno lo dice.
    Silent,
}

impl Origin {
    pub fn label(self) -> &'static str {
        match self {
            Origin::Guide => "guida",
            Origin::Calculated => "calcolo",
            Origin::Yours => "scelta tua",
            Origin::Silent => "nessuna guida",
        }
    }
}

/// Un elenco di cose volute, la prima conta di più.
#[derive(Clone, Debug, PartialEq)]
pub struct Wants {
    pub origin: Origin,
    /// Prima quelle volute, nell'ordine; poi le altre fra cui scegliere.
    pub options: Vec<Choice>,
    /// I nomi di prima della scelta, se è stata cambiata.
    pub was: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub on: bool,
    /// Quanti se ne possiedono; assente = non letto.
    pub owned: Option<usize>,
    /// Di un set, quanti pezzi ne servono; assente = la guida non lo dice.
    pub pieces: Option<usize>,
}

/// I set di un'altra fonte che non concorda con la guida.
#[derive(Clone, Debug, PartialEq)]
pub struct OtherSets {
    pub source: String,
    /// «4 Polar Metal», nell'ordine della fonte.
    pub names: Vec<String>,
    /// Gli id da scegliere per seguirla.
    pub ids: Vec<String>,
}

impl OtherSets {
    pub fn text(&self) -> String {
        format!("Un'altra fonte vuole {} ({}). Finché non scegli vale la guida, e di questi set non si scarta niente.", self.names.join(" e "), self.source)
    }
}

impl Wants {
    /// Gli id voluti dopo aver acceso o spento `id`: uno acceso va in fondo.
    pub fn toggled(&self, id: &str) -> Vec<String> {
        let mut ids = self.ids();
        match ids.iter().position(|i| i == id) {
            Some(at) => drop(ids.remove(at)),
            None => ids.push(id.to_owned()),
        }
        ids
    }

    /// Gli id voluti con `id` spostato al posto `to`.
    pub fn moved(&self, id: &str, to: usize) -> Vec<String> {
        let mut ids = self.ids();
        if let Some(at) = ids.iter().position(|i| i == id) {
            let id = ids.remove(at);
            ids.insert(to.min(ids.len()), id);
        }
        ids
    }

    fn ids(&self) -> Vec<String> {
        self.wanted().map(|c| c.id.clone()).collect()
    }

    pub fn wanted(&self) -> impl Iterator<Item = &Choice> {
        self.options.iter().filter(|c| c.on)
    }
}

/// Quale pezzo va nel posto principale. Gli id di `wants` sono nomi senza l'aspetto: si salvano con [`Panel::set_leads`].
#[derive(Clone, Debug, PartialEq)]
pub struct LeadRow {
    pub slot: String,
    pub slot_name: String,
    /// Vuoto (nessuno `on`) = non si sa quale serve, e in quel posto non si scarta niente.
    pub wants: Wants,
    /// Da dove viene il consiglio, a parole; vuoto = nessuno lo dà.
    pub source: String,
    /// Ne porta due in quel posto: il secondo può essere un pezzo qualsiasi.
    pub doubled: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WeightRow {
    pub stat: String,
    pub name: String,
    /// 0-1.
    pub value: f64,
    pub was: f64,
    pub origin: Origin,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FloorRow {
    pub stat: String,
    pub name: String,
    pub percent: bool,
    /// Assente = nessuna soglia.
    pub min: Option<f64>,
    pub was: Option<f64>,
    pub origin: Origin,
    /// A quanto arriva la build proposta. `Err` = perché non si sa; assente = si sta calcolando, o la soglia non c'è.
    pub reached: Option<Result<f64, String>>,
    /// Il massimo da proporre.
    pub top: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModeTab {
    pub id: String,
    pub name: String,
    pub in_use: bool,
    pub touched: bool,
}

/// Chi ha deciso la modalità in uso.
#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    /// L'utente, a mano: `Panel::free_mode` la ridà al calcolo.
    You,
    /// La squadra più forte in cui sta: il suo posto nell'elenco, da 0, e i nomi degli altri.
    Squad { place: usize, others: Vec<String> },
    /// Nessuna squadra lo vuole: resta la prima.
    Nobody,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub role: String,
    pub name: String,
    pub modes: Vec<ModeTab>,
    pub mode: String,
    pub chosen: Chosen,
    /// Vero se in questa modalità c'è almeno una scelta dell'utente.
    pub touched: bool,
    /// La fonte dei valori calcolati, a parole.
    pub source: String,
    /// Assente = in questo gioco i pezzi di un posto si equivalgono.
    pub lead: Option<LeadRow>,
    pub sets: Wants,
    /// Assente = le fonti concordano, o l'utente ha già scelto i set.
    pub other_sets: Option<OtherSets>,
    /// (posto, nome, principali).
    pub mains: Vec<(String, String, Wants)>,
    pub weights: Vec<WeightRow>,
    pub weapons: Wants,
    pub floors: Vec<FloorRow>,
    /// Perché le soglie non cambiano la build di questo gioco.
    pub floors_note: Option<String>,
}

impl Sheet {
    pub fn viewed(&self) -> Option<&ModeTab> {
        self.modes.iter().find(|m| m.id == self.mode)
    }

    /// Le secondarie da nominare dove non c'è posto per tutte: quelle che contano, dalla più pesante, e quelle che l'utente ha azzerato.
    pub fn counted(&self) -> Vec<&WeightRow> {
        let mut rows: Vec<&WeightRow> = self.weights.iter().filter(|w| w.value > 0.0 || w.origin == Origin::Yours).collect();
        rows.sort_by(|a, b| b.value.total_cmp(&a.value));
        rows
    }

    /// Le soglie che ci sono, o che l'utente ha tolto.
    pub fn floors_set(&self) -> Vec<&FloorRow> {
        self.floors.iter().filter(|f| f.min.is_some() || f.origin == Origin::Yours).collect()
    }
}

/// Cosa succede se si salva, a parole e numeri pronti.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectView {
    pub lock: usize,
    pub discard: usize,
    /// Pezzi che non hanno più un verdetto.
    pub leave: usize,
    pub builds: Vec<BuildChange>,
    /// Perché le etichette non cambiano mai, se è così.
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuildChange {
    pub role: String,
    pub name: String,
    pub mode: String,
    pub before: Option<f64>,
    pub after: Option<f64>,
    pub pieces: usize,
    pub arm: bool,
}

impl BuildChange {
    /// «41 → 37»; coi decimali se senza sembrerebbe uguale.
    pub fn scores(&self) -> String {
        let whole = (points(self.before), points(self.after));
        match (self.before, self.after) {
            (Some(before), Some(after)) if whole.0 == whole.1 && (before - after).abs() >= 0.05 => format!("{before:.1} → {after:.1}").replace('.', ","),
            _ => format!("{} → {}", whole.0, whole.1),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Preview {
    /// Nessuna bozza.
    Nothing,
    Computing,
    Ready(EffectView),
}

const FIRST: &str = "Principale";

impl Panel {
    /// La scheda del personaggio aperto; con una bozza mostra quella.
    pub fn sheet(&self) -> Option<Sheet> {
        let (game, role) = (self.game.as_ref()?, self.detail.as_ref()?.row.id.clone());
        let choices = self.choices();
        let all = choices.modes(&role);
        let mode = all.iter().find(|m| m.0 == self.edit.mode).or(all.first())?.0.clone();
        let none = RoleGuide { role: role.clone(), ..Default::default() };
        let was = game.calculated(&role).unwrap_or(&none);
        let now = choices.guides(std::slice::from_ref(was)).into_iter().find(|g| g.role == role && g.mode == mode)?;
        let blank = Mode::default();
        let edits = choices.mode(&role, &mode).unwrap_or(&blank);
        let origin = |field: Field, silent: bool, base: Origin| match (edits.touched(&field), silent) {
            (true, _) => Origin::Yours,
            (_, true) => Origin::Silent,
            _ => base,
        };
        let name = |id: &str, name: &str| if name.is_empty() && id == BASE { FIRST.to_owned() } else { name.to_owned() };
        // Scelta a mano è la prima delle scelte; altrimenti l'hanno decisa le squadre, e lo dice l'ordine delle guide.
        let shown = self.edit.draft.as_ref().and_then(|d| d.game()).unwrap_or(game);
        let decided = shown.guides().iter().find(|g| g.role == role).map(|g| &g.mode).filter(|m| all.iter().any(|a| a.0 == **m));
        let by_hand = choices.by_hand().contains(&role);
        let squad = shown.squads.iter().enumerate().find(|(_, s)| s.members.iter().any(|m| m.role == role));
        let chosen = match squad {
            _ if by_hand => Chosen::You,
            Some((place, squad)) => Chosen::Squad { place, others: squad.members.iter().filter(|m| m.role != role).map(|m| game.role_name(&m.role)).collect() },
            None => Chosen::Nobody,
        };
        let in_use = if by_hand { all.first().map(|m| &m.0) } else { decided.or(all.first().map(|m| &m.0)) };
        let modes = all.iter().map(|(id, given)| ModeTab {
            id: id.clone(),
            name: name(id, given),
            in_use: Some(id) == in_use,
            touched: choices.mode(&role, id).is_some_and(|m| !m.untouched()),
        });
        let mut modes: Vec<ModeTab> = modes.collect();
        // A schermo l'ordine è fisso: mettere in uso una modalità non sposta le linguette.
        modes.sort_by_key(|m| m.id.parse::<u32>().unwrap_or(0));

        let stats = |ids: &[String]| ids.iter().map(|s| game.stat_name(s)).collect::<Vec<_>>();
        let mains = game.data.profile.slots.iter().map(|slot| {
            let (on, before) = (now.mains.get(&slot.id), was.mains.get(&slot.id));
            let field = Field::Mains(slot.id.clone());
            let wants = Wants {
                origin: origin(field.clone(), before.is_none(), Origin::Guide),
                options: options(on.map_or(&[], Vec::as_slice), slot.mains.iter().cloned(), |s| game.stat_name(s), |_| None),
                was: edits.touched(&field).then(|| stats(before.map_or(&[], Vec::as_slice))),
            };
            (slot.id.clone(), game.label(&slot.id), wants)
        });
        let lead = now.lead(&game.data.profile).map(|slot| LeadRow {
            slot: slot.to_owned(),
            slot_name: game.label(slot),
            wants: Wants {
                origin: origin(Field::Leads, was.leads.is_empty(), Origin::Guide),
                options: options(&game.plain_names(&now.leads), game.lead_names(slot).into_iter(), str::to_owned, |n| game.owned_named(n, slot)),
                was: edits.touched(&Field::Leads).then(|| game.plain_names(&was.leads)),
            },
            source: if was.leads_source.is_empty() && !was.leads.is_empty() { was.source.clone() } else { was.leads_source.clone() },
            doubled: now.lead_doubled,
        });
        let mut weights: Vec<WeightRow> = game.data.profile.subs.iter().map(|d| WeightRow {
            stat: d.stat.clone(),
            name: game.stat_name(&d.stat),
            value: now.weight(&d.stat),
            was: was.weight(&d.stat),
            origin: origin(Field::Weight(d.stat.clone()), was.weights.is_empty(), Origin::Calculated),
        }).collect();
        // Per il valore calcolato, non per quello scelto: una riga non si sposta mentre la si regola.
        weights.sort_by(|a, b| b.was.total_cmp(&a.was));
        let (floors, floors_note) = self.floors(game, &now, was, &origin);
        let mut sets = options(&now.sets, game.sets().into_keys(), str::to_owned, |s| game.owned_of_set(s));
        sets.iter_mut().for_each(|c| c.pieces = now.pieces.get(&c.id).copied());
        Some(Sheet {
            name: game.role_name(&role),
            touched: !edits.untouched(),
            source: was.source.clone(),
            lead,
            sets: Wants {
                origin: origin(Field::Sets, was.sets.is_empty(), Origin::Guide),
                options: sets,
                was: edits.touched(&Field::Sets).then(|| was.sets.clone()),
            },
            other_sets: now.dissent.as_ref().map(|d| OtherSets {
                source: d.source.clone(),
                names: d.sets.iter().map(|(set, n)| format!("{n} {set}")).collect(),
                ids: d.sets.iter().map(|s| s.0.clone()).collect(),
            }),
            mains: mains.collect(),
            weights,
            weapons: Wants {
                origin: origin(Field::Weapons, was.weapons.is_empty(), Origin::Guide),
                options: game.weapon_options(&role, &now.weapons),
                was: edits.touched(&Field::Weapons).then(|| was.weapons.iter().map(|w| game.weapon_name(w)).collect()),
            },
            floors,
            floors_note,
            modes,
            mode,
            chosen,
            role,
        })
    }

    fn floors(&self, game: &Game, now: &RoleGuide, was: &RoleGuide, origin: &dyn Fn(Field, bool, Origin) -> Origin) -> (Vec<FloorRow>, Option<String>) {
        let bases = game.data.catalog.ready().and_then(|c| c.bases.as_ref());
        // Con una bozza il valore raggiunto è quello di dopo, appena calcolato.
        let shown = match &self.edit.draft {
            Some(draft) => draft.game(),
            None => Some(game),
        };
        let proposal = shown.and_then(|g| g.proposals.iter().find(|p| p.role == now.role && p.mode == now.mode));
        let checks = proposal.map(|p| &p.floors[..]).unwrap_or_default();
        let known = bases.and_then(|b| b.roles.get(&now.role)).into_iter().flat_map(|r| r.base.keys());
        let mut stats: Vec<&String> = was.floors.keys().chain(now.floors.keys()).chain(known).collect();
        let mut seen = std::collections::BTreeSet::new();
        stats.retain(|s| seen.insert(*s));
        let row = |stat: &String| {
            let reached = checks.iter().find(|c| c.stat == *stat).map(|c| c.value.clone());
            let percent = game.data.profile.stats.iter().any(|s| s.id == *stat && s.percent);
            let (min, before) = (now.floors.get(stat).copied(), was.floors.get(stat).copied());
            let most = [min, before, reached.as_ref().and_then(|r| r.as_ref().ok().copied())].into_iter().flatten().fold(0.0, f64::max);
            FloorRow {
                stat: stat.clone(),
                name: game.stat_name(stat),
                percent,
                min,
                was: before,
                origin: origin(Field::Floor(stat.clone()), before.is_none(), Origin::Guide),
                reached,
                top: if percent { f64::max(300.0, most * 1.25) } else { f64::max(4000.0, most * 1.5) },
            }
        };
        let note = bases.is_none().then(|| "Di questo gioco non si conoscono ancora i valori di partenza dei personaggi: le soglie non cambiano la build.".to_owned());
        (stats.into_iter().map(row).collect(), note)
    }

    pub fn preview(&self) -> Preview {
        let (Some(draft), Some(game)) = (&self.edit.draft, &self.game) else { return Preview::Nothing };
        let Some(effect) = draft.effect().filter(|_| draft.kind() == Kind::Change) else { return Preview::Computing };
        let choices = draft.choices();
        let saved = game.data.book.ready().map(|b| &b.now);
        let mode = |b: &Rebuild| {
            let all = choices.modes(&b.role).into_iter().chain(saved.into_iter().flat_map(|c| c.modes(&b.role)));
            all.into_iter().find(|m| m.0 == b.mode).map(|m| if m.1.is_empty() { FIRST.into() } else { m.1 }).unwrap_or_default()
        };
        let builds = effect.builds.iter().map(|b| BuildChange {
            name: game.role_name(&b.role),
            mode: mode(b),
            role: b.role.clone(),
            before: b.before,
            after: b.after,
            pieces: b.pieces,
            arm: b.arm,
        });
        let mut builds: Vec<BuildChange> = builds.collect();
        // Prima il personaggio che si sta cambiando.
        let open = self.detail.as_ref().map(|d| d.row.id.clone());
        builds.sort_by_key(|b| Some(&b.role) != open.as_ref());
        let free: Vec<_> = game.data.inventory.ready().into_iter().flat_map(|i| &i.gear).filter(|g| g.equipped_by.is_none()).collect();
        let blind = free.iter().filter(|g| g.locked.is_none()).count();
        Preview::Ready(EffectView {
            lock: effect.becoming(Label::Lock),
            discard: effect.becoming(Label::Discard),
            leave: effect.becoming(Label::Leave),
            builds,
            note: (blind > 0).then(|| format!("Di {blind} pezzi liberi su {} non si è letto se sono bloccati: finché non si leggono non si toccano, qualunque sia la scelta.", free.len())),
        })
    }
}

/// Prima quelli voluti nel loro ordine, poi gli altri.
fn options(on: &[String], all: impl Iterator<Item = String>, name: impl Fn(&str) -> String, owned: impl Fn(&str) -> Option<usize>) -> Vec<Choice> {
    let rest = all.filter(|id| !on.contains(id)).map(|id| (id, false)).collect::<Vec<_>>();
    let make = |(id, on): (String, bool)| Choice { name: name(&id), owned: owned(&id), pieces: None, id, on };
    on.iter().map(|id| (id.clone(), true)).chain(rest).map(make).collect()
}

impl Game {
    /// I nomi senza l'aspetto, ognuno una volta sola. Un aspetto di un pezzo che non si conosce resta com'è.
    pub(crate) fn plain_names(&self, names: &[String]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        names.iter().map(|n| self.plain(n)).for_each(|n| if !out.iter().any(|o| o == n) { out.push(n.to_owned()) });
        out
    }

    fn plain<'a>(&self, name: &'a str) -> &'a str {
        let plain = self.data.profile.plain(name);
        if plain != name && self.piece_names().any(|n| n == plain) { plain } else { name }
    }

    /// Ogni nome di pezzo che compare nei dati.
    fn piece_names(&self) -> impl Iterator<Item = &String> {
        let catalog = self.data.catalog.ready().into_iter().flat_map(|c| c.gear_sets.keys());
        let owned = self.data.inventory.ready().into_iter().flat_map(|i| &i.gear).map(|g| &g.name);
        catalog.chain(self.calculated.iter().flat_map(|g| &g.leads)).chain(owned)
    }

    /// Fra cosa scegliere il pezzo principale: quelli consigliati a qualcuno per questo posto e quelli posseduti, in ordine di nome.
    fn lead_names(&self, slot: &str) -> Vec<String> {
        let guides = self.calculated.iter().filter(|g| g.lead(&self.data.profile) == Some(slot)).flat_map(|g| &g.leads);
        let owned = self.data.inventory.ready().into_iter().flat_map(|i| &i.gear).filter(|g| g.slot == slot).map(|g| &g.name);
        let mut names = self.plain_names(&guides.chain(owned).cloned().collect::<Vec<_>>());
        names.sort();
        names
    }

    fn owned_named(&self, name: &str, slot: &str) -> Option<usize> {
        Some(self.data.inventory.ready()?.gear.iter().filter(|g| g.slot == slot && self.plain(&g.name) == name).count())
    }

    /// Ogni aspetto dei pezzi scelti, ciascuno dopo il suo: è così che li scrive anche la guida.
    pub(crate) fn with_looks(&self, names: &[String]) -> Vec<String> {
        let all: std::collections::BTreeSet<&String> = self.piece_names().collect();
        let looks = |name: &String| all.iter().filter(|n| **n != name && self.plain(n) == name).map(|n| (*n).clone()).collect::<Vec<_>>();
        names.iter().flat_map(|n| std::iter::once(n.clone()).chain(looks(n))).collect()
    }

    /// Ogni set che esiste.
    fn sets(&self) -> BTreeMap<String, ()> {
        let catalog = self.data.catalog.ready();
        let all = catalog.into_iter().flat_map(|c| c.gear_sets.values().flatten()).chain(self.calculated.iter().flat_map(|g| &g.sets));
        all.map(|s| (s.clone(), ())).collect()
    }

    fn owned_of_set(&self, set: &str) -> Option<usize> {
        Some(self.data.inventory.ready()?.gear.iter().filter(|g| g.set == set).count())
    }

    fn weapon_name(&self, id: &str) -> String {
        let known = self.data.catalog.ready().and_then(|c| c.weapons.iter().find(|w| w.id == id));
        known.map_or_else(|| id.to_owned(), |w| w.name.clone())
    }

    /// Le armi che può impugnare, prima quelle che ci sono. Se del personaggio non si sa il tipo, solo quelle già volute.
    fn weapon_options(&self, role: &str, on: &[String]) -> Vec<Choice> {
        let inventory = self.data.inventory.ready();
        // Un elenco mai letto non vuol dire «nessuna».
        let owned = |id: &str| {
            let all = &inventory?.weapons;
            (!all.is_empty()).then(|| all.iter().filter(|w| w.weapon == id).count())
        };
        let catalog = self.data.catalog.ready();
        let fit = catalog.into_iter().flat_map(|c| c.weapons.iter().filter(|w| c.arms.fits(role, &w.id) == Some(true)));
        let mut all: Vec<(bool, &str, String)> = fit.map(|w| (owned(&w.id).unwrap_or(0) == 0, w.name.as_str(), w.id.clone())).collect();
        all.sort();
        options(on, all.into_iter().map(|w| w.2), |id| self.weapon_name(id), owned)
    }
}
