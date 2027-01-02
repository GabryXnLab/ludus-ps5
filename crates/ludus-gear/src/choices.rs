//! Le scelte dell'utente sopra i valori calcolati. Si salva solo la differenza: un campo mai toccato segue il catalogo nuovo, e
//! togliere la differenza è tornare al principio.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::aims::{AimEdits, AimField};
use crate::catalog::Catalog;
use crate::model::{Inventory, RoleGuide};
use crate::profile::GameProfile;
use crate::store;
use crate::wanted::NeedKey;

/// La modalità che esiste sempre: quella calcolata, con o senza modifiche.
pub const BASE: &str = "";
/// [`RoleChoices::active`] quando quella calcolata è scelta a mano. Non è l'id di nessuna modalità, quindi vale [`BASE`] anche
/// per chi non lo conosce.
const BASE_BY_HAND: &str = "base";
/// Passi che si possono annullare.
const KEPT: usize = 100;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Choices {
    /// Per id del personaggio. Chi non c'è è come lo calcola il software.
    pub roles: BTreeMap<String, RoleChoices>,
    /// Non si scrive finché è quella di partenza: un programma che non la conosce rifiuterebbe il file.
    #[serde(skip_serializing_if = "Scope::is_start")]
    pub scope: Scope,
    /// Come [`Self::scope`]: scritta solo se non è quella di partenza.
    #[serde(skip_serializing_if = "TeamStrength::is_start")]
    pub team_strength: TeamStrength,
    /// Quanta energia si può spendere in battaglie in 24 ore. Di partenza nessun tetto: si combatte finché ne resta per una battaglia
    /// (proprietario, 1/1/2027).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub energy_limit: Option<u32>,
    /// Quanto deve rendere ogni scambio, in percento. Assente = quello degli obiettivi di partenza.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_gain: Option<f64>,
    /// Gli id dei personaggi, il più importante per primo: i pezzi vanno prima a lui. Chi non c'è viene dopo.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub role_order: Vec<String>,
    /// Le righe di «Da farmare» che l'utente non vuole cercare adesso.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub set_aside: Vec<NeedKey>,
    /// Squadra ([`crate::teams::key`]) → i posti come li vuole l'utente. Vuota = quella consigliata non si usa; una chiave che nessuna
    /// consigliata ha è una squadra dell'utente.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub teams: BTreeMap<String, Vec<Vec<String>>>,
}

/// Come la forza dei membri fa quella della squadra.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamStrength {
    /// L'attaccante principale conta metà, gli altri insieme l'altra metà.
    #[default]
    MainHalf,
    Even,
}

impl TeamStrength {
    fn is_start(&self) -> bool {
        *self == Self::default()
    }

    /// `main` = il posto dell'attaccante principale; senza, contano tutti uguale.
    pub fn of(self, members: &[f64], main: Option<usize>) -> f64 {
        let mean = |sum: f64, n: usize| sum / n.max(1) as f64;
        let sum: f64 = members.iter().sum();
        match main.and_then(|n| members.get(n)) {
            Some(first) if self == Self::MainHalf && members.len() > 1 => (first + mean(sum - first, members.len() - 1)) / 2.0,
            _ => mean(sum, members.len()),
        }
    }
}

/// Per quali personaggi si giudica se un pezzo va tenuto. Build, squadre e punteggi restano su quelli posseduti.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Tutti quelli del gioco: un pezzo distrutto non torna, e un personaggio può arrivare domani.
    #[default]
    All,
    Owned,
}

