//! Cosa mostra la finestra. Un valore non letto è `None` e a schermo è «—», mai 0.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ludus_gear::catalog::{CatalogRole, Icons};
use ludus_gear::cost::{self, Farm, Source};
use ludus_gear::upgrade::Limits;
use ludus_gear::{Catalog, Gear, Inventory, Role, RoleGuide, advice, score};

use crate::command::Update;
use crate::data::{GameData, GameEntry, Loaded, default_limits};
use crate::ludusd::Daemon;
use crate::quality::{LuckView, NO_GUIDE, Quality};

const WEAKEST_SHOWN: usize = 12;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Activity {
    #[default]
    Idle,
    Reading { done: u32, total: Option<u32> },
    /// Un ordine in corso: com'è messo lo dice il registro in [`GameData::journal`].
    Improving { stopping: bool },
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
    /// Quanta fortuna ha avuto nei pezzi che indossa, nella modalità in uso: non entra nel punteggio.
    pub luck: LuckView,
    /// (nome, punteggio) del pezzo peggiore.
    pub worst: Option<(String, f64)>,
    /// «1/5 · costo 4/12 · 4»: quanti pezzi indossa e quanto pesano.
    pub worn: String,
    /// Lo stesso dove c'è posto per una quindicina di caratteri: «5/5 · costo 12/12», «1/5 · da leggere».
    pub worn_short: String,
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
    pub luck: LuckView,
    pub main: String,
    /// Id della principale: serve a trovarne l'icona.
    pub main_id: String,
    pub set: String,
    /// Rispetto alla guida; assente = nessuna guida.
    pub main_ok: Option<bool>,
    pub set_ok: Option<bool>,
    pub subs: Vec<(String, f64, bool)>,
    /// Di una rarità che si scarta sempre: chi lo indossa va avvisato.
    pub junk: bool,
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

impl Plan {
    /// Quanti percorsi mancano al conto. Nel gioco non hanno un nome: gli id del catalogo non dicono niente a chi legge.
    pub fn unread_note(&self) -> Option<String> {
        match self.unread.len() {
            0 => None,
            1 => Some("Un percorso di crescita non è stato letto: il suo costo non è contato.".into()),
            n => Some(format!("{n} percorsi di crescita non sono stati letti: il loro costo non è contato.")),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoleDetail {
    pub row: RoleRow,
    /// (id, nome) dell'arma impugnata, se il catalogo la conosce.
    pub weapon: Option<(String, String)>,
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
    /// Le guide di `catalog` qui sono quelle volute; quelle calcolate stanno in `calculated`.
    pub data: GameData,
    /// Le guide come le dà il catalogo.
    pub(crate) imported: Vec<RoleGuide>,
    pub calculated: Vec<RoleGuide>,
    pub limits: Limits,
    pub roles: Vec<RoleRow>,
    pub weakest: Vec<WeakRow>,
    /// La build ideale di ognuno: un pezzo non va a due, quindi si calcolano insieme.
    pub proposals: Vec<ludus_gear::build::Proposal>,
    pub farm: crate::farm::FarmView,
    pub needs: crate::need::NeedView,
    /// Arriva dopo il resto: lo calcola [`crate::wanted::HuntJob`].
    pub counsel: crate::wanted::Counsel,
    /// La più forte per prima; ognuna colpisce una debolezza che le altre prima non colpiscono.
    pub squads: Vec<ludus_gear::teams::Squad>,
    pub verdicts: crate::verdicts::Verdicts,
    /// A che punto è ognuno coi suoi obiettivi.
    pub aims: BTreeMap<String, crate::aims::AimState>,
    /// Punteggio e fortuna di ogni pezzo.
    pub quality: Quality,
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
    pub edit: crate::edit::Edit,
    /// Le modifiche che valgono per tutto Ludus. `None` = non ancora lette ([`crate::Paths::load_settings`]): non si cambiano.
    pub settings: Option<Loaded<ludus_settings::Edits>>,
    /// Quelle custodite da ludusd, com'erano all'ultima risposta. `None` = non ancora chieste.
    pub daemon_settings: Option<Result<ludus_proto::settings::Settings, String>>,
    /// La pagina «Builda e migliora» del personaggio aperto.
    pub improve: Option<crate::improve::Improve>,
    /// La pagina degli obiettivi.
    pub(crate) aims: crate::aims::Aims,
    /// Il consiglio su cosa farmare, e gli avvisi.
    pub(crate) hunts: crate::wanted::Hunts,
    /// I pezzi degli altri: di norma non si toccano.
    pub others: ludus_gear::improve::Others,
    pub(crate) pending: crate::opening::Pending,
    pub(crate) grip: crate::settings::Grip,
}

impl Game {
    pub fn new(id: String, data: GameData) -> Self {
        let limits = data.limits.ready().cloned().unwrap_or_else(|| default_limits(&data.profile));
        let imported = data.catalog.ready().map(|c| c.guides.clone()).unwrap_or_default();
        let mut game = Self { id, imported, calculated: Vec::new(), limits, roles: Vec::new(), weakest: Vec::new(), proposals: Vec::new(), farm: crate::farm::FarmView::Unknown, needs: Default::default(), counsel: Default::default(), squads: Vec::new(), verdicts: Default::default(), aims: Default::default(), quality: Default::default(), data };
        game.calculate();
        game.choose();
        game
    }

    fn calculate(&mut self) {
        self.calculated.clone_from(&self.imported);
        ludus_gear::floors::lend(&self.data.profile.tuning, &mut self.calculated, self.data.more.ready().map_or(&[], Vec::as_slice));
    }

    /// Da capo con le impostazioni di adesso.
    pub(crate) fn retune(&mut self) {
        if let Err(error) = self.data.tune() {
            self.data.settings = Loaded::Failed(error);
        }
        self.calculate();
        self.choose();
    }

    /// Le guide volute, da capo dopo ogni cambio delle scelte. Con le scelte illeggibili non ce n'è nessuna.
    pub(crate) fn choose(&mut self) {
        let guides = match &self.data.book {
            Loaded::Failed(_) => Vec::new(),
            Loaded::Missing => self.calculated.clone(),
            Loaded::Ready(book) => book.now.guides(&self.calculated),
        };
        if let Loaded::Ready(catalog) = &mut self.data.catalog {
            catalog.guides = guides;
        }
        self.refresh();
    }

    pub(crate) fn refresh(&mut self) {
        let empty = Inventory::default();
        // Prima di tutto il resto: la modalità in uso è la prima guida, e la scelgono le squadre.
        let choices = self.data.book.ready().map(|b| b.now.clone()).unwrap_or_default();
        let teams = self.data.teams.ready().map_or(&[][..], Vec::as_slice);
        let settled = match &mut self.data.catalog {
            Loaded::Ready(catalog) => ludus_gear::teams::settle(&self.data.profile, catalog, self.data.inventory.ready().unwrap_or(&empty), teams, &choices),
            _ => Default::default(),
        };
        (self.proposals, self.squads) = settled;
        let inventory = self.data.inventory.ready().unwrap_or(&empty);
        let quality = self.measure(inventory);
        self.quality = quality;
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
        let queue = self.queue();
        self.farm = self.farm_view(None);
        self.counsel = Default::default();
        self.needs = self.need_view(queue);
        self.verdicts = self.judge();
        self.aims = self.aim_states();
    }

    /// Il file dell'icona di `key`; assente = segnaposto. Che il file ci sia e si legga lo dice chi lo disegna.
    pub fn icon(&self, kind: fn(&Icons) -> &BTreeMap<String, String>, key: &str) -> Option<PathBuf> {
        kind(&self.catalog()?.icons).get(key).map(|path| self.data.dir.join(path))
    }

    fn catalog(&self) -> Option<&Catalog> {
        self.data.catalog.ready()
    }

    pub(crate) fn guides(&self) -> &[RoleGuide] {
        self.catalog().map_or(&[], |c| &c.guides)
    }

    fn row(&self, role: &Role, inventory: &Inventory) -> RoleRow {
        let none = RoleGuide { role: role.id.clone(), ..Default::default() };
        let guide = self.guides().iter().find(|g| g.role == role.id).unwrap_or(&none);
        let known = self.catalog().and_then(|c| c.roles.iter().find(|r| r.id == role.id));
        let max: BTreeMap<String, u32> = known.into_iter().chain(self.weapon(role)).flat_map(|r| r.max()).collect();
        let s = score::role(&self.data.profile, guide, role, &max, &inventory.gear);
        let name_of = |id: &str| inventory.gear.iter().find(|g| g.id == id).map_or(id.to_owned(), |g| g.name.clone());
        let (worn, worn_short) = self.worn(role, inventory);
        RoleRow {
            id: role.id.clone(),
            name: role.name.clone(),
            total: (s.growth.is_some() || s.gear.is_some()).then_some(s.total),
            growth: s.growth,
            gear: s.gear,
            luck: self.quality.of_role(&role.id, &guide.mode),
            worst: s.pieces.first().map(|(id, score)| (name_of(id), *score)),
            worn,
            worn_short,
        }
    }

    /// Ciò che si è visto occupato ma non letto si dice, invece di farlo passare per vuoto.
    fn worn(&self, role: &Role, inventory: &Inventory) -> (String, String) {
        let profile = &self.data.profile;
        let own = inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&role.id));
        let mut weights: Vec<u32> = own.map(|g| profile.slots.iter().find(|s| s.id == g.slot).map_or(0, |s| s.weight)).collect();
        weights.sort_by(|a, b| b.cmp(a));
        let read = weights.len();
        let filled = role.filled.map_or(read, |f| f.max(read));
        let mut out = format!("{filled}/{}", profile.pieces);
        let unread = format!("{out} · da leggere");
        let mut short = out.clone();
        if let Some(cap) = profile.weight_cap.filter(|_| read > 0) {
            let each: Vec<String> = weights.iter().map(u32::to_string).collect();
            short += &format!(" · costo {}/{cap}", weights.iter().sum::<u32>());
            out = format!("{short} · {}", each.join(" "));
        }
        match (role.filled, filled - read) {
            (None, _) if read < profile.pieces => (out + " · resto non letto", unread),
            (_, 0) => (out, short),
            (_, n) => (out + &format!(" · {n} non letti"), unread),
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

    pub(crate) fn stat_name(&self, id: &str) -> String {
        self.data.profile.stats.iter().find(|s| s.id == id).and_then(|s| s.names.first()).cloned().unwrap_or_else(|| id.to_owned())
    }

    pub(crate) fn piece(&self, guide: Option<&RoleGuide>, gear: &Gear) -> PieceRow {
        let profile = &self.data.profile;
        PieceRow {
            id: gear.id.clone(),
            name: gear.name.clone(),
            slot: self.label(&gear.slot),
            level: gear.level,
            max_level: profile.rarity(gear.rarity).map(|r| r.max_level()),
            score: guide.and_then(|g| score::gear(profile, g, gear)),
            luck: guide.map_or(NO_GUIDE, |g| self.quality.of_piece(&g.role, &g.mode, &gear.id)),
            main: self.stat_name(&gear.main),
            main_id: gear.main.clone(),
            set: gear.set.clone(),
            main_ok: guide.and_then(|g| g.mains.get(&gear.slot)).map(|m| m.contains(&gear.main)),
            set_ok: guide.map(|g| g.sets.contains(&gear.set)),
            junk: profile.is_junk(gear),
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
        Some(RoleDetail {
            row: self.row(read, inventory),
            weapon: self.weapon(read).map(|w| (w.id.clone(), w.name.clone())),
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
}

impl Panel {
    pub fn select(&mut self, role: Option<&str>) {
        let same = self.detail.as_ref().map(|d| d.row.id.as_str()) == role;
        self.detail = role.and_then(|id| self.game.as_ref()?.detail(id));
        // Si apre su quella in uso; chi era già aperto resta dov'era.
        if !same {
            self.improve = None;
            self.close_aims();
            // Quella in uso: la prima guida, che l'abbia scelta l'utente o la squadra.
            let guides = self.game.as_ref().map_or(&[][..], |g| g.guides());
            self.edit.mode = role.and_then(|r| guides.iter().find(|g| g.role == r)).map(|g| g.mode.clone()).unwrap_or_default();
        }
        self.settle_mode();
    }

    /// Lo stesso personaggio, coi dati di adesso.
    pub(crate) fn reopen(&mut self) {
        let open = self.detail.as_ref().map(|d| d.row.id.clone());
        self.select(open.as_deref());
    }

    pub fn apply(&mut self, update: Update) {
        match update {
            Update::Daemon(daemon) => self.daemon = daemon,
            Update::Activity(activity) => self.activity = activity,
            Update::Halting => {
                if let Activity::Improving { stopping } = &mut self.activity {
                    *stopping = true;
                }
            }
            Update::Journal { game, journal } => {
                if let Some(open) = self.game.as_mut().filter(|g| g.id == game) {
                    open.data.journal = journal.map_or(Loaded::Missing, |j| Loaded::Ready(*j));
                    self.hunt_changed();
                }
            }
            Update::Refused(why) => self.notice = Some(why),
            Update::Settings(settings) => self.daemon_settings = Some(settings.map(|s| *s)),
            Update::Inventory { game, inventory } => self.arrived(&game, inventory),
        }
    }

    pub fn paused(&self) -> bool {
        self.daemon.status().is_some_and(|s| s.paused)
    }

    pub fn headline(&self) -> Headline {
        let opening = self.opening().and_then(|id| self.games.iter().find(|g| g.id == id)).map(|g| g.name.clone());
        let game = self.game.as_ref().map(|g| g.data.profile.name.clone()).or(opening).unwrap_or("Nessun gioco".into());
        let (text, mood, progress) = match (&self.activity, &self.daemon) {
            // Senza ludusd nessuna attività può andare avanti, qualunque cosa si sapesse prima.
            (_, Daemon::Unreachable(_)) => ("ludusd non raggiungibile".into(), Mood::Bad, None),
            (Activity::Improving { stopping }, _) => self.improving_line(*stopping),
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

    fn improving_line(&self, stopping: bool) -> (String, Mood, Option<f32>) {
        let story = self.game.as_ref().and_then(|g| g.story());
        let share = story.as_ref().and_then(|s| s.used.iter().filter_map(|u| Some(u.spent as f32 / u.cap.max()?.max(1) as f32)).reduce(f32::max)).map(|s| s.min(1.0));
        let who = story.map_or(String::new(), |s| format!(" · {}", s.role_name));
        match stopping {
            true => (format!("Finisco il passo e mi fermo{who}"), Mood::Warning, share),
            false => (format!("Potenzio{who}"), Mood::Working, share),
        }
    }
}
