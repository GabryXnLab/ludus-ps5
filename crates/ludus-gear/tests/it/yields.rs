//! Quante battaglie ed energia ci vogliono in media per un pezzo che manca, e come questo mette in ordine righe e luoghi.

use std::collections::BTreeMap;

use ludus_gear::counsel::{counsel, Tip};
use ludus_gear::farm::{plans, Domain, FarmData};
use ludus_gear::need::{Need, Place, PlaceKind, Play, Reason, Search};
use ludus_gear::yields::{Drops, Farm, Share, Trust, Until, Yield};
use ludus_gear::{Catalog, GameProfile, Inventory};

use super::farm::{profile, world, Who};

const ICE: Who = ("ice", "Bob", "Blade", "ice", 80, 2, "S");
const FIRE: Who = ("fire", "Ann", "Blade", "fire", 80, 2, "S");

fn ids(all: &[&str]) -> Vec<String> {
    all.iter().map(|s| s.to_string()).collect()
}

fn share(list: &[(&str, f64)]) -> Share {
    Share { p: list.iter().map(|(k, v)| (k.to_string(), *v)).collect(), ..Default::default() }
}

fn farm(pieces: &[(&str, f64)], slots: &[(&str, f64)]) -> Farm {
    Farm { id: "f".into(), pieces: share(pieces), slots: share(slots), sets: Trust::default() }
}

/// Due posti alla pari: nel Corpo il critico esce una volta su dieci, nei Piedi la velocità una su due.
fn drops() -> Drops {
    let mains = [("body", share(&[("crit_rate", 0.1), ("hp_pct", 0.9)])), ("feet", share(&[("spd", 0.5), ("hp_pct", 0.5)]))];
    Drops { rarity: 5, farms: vec![farm(&[("2", 0.9), ("3", 0.1)], &[("body", 0.5), ("feet", 0.5)])], mains: mains.map(|(s, m)| (s.to_owned(), m)).into(), credits: None }
}

fn row(rank: u32, role: &str, slot: &str, main: &str, domains: &[&str]) -> Need {
    let place = |d: &&str| Place { kind: PlaceKind::Domain, id: d.to_string(), name: d.to_string(), energy: Some(40), play: Play::Auto, yields: None, source: "test".into(), verified: false };
    let sets = domains.iter().map(|d| if *d == "north" { "S" } else { "T" }).collect::<Vec<_>>();
    Need {
        role: role.into(), slot: slot.into(), count: 1, names: vec![], sets: ids(&sets), mains: ids(&[main]), source: "test".into(), reason: Reason::Missing, lead: false, rank: Some(rank),
        because: "test".into(), chances: BTreeMap::new(), places: domains.iter().map(place).collect(),
    }
}

fn with<T>(drops: Option<&Drops>, who: &[Who], run: impl FnOnce(&Search) -> T) -> T {
    let (catalog, inventory) = world(who);
    run(&Search { profile: &profile(), catalog: &catalog, inventory: &inventory, unread: Some(&[]), layouts: &BTreeMap::new(), places: &BTreeMap::new(), fights: true, drops })
}

fn near(a: f64, b: f64, off: f64) {
    assert!((a - b).abs() < off, "{a} invece di {b}");
}

/// L'esempio del README: Corpo del set giusto con CRIT Rate, metà dei pezzi è dell'altro set.
#[test]
fn the_example_of_the_plan_comes_back() {
    let (mut catalog, inventory) = world(&[FIRE]);
    catalog.farm.domains[0].sets = ids(&["S", "X"]);
    let drops = Drops { farms: vec![farm(&[("2", 0.9), ("3", 0.1)], &[("body", 0.25), ("feet", 0.75)])], ..drops() };
    let search = Search { profile: &profile(), catalog: &catalog, inventory: &inventory, unread: Some(&[]), layouts: &BTreeMap::new(), places: &BTreeMap::new(), fights: true, drops: Some(&drops) };
    let y = search.yields(&row(1, "fire", "body", "crit_rate", &["north"]), "north").unwrap();
    near(y.runs[0], 38.37, 0.01);
    near(y.energy[0], 1535.0, 1.0);
    near(y.energy[0] / 240.0, 6.40, 0.01);
    assert_eq!((y.runs[0], y.until), (y.runs[1], Until::Found));
}

