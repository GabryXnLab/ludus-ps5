//! Tenere o segnare come scarto: il verdetto su un pezzo guarda tutti i personaggi, non solo chi lo cercava.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::model::{Gear, Inventory, RoleGuide};
use crate::profile::GameProfile;
use crate::{score, upgrade};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Label {
    /// In uso, o già bloccato e serve: è giusto così.
    Keep,
    /// Serve a qualcuno e non è bloccato.
    Lock,
    Discard,
    /// Il verdetto manca: elenco dei personaggi incompleto, guida assente, blocco non letto, rarità ignota o gioco in cui lo scarto distrugge. Non si tocca.
    Leave,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Verdict {
    pub gear: String,
    pub label: Label,
    /// A chi può servire, con la probabilità di battere ciò che ha: il più favorito per primo.
    pub useful_for: Vec<(String, f64)>,
}

/// I personaggi che contano nel giudizio: quelli posseduti, con ciò che indossano, e se si vuole gli altri, a mani vuote.
pub struct Roster<'a> {
    /// Tutte le modalità, anche quelle non in uso: un pezzo che serve a una sola si tiene.
    guides: Vec<&'a RoleGuide>,
    /// Punteggio del pezzo più debole di (personaggio, modalità, slot, se il nome non è quello voluto nel posto principale): lì un
    /// pezzo sbagliato non si confronta con uno giusto. Assente = slot mai occupato.
    weakest: BTreeMap<(&'a str, &'a str, &'a str, bool), f64>,
    /// Chi ha ancora un posto libero, dove qualunque pezzo giusto è un guadagno.
    open: BTreeSet<&'a str>,
    /// Falso se manca un personaggio o la guida di uno: non si può escludere che un pezzo gli serva.
    complete: bool,
    others: &'a [String],
}

impl<'a> Roster<'a> {
    /// `others`: i personaggi non posseduti che contano ([`crate::Choices::others`]).
    pub fn new(profile: &GameProfile, guides: &'a [RoleGuide], inventory: &'a Inventory, others: &'a [String]) -> Self {
        let guides: Vec<&RoleGuide> = guides.iter().filter(|g| counts(inventory, others, &g.role)).collect();
        let (mut weakest, mut open) = (BTreeMap::new(), BTreeSet::new());
        for guide in &guides {
            let worn = || inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&guide.role));
            if worn().count() < profile.pieces {
                open.insert(guide.role.as_str());
            }
            for g in worn() {
                let Some(s) = score::gear(profile, guide, g) else { continue };
                let other = score::leads(profile, guide, g) == Some(false);
                weakest.entry((guide.role.as_str(), guide.mode.as_str(), g.slot.as_str(), other)).and_modify(|v: &mut f64| *v = v.min(s)).or_insert(s);
            }
        }
        let known = |id: &String| guides.iter().any(|g| g.role == *id && !g.sets.is_empty());
        let complete = inventory.roles_complete && inventory.roles.iter().map(|r| &r.id).chain(others).all(known);
        Self { guides, weakest, open, complete, others }
    }

    /// Le guide che `other` non ha uguali; `None` se i due elenchi non sono completi allo stesso modo.
    pub(crate) fn differing(&self, other: &Self) -> Option<Vec<&'a RoleGuide>> {
        (self.complete == other.complete).then(|| self.guides.iter().copied().filter(|g| !other.guides.contains(g)).collect())
    }

    /// Ciò che queste guide dicono del pezzo: (serve a qualcuno, qualcuno tace).
    pub(crate) fn opinion(&self, guides: &[&RoleGuide], profile: &GameProfile, gear: &Gear, min_chance: f64) -> (bool, bool) {
        let useful = |g: &&RoleGuide| {
            let chance = self.use_of(profile, g, gear);
            chance >= min_chance && chance > 0.0
        };
        (guides.iter().any(useful), guides.iter().any(|g| self.silent(profile, g, gear)))
    }

    /// Una guida che vuole questo set ma tace sullo slot, non dà la soglia a cui serve la sua principale, o non dice quale
    /// pezzo va nel posto principale, non dice che è inutile.
    fn silent(&self, profile: &GameProfile, guide: &RoleGuide, gear: &Gear) -> bool {
        if guide.dissent.as_ref().is_some_and(|d| d.disputed.contains(&gear.set)) {
            return true;
        }
        let floor = profile.labels.thresholds.contains(&gear.main) && !guide.floors.contains_key(&gear.main);
        (guide.sets.contains(&gear.set) && (floor || !guide.mains.contains_key(&gear.slot)))
            || guide.lead(profile) == Some(&gear.slot) && guide.leads.is_empty() && nameless(self.others, &guide.role, guide.sets.contains(&gear.set))
    }

    /// Probabilità che il pezzo migliori ciò che il personaggio indossa.
    fn use_of(&self, profile: &GameProfile, guide: &RoleGuide, gear: &Gear) -> f64 {
        let other = score::leads(profile, guide, gear) == Some(false);
        let now = self.weakest.get(&(guide.role.as_str(), guide.mode.as_str(), gear.slot.as_str(), other)).copied();
        // Una principale che serve a una soglia vale come una di quelle volute.
        let slot = profile.slots.iter().find(|s| s.id == gear.slot);
        let floor = slot.is_some_and(|s| guide.floor_mains(s).any(|m| *m == gear.main));
        let widened = guide.mains.get(&gear.slot).filter(|m| floor && !m.contains(&gear.main)).map(|_| {
            let mut wide = guide.clone();
            wide.mains.entry(gear.slot.clone()).or_default().push(gear.main.clone());
            wide
        });
        let guide = widened.as_ref().unwrap_or(guide);
        let right = (!other || guide.lead_doubled) && guide.sets.contains(&gear.set) && guide.mains.get(&gear.slot).is_some_and(|m| m.contains(&gear.main));
        if right {
            let now = if self.open.contains(guide.role.as_str()) { 0.0 } else { now.unwrap_or(0.0) };
            // Oltre il pezzo attuale, non alla pari: un doppione non è un miglioramento.
            return upgrade::chance(profile, guide, gear, now + 1e-6 + now * 1e-9);
        }
        // Set o principale sbagliati: vale solo per com'è già (un avanzo livellato), non per ciò che potrebbe diventare,
        // altrimenti ogni pezzo nuovo andrebbe tenuto per chi oggi è messo male.
        let better = now.zip(score::gear(profile, guide, gear)).is_some_and(|(now, s)| s > now + 1e-6);
        f64::from(u8::from(better))
    }
}

