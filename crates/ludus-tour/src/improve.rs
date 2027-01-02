//! Un ordine di [`ludus_gear::improve`] dai file del gioco al gioco: `improve.json` è il registro dell'ordine in corso o dell'ultimo,
//! `orders/` conserva i precedenti. Un registro illeggibile ferma tutto: dentro c'è ciò che si è speso.

use std::path::{Path, PathBuf};

use ludus_gear::improve::{Judge, Order};
use ludus_gear::lift::Whole;
use ludus_gear::limits::{Bill, Paid, NO_LIMIT};
use ludus_gear::raise::{Desk, Journal};
use ludus_gear::{build, store, Catalog, GameProfile, Inventory, RoleGuide};

use crate::files::{json, live, text};
use crate::{carry_out, Carried, Files, ForgeScreens, Tour};

/// Cosa portare avanti.
#[derive(Clone, Debug, PartialEq)]
pub enum Start {
    New(Order),
    /// L'ordine rimasto in `improve.json`.
    Resume,
}

/// Cosa manca in questo gioco per eseguire un ordine. `None` = niente.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Missing {
    /// Provare senza spendere.
    pub dry: Option<String>,
    /// Spendere.
    pub real: Option<String>,
    /// Togliere un pezzo a un altro personaggio.
    pub take: Option<String>,
}

/// Perché un ordine deciso a punti non si esegue: i punti di un pezzo non dicono cosa succede al totale del personaggio.
const NOT_YET: &str = "non ancora disponibile: si eseguono solo gli scambi decisi sul totale del personaggio (`--scambi`)";

pub(crate) fn allowed(order: &Order) -> Result<(), String> {
    if (order.wear.is_some() && order.lift.is_none()) || order.dry { Ok(()) } else { Err(NOT_YET.into()) }
}

/// Inventario e registro insieme, a ogni passo.
struct Disk<'a> {
    inventory: PathBuf,
    journal: PathBuf,
    /// Gli ordini di prima.
    orders: PathBuf,
    profile: &'a GameProfile,
    stop: &'a dyn Fn() -> bool,
    emit: &'a mut dyn FnMut(&Journal, &Inventory),
}

impl Desk for Disk<'_> {
    fn stop(&self) -> bool {
        (self.stop)()
    }

    fn now(&self) -> u64 {
        // Un orologio prima del 1970 vale zero: le spese di prima restano nel giorno, e si spende di meno.
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
    }

    fn earlier(&self) -> Result<Vec<Paid>, String> {
        earlier(&self.orders, self.profile)
    }

    /// Prima i pezzi: fra una scrittura e l'altra il registro dice ancora «forse speso», e la ripresa guarda il gioco.
    fn save(&mut self, journal: &Journal, inventory: &Inventory) -> Result<(), String> {
        store::save(&self.inventory, inventory)?;
        store::write(&self.journal, journal)?;
        (self.emit)(journal, inventory);
        Ok(())
    }
}

/// Le spese degli ordini messi via, che restano tutti in `orders/`.
fn earlier(orders: &Path, profile: &GameProfile) -> Result<Vec<Paid>, String> {
    let at = |e: std::io::Error| format!("{}: {e}", orders.display());
    let files = match std::fs::read_dir(orders) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        files => files.map_err(at)?,
    };
    let mut out = Vec::new();
    for file in files {
        let path = file.map_err(at)?.path();
        if path.extension().is_some_and(|e| e == "json") {
            let journal: Option<Journal> = store::read(&path)?;
            out.extend(journal.iter().flat_map(|j| j.paid(profile)));
        }
    }
    Ok(out)
}

/// Un tasto senza esito o pezzi ancora da equipaggiare: un ordine nuovo ci passerebbe sopra.
pub fn unsettled(journal: &Journal) -> bool {
    journal.pending.is_some() || !journal.moves.is_empty()
}

impl Files {
    fn order_path(&self) -> PathBuf {
        self.data.join("improve.json")
    }

    fn orders_path(&self) -> PathBuf {
        self.data.join("orders")
    }

    /// L'ordine in corso o l'ultimo finito. `Ok(None)` = mai dato uno, o chiuso a mano.
    pub fn journal(&self) -> Result<Option<Journal>, String> {
        store::read(&self.order_path())
    }