#[test]
fn many_pieces_a_run_never_mean_less_than_one_run() {
    let many = farm(&[("4", 0.7), ("5", 0.3)], &[]);
    let one = many.runs(&[0.5]);
    assert!(one > 1.0 && one < 1.1, "{one}");
    near(many.runs(&[1.0]), 1.0, 1e-12);
    assert!(many.runs(&[1.0; 5]) > 1.0);
}

/// Più pezzi uno dopo l'altro: conti a mano, con due nella stessa battaglia.
#[test]
fn several_pieces_are_found_one_after_the_other() {
    near(farm(&[("1", 1.0)], &[]).runs(&[0.5, 0.25]), 6.0, 1e-12);
    // Da uno: 1 / (1 - 1/4). Da zero: (1 + 1/2 × 4/3) / (1 - 1/4).
    near(farm(&[("2", 1.0)], &[]).runs(&[0.5, 0.5]), 20.0 / 9.0, 1e-12);
}

#[test]
fn a_place_without_the_set_or_unknown_rates_promises_nothing() {
    let here = row(1, "fire", "body", "crit_rate", &["north"]);
    let ask = |drops: Option<&Drops>, need: &Need, place: &str| with(drops, &[FIRE], |s| s.yields(need, place));
    let all = drops();
    assert!(ask(Some(&all), &here, "north").is_some());
    assert_eq!(ask(Some(&all), &here, "south"), None, "lì esce un altro set");
    assert_eq!(ask(None, &here, "north"), None);
    assert_eq!(ask(Some(&all), &here, "altrove"), None);
    let other = Drops { farms: vec![farm(&[("2", 1.0)], &[("head", 1.0)])], ..drops() };
    assert_eq!(ask(Some(&other), &here, "north"), None, "di quel tipo di dominio non ci sono rese");
    // Una principale mai uscita nel campione non è impossibile.
    let never = Drops { mains: [("body".to_owned(), share(&[("crit_rate", 0.0), ("hp_pct", 1.0)])), ("feet".to_owned(), share(&[("spd", 1.0)]))].into(), ..drops() };
    assert_eq!(ask(Some(&never), &here, "north"), None);
}

/// Una resa che si sa solo fra due valori dà due numeri, e chi non è controllato nel gioco lo resta fino in fondo.
#[test]
fn doubts_reach_the_answer() {
    let here = row(1, "fire", "body", "crit_rate", &["north"]);
    let ask = |drops: &Drops| with(Some(drops), &[FIRE], |s| s.yields(&here, "north")).unwrap();
    let mut told = drops();
    told.farms[0].slots.range = [("feet".to_owned(), [0.5, 0.75])].into();
    let y = ask(&told);
    near(y.runs[0], ask(&drops()).runs[0], 1e-9);
    assert!(y.runs[1] > y.runs[0] * 1.9 && y.energy[1] == y.runs[1] * 40.0, "{y:?}");

    let seen = Trust { verified: true, estimate: false };
    let mut sure = drops();
    (sure.farms[0].pieces.trust, sure.farms[0].slots.trust, sure.farms[0].sets) = (seen, seen, seen);
    sure.mains.values_mut().for_each(|m| m.trust = seen);
    assert_eq!(ask(&sure).trust, seen);
    let mut guess = sure.clone();
    guess.farms[0].sets.estimate = true;
    assert_eq!(ask(&guess).trust, Trust { verified: true, estimate: true });
    sure.mains.get_mut("body").unwrap().trust.verified = false;
    assert_eq!(ask(&sure).trust, Trust::default());
}