fn counts(inventory: &Inventory, others: &[String], role: &String) -> bool {
    inventory.roles.iter().any(|r| r.id == *role) || others.contains(role)
}

/// Dove non si sa quale pezzo va nel posto principale di `role` non si scarta: di nessun set se è posseduto (proprietario,
/// 2026-12-30), solo dei suoi se non lo è, altrimenti un personaggio che non c'è fermerebbe tutto.
fn nameless(others: &[String], role: &String, own_set: bool) -> bool {
    own_set || !others.contains(role)
}

/// Un pezzo già al massimo ha probabilità 0 o 1: la stessa regola vale per i drop nuovi e per gli avanzi.
pub fn review(profile: &GameProfile, roster: &Roster, gear: &Gear, min_chance: f64) -> Verdict {
    let verdict = |label, useful_for| Verdict { gear: gear.id.clone(), label, useful_for };
    if profile.is_junk(gear) && gear.equipped_by.is_none() {
        return verdict(if gear.locked.is_none() { Label::Leave } else { Label::Discard }, Vec::new());
    }
    if gear.locked == Some(true) || gear.equipped_by.is_some() {
        return verdict(Label::Keep, Vec::new());
    }
    if profile.rarity(gear.rarity).is_none() {
        return verdict(Label::Leave, Vec::new());
    }
    let mut useful: Vec<(String, f64)> =
        roster.guides.iter().map(|g| (g.role.clone(), roster.use_of(profile, g, gear))).filter(|u| u.1 >= min_chance && u.1 > 0.0).collect();
    useful.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut seen = BTreeSet::new();
    useful.retain(|u| seen.insert(u.0.clone()));
    let unknown = !roster.complete || gear.locked.is_none() || roster.guides.iter().any(|g| roster.silent(profile, g, gear));
    let label = match useful.first() {
        Some(_) if gear.locked == Some(false) => Label::Lock,
        Some(_) => Label::Leave,
        None if unknown || !profile.labels.discard_is_label => Label::Leave,
        None => Label::Discard,
    };
    verdict(label, useful)
}

