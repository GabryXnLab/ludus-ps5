//! «Da farmare» sul caso vero di Zani (1/1/2027): il costo 4 del suo set non c'è, e il programma ne proponeva un altro.

use std::collections::BTreeMap;

use ludus_gear::need::{Need, Place, PlaceKind, Play, Reason, Search, Unread};
use ludus_gear::{Catalog, Gear, Inventory, RoleGuide};

use crate::{echo, wuwa};

fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|s| s.to_string()).collect()
}

fn piece(name: &str, slot: &str, set: &str, main: &str) -> Gear {
    Gear { id: format!("{name}/{main}"), name: name.into(), slot: slot.into(), set: set.into(), main: main.into(), ..echo("", 0, &[]) }
}

struct Case {
    guide: RoleGuide,
    gear: Vec<Gear>,
    unread: Option<Vec<Unread>>,
    layout: Vec<String>,
}

/// Ha tutto il set tranne il costo 4, e indossa quello di un altro.
fn zani() -> Case {
    let gear = vec![
        piece("Crownless", "cost4", "Eclipse", "crit_rate"),
        piece("Capitaneus", "cost3", "Radiance", "spectro"),
        piece("Dancer", "cost3", "Radiance", "spectro"),
        piece("Ignis", "cost1", "Radiance", "atk_pct"),
        piece("Diggy", "cost1", "Radiance", "atk_pct"),
    ];
    let guide = RoleGuide {
        role: "zani".into(),
        source: "guida".into(),
        sets: strings(&["Radiance"]),
        mains: [("cost4", "crit_rate"), ("cost3", "spectro"), ("cost1", "atk_pct")].map(|(s, m)| (s.to_string(), strings(&[m]))).into(),
        lead_slot: "cost3".into(),
        leads: strings(&["Capitaneus"]),
        ..Default::default()
    };
    Case { guide, gear, unread: Some(vec![]), layout: strings(&["cost4", "cost3", "cost3", "cost1", "cost1"]) }
}

impl Case {
    fn needs(&self) -> Result<Vec<Need>, String> {
        let profile = ludus_gear::GameProfile { lead: Some("cost4".into()), looks: strings(&["Phantom: "]), ..wuwa() };
        let named = [("Aix", "cost4", &["Radiance"][..]), ("Phantom: Aix", "cost4", &["Radiance"]), ("Crownless", "cost4", &["Eclipse"]), ("Capitaneus", "cost3", &["Radiance", "Welkin"]),
            ("Dancer", "cost3", &["Radiance"]), ("Statue", "cost3", &["Radiance", "Harmony"]), ("Ignis", "cost1", &["Radiance"]), ("Diggy", "cost1", &["Radiance"])];
        let catalog = Catalog {
            guides: vec![self.guide.clone()],
            gear_sets: named.iter().map(|(n, _, sets)| (n.to_string(), strings(sets))).collect(),
            gear_slots: named.iter().map(|(n, slot, _)| (n.to_string(), slot.to_string())).collect(),
            ..Default::default()
        };
        let inventory = Inventory { gear: self.gear.clone(), ..Default::default() };
        let layouts = if self.layout.is_empty() { BTreeMap::new() } else { [("zani".to_string(), self.layout.clone())].into() };
        let place = Place { kind: PlaceKind::World, id: "arena".into(), name: "Arena".into(), energy: None, play: Play::Owner, yields: None, source: "web".into(), verified: false };
        let places = [("Aix".to_string(), vec![place])].into();
        Search { profile: &profile, catalog: &catalog, inventory: &inventory, unread: self.unread.as_deref(), layouts: &layouts, places: &places, fights: false, drops: None }.needs("zani")
    }

    fn with(mut self, more: Gear) -> Self {
        self.gear.push(more);
        self
    }
}