/// I file veri si leggono, e nessuno dei loro numeri passa per controllato.
#[test]
fn the_rates_of_the_three_games_are_told_as_estimates() {
    let games = [
        (include_str!("../../../../games/wuwa/profile.json"), include_str!("../../../../games/wuwa/drops.json"), vec!["cost3", "cost1"], "cost3", "fusion"),
        (include_str!("../../../../games/hsr/profile.json"), include_str!("../../../../games/hsr/drops.json"), vec!["head", "hands", "body", "feet"], "body", "heal"),
        (include_str!("../../../../games/zzz/profile.json"), include_str!("../../../../games/zzz/drops.json"), vec!["1", "2", "3", "4", "5", "6"], "4", "crit_rate"),
    ];
    for (p, d, slots, slot, main) in games {
        let (profile, drops) = (GameProfile::parse(p).unwrap(), serde_json::from_str::<Drops>(d).unwrap());
        let domain = Domain { id: "north".into(), name: "north".into(), energy: 40, sets: ids(&["S", "X"]), slots: ids(&slots), weak: BTreeMap::new() };
        let catalog = Catalog { farm: FarmData { domains: vec![domain], ..Default::default() }, ..Default::default() };
        let search = Search { profile: &profile, catalog: &catalog, inventory: &Inventory::default(), unread: None, layouts: &BTreeMap::new(), places: &BTreeMap::new(), fights: true, drops: Some(&drops) };
        let y = search.yields(&row(1, "a", slot, main, &["north"]), "north").unwrap();
        assert!(y.trust == Trust { verified: false, estimate: true } && y.runs[0] > 1.0, "{}: {y:?}", profile.id);
        assert_eq!(y.runs[0] < y.runs[1], profile.id == "wuwa", "solo lì la quota dei posti è un intervallo");
    }
}

/// Dove un set ha più specie per posto conta quali servono ancora, e di due dello stesso nome ne serve una.
#[test]
fn the_species_still_missing_count() {
    let (mut catalog, inventory) = world(&[FIRE]);
    let mut profile = profile();
    profile.pieces = 3;
    let species = ["A", "B", "C", "D"];
    catalog.gear_sets = species.map(|n| (n.to_owned(), ids(&["S"]))).into();
    catalog.gear_slots = species.map(|n| (n.to_owned(), "body".to_owned())).into();
    let rates = drops();
    let ask = |catalog: &Catalog, names: &[&str], count| {
        let search = Search { profile: &profile, catalog, inventory: &inventory, unread: Some(&[]), layouts: &BTreeMap::new(), places: &BTreeMap::new(), fights: true, drops: Some(&rates) };
        search.yields(&Need { names: ids(names), count, ..row(1, "fire", "body", "crit_rate", &["north"]) }, "north")
    };
    let runs = |names: &[&str], count| ask(&catalog, names, count).unwrap().runs[0];
    near(runs(&species, 1), rates.farms[0].runs(&[0.05]), 1e-9);
    near(runs(&["A"], 1), rates.farms[0].runs(&[0.0125]), 1e-9);
    near(runs(&["A", "B"], 2), rates.farms[0].runs(&[0.025, 0.0125]), 1e-9);
    assert_eq!(ask(&catalog, &["A"], 2), None, "due nomi diversi da uno solo");
    catalog.gear_slots.remove("D");
    assert_eq!(ask(&catalog, &["A"], 1), None, "di una specie non si sa il posto");
}

fn energy(y: &Option<Yield>) -> f64 {
    y.as_ref().unwrap().energy[1]
}

/// Lo stesso personaggio: prima il posto che esce prima, non quello che viene prima nel profilo.
#[test]
fn the_cheapest_row_of_a_person_comes_first() {
    let bare = ("bare", "Eve", "Song", "wind", 80, 0, "T");
    let order = |drops: Option<&Drops>| with(drops, &[bare], |s| s.queue(&[]).rows.iter().map(|r| (r.rank.unwrap(), r.slot.clone(), r.places[0].yields.is_some())).collect::<Vec<_>>());
    assert_eq!(order(None), [(1, "body".to_owned(), false), (2, "feet".to_owned(), false)]);
    assert_eq!(order(Some(&drops())), [(1, "feet".to_owned(), true), (2, "body".to_owned(), true)]);
    // L'ordine dell'utente e chi è più cresciuto restano sopra.
    let young = ("young", "Fay", "Song", "wind", 10, 1, "U");
    with(Some(&drops()), &[bare, young], |s| {
        assert_eq!(s.queue(&ids(&["bare"])).rows.iter().map(|r| r.role.as_str()).collect::<Vec<_>>(), ["bare", "bare", "young"]);
        assert_eq!(s.queue(&[]).rows[0].role, "young", "a cui manca un pezzo solo");
    });
}