/// Cosa serve ai personaggi che contano, tutti insieme: (set, slot, principale) → chi la vuole. Basta a giudicare un pezzo
/// appena trovato, che oltre a questo ha solo la statistica fissa del suo slot, uguale per tutti.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    by: BTreeMap<(String, String, String), BTreeSet<String>>,
    /// (set, slot) che qualcuno vuole senza dire con quale principale.
    silent: BTreeSet<(String, String)>,
    /// (set, slot, principale) che servirebbe a una soglia che la guida di qualcuno non dà.
    unsure: BTreeSet<(String, String, String)>,
    /// Set → i personaggi per cui le fonti non concordano ([`crate::model::Dissent`]).
    disputed: BTreeMap<String, BTreeSet<String>>,
    /// Il posto principale di ognuno, dove conta anche il nome: uno per personaggio e modalità.
    leads: Vec<LeadAsk>,
    complete: bool,
}

/// Perché un pezzo che nessuno vuole non si scarta.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Doubt {
    /// Manca un personaggio posseduto, o la guida di uno che conta.
    Roles,
    /// Le fonti non concordano sul set per questi personaggi (id).
    Sets(Vec<String>),
    /// Una guida vuole il set e non dice niente dello slot.
    Slot,
    /// La principale serve a una soglia che una guida non dà.
    Floor,
    /// Non si sa quale pezzo serve nel posto principale di questi personaggi (id).
    Lead(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
struct LeadAsk {
    role: String,
    slot: String,
    sets: BTreeSet<String>,
    mains: BTreeSet<String>,
    /// Vuoto = non si sa quale serve.
    names: BTreeSet<String>,
    /// Ne serve anche un secondo, con un nome qualsiasi.
    doubled: bool,
    /// Senza nomi ferma lo scarto in ogni set, non solo nei suoi.
    everywhere: bool,
}

impl LeadAsk {
    /// Non si sa quale pezzo serve, e questo potrebbe esserlo.
    fn silent(&self, set: &str, slot: &str) -> bool {
        self.names.is_empty() && self.slot == slot && (self.everywhere || self.sets.contains(set))
    }

    fn wants(&self, gear: &Gear) -> bool {
        let named = self.names.is_empty() || self.doubled || self.names.contains(&gear.name);
        self.slot != gear.slot || named && self.sets.contains(&gear.set) && self.mains.contains(&gear.main)
    }
}

impl Wanted {
    /// `guides` di più fonti insieme: si scarta solo ciò che nessuna vuole. `others` come in [`Roster::new`].
    pub fn new(profile: &GameProfile, guides: &[RoleGuide], inventory: &Inventory, others: &[String]) -> Self {
        let (mut by, mut silent) = (BTreeMap::<_, BTreeSet<String>>::new(), BTreeSet::new());
        let mut unsure = BTreeSet::new();
        let mut leads = Vec::new();
        let mut complete = inventory.roles_complete;
        complete &= inventory.roles.iter().map(|r| &r.id).chain(others).all(|id| guides.iter().any(|g| g.role == *id && !g.sets.is_empty()));
        let counted = guides.iter().filter(|g| counts(inventory, others, &g.role));
        let mut disputed = BTreeMap::<String, BTreeSet<String>>::new();
        for (role, dissent) in counted.clone().filter_map(|g| Some((&g.role, g.dissent.as_ref()?))) {
            for set in &dissent.disputed {
                disputed.entry(set.clone()).or_default().insert(role.clone());
            }
        }
        let def = |slot: &str| profile.slots.iter().find(|s| s.id == slot);
        // Le fonti si uniscono dentro una modalità: il set di una con la principale di un'altra non serve a nessuno.
        for (role, mode) in counted.map(|g| (&g.role, &g.mode)).collect::<BTreeSet<_>>() {
            let own = || guides.iter().filter(|g| g.role == *role && g.mode == *mode);
            let naming = own().find(|g| !g.leads.is_empty()).or_else(|| own().next());
            if let Some(slot) = naming.and_then(|g| g.lead(profile)) {
                leads.push(LeadAsk {
                    role: role.clone(),
                    slot: slot.to_owned(),
                    sets: own().flat_map(|g| &g.sets).cloned().collect(),
                    // Anche quelle che servono a una soglia, come sotto in `by`: altrimenti chi le vuole risulterebbe non volerle.
                    mains: own()
                        .flat_map(|g| g.mains.get(slot).into_iter().flatten().chain(def(slot).into_iter().flat_map(|d| g.floor_mains(d))))
                        .cloned()
                        .collect(),
                    names: own().flat_map(|g| &g.leads).cloned().collect(),
                    doubled: own().any(|g| g.lead_doubled),
                    everywhere: nameless(others, role, false),
                });
            }
            for (set, slot) in own().flat_map(|g| &g.sets).flat_map(|set| profile.slots.iter().map(move |s| (set, s))) {
                let (def, slot) = (slot, &slot.id);
                let mut mains = own().filter_map(|g| g.mains.get(slot)).flatten().peekable();
                if mains.peek().is_none() {
                    silent.insert((set.clone(), slot.clone()));
                }
                let missing = profile.labels.thresholds.iter().filter(|t| def.mains.contains(t) && !own().any(|g| g.floors.contains_key(*t)));
                unsure.extend(missing.map(|t| (set.clone(), slot.clone(), t.clone())));
                for main in mains.chain(own().flat_map(|g| g.floor_mains(def))) {
                    by.entry((set.clone(), slot.clone(), main.clone())).or_default().insert(role.clone());
                }
            }
        }
        Self { by, silent, unsure, disputed, leads, complete }
    }

    /// Chi vuole un pezzo con questo set, slot e principale, e nel posto principale con questo nome.
    pub fn roles<'a>(&'a self, gear: &'a Gear) -> impl Iterator<Item = &'a String> {
        let named = move |role: &&String| {
            let mut own = self.leads.iter().filter(|a| a.role == **role).peekable();
            own.peek().is_none() || own.any(|a| a.wants(gear))
        };
        self.by.get(&(gear.set.clone(), gear.slot.clone(), gear.main.clone())).into_iter().flatten().filter(named)
    }

    /// Il primo motivo per non scartare un pezzo che nessuno vuole. `None` = si può.
    pub fn doubt(&self, gear: &Gear) -> Option<Doubt> {
        let leads: Vec<String> = self.unnamed(gear).cloned().collect();
        if !self.complete {
            Some(Doubt::Roles)
        } else if let Some(roles) = self.disputed.get(&gear.set) {
            Some(Doubt::Sets(roles.iter().cloned().collect()))
        } else if self.silent.contains(&(gear.set.clone(), gear.slot.clone())) {
            Some(Doubt::Slot)
        } else if self.unsure.contains(&(gear.set.clone(), gear.slot.clone(), gear.main.clone())) {
            Some(Doubt::Floor)
        } else {
            (!leads.is_empty()).then_some(Doubt::Lead(leads))
        }
    }

    /// Chi ferma lo scarto di questo pezzo perché non si sa quale serve nel suo posto principale.
    pub fn unnamed<'a>(&'a self, gear: &'a Gear) -> impl Iterator<Item = &'a String> {
        self.leads.iter().filter(|a| a.silent(&gear.set, &gear.slot)).map(|a| &a.role)
    }

    /// Di un set: (slot, principale) → chi la vuole. È la tabella da far vedere prima di mettere etichette.
    pub fn of_set<'a>(&'a self, set: &'a str) -> impl Iterator<Item = (&'a str, &'a str, &'a BTreeSet<String>)> {
        self.by.iter().filter(move |((s, ..), _)| s == set).map(|((_, slot, main), roles)| (slot.as_str(), main.as_str(), roles))
    }

    /// Il verdetto su un pezzo mai potenziato; per gli altri c'è [`review`], che guarda le secondarie. Un'etichetta messa a mano
    /// si rivede come le altre (proprietario, 2026-12-30): un blocco che non serve a nessuno diventa scarto, uno scarto che serve blocco.
    pub fn fresh(&self, profile: &GameProfile, gear: &Gear) -> Label {
        if gear.equipped_by.is_some() {
            return Label::Keep;
        }
        if profile.is_junk(gear) {
            return if gear.locked.is_none() { Label::Leave } else { Label::Discard };
        }
        if gear.locked.is_none() || gear.level > 0 || !gear.subs.is_empty() || profile.rarity(gear.rarity).is_none() {
            return Label::Leave;
        }
        if self.roles(gear).next().is_some() {
            return if gear.locked == Some(true) { Label::Keep } else { Label::Lock };
        }
        if self.doubt(gear).is_some() || !profile.labels.discard_is_label { Label::Leave } else { Label::Discard }
    }
}