    /// Ciò che tutti gli ordini hanno speso nelle ultime 24 ore.
    pub fn today(&self, profile: &GameProfile) -> Result<Bill, String> {
        let mut paid = earlier(&self.orders_path(), profile)?;
        paid.extend(self.journal()?.iter().flat_map(|j| j.paid(profile)));
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        Ok(Bill::of_the_day(paid.iter(), now))
    }

    /// Mette via l'ultimo ordine così com'è, anche interrotto: lo decide l'utente, dopo aver guardato il gioco.
    pub fn close_order(&self) -> Result<(), String> {
        if self.journal()?.is_none() {
            return Ok(());
        }
        let dir = self.orders_path();
        let at = |e: std::io::Error| format!("{}: {e}", dir.display());
        std::fs::create_dir_all(&dir).map_err(at)?;
        let free = (1..).map(|n| dir.join(format!("{n:04}.json"))).find(|p| !p.exists());
        std::fs::rename(self.order_path(), free.unwrap_or_default()).map_err(at)
    }

    pub fn missing(&self) -> Missing {
        let forge = self.forge();
        let why = |dry, takes| forge.as_ref().map_or_else(|e| Err(e.clone()), |f| f.missing(dry, takes, true)).err();
        Missing { dry: why(true, false), real: Some(NOT_YET.into()), take: why(false, true) }
    }

    fn forge(&self) -> Result<ForgeScreens, String> {
        let path = self.games.join("forge.json");
        match path.try_exists() {
            Ok(false) => Err("le schermate del potenziamento di questo gioco non sono ancora registrate".to_owned()),
            _ => text(&path).and_then(|t| ForgeScreens::parse(&t)),
        }
    }

    /// I materiali interi di questo gioco. `None` = non misurati, e il caso peggiore non si sa ([`Files::missing`] dice se il file non si legge).
    pub fn whole(&self) -> Option<Whole> {
        self.forge().ok()?.whole()
    }

    /// Il registro da cui partire, con l'inventario. `guides` = quelle scelte dall'utente, non quelle del catalogo.
    fn begin(&self, start: Start, profile: &GameProfile, catalog: &Catalog) -> Result<(Journal, Inventory), String> {
        let inventory = store::load(&self.data.join("inventory.json"))?.ok_or("nessun pezzo letto: prima serve una lettura")?;
        let last = self.journal()?;
        let order = match (start, last) {
            (Start::Resume, Some(journal)) if journal.open() => return Ok((journal, inventory)),
            (Start::Resume, _) => return Err("non c'è nessun ordine da riprendere".into()),
            (Start::New(_), Some(last)) if unsettled(&last) => return Err("l'ordine di prima è rimasto a metà: va ripreso, o chiuso".into()),
            (Start::New(order), _) => order,
        };
        // La proposta è stata calcolata su un inventario che intanto può essere cambiato.
        let by = |id: &str| inventory.gear.iter().find(|g| g.id == id).and_then(|g| g.equipped_by.clone());
        let worn = order.posts.iter().filter_map(|p| p.worn.as_ref()).all(|id| by(id).as_ref() == Some(&order.role));
        let wear: Vec<_> = order.wear.iter().flat_map(|w| &w.moves).collect();
        let held = wear.iter().all(|m| m.role == order.role && by(&m.gear) == m.from && m.replaces.as_ref().is_none_or(|id| by(id).as_ref() == Some(&m.role)));
        if order.game != profile.id || !worn || !held || order.takes.iter().any(|t| by(&t.gear).as_ref() != Some(&t.from)) {
            return Err("i pezzi sono cambiati da quando hai visto la proposta: va rifatta".into());
        }
        if order.wear.is_none() && !order.limits.any(profile) {
            return Err(NO_LIMIT.into());
        }
        let guide = guide(catalog, &order)?;
        let before = build::worn(profile, catalog, &inventory, guide).or((order.wear.is_some() || order.lift.is_some()).then_some(0.0)).ok_or("non so quanto vale adesso il suo equipaggiamento")?;
        self.close_order()?;
        Ok((Journal::new(order, before), inventory))
    }