fn tips(drops: Option<&Drops>, rows: &[Need], order: &[&str]) -> Vec<Tip> {
    with(drops, &[FIRE, ICE], |s| counsel(s, rows, &[], &ids(order)))
}

fn first(tips: &[Tip]) -> &str {
    &tips[0].place.as_ref().unwrap().id
}

/// A parità di persone e di compagni decide la resa, prima della riga più urgente; mai sopra l'utente o chi serve a di più.
#[test]
fn the_yield_breaks_the_tie_between_places() {
    let rows = [row(1, "fire", "body", "crit_rate", &["north"]), row(2, "ice", "feet", "spd", &["south"])];
    let all = drops();
    assert_eq!(first(&tips(None, &rows, &[])), "north");
    let found = tips(Some(&all), &rows, &[]);
    assert_eq!(first(&found), "south");
    assert!(energy(&found[0].place.as_ref().unwrap().yields) < energy(&found[1].place.as_ref().unwrap().yields));
    assert_eq!(first(&tips(Some(&all), &rows, &["fire"])), "north");
    let more = [rows[0].clone(), row(2, "ice", "body", "crit_rate", &["north"]), row(3, "ice", "feet", "spd", &["south"])];
    assert_eq!(first(&tips(Some(&all), &more, &[])), "north");
    // I domini per le migliorie non cambiano.
    with(Some(&all), &[FIRE, ICE], |s| assert_eq!(plans(s.profile, s.catalog, s.inventory)[0].domain, "north"));
}

/// Un pezzo che serve a due conta una volta; due posti diversi si sommano.
#[test]
fn a_place_is_worth_the_first_useful_piece() {
    let wait = |rows: &[Need]| energy(&tips(Some(&drops()), rows, &[])[0].place.as_ref().unwrap().yields);
    let body = row(1, "fire", "body", "crit_rate", &["north"]);
    let alone = wait(std::slice::from_ref(&body));
    near(wait(&[body.clone(), Need { role: "ice".into(), ..body.clone() }]), alone, 1e-9);
    assert_eq!(tips(Some(&drops()), &[body.clone(), row(2, "fire", "feet", "spd", &["north"])], &[])[0].place.as_ref().unwrap().yields.as_ref().unwrap().until, Until::First);
    near(wait(&[body, row(2, "fire", "feet", "spd", &["north"])]), 40.0 * drops().farms[0].runs(&[0.05 + 0.25]), 1e-9);
}

/// Chi ha finito i tentativi: conta la probabilità che il pezzo basti; se uno solo non basta non si promette e non si ordina.
#[test]
fn a_new_piece_that_is_not_enough_is_never_called_cheap() {
    let all = drops();
    let tired = |row: Need, chance: f64| {
        let chances = if chance > 0.0 { [(row.mains[0].clone(), chance)].into() } else { BTreeMap::new() };
        Need { reason: Reason::Exhausted, chances, ..row }
    };
    let (body, feet) = (row(1, "fire", "body", "crit_rate", &["north"]), row(2, "ice", "feet", "spd", &["south"]));
    let y = with(Some(&all), &[FIRE], |s| s.yields(&tired(body.clone(), 0.5), "north")).unwrap();
    near(y.runs[0], all.farms[0].runs(&[0.025]), 1e-9);
    assert_eq!(y.until, Until::Reached);
    // I Piedi escono prima, ma riescono una volta su cento.
    assert_eq!(first(&tips(Some(&all), &[tired(body.clone(), 1.0), tired(feet.clone(), 0.01)], &[])), "north");
    let found = tips(Some(&all), &[tired(body.clone(), 0.5), tired(feet.clone(), 0.0)], &[]);
    assert_eq!((first(&found), found[1].place.as_ref().unwrap().yields.as_ref().unwrap().until), ("north", Until::Kind));
    // Nello stesso luogo chi si chiude con un pezzo basta a dire quanto ci vuole.
    let both = tips(Some(&all), &[body, Need { role: "fire".into(), ..tired(row(2, "fire", "feet", "spd", &["north"]), 0.0) }], &[]);
    assert_eq!(both[0].place.as_ref().unwrap().yields.as_ref().unwrap().until, Until::Found);
}