/// Un piano automatico del gioco: di un set, le principali da tenere per slot. Il resto del set si scarta.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct AutoPlan {
    pub set: String,
    pub keep: BTreeMap<String, BTreeSet<String>>,
    /// Principali che nessuno vuole ma che il piano non deve scartare, per slot: potrebbero servire a una soglia che non si sa.
    pub unsure: BTreeMap<String, BTreeSet<String>>,
    /// Slot su cui almeno una guida tace, tutti se le fonti non concordano sul set, o dove non si sa quale pezzo va nel posto principale: il piano non deve scartarci niente.
    pub unknown: BTreeSet<String>,
    /// Slot dove conta anche quale pezzo è: ciò che il piano tiene va rivisto con [`Wanted::fresh`].
    pub by_name: BTreeSet<String>,
}

/// I piani da impostare, dalle stesse regole di [`Wanted::fresh`], al più quanti ne ammette il gioco (prima i set più usati). Gli
/// altri set restano senza piano, cioè senza scarto automatico. Nessun piano se manca un personaggio o la guida di uno.
pub fn auto_plans(profile: &GameProfile, wanted: &Wanted) -> Vec<AutoPlan> {
    if !wanted.complete {
        return Vec::new();
    }
    let sets: BTreeSet<&String> = wanted.by.keys().map(|k| &k.0).chain(wanted.silent.iter().map(|k| &k.0)).collect();
    // Dove manca un nome non si scarta, come in `fresh`.
    let nameless = |set: &String| wanted.leads.iter().filter(|a| a.silent(set, &a.slot)).map(|a| a.slot.clone()).collect();
    let plan = |set: &String| {
        let mut plan = AutoPlan { set: set.clone(), unknown: nameless(set), ..Default::default() };
        let mut users = BTreeSet::new();
        for (slot, main, roles) in wanted.of_set(set) {
            plan.keep.entry(slot.to_owned()).or_default().insert(main.to_owned());
            users.extend(roles);
        }
        plan.unknown.extend(wanted.silent.iter().filter(|k| k.0 == *set).map(|k| k.1.clone()));
        if wanted.disputed.contains_key(set) {
            plan.unknown.extend(profile.slots.iter().map(|s| s.id.clone()));
        }
        for (_, slot, main) in wanted.unsure.iter().filter(|k| k.0 == *set) {
            if !plan.keep.get(slot).is_some_and(|k| k.contains(main)) {
                plan.unsure.entry(slot.clone()).or_default().insert(main.clone());
            }
        }
        plan.by_name = wanted.leads.iter().filter(|a| a.sets.contains(set) && !a.names.is_empty()).map(|a| a.slot.clone()).collect();
        (users.len(), plan)
    };
    let mut plans: Vec<_> = sets.into_iter().map(plan).collect();
    plans.sort_by_key(|p| std::cmp::Reverse(p.0));
    plans.into_iter().take(profile.labels.auto_plans).map(|p| p.1).collect()
}
