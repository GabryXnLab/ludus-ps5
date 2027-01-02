//! I file di un gioco. Un file assente e uno illeggibile sono due cose diverse: il secondo non si sovrascrive.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use ludus_gear::cost::Cost;
use ludus_gear::lift::Whole;
use ludus_gear::upgrade::Limits;
use ludus_gear::goal::GoalGuide;
use ludus_gear::{Book, Catalog, GameProfile, Inventory, RoleGuide, store};
use ludus_gear::raise::Journal;
use ludus_gear::tuning::tuned;
use ludus_gear::wanted::NeedKey;
use ludus_settings::Edits;
use ludus_tour::{Files, Ground, Hunt, Kept, Missing};
use serde::Serialize;
use serde::de::DeserializeOwned;

#[derive(Clone, Debug, PartialEq)]
pub enum Loaded<T> {
    Missing,
    Failed(String),
    Ready(T),
}

impl<T> Loaded<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Loaded::Ready(value) => Some(value),
            _ => None,
        }
    }

    pub fn error(&self) -> Option<&str> {
        match self {
            Loaded::Failed(error) => Some(error),
            _ => None,
        }
    }
}

/// Un gioco trovato in `games/`. Un profilo rotto resta in elenco, col suo errore.
#[derive(Clone, Debug, PartialEq)]
pub struct GameEntry {
    pub id: String,
    pub name: String,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Paths {
    /// La cartella `games/` del repo.
    pub games: PathBuf,
    /// `$XDG_DATA_HOME/ludus/games`: catalogo e inventario, mai in git.
    pub data: PathBuf,
}

/// Tutto ciò che si sa di un gioco.
#[derive(Clone, Debug)]
pub struct GameData {
    /// Con le scelte dell'utente ([`ludus_gear::tuning`]): lo rifà [`GameData::tune`] quando cambiano.
    pub profile: GameProfile,
    /// Com'è nel file del gioco: da qui vengono i valori iniziali.
    pub base: GameProfile,
    /// La cartella dati del gioco: le icone del catalogo sono relative a questa.
    pub dir: PathBuf,
    /// Come lo calcola il software: le scelte dell'utente si applicano in [`crate::state::Game`].
    pub catalog: Loaded<Catalog>,
    /// Le scelte dell'utente. Illeggibili = nessun giudizio, invece di quello calcolato che l'utente aveva cambiato.
    pub book: Loaded<Book>,
    /// Le guide dell'altra fonte: contano solo per le etichette.
    pub more: Loaded<Vec<RoleGuide>>,
    /// Le stesse come sono scritte: i loro pesi dipendono dalle scelte dell'utente.
    pub told: Vec<GoalGuide>,
    /// I pezzi che restano senza etichetta per scelta dell'utente.
    pub kept: Loaded<Vec<Kept>>,
    /// Le righe di «Da farmare» di cui si è già avvisato.
    pub noticed: Loaded<Vec<NeedKey>>,
    /// Le squadre consigliate.
    pub teams: Loaded<Vec<ludus_gear::teams::Team>>,
    pub inventory: Loaded<Inventory>,
    /// Disposizioni, luoghi e pezzi non letti, per «Da farmare».
    pub hunt: Result<Hunt, String>,
    /// Gli obiettivi di partenza, le soglie delle guide e i totali letti.
    pub ground: Result<Ground, String>,
    pub limits: Loaded<Limits>,
    /// Le modifiche dell'utente alle altre impostazioni di questo gioco.
    pub settings: Loaded<Edits>,
    /// L'ordine di miglioramento in corso o l'ultimo, con ciò che ha speso.
    pub journal: Loaded<Journal>,
    /// Cosa manca per potenziare in questo gioco.
    pub missing: Missing,
    /// I materiali interi: danno il caso peggiore di un potenziamento. `None` = non misurati in questo gioco.
    pub whole: Option<Whole>,
}

/// Le righe di «Da farmare» di cui la finestra ha già avvisato.
pub(crate) const NOTICED: &str = "noticed.json";
const KEPT: &str = "kept.json";

impl GameData {
    /// Applica le impostazioni salvate a ciò che ne dipende. Se non si può resta tutto com'era.
    pub(crate) fn tune(&mut self) -> Result<(), String> {
        self.profile = match &self.settings {
            Loaded::Ready(edits) => tuned(&self.base, edits)?,
            Loaded::Missing | Loaded::Failed(_) => self.base.clone(),
        };
        let tuning = &self.profile.tuning;
        if !self.told.is_empty() {
            let told = if tuning.written_guides { self.told.as_slice() } else { &[] };
            self.more = Loaded::Ready(told.iter().map(|g| g.wants(tuning)).collect());
            if let Ok(hunt) = &mut self.hunt {
                hunt.layouts = ludus_tour::layouts(told);
            }
        }
        Ok(())
    }
}

impl Paths {
    /// `$LUDUS_GAMES` o la prima `games/` salendo da `from`; `$XDG_DATA_HOME` o `~/.local/share`.
    pub fn from_env(from: &Path) -> Self {
        let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let games = var("LUDUS_GAMES")
            .or_else(|| from.ancestors().map(|dir| dir.join("games")).find(|dir| dir.is_dir()))
            .unwrap_or_else(|| from.join("games"));
        let share = var("XDG_DATA_HOME").unwrap_or_else(|| var("HOME").unwrap_or_default().join(".local/share"));
        Self { games, data: share.join("ludus/games") }
    }