#[test]
fn the_piece_nobody_has_is_told_with_its_species_and_where_it_drops() {
    let needs = zani().needs().unwrap();
    let [n] = needs.as_slice() else { panic!("{needs:?}") };
    assert_eq!((n.slot.as_str(), n.count, n.reason, n.source.as_str()), ("cost4", 1, Reason::Missing, "guida"));
    assert_eq!((&n.names, &n.sets, &n.mains), (&strings(&["Aix"]), &strings(&["Radiance"]), &strings(&["crit_rate"])));
    assert_eq!((n.places.len(), n.rank), (1, None));
}

/// La riga non si salva: con il pezzo nell'inventario sparisce, anche da livellare, segnato scarto o addosso a un altro.
#[test]
fn a_piece_found_later_clears_the_row_and_a_wrong_one_does_not() {
    let aix = piece("Aix", "cost4", "Radiance", "crit_rate");
    for found in [aix.clone(), Gear { discarded: Some(true), ..aix.clone() }, Gear { equipped_by: Some("altro".into()), ..aix.clone() }, Gear { name: "Phantom: Aix".into(), ..aix.clone() }] {
        assert_eq!(zani().with(found).needs(), Ok(vec![]));
    }
    for wrong in [Gear { set: "Eclipse".into(), ..aix.clone() }, Gear { main: "def_pct".into(), ..aix.clone() }, Gear { rarity: 4, ..aix }] {
        assert_eq!(zani().with(wrong.clone()).needs().unwrap().len(), 1, "{wrong:?}");
    }
}

/// Il pezzo principale vuole proprio quella specie, e chi c'è già può riempire solo gli altri posti.
#[test]
fn the_species_of_the_guide_is_a_need_of_its_own() {
    let mut case = zani().with(piece("Aix", "cost4", "Radiance", "crit_rate"));
    case.gear.retain(|g| g.name != "Capitaneus");
    let needs = case.needs().unwrap();
    assert_eq!(needs.iter().map(|n| (n.slot.as_str(), n.count, n.names.clone())).collect::<Vec<_>>(), [("cost3", 1, strings(&["Capitaneus"]))]);
    case.gear.retain(|g| g.name != "Dancer");
    let needs = case.needs().unwrap();
    assert_eq!(needs.iter().map(|n| (n.count, n.names.len())).collect::<Vec<_>>(), [(1, 1), (1, 2)]);
}

/// Due copie dello stesso nome nel gioco valgono una per il set.
#[test]
fn twins_fill_one_place_only() {
    let mut case = zani().with(piece("Aix", "cost4", "Radiance", "crit_rate"));
    case.gear.iter_mut().filter(|g| g.name == "Diggy").for_each(|g| g.name = "Phantom: Ignis".into());
    let needs = case.needs().unwrap();
    assert_eq!(needs.iter().map(|n| (n.slot.as_str(), n.count, n.names.clone())).collect::<Vec<_>>(), [("cost1", 1, strings(&["Diggy"]))]);
}

#[test]
fn two_pieces_missing_in_one_place_are_one_row() {
    let mut case = zani().with(piece("Aix", "cost4", "Radiance", "crit_rate"));
    case.gear.retain(|g| g.slot != "cost1");
    assert_eq!(case.needs().unwrap().iter().map(|n| (n.slot.as_str(), n.count)).collect::<Vec<_>>(), [("cost1", 2)]);
}

/// Un altro set intero della guida già completo basta; se nessuno lo è si cerca per il primo.
#[test]
fn a_second_whole_set_already_owned_is_enough() {
    let mut case = zani();
    case.guide.leads.clear();
    case.guide.sets = strings(&["Radiance", "Eclipse"]);
    assert_eq!(case.needs().unwrap()[0].sets, ["Radiance"]);
    case.guide.sets = strings(&["Eclipse", "Radiance"]);
    case.gear.push(piece("Aix", "cost4", "Radiance", "crit_rate"));
    assert_eq!(case.needs(), Ok(vec![]));
}