impl Scope {
    fn is_start(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RoleChoices {
    /// La modalità in uso scelta a mano. Vuoto = la sceglie il calcolo ([`crate::teams`]).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub active: String,
    /// [`BASE`] c'è solo se è stata modificata o rinominata.
    pub modes: BTreeMap<String, Mode>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mode {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sets: Option<Vec<String>>,
    /// Per slot.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub mains: BTreeMap<String, Vec<String>>,
    /// Per statistica.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub weights: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapons: Option<Vec<String>>,
    /// `None` = nessuna soglia, anche se la guida ne ha una.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub floors: BTreeMap<String, Option<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leads: Option<Vec<String>>,
    /// Quanti pezzi di un set.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pieces: BTreeMap<String, usize>,
    /// Gli obiettivi sul totale, tranne i minimi, che sono `floors`.
    #[serde(skip_serializing_if = "AimEdits::is_empty")]
    pub aim: AimEdits,
}

/// Un valore che si può cambiare e riportare al principio da solo.
#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    Sets,
    Mains(String),
    Weight(String),
    Weapons,
    Floor(String),
    Leads,
    Pieces(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Il primo conta di più.
    Sets(Vec<String>),
    Mains(String, Vec<String>),
    /// 0-1; 0 = non serve.
    Weight(String, f64),
    Weapons(Vec<String>),
    Floor(String, Option<f64>),
    /// Nomi per il posto principale, il preferito per primo.
    Leads(Vec<String>),
    /// Quanti pezzi di un set.
    Pieces(String, usize),
}

impl Mode {
    fn apply(&self, guide: &mut RoleGuide) {
        if let Some(sets) = &self.sets {
            guide.sets.clone_from(sets);
            guide.dissent = None;
        }
        if let Some(weapons) = &self.weapons {
            guide.weapons.clone_from(weapons);
        }
        if let Some(leads) = &self.leads {
            guide.leads.clone_from(leads);
        }
        guide.pieces.extend(self.pieces.clone());
        guide.gear.clone_from(&self.aim.gear);
        guide.mains.extend(self.mains.clone());
        guide.weights.extend(self.weights.clone());
        for (stat, min) in &self.floors {
            match min {
                Some(min) => guide.floors.insert(stat.clone(), *min),
                None => guide.floors.remove(stat),
            };
        }
    }

    pub fn touched(&self, field: &Field) -> bool {
        match field {
            Field::Sets => self.sets.is_some(),
            Field::Mains(slot) => self.mains.contains_key(slot),
            Field::Weight(stat) => self.weights.contains_key(stat),
            Field::Weapons => self.weapons.is_some(),
            Field::Leads => self.leads.is_some(),
            Field::Floor(stat) => self.floors.contains_key(stat),
            Field::Pieces(set) => self.pieces.contains_key(set),
        }
    }

    /// Vero se i valori sono tutti quelli calcolati.
    pub fn untouched(&self) -> bool {
        Self { name: String::new(), ..self.clone() } == Self::default()
    }

    fn clear(&mut self, field: &Field) {
        match field {
            Field::Sets => self.sets = None,
            Field::Mains(slot) => drop(self.mains.remove(slot)),
            Field::Weight(stat) => drop(self.weights.remove(stat)),
            Field::Weapons => self.weapons = None,
            Field::Leads => self.leads = None,
            Field::Floor(stat) => drop(self.floors.remove(stat)),
            Field::Pieces(set) => drop(self.pieces.remove(set)),
        }
    }
}

impl RoleChoices {
    /// Le modalità, quella in uso per prima.
    fn order(&self) -> Vec<&str> {
        let all: BTreeSet<&str> = self.modes.keys().map(String::as_str).chain([BASE]).collect();
        let active = if all.contains(self.active.as_str()) { self.active.as_str() } else { BASE };
        [active].into_iter().chain(all.into_iter().filter(|m| *m != active)).collect()
    }
}

impl Choices {
    /// Le guide da usare al posto di quelle calcolate: una per modalità, e per ogni personaggio quella in uso per prima.
    pub fn guides(&self, calculated: &[RoleGuide]) -> Vec<RoleGuide> {
        let known: BTreeSet<&str> = calculated.iter().map(|g| g.role.as_str()).collect();
        // Chi non ha una guida può averne una tutta scritta dall'utente.
        let own = self.roles.keys().filter(|r| !known.contains(r.as_str())).map(|r| RoleGuide { role: r.clone(), ..Default::default() });
        let mut out = Vec::new();
        for guide in calculated.iter().cloned().chain(own) {
            let Some(role) = self.roles.get(&guide.role) else {
                out.push(guide);
                continue;
            };
            for id in role.order() {
                let mut mode = RoleGuide { mode: id.to_owned(), ..guide.clone() };
                if let Some(edits) = role.modes.get(id) {
                    edits.apply(&mut mode);
                }
                out.push(mode);
            }
        }
        out
    }

    /// Lo stesso catalogo con le guide volute.
    pub fn apply(&self, mut catalog: Catalog) -> Catalog {
        catalog.guides = self.guides(&catalog.guides);
        catalog
    }

    /// I personaggi non posseduti che contano per tenere o scartare un pezzo.
    pub fn others(&self, catalog: &Catalog, inventory: &Inventory) -> Vec<String> {
        let ids = catalog.roles.iter().filter(|_| self.scope == Scope::All).map(|r| &r.id);
        ids.filter(|id| inventory.roles.iter().all(|r| r.id != **id)).cloned().collect()
    }

    pub fn mode(&self, role: &str, mode: &str) -> Option<&Mode> {
        self.roles.get(role)?.modes.get(mode)
    }

    /// (id, nome) delle modalità, quella in uso per prima. Il nome di quella calcolata è vuoto finché non lo si sceglie.
    pub fn modes(&self, role: &str) -> Vec<(String, String)> {
        let Some(role) = self.roles.get(role) else { return vec![(BASE.into(), String::new())] };
        role.order().into_iter().map(|id| (id.to_owned(), role.modes.get(id).map(|m| m.name.clone()).unwrap_or_default())).collect()
    }

    /// Un valore uguale a quello calcolato non è una scelta: resta agganciato al catalogo. `calculated` assente = nessuna guida.
    pub fn set(&mut self, role: &str, mode: &str, value: Value, calculated: Option<&RoleGuide>) -> Result<(), String> {
        let none = RoleGuide::default();
        let was = calculated.unwrap_or(&none);
        let (field, same) = match &value {
            Value::Sets(v) if v.is_empty() => return Err("serve almeno un set: senza, ogni pezzo sarebbe sbagliato".into()),
            Value::Leads(v) if v.is_empty() => return Err("serve almeno un pezzo per il posto principale".into()),
            Value::Mains(_, v) if v.is_empty() => return Err("in questo posto serve almeno una principale".into()),
            Value::Weight(_, w) if !(0.0..=1.0).contains(w) => return Err("il peso va da 0 a 1".into()),
            Value::Floor(_, Some(min)) if !(min.is_finite() && *min > 0.0) => return Err("la soglia deve essere positiva".into()),
            Value::Pieces(set, 0) => return Err(format!("di «{set}» serve almeno un pezzo")),
            Value::Sets(v) => (Field::Sets, *v == was.sets),
            Value::Mains(slot, v) => (Field::Mains(slot.clone()), was.mains.get(slot) == Some(v)),
            Value::Weight(stat, w) => (Field::Weight(stat.clone()), was.weight(stat) == *w),
            Value::Weapons(v) => (Field::Weapons, *v == was.weapons),
            Value::Leads(v) => (Field::Leads, *v == was.leads),
            Value::Floor(stat, min) => (Field::Floor(stat.clone()), was.floors.get(stat) == min.as_ref()),
            Value::Pieces(set, n) => (Field::Pieces(set.clone()), was.pieces.get(set) == Some(n)),
        };
        if same {
            self.reset(role, mode, &field);
            return Ok(());
        }
        let edits = self.known(role, mode)?;
        match value {
            Value::Sets(v) => edits.sets = Some(v),
            Value::Mains(slot, v) => drop(edits.mains.insert(slot, v)),
            Value::Weight(stat, w) => drop(edits.weights.insert(stat, w)),
            Value::Weapons(v) => edits.weapons = Some(v),
            Value::Leads(v) => edits.leads = Some(v),
            Value::Floor(stat, min) => drop(edits.floors.insert(stat, min)),
            Value::Pieces(set, n) => drop(edits.pieces.insert(set, n)),
        }
        Ok(())
    }

    pub(crate) fn known(&mut self, role: &str, mode: &str) -> Result<&mut Mode, String> {
        if mode != BASE && self.mode(role, mode).is_none() {
            return Err("questa modalità non c'è più".into());
        }
        Ok(self.roles.entry(role.to_owned()).or_default().modes.entry(mode.to_owned()).or_default())
    }

    /// Un campo torna al valore calcolato.
    pub fn reset(&mut self, role: &str, mode: &str, field: &Field) {
        if let Some(m) = self.roles.get_mut(role).and_then(|r| r.modes.get_mut(mode)) {
            m.clear(field);
        }
        self.tidy(role);
    }

    /// Lo stesso per un campo degli obiettivi.
    pub fn reset_aim(&mut self, role: &str, mode: &str, field: &AimField) {
        if let Some(m) = self.roles.get_mut(role).and_then(|r| r.modes.get_mut(mode)) {
            m.aim.clear(field);
        }
        self.tidy(role);
    }

    /// Tutti i valori di una modalità tornano quelli calcolati; il nome resta.
    pub fn reset_mode(&mut self, role: &str, mode: &str) {
        if let Some(m) = self.roles.get_mut(role).and_then(|r| r.modes.get_mut(mode)) {
            *m = Mode { name: std::mem::take(&mut m.name), ..Default::default() };
        }
        self.tidy(role);
    }

    /// Il personaggio torna com'era al principio: una modalità sola, quella calcolata.
    pub fn reset_role(&mut self, role: &str) {
        self.roles.remove(role);
    }

    /// Una modalità nuova, copia di `from`. Rende il suo id.
    pub fn add_mode(&mut self, role: &str, name: &str, from: &str) -> Result<String, String> {
        let name = self.free_name(role, name, None)?;
        let copy = Mode { name, ..self.mode(role, from).cloned().unwrap_or_default() };
        let role = self.roles.entry(role.to_owned()).or_default();
        // Mai l'id di una tolta: chi lo ricorda (una finestra aperta) troverebbe un'altra modalità.
        let id = role.modes.keys().filter_map(|k| k.parse::<u32>().ok()).max().map_or(1, |n| n + 1).to_string();
        role.modes.insert(id.clone(), copy);
        Ok(id)
    }

    pub fn rename_mode(&mut self, role: &str, mode: &str, name: &str) -> Result<(), String> {
        let name = self.free_name(role, name, Some(mode))?;
        self.known(role, mode)?.name = name;
        Ok(())
    }

    fn free_name(&self, role: &str, name: &str, but: Option<&str>) -> Result<String, String> {
        let name = name.trim();
        let taken = self.roles.get(role).is_some_and(|r| r.modes.iter().any(|(id, m)| Some(id.as_str()) != but && m.name == name));
        match name {
            "" => Err("la modalità vuole un nome".into()),
            _ if taken => Err(format!("c'è già una modalità «{name}»")),
            _ => Ok(name.to_owned()),
        }
    }

    /// Quella calcolata non si toglie: si riporta al principio.
    pub fn remove_mode(&mut self, role: &str, mode: &str) -> Result<(), String> {
        let found = self.roles.get_mut(role).filter(|_| mode != BASE).and_then(|r| {
            r.modes.remove(mode)?;
            if r.active == mode {
                r.active = BASE.into();
            }
            Some(())
        });
        self.tidy(role);
        found.ok_or_else(|| "questa modalità non si toglie".into())
    }

    pub fn use_mode(&mut self, role: &str, mode: &str) -> Result<(), String> {
        if mode != BASE && self.mode(role, mode).is_none() {
            return Err("questa modalità non c'è più".into());
        }
        self.roles.entry(role.to_owned()).or_default().active = if mode == BASE { BASE_BY_HAND } else { mode }.to_owned();
        self.tidy(role);
        Ok(())
    }

    /// La modalità torna a sceglierla il calcolo.
    pub fn free_mode(&mut self, role: &str) {
        if let Some(r) = self.roles.get_mut(role) {
            r.active.clear();
        }
        self.tidy(role);
    }

    /// Chi ha la modalità scelta a mano.
    pub fn by_hand(&self) -> BTreeSet<String> {
        self.roles.iter().filter(|(_, r)| !r.active.is_empty()).map(|(id, _)| id.clone()).collect()
    }

    /// Chi non ha più differenze sparisce, così «come al principio» è una cosa sola.
    fn tidy(&mut self, role: &str) {
        let Some(r) = self.roles.get_mut(role) else { return };
        if r.modes.get(BASE).is_some_and(|m| *m == Mode::default()) {
            r.modes.remove(BASE);
        }
        if r.modes.is_empty() {
            self.roles.remove(role);
        }
    }

    /// Scelte che questo profilo e questo catalogo non conoscono: restano salvate, ma non hanno effetto.
    pub fn problems(&self, profile: &GameProfile, catalog: &Catalog) -> Vec<String> {
        let sets: BTreeSet<&String> = catalog.gear_sets.values().flatten().chain(catalog.guides.iter().flat_map(|g| &g.sets)).collect();
        let stat = |id: &String| profile.stats.iter().any(|s| s.id == *id);
        let mut out = Vec::new();
        for (id, mode) in self.roles.iter().flat_map(|(r, c)| c.modes.values().map(move |m| (r, m))) {
            let role = catalog.roles.iter().find(|r| r.id == *id).map_or(id, |r| &r.name);
            let mut bad = |what: &str, id: &String| out.push(format!("{role}: {what} «{id}» sconosciuto"));
            mode.leads.iter().flatten().filter(|n| !catalog.gear_sets.contains_key(*n)).for_each(|n| bad("pezzo", n));
            mode.sets.iter().flatten().chain(mode.pieces.keys()).filter(|s| !sets.contains(s)).for_each(|s| bad("set", s));
            mode.mains.iter().filter(|(slot, _)| profile.slots.iter().all(|s| s.id != **slot)).for_each(|(s, _)| bad("posto", s));
            mode.mains.values().flatten().chain(mode.weights.keys()).chain(mode.floors.keys()).chain(mode.aim.stats()).filter(|s| !stat(s)).for_each(|s| bad("valore", s));
            mode.weapons.iter().flatten().filter(|w| catalog.weapons.iter().all(|c| c.id != **w)).for_each(|w| bad("arma", w));
            let over = mode.pieces.iter().filter(|(_, n)| **n > profile.pieces);
            out.extend(over.map(|(set, n)| format!("{role}: {n} pezzi di «{set}» sono più di quanti se ne indossano")));
            let caps = mode.aim.caps.iter().filter_map(|(stat, max)| Some((stat, mode.floors.get(stat).copied()??, (*max)?)));
            out.extend(caps.filter(|(_, min, max)| min > max).map(|(stat, min, max)| format!("{role}: {} non può essere almeno {} e al massimo {}", profile.stat(stat), profile.amount(stat, min), profile.amount(stat, max))));
            let wrong = mode.weapons.iter().flatten().filter(|w| catalog.arms.fits(id, w) == Some(false));
            out.extend(wrong.map(|w| format!("{role}: non può impugnare «{}»", catalog.weapons.iter().find(|c| c.id == *w).map_or(w, |c| &c.name))));
        }
        out
    }
}

/// Le altre scelte che valgono per tutto il gioco, tutte insieme.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Rest {
    energy_limit: Option<u32>,
    min_gain: Option<f64>,
    role_order: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    set_aside: Vec<NeedKey>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    teams: BTreeMap<String, Vec<Vec<String>>>,
}

impl Rest {
    fn of(c: &Choices) -> Self {
        Self { energy_limit: c.energy_limit, min_gain: c.min_gain, role_order: c.role_order.clone(), set_aside: c.set_aside.clone(), teams: c.teams.clone() }
    }

    fn put(self, c: &mut Choices) {
        (c.energy_limit, c.min_gain, c.role_order, c.set_aside, c.teams) = (self.energy_limit, self.min_gain, self.role_order, self.set_aside, self.teams);
    }
}

/// Com'era ciò che un passo tocca.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Step {
    /// `None` = non toccata. L'id di un personaggio non può essere «scope», «team_strength» o «rest»: stanno allo stesso livello, come prima che ci fossero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scope: Option<Scope>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    team_strength: Option<TeamStrength>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rest: Option<Rest>,
    /// `None` = senza scelte.
    #[serde(flatten)]
    roles: BTreeMap<String, Option<RoleChoices>>,
}

/// Le scelte con la loro storia, nello stesso file: si annulla anche dopo aver chiuso.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Book {
    pub now: Choices,
    past: Vec<Step>,
    future: Vec<Step>,
}