    pub fn list(&self) -> Result<Vec<GameEntry>, String> {
        let dir = std::fs::read_dir(&self.games).map_err(|e| format!("{}: {e}", self.games.display()))?;
        let mut out: Vec<GameEntry> = dir
            .flatten()
            .filter(|entry| entry.path().join("profile.json").is_file())
            .map(|entry| {
                let id = entry.file_name().to_string_lossy().into_owned();
                match self.profile(&id) {
                    Ok(profile) => GameEntry { id, name: profile.name, error: None },
                    Err(error) => GameEntry { name: id.clone(), id, error: Some(error) },
                }
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    fn profile(&self, game: &str) -> Result<GameProfile, String> {
        let path = self.games.join(game).join("profile.json");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        GameProfile::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn load(&self, game: &str) -> Result<GameData, String> {
        let dir = self.data.join(game);
        let files = Files { games: self.games.join(game), data: dir.clone() };
        let base = self.profile(game)?;
        let (told, more) = match read::<Vec<GoalGuide>>(&dir.join("goal_guides.json")) {
            Loaded::Ready(found) => (found, Loaded::Ready(Vec::new())),
            Loaded::Missing => (Vec::new(), Loaded::Missing),
            Loaded::Failed(error) => (Vec::new(), Loaded::Failed(error)),
        };
        let mut data = GameData {
            missing: files.missing(),
            whole: files.whole(),
            hunt: files.hunt(),
            kept: read(&dir.join(KEPT)),
            noticed: read(&dir.join(NOTICED)),
            told,
            more,
            ground: files.ground(),
            journal: match files.journal() {
                Ok(Some(journal)) => Loaded::Ready(journal),
                Ok(None) => Loaded::Missing,
                Err(error) => Loaded::Failed(error),
            },
            profile: base.clone(),
            base,
            catalog: read(&dir.join("catalog.json")),
            inventory: match store::load(&dir.join("inventory.json")) {
                Ok(Some(inventory)) => Loaded::Ready(inventory),
                Ok(None) => Loaded::Missing,
                Err(error) => Loaded::Failed(error),
            },
            limits: read(&self.limits_path(game)),
            settings: self.load_settings(Some(game)),
            book: match Book::load(&self.choices_path(game)) {
                Ok(Some(book)) => Loaded::Ready(book),
                Ok(None) => Loaded::Missing,
                Err(error) => Loaded::Failed(error),
            },
            teams: read(&dir.join("teams.json")),
            dir,
        };
        // Illeggibili o in contrasto fra loro: si vede il gioco coi valori iniziali, e l'errore lo dice la pagina. Chi spende si ferma.
        if let Err(error) = data.tune() {
            data.settings = Loaded::Failed(error);
        }
        Ok(data)
    }

    fn choices_path(&self, game: &str) -> PathBuf {
        self.data.join(game).join("choices.json")
    }

    pub fn save_choices(&self, game: &str, book: &Book) -> Result<(), String> {
        book.save(&self.choices_path(game))
    }

    pub(crate) fn save_kept(&self, game: &str, kept: &[Kept]) -> Result<(), String> {
        write(&self.data.join(game).join(KEPT), &kept.to_vec())
    }

    pub fn save_noticed(&self, game: &str, noticed: &[NeedKey]) -> Result<(), String> {
        write(&self.data.join(game).join(NOTICED), &noticed.to_vec())
    }

    fn limits_path(&self, game: &str) -> PathBuf {
        self.data.join(game).join("limits.json")
    }

    pub fn save_limits(&self, game: &str, limits: &Limits) -> Result<(), String> {
        write(&self.limits_path(game), limits)
    }
}

/// Scrive accanto e rinomina. Un file che c'è e non si legge non si sovrascrive.
pub(crate) fn write<T: Serialize + DeserializeOwned>(path: &Path, value: &T) -> Result<(), String> {
    if let Loaded::Failed(error) = read::<T>(path) {
        return Err(error);
    }
    let tmp = path.with_extension("tmp");
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        std::fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
        std::fs::rename(&tmp, path)
    };
    write().map_err(|e| format!("{}: {e}", path.display()))
}

pub(crate) fn read<T: DeserializeOwned>(path: &Path) -> Loaded<T> {
    match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(value) => Loaded::Ready(value),
            Err(e) => Loaded::Failed(format!("{}: {e}", path.display())),
        },
        Err(e) if e.kind() == ErrorKind::NotFound => Loaded::Missing,
        Err(e) => Loaded::Failed(format!("{}: {e}", path.display())),
    }
}

/// Quanto costa portare al massimo un pezzo della rarità più alta: l'unità con cui si ragiona sui tetti.
pub fn full_piece(profile: &GameProfile) -> Cost {
    profile.rarities.iter().max_by_key(|r| r.id).map(|r| r.cost_from(0)).unwrap_or_default()
}

pub fn default_limits(profile: &GameProfile) -> Limits {
    Limits::usual(profile)
}