/// Non aver letto non è non avere: nel dubbio non si manda nessuno a cercare.
#[test]
fn what_was_not_read_is_unknown_and_not_missing() {
    let ask = |unread: Option<Vec<Unread>>| Case { unread, ..zani() }.needs();
    let sets = |all: &[&str]| Some(vec![Unread { sets: strings(all) }]);
    assert!(ask(None).unwrap_err().contains("fino in fondo"));
    assert!(ask(sets(&[])).unwrap_err().contains("potrebbe essere"));
    assert!(ask(sets(&["Radiance"])).unwrap_err().contains("potrebbe essere"));
    // Dal vivo: quei set insieme li ha solo un costo 3, che il posto vuoto non lo riempie.
    assert_eq!(ask(sets(&["Harmony", "Radiance"])).unwrap().len(), 1);
    assert!(Case { layout: vec![], ..zani() }.needs().unwrap_err().contains("quanti pezzi"));
}

#[test]
fn the_format_is_the_one_agreed() {
    let text = serde_json::to_value(&zani().needs().unwrap()[0]).unwrap();
    assert_eq!((&text["reason"], &text["places"][0]["kind"], &text["places"][0]["play"]), (&"missing".into(), &"world".into(), &"owner".into()));
    assert!(text.get("rank").is_none());
}

/// I quattro posti della Caverna e i due degli ornamenti, col profilo vero di Star Rail e un catalogo come quello vero: il posto di un pezzo non c'è.
mod star_rail {
    use ludus_gear::farm::{Domain, FarmData};
    use ludus_gear::GameProfile;

    use super::*;

    const GENIUS: &str = "Genius of Brilliant Stars";
    const SALSOTTO: &str = "Inert Salsotto";
    const CAVERN: [&str; 4] = ["head", "hands", "body", "feet"];
    const ORNAMENTS: [&str; 2] = ["planar_sphere", "link_rope"];