    /// Porta avanti un ordine nel gioco. `stop` si guarda fra un tasto e l'altro: il passo in corso finisce sempre.
    pub fn improve_live(&self, start: Start, guides: Vec<RoleGuide>, stop: &dyn Fn() -> bool, emit: &mut dyn FnMut(&Journal, &Inventory)) -> Result<Carried, String> {
        let screens = self.screens()?;
        let forge = ForgeScreens::parse(&text(&self.games.join("forge.json"))?)?;
        let profile = self.profile()?;
        let catalog = Catalog { guides, ..json(&self.data.join("catalog.json"))? };
        // Ciò che non è registrato si dice prima di mettere via l'ordine di prima.
        if let Start::New(order) = &start {
            forge.lacks(order)?;
            allowed(order)?;
        }
        let (journal, inventory) = self.begin(start, &profile, &catalog)?;
        allowed(&journal.order)?;
        let judge = Judge { profile: &profile, catalog: &catalog, guide: guide(&catalog, &journal.order)? };
        let (console, shot) = live(screens.size);
        let mut tour = Tour { screens: &screens, profile: &profile, catalog: &catalog, console, player: None };
        let desk = Disk { inventory: self.data.join("inventory.json"), journal: self.order_path(), orders: self.orders_path(), profile: &profile, stop, emit };
        let end = carry_out(&mut tour, &forge, judge, desk, stop, inventory, journal);
        let _ = std::fs::remove_file(shot);
        end
    }
}

fn guide<'a>(catalog: &'a Catalog, order: &Order) -> Result<&'a RoleGuide, String> {
    let own = |g: &&RoleGuide| g.role == order.role && g.mode == order.mode;
    catalog.guides.iter().find(own).ok_or_else(|| format!("manca la guida di «{}» in quella modalità", order.role))
}

#[cfg(test)]
mod tests {
    use ludus_gear::improve::Post;
    use ludus_gear::raise::{Act, End, Pending, Spent};
    use ludus_gear::upgrade::Limits;
    use ludus_gear::{Gear, Role};

    use super::*;

    const PROFILE: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/order.json"));

    fn gear(by: &str) -> Gear {
        let (main, slot) = ("atk".into(), "testa".into());
        Gear { id: "g1".into(), name: "g1".into(), set: "s".into(), slot, rarity: 5, level: 0, main, subs: Vec::new(), locked: Some(false), discarded: Some(false), equipped_by: Some(by.into()), pile: None }
    }

    fn pieces(files: &Files, by: &str) {
        let role = Role { id: "r1".into(), name: "r1".into(), tracks: Default::default(), weapon: None, filled: Some(1) };
        store::save(&files.data.join("inventory.json"), &Inventory { roles: vec![role], gear: vec![gear(by)], ..Inventory::default() }).unwrap();
    }

    fn order() -> Order {
        let post = Post { slot: "testa".into(), set: "s".into(), lead: false, worn: Some("g1".into()) };
        let limits = Limits { budget: [("polvere".to_owned(), 40)].into(), max_pieces: 1, min_chance: 0.1, ..Default::default() };
        Order { game: "prova".into(), role: "r1".into(), mode: String::new(), posts: vec![post], limits, takes: Vec::new(), only: None, dry: false, wear: None, lift: None }
    }