impl Book {
    /// `Ok(None)` = mai scelto niente. Un file illeggibile è un errore: chi classifica si ferma, non ripiega sul calcolo.
    pub fn load(path: &Path) -> Result<Option<Self>, String> {
        store::read(path)
    }

    /// Un file che c'è e non si legge non si sovrascrive.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        Self::load(path)?;
        store::write(path, self)
    }

    /// Tutto ciò che `next` cambia è un passo solo. Falso = non cambia niente.
    pub fn commit(&mut self, next: Choices) -> bool {
        let touched = self.now.roles.keys().chain(next.roles.keys()).collect::<BTreeSet<_>>();
        let roles = touched.into_iter().filter(|r| self.now.roles.get(*r) != next.roles.get(*r)).map(|r| (r.clone(), self.now.roles.get(r).cloned())).collect();
        let step = Step {
            scope: (self.now.scope != next.scope).then_some(self.now.scope),
            team_strength: (self.now.team_strength != next.team_strength).then_some(self.now.team_strength),
            rest: (Rest::of(&self.now) != Rest::of(&next)).then(|| Rest::of(&self.now)),
            roles,
        };
        if step == Step::default() {
            return false;
        }
        self.past.push(step);
        let over = self.past.len().saturating_sub(KEPT);
        self.past.drain(..over);
        self.future.clear();
        self.now = next;
        true
    }

    /// Falso = niente da annullare.
    pub fn undo(&mut self) -> bool {
        turn(&mut self.now, &mut self.past, &mut self.future)
    }

    pub fn redo(&mut self) -> bool {
        turn(&mut self.now, &mut self.future, &mut self.past)
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}

fn turn(now: &mut Choices, from: &mut Vec<Step>, to: &mut Vec<Step>) -> bool {
    let Some(step) = from.pop() else { return false };
    let scope = step.scope.map(|was| std::mem::replace(&mut now.scope, was));
    let team_strength = step.team_strength.map(|was| std::mem::replace(&mut now.team_strength, was));
    let rest = step.rest.map(|was| {
        let before = Rest::of(now);
        was.put(now);
        before
    });
    let back = step.roles.into_iter().map(|(role, was)| {
        let before = match was {
            Some(was) => now.roles.insert(role.clone(), was),
            None => now.roles.remove(&role),
        };
        (role, before)
    });
    let roles = back.collect();
    to.push(Step { scope, team_strength, rest, roles });
    true
}
