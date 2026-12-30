//! Cosa mostra la finestra. Un valore non letto è `None` e a schermo è «—», mai 0.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ludus_gear::catalog::{CatalogRole, Icons};
use ludus_gear::cost::{self, Cost, Farm, Source};
use ludus_gear::upgrade::Limits;
use ludus_gear::{Catalog, Gear, Inventory, Role, RoleGuide, advice, score};

use crate::command::{Command, Update};
use crate::data::{GameData, GameEntry, Loaded, default_limits, full_piece};
use crate::ludusd::Daemon;

/// Di quanto un pezzo trovato deve battere quello che ha già: sotto, il cambio non vale la spesa.
const MARGIN: f64 = 5.0;
const WEAKEST_SHOWN: usize = 12;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Activity {
    #[default]
    Idle,
    Reading { done: u32, total: Option<u32> },
    Search(Box<Search>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Search {
    pub role: String,
    pub slot: String,
    pub target: f64,
    /// Il pezzo su cui si lavora.
    pub piece: Option<Attempt>,
    pub spent: Cost,
    pub touched: usize,
    pub limits: Limits,
    /// Assente finché la ricerca è in corso.
    pub outcome: Option<Outcome>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attempt {
    pub name: String,
    pub to: u32,
    pub chance: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Found { name: String, score: f64 },
    LimitReached,
    NoCandidate,
    Stopped,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Quiet,
    Working,
    Good,
    Warning,
    Bad,
    Unknown,
}

/// Ciò che deve dire l'icona, dove non c'è posto per il testo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alert {
    /// ludusd non risponde.
    Offline,
    /// Un comando non riuscito o un'attività finita male.
    Failed,
    Mood(Mood),
}

/// La riga che si legge anche da compatta.
#[derive(Clone, Debug, PartialEq)]
pub struct Headline {
    pub game: String,
    pub text: String,
    pub mood: Mood,
    /// Assente = non misurabile.
    pub progress: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoleRow {
    pub id: String,
    pub name: String,
    pub total: Option<f64>,
    pub growth: Option<f64>,
    pub gear: Option<f64>,
    /// (nome, punteggio) del pezzo peggiore.
    pub worst: Option<(String, f64)>,
    /// «1/5 · costo 4/12 · 4»: quanti pezzi indossa e quanto pesano.
    pub worn: String,
}

impl RoleRow {
    /// Le righe sotto il nome nell'elenco. I pezzi stanno da soli: in fondo a un'altra riga finivano tagliati.
    pub fn lines(&self) -> [String; 2] {
        [self.worn.clone(), format!("crescita {} · equipaggiamento {}", points(self.growth), points(self.gear))]
    }
}

/// Un punteggio 0-100 senza decimali, o «—».
pub fn points(score: Option<f64>) -> String {
    score.map_or("—".into(), |s| format!("{s:.0}"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct PieceRow {
    pub id: String,
    pub name: String,
    pub slot: String,
    pub level: u32,
    pub max_level: Option<u32>,
    pub score: Option<f64>,
    pub main: String,
    /// Id della principale: serve a trovarne l'icona.
    pub main_id: String,
    pub set: String,
    /// Rispetto alla guida; assente = nessuna guida.
    pub main_ok: Option<bool>,
    pub set_ok: Option<bool>,
    pub subs: Vec<(String, f64, bool)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GuideView {
    pub source: String,
    pub sets: Vec<String>,
    /// (slot, statistiche principali buone come (id, nome)).
    pub mains: Vec<(String, Vec<(String, String)>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    Exact,
    /// Manca qualche tempo o qualche percorso: il totale vero è più alto.
    AtLeast,
    /// Non si sa quanto se ne possiede già: il totale vero può essere più basso o più alto.
    Rough,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Need {
    pub id: String,
    pub name: String,
    pub missing: u64,
    /// Falso = quanto se ne possiede non è stato letto, e `missing` è l'intero fabbisogno.
    pub owned_known: bool,
    pub place: Option<String>,
    pub stamina: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub needs: Vec<Need>,
    /// Assente = di nessuna risorsa si conosce il tempo.
    pub stamina: Option<u64>,
    pub days: Option<f64>,
    pub trust: Trust,
    /// Percorsi di crescita non letti: il loro costo non è contato.
    pub unread: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoleDetail {
    pub row: RoleRow,
    /// (id, nome) dell'arma impugnata, se il catalogo la conosce.
    pub weapon: Option<(String, String)>,
    pub pieces: Vec<PieceRow>,
    pub guide: Option<GuideView>,
    /// Assente = il catalogo non c'è o non conosce questo personaggio.
    pub plan: Option<Plan>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WeakRow {
    pub role: String,
    pub role_name: String,
    pub piece: String,
    pub slot: String,
    pub slot_name: String,
    pub score: f64,
}

/// Il gioco scelto, con ciò che si ricava dai suoi file già calcolato.
#[derive(Clone, Debug)]
pub struct Game {
    pub id: String,
    pub data: GameData,
    pub limits: Limits,
    pub roles: Vec<RoleRow>,
    pub weakest: Vec<WeakRow>,
}

#[derive(Clone, Debug, Default)]
pub struct Panel {
    pub games: Vec<GameEntry>,
    pub game: Option<Game>,
    /// Un errore da leggere: comando rifiutato o file che non si apre.
    pub notice: Option<String>,
    pub daemon: Daemon,
    pub activity: Activity,
    pub detail: Option<RoleDetail>,
}

impl Game {
    pub fn new(id: String, data: GameData) -> Self {
        let limits = data.limits.ready().cloned().unwrap_or_else(|| default_limits(&data.profile));
        let mut game = Self { id, limits, roles: Vec::new(), weakest: Vec::new(), data };
        game.refresh();
        game
    }

    fn refresh(&mut self) {
        let empty = Inventory::default();
        let inventory = self.data.inventory.ready().unwrap_or(&empty);
        let mut roles: Vec<RoleRow> = inventory.roles.iter().map(|role| self.row(role, inventory)).collect();
        // I peggiori per primi, i non misurati in fondo.
        roles.sort_by(|a, b| a.total.unwrap_or(f64::MAX).total_cmp(&b.total.unwrap_or(f64::MAX)));
        let weakest = advice::weakest(&self.data.profile, self.guides(), &inventory.gear)
            .into_iter()
            .take(WEAKEST_SHOWN)
            .map(|w| WeakRow {
                role_name: self.role_name(&w.role),
                piece: inventory.gear.iter().find(|g| g.id == w.gear).map_or(w.gear, |g| g.name.clone()),
                role: w.role,
                slot_name: self.label(&w.slot),
                slot: w.slot,
                score: w.score,
            })
            .collect();
        (self.roles, self.weakest) = (roles, weakest);
    }

    /// Il file dell'icona di `key`; assente = segnaposto. Che il file ci sia e si legga lo dice chi lo disegna.
    pub fn icon(&self, kind: fn(&Icons) -> &BTreeMap<String, String>, key: &str) -> Option<PathBuf> {
        kind(&self.catalog()?.icons).get(key).map(|path| self.data.dir.join(path))
    }

    fn catalog(&self) -> Option<&Catalog> {
        self.data.catalog.ready()
    }

    fn guides(&self) -> &[RoleGuide] {
        self.catalog().map_or(&[], |c| &c.guides)
    }

    fn row(&self, role: &Role, inventory: &Inventory) -> RoleRow {
        let none = RoleGuide {
            role: role.id.clone(),
            source: String::new(),
            sets: Vec::new(),
            mains: BTreeMap::new(),
            weights: BTreeMap::new(),
        };
        let guide = self.guides().iter().find(|g| g.role == role.id).unwrap_or(&none);
        let known = self.catalog().and_then(|c| c.roles.iter().find(|r| r.id == role.id));
        let max: BTreeMap<String, u32> = known.into_iter().chain(self.weapon(role)).flat_map(|r| r.max()).collect();
        let s = score::role(&self.data.profile, guide, role, &max, &inventory.gear);
        let name_of = |id: &str| inventory.gear.iter().find(|g| g.id == id).map_or(id.to_owned(), |g| g.name.clone());
        RoleRow {
            id: role.id.clone(),
            name: role.name.clone(),
            total: (s.growth.is_some() || s.gear.is_some()).then_some(s.total),
            growth: s.growth,
            gear: s.gear,
            worst: s.pieces.first().map(|(id, score)| (name_of(id), *score)),
            worn: self.worn(role, inventory),
        }
    }

    /// Ciò che si è visto occupato ma non letto si dice, invece di farlo passare per vuoto.
    fn worn(&self, role: &Role, inventory: &Inventory) -> String {
        let profile = &self.data.profile;
        let own = inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&role.id));
        let mut weights: Vec<u32> = own.map(|g| profile.slots.iter().find(|s| s.id == g.slot).map_or(0, |s| s.weight)).collect();
        weights.sort_by(|a, b| b.cmp(a));
        let read = weights.len();
        let filled = role.filled.map_or(read, |f| f.max(read));
        let mut out = format!("{filled}/{}", profile.pieces);
        if let Some(cap) = profile.weight_cap.filter(|_| read > 0) {
            let each: Vec<String> = weights.iter().map(u32::to_string).collect();
            out += &format!(" · costo {}/{cap} · {}", weights.iter().sum::<u32>(), each.join(" "));
        }
        match (role.filled, filled - read) {
            (None, _) if read < profile.pieces => out + " · posti vuoti non verificati",
            (_, 0) => out,
            (_, n) => out + &format!(" · {n} non letti"),
        }
    }

    /// L'arma impugnata, con i costi per farla crescere.
    fn weapon(&self, role: &Role) -> Option<&CatalogRole> {
        self.catalog()?.weapons.iter().find(|w| Some(&w.id) == role.weapon.as_ref())
    }

    pub fn role_name(&self, id: &str) -> String {
        let read = self.data.inventory.ready().and_then(|i| i.roles.iter().find(|r| r.id == id)).map(|r| &r.name);
        let known = || self.catalog().and_then(|c| c.roles.iter().find(|r| r.id == id)).map(|r| &r.name);
        read.or_else(known).cloned().unwrap_or_else(|| id.to_owned())
    }

    pub fn resource_name(&self, id: &str) -> String {
        self.catalog().and_then(|c| c.resources.get(id)).cloned().unwrap_or_else(|| self.label(id))
    }

    /// Nome da mostrare di uno slot o di una risorsa del profilo.
    pub fn label(&self, id: &str) -> String {
        self.data.profile.label(id).to_owned()
    }

    fn stat_name(&self, id: &str) -> String {
        self.data.profile.stats.iter().find(|s| s.id == id).and_then(|s| s.names.first()).cloned().unwrap_or_else(|| id.to_owned())
    }

    fn piece(&self, guide: Option<&RoleGuide>, gear: &Gear) -> PieceRow {
        let profile = &self.data.profile;
        PieceRow {
            id: gear.id.clone(),
            name: gear.name.clone(),
            slot: self.label(&gear.slot),
            level: gear.level,
            max_level: profile.rarity(gear.rarity).map(|r| r.max_level()),
            score: guide.and_then(|g| score::gear(profile, g, gear)),
            main: self.stat_name(&gear.main),
            main_id: gear.main.clone(),
            set: gear.set.clone(),
            main_ok: guide.and_then(|g| g.mains.get(&gear.slot)).map(|m| m.contains(&gear.main)),
            set_ok: guide.map(|g| g.sets.contains(&gear.set)),
            subs: gear
                .subs
                .iter()
                .map(|s| (self.stat_name(&s.stat), s.value, profile.stats.iter().any(|d| d.id == s.stat && d.percent)))
                .collect(),
        }
    }

    pub fn detail(&self, role: &str) -> Option<RoleDetail> {
        let inventory = self.data.inventory.ready()?;
        let read = inventory.roles.iter().find(|r| r.id == role)?;
        let guide = self.guides().iter().find(|g| g.role == role);
        let mut pieces: Vec<PieceRow> = inventory
            .gear
            .iter()
            .filter(|g| g.equipped_by.as_deref() == Some(role))
            .map(|g| self.piece(guide, g))
            .collect();
        pieces.sort_by(|a, b| a.score.unwrap_or(f64::MAX).total_cmp(&b.score.unwrap_or(f64::MAX)));
        Some(RoleDetail {
            row: self.row(read, inventory),
            weapon: self.weapon(read).map(|w| (w.id.clone(), w.name.clone())),
            pieces,
            guide: guide.map(|g| GuideView {
                source: g.source.clone(),
                sets: g.sets.clone(),
                mains: g
                    .mains
                    .iter()
                    .map(|(slot, m)| (self.label(slot), m.iter().map(|s| (s.clone(), self.stat_name(s))).collect()))
                    .collect(),
            }),
            plan: self.plan(read, inventory),
        })
    }

    fn plan(&self, role: &Role, inventory: &Inventory) -> Option<Plan> {
        let catalog = self.catalog()?;
        let (mut need, mut unread) = catalog.roles.iter().find(|r| r.id == role.id)?.missing(role, &BTreeMap::new());
        if let Some(weapon) = self.weapon(role) {
            let (more, unknown) = weapon.missing(role, &BTreeMap::new());
            cost::add(&mut need, &more);
            unread.extend(unknown);
        }
        let mut sources: BTreeMap<String, Source> = self.data.profile.sources.clone();
        sources.extend(catalog.sources.clone());
        let farm = cost::farm(&need, &inventory.resources, &sources, &self.data.profile.stamina);
        let owned_known = |f: &Farm| inventory.resources.contains_key(&f.resource);
        let trust = if !farm.items.iter().all(owned_known) {
            Trust::Rough
        } else if farm.unknown.is_empty() && unread.is_empty() {
            Trust::Exact
        } else {
            Trust::AtLeast
        };
        // Tutto sconosciuto non è «zero giorni».
        let timed = farm.items.iter().any(|f| f.stamina.is_some()) || (farm.items.is_empty() && unread.is_empty());
        Some(Plan {
            needs: farm
                .items
                .iter()
                .map(|f| Need {
                    id: f.resource.clone(),
                    name: self.resource_name(&f.resource),
                    missing: f.missing,
                    owned_known: owned_known(f),
                    place: f.place.clone(),
                    stamina: f.stamina,
                })
                .collect(),
            stamina: timed.then_some(farm.stamina),
            days: timed.then_some(farm.days),
            trust,
            unread,
        })
    }

    /// I tetti da regolare: (risorsa, nome, tetto, massimo proponibile).
    pub fn caps(&self) -> Vec<(String, String, u64, u64)> {
        let piece = full_piece(&self.data.profile);
        self.limits
            .budget
            .iter()
            .map(|(id, cap)| {
                let top = piece.get(id).copied().unwrap_or(0) * 20;
                (id.clone(), self.resource_name(id), *cap, top.max(*cap))
            })
            .collect()
    }
}

impl Panel {
    /// Il comando per cercare di meglio di un pezzo debole, coi limiti di adesso.
    pub fn search_for(&self, weak: &WeakRow) -> Option<Command> {
        let game = self.game.as_ref()?;
        Some(Command::Search {
            game: game.id.clone(),
            role: weak.role.clone(),
            slot: weak.slot.clone(),
            target: weak.score + MARGIN,
            limits: game.limits.clone(),
        })
    }

    pub fn open(&mut self, id: &str, data: Result<GameData, String>) {
        self.detail = None;
        self.game = None;
        match data {
            Ok(data) => {
                let broken = [data.catalog.error(), data.inventory.error(), data.limits.error()];
                self.notice = broken.into_iter().flatten().next().map(str::to_owned);
                self.game = Some(Game::new(id.to_owned(), data));
            }
            Err(error) => self.notice = Some(error),
        }
    }

    pub fn select(&mut self, role: Option<&str>) {
        self.detail = role.and_then(|id| self.game.as_ref()?.detail(id));
    }

    pub fn apply(&mut self, update: Update) {
        match update {
            Update::Daemon(daemon) => self.daemon = daemon,
            Update::Activity(activity) => self.activity = activity,
            Update::Refused(why) => self.notice = Some(why),
            Update::Inventory(inventory) => {
                if let Some(game) = &mut self.game {
                    game.data.inventory = Loaded::Ready(*inventory);
                    game.refresh();
                }
                let open = self.detail.take().map(|d| d.row.id);
                self.select(open.as_deref());
            }
        }
    }

    pub fn paused(&self) -> bool {
        self.daemon.status().is_some_and(|s| s.paused)
    }

    pub fn headline(&self) -> Headline {
        let game = self.game.as_ref().map_or("Nessun gioco".into(), |g| g.data.profile.name.clone());
        let (text, mood, progress) = match (&self.activity, &self.daemon) {
            // Senza ludusd nessuna attività può andare avanti, qualunque cosa si sapesse prima.
            (_, Daemon::Unreachable(_)) => ("ludusd non raggiungibile".into(), Mood::Bad, None),
            (Activity::Search(s), _) => self.search_line(s),
            (Activity::Reading { done, total }, _) => {
                let of = total.map_or(String::new(), |t| format!(" di {t}"));
                let share = total.filter(|t| *t > 0).map(|t| *done as f32 / t as f32);
                (format!("Lettura: {done}{of}"), Mood::Working, share)
            }
            (_, Daemon::Unknown) => ("Collegamento a ludusd…".into(), Mood::Unknown, None),
            (_, Daemon::Up(s)) if s.paused => ("In pausa".into(), Mood::Warning, None),
            (_, Daemon::Up(s)) => match &s.goal {
                Some(goal) => (goal.clone(), Mood::Working, None),
                None => ("In attesa".into(), Mood::Quiet, None),
            },
        };
        Headline { game, text, mood, progress }
    }

    pub fn alert(&self) -> Alert {
        match (&self.daemon, self.headline().mood) {
            (Daemon::Unreachable(_), _) => Alert::Offline,
            (_, Mood::Bad) => Alert::Failed,
            _ if self.notice.is_some() => Alert::Failed,
            (_, mood) => Alert::Mood(mood),
        }
    }

    fn search_line(&self, s: &Search) -> (String, Mood, Option<f32>) {
        let role = self.game.as_ref().map_or(s.role.clone(), |g| g.role_name(&s.role));
        let share = s.share();
        match &s.outcome {
            None if self.paused() => (format!("Ricerca in pausa · {role}"), Mood::Warning, share),
            None => (format!("Ricerca · {role}"), Mood::Working, share),
            Some(Outcome::Found { .. }) => (format!("Trovato per {role}"), Mood::Good, share),
            Some(Outcome::LimitReached) => ("Fermata al tetto".into(), Mood::Warning, share),
            Some(Outcome::NoCandidate) => ("Nessun pezzo promettente".into(), Mood::Warning, share),
            Some(Outcome::Stopped) => ("Ricerca fermata".into(), Mood::Quiet, share),
            Some(Outcome::Failed(_)) => ("Ricerca interrotta da un errore".into(), Mood::Bad, share),
        }
    }
}

impl Search {
    /// La quota del tetto più vicino.
    pub fn share(&self) -> Option<f32> {
        let shares = self.limits.budget.iter().map(|(k, max)| self.spent.get(k).copied().unwrap_or(0) as f32 / (*max).max(1) as f32);
        shares.reduce(f32::max).map(|s| s.min(1.0))
    }
}