    fn bench(name: &str) -> (Files, GameProfile, Catalog) {
        let dir = std::env::temp_dir().join(format!("ludus-improve-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files = Files { games: dir.clone(), data: dir };
        pieces(&files, "r1");
        let guide = RoleGuide { role: "r1".into(), sets: vec!["s".into()], ..RoleGuide::default() };
        (files, GameProfile::parse(PROFILE).unwrap(), Catalog { guides: vec![guide], ..Catalog::default() })
    }

    fn write(files: &Files, journal: &Journal) {
        store::write(&files.order_path(), journal).unwrap();
    }

    #[test]
    fn a_half_done_order_is_resumed_or_closed_but_never_replaced() {
        let (files, profile, catalog) = bench("half");
        let begin = |start| files.begin(start, &profile, &catalog);
        assert!(begin(Start::Resume).is_err(), "non c'è niente da riprendere");
        let mut half = Journal::new(order(), 10.0);
        half.pending = Some(Pending { at: None, act: Act::Level(5), cost: [("polvere".to_owned(), 3)].into(), owned: [].into(), before: gear("r1") });
        write(&files, &half);
        assert!(begin(Start::New(order())).unwrap_err().contains("a metà"));
        assert_eq!(begin(Start::Resume).unwrap().0, half);
        // Chiuso a mano resta fra i precedenti, con la spesa dubbia scritta.
        files.close_order().unwrap();
        assert_eq!(files.journal().unwrap(), None);
        let kept: Journal = store::read(&files.data.join("orders/0001.json")).unwrap().unwrap();
        assert_eq!(kept, half);
        assert!(begin(Start::New(order())).is_ok());
    }

    /// Dalla finestra non parte niente di vero, nemmeno quando tutte le schermate saranno registrate.
    #[test]
    fn an_order_decided_by_points_is_never_carried_out() {
        let (files, ..) = bench("points");
        assert!(files.missing().real.unwrap().contains("non ancora disponibile"));
        assert!(allowed(&order()).unwrap_err().contains("non ancora disponibile"));
        assert!(allowed(&Order { dry: true, ..order() }).is_ok());
        let wear = Some(ludus_gear::improve::Wear { moves: Vec::new(), then: Default::default() });
        assert!(allowed(&Order { wear, ..order() }).is_ok());
    }

    #[test]
    fn every_finished_order_is_kept() {
        let (files, profile, catalog) = bench("kept");
        for _ in 0..2 {
            let mut done = Journal::new(order(), 10.0);
            done.end = Some(End::Finished);
            write(&files, &done);
            assert!(files.begin(Start::New(order()), &profile, &catalog).is_ok());
        }
        assert!(files.data.join("orders/0001.json").exists() && files.data.join("orders/0002.json").exists());
    }

    /// Il limite del giorno somma gli ordini messi via; un registro che non si legge non è «nessuna spesa».
    #[test]
    fn earlier_orders_are_counted_and_an_unreadable_one_is_an_error() {
        let (files, profile, _) = bench("earlier");
        let read = || earlier(&files.orders_path(), &profile);
        assert_eq!(read().unwrap(), Vec::new(), "nessun ordine ancora");
        for at in [10, 20] {
            let mut done = Journal::new(order(), 10.0);
            done.steps.push(Spent { at: Some(at), act: Act::Level(5), cost: [("polvere".to_owned(), 12)].into(), before: gear("r1"), after: Gear { level: 5, ..gear("r1") } });
            done.end = Some(End::Finished);
            write(&files, &done);
            files.close_order().unwrap();
        }
        let mut times: Vec<_> = read().unwrap().into_iter().map(|p| (p.at, p.bill.cost["polvere"], p.bill.levelings)).collect();
        times.sort_by_key(|t| t.0);
        assert_eq!(times, [(Some(10), 12, 0.25), (Some(20), 12, 0.25)]);
        std::fs::write(files.orders_path().join("0003.json"), "{").unwrap();
        assert!(read().is_err());
    }

    #[test]
    fn an_order_without_any_limit_does_not_start() {
        let (files, profile, catalog) = bench("free");
        let limits = Limits { unlimited: ["polvere".to_owned()].into(), max_pieces: 1, ..Default::default() };
        let refused = files.begin(Start::New(Order { limits, ..order() }), &profile, &catalog);
        assert!(refused.unwrap_err().contains("nessun limite"));
    }

    #[test]
    fn an_unreadable_journal_or_a_changed_piece_stops_before_the_game() {
        let (files, profile, catalog) = bench("changed");
        let begin = |start| files.begin(start, &profile, &catalog);
        std::fs::write(files.order_path(), "{").unwrap();
        assert!(begin(Start::New(order())).is_err());
        assert_eq!(std::fs::read_to_string(files.order_path()).unwrap(), "{", "il registro rotto non si tocca");
        std::fs::remove_file(files.order_path()).unwrap();
        pieces(&files, "r2");
        assert!(begin(Start::New(order())).unwrap_err().contains("cambiati"));
    }
}