    fn main(slot: &str) -> &'static str {
        match slot { "head" => "hp", "hands" => "atk", "body" => "crit_rate", "feet" => "spd", "planar_sphere" => "quantum", _ => "atk_pct" }
    }

    fn relic(set: &str, slot: &str) -> Gear {
        piece(&format!("{set} {slot}"), slot, set, main(slot))
    }

    fn guide(sets: &[&str]) -> RoleGuide {
        let mains = CAVERN.iter().chain(&ORNAMENTS).map(|s| (s.to_string(), strings(&[main(s)]))).collect();
        RoleGuide { role: "seele".into(), source: "client".into(), sets: strings(sets), mains, ..Default::default() }
    }

    fn needs(guide: RoleGuide, gear: Vec<Gear>) -> Result<Vec<Need>, String> {
        let profile = GameProfile::parse(include_str!("../../../../games/hsr/profile.json")).unwrap();
        let domain = Domain { id: "1204".into(), name: "Caverna".into(), energy: 40, sets: strings(&[GENIUS, "Band of Sizzling Thunder"]), slots: strings(&CAVERN), weak: BTreeMap::new() };
        let catalog = Catalog { guides: vec![guide], farm: FarmData { domains: vec![domain], ..Default::default() }, ..Default::default() };
        let inventory = Inventory { gear, ..Default::default() };
        Search { profile: &profile, catalog: &catalog, inventory: &inventory, unread: Some(&[]), layouts: &BTreeMap::new(), places: &BTreeMap::new(), fights: true, drops: None }.needs("seele")
    }

    fn asked(rows: &[Need]) -> Vec<(&str, &str)> {
        rows.iter().map(|n| (n.slot.as_str(), n.sets.first().map_or("", String::as_str))).collect()
    }

    fn all(set: &str, slots: &[&str]) -> Vec<Gear> {
        slots.iter().map(|s| relic(set, s)).collect()
    }

    /// Visto il 2/1/2027: con i quattro pezzi e i due ornamenti al loro posto chiedeva anche la Sfera di Genius, che non esiste.
    #[test]
    fn a_set_is_not_wanted_in_the_places_of_the_other_group() {
        let sets = [GENIUS, SALSOTTO];
        let whole = [all(GENIUS, &CAVERN), all(SALSOTTO, &ORNAMENTS)].concat();
        assert_eq!(needs(guide(&sets), whole.clone()), Ok(vec![]));
        let without = |slot: &str| needs(guide(&sets), whole.iter().filter(|g| g.slot != slot).cloned().collect()).unwrap();
        assert_eq!(asked(&without("body")), [("body", GENIUS)]);
        assert_eq!(asked(&without("link_rope")), [("link_rope", SALSOTTO)]);
        // Un altro set intero del gruppo basta; senza, si cerca il primo.
        let second = [all("Band of Sizzling Thunder", &CAVERN), all(SALSOTTO, &ORNAMENTS)].concat();
        assert_eq!(needs(guide(&[GENIUS, "Band of Sizzling Thunder", SALSOTTO]), second), Ok(vec![]));
    }

    /// Senza un pezzo né un dominio non si sa dove va un set: se il resto è a posto si tace, non si dice «niente».
    #[test]
    fn a_set_never_seen_is_unknown() {
        assert!(needs(guide(&[GENIUS, "mai visto"]), all(GENIUS, &CAVERN)).unwrap_err().contains("non so quale set"));
    }

    /// La guida che ammette proprio due mezzi set: i posti si dividono come conviene.
    #[test]
    fn two_half_sets_share_the_places() {
        let halves = RoleGuide { pieces: [(GENIUS.to_string(), 2), ("Band of Sizzling Thunder".to_string(), 2)].into(), ..guide(&[GENIUS, "Band of Sizzling Thunder", SALSOTTO]) };
        let gear = [all(GENIUS, &["hands", "feet"]), all("Band of Sizzling Thunder", &["head", "body"]), all(SALSOTTO, &ORNAMENTS)].concat();
        assert_eq!(needs(halves.clone(), gear.clone()), Ok(vec![]));
        let rows = needs(halves, gear.into_iter().filter(|g| g.slot != "head").collect()).unwrap();
        assert_eq!(asked(&rows), [("head", "Band of Sizzling Thunder")]);
    }
}

/// «4+2» di Zenless: ogni set vale per il numero di pezzi della guida, e i posti si dividono come conviene.
#[test]
fn four_and_two_share_the_six_places() {
    let profile = ludus_gear::GameProfile::parse(include_str!("../../../../games/zzz/profile.json")).unwrap();
    let pieces = [("A", 4), ("B", 4), ("C", 2)].map(|(s, n)| (s.to_string(), n)).into();
    let guide = RoleGuide { role: "x".into(), source: "client".into(), sets: strings(&["A", "B", "C"]), pieces, ..Default::default() };
    let needs = |own: &[(&str, &str)]| {
        let gear = own.iter().map(|(set, slot)| Gear { rarity: 4, ..piece(&format!("{set}{slot}"), slot, set, "hp") }).collect();
        let (catalog, inventory) = (Catalog { guides: vec![guide.clone()], ..Default::default() }, Inventory { gear, ..Default::default() });
        let rows = Search { profile: &profile, catalog: &catalog, inventory: &inventory, unread: Some(&[]), layouts: &BTreeMap::new(), places: &BTreeMap::new(), fights: true, drops: None }.needs("x").unwrap();
        rows.into_iter().map(|n| (n.slot, n.sets.concat())).collect::<Vec<_>>()
    };
    let own = [("C", "1"), ("A", "2"), ("A", "3"), ("C", "4"), ("A", "5"), ("A", "6")];
    assert!(needs(&own).is_empty());
    assert_eq!(needs(&own[1..]), [("1".to_string(), "C".to_string())]);
}
