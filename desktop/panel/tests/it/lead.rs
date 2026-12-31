//! Il pezzo del posto principale, le etichette col loro perché e chi indossa pezzi da scartare.

use ludus_gear::GameProfile;
use ludus_gear::choices::{Field, Value};
use ludus_panel::data::{GameData, Loaded};
use ludus_panel::sheet::{LeadRow, Origin};
use ludus_panel::{Panel, demo};

fn panel(role: &str, change: impl FnOnce(&mut GameData)) -> Panel {
    let mut profile = GameProfile::parse(include_str!("../fixtures/profile.json")).unwrap();
    profile.lead = Some("testa".into());
    profile.looks = vec!["Aspetto: ".into()];
    let mut data = demo::data(profile);
    change(&mut data);
    let mut panel = Panel::default();
    panel.open("prova", Ok(data));
    panel.select(Some(role));
    panel
}

fn guides(data: &mut GameData, leads: &[&str]) {
    let Loaded::Ready(catalog) = &mut data.catalog else { unreachable!() };
    catalog.guides.iter_mut().for_each(|g| g.leads = leads.iter().map(|l| (*l).to_owned()).collect());
}

fn inventory(data: &mut GameData) -> &mut ludus_gear::Inventory {
    let Loaded::Ready(inventory) = &mut data.inventory else { unreachable!() };
    inventory
}

fn lead(panel: &Panel) -> LeadRow {
    panel.sheet().unwrap().lead.unwrap()
}

fn wanted(panel: &Panel) -> Vec<String> {
    lead(panel).wants.wanted().map(|c| c.name.clone()).collect()
}

#[test]
fn another_look_is_the_same_piece_shown_once_and_saved_with_it() {
    let mut p = panel("r1", |d| {
        guides(d, &["Pezzo A1", "Aspetto: Pezzo A1", "Aspetto: Solo"]);
        inventory(d).gear.iter_mut().filter(|g| g.name == "Pezzo libero 1").for_each(|g| g.name = "Aspetto: Pezzo A1".into());
    });
    // «Aspetto: Solo» non ha un originale fra i pezzi noti: resta col suo nome.
    assert_eq!(wanted(&p), ["Pezzo A1", "Aspetto: Solo"]);
    let row = lead(&p);
    assert_eq!((row.wants.origin, row.source.as_str(), row.wants.options[0].owned), (Origin::Guide, "dati di prova", Some(2)));
    assert_eq!(row.wants.options.iter().filter(|c| c.name.contains("Pezzo A1")).count(), 1);
    // Rimettere gli stessi non è una scelta: gli aspetti si riscrivono come li scrive la guida.
    p.set_leads(&["Pezzo A1".into(), "Aspetto: Solo".into()]);
    assert_eq!(lead(&p).wants.origin, Origin::Guide);
    p.set_leads(&["Pezzo A1".into()]);
    assert_eq!(p.choices().guides(&p.game.as_ref().unwrap().calculated).iter().find(|g| g.role == "r1").unwrap().leads, ["Pezzo A1", "Aspetto: Pezzo A1"]);
    assert_eq!((lead(&p).wants.origin, lead(&p).wants.was), (Origin::Yours, Some(vec!["Pezzo A1".into(), "Aspetto: Solo".into()])));
    p.reset(&Field::Leads);
    assert_eq!(lead(&p).wants.origin, Origin::Guide);
}

#[test]
fn an_unknown_main_piece_is_said_and_stops_the_discards_of_its_slot() {
    let mut p = panel("r3", |_| {});
    let row = lead(&p);
    assert_eq!((row.wants.origin, row.wants.wanted().count(), row.source.as_str()), (Origin::Silent, 0, ""));
    assert!(row.wants.options.iter().any(|c| c.name == "Pezzo A1"), "fra cui scegliere, i consigliati agli altri e i posseduti");
    assert_eq!(p.build().unwrap().lead, None, "non si dice che manca ciò che non si conosce");
    let verdicts = &p.game.as_ref().unwrap().verdicts;
    assert!(verdicts.leave.iter().any(|(why, _)| why.contains("pezzo principale") && why.contains("Personaggio D")), "{verdicts:?}");
    // Sceglierlo a mano basta a togliere il dubbio.
    p.set(Value::Leads(vec!["Pezzo D1".into()]));
    let outcome = p.job().unwrap().run();
    p.computed(outcome);
    p.save(|_, _| Ok(()));
    assert!(p.game.as_ref().unwrap().verdicts.leave.iter().all(|(why, _)| !why.contains("pezzo principale")));
}

#[test]
fn a_build_without_the_right_piece_says_which_one_and_what_stands_in() {
    let gap = |change: fn(&mut GameData)| panel("r1", change).build().unwrap().lead;
    assert_eq!(gap(|d| guides(d, &["Pezzo B1"])), None, "lo indossa già");
    let missing = gap(|d| guides(d, &["Mai visto", "Altro"])).unwrap();
    assert_eq!(missing.wanted, ["Mai visto", "Altro"]);
    let text = missing.text();
    assert!(text.starts_with("Manca il pezzo principale: Mai visto o Altro."), "{text}");
    assert_eq!(text.contains("ripiego"), missing.stopgap.is_some());
    let unread = gap(|d| {
        guides(d, &["Mai visto"]);
        inventory(d).roles[1].filled = Some(3);
    });
    assert!(unread.unwrap().text().starts_with("Forse manca"));
}

#[test]
fn every_free_piece_is_counted_with_its_reason_and_worn_junk_is_reported() {
    let p = panel("r1", |d| {
        d.profile.labels.discard_below = Some(5);
        let i = inventory(d);
        i.gear.iter_mut().filter(|g| g.id == "g10" || g.id == "l0").for_each(|g| g.rarity = 4);
        i.gear.iter_mut().filter(|g| g.id == "l1").for_each(|g| g.locked = None);
    });
    let game = p.game.as_ref().unwrap();
    let free = game.data.inventory.ready().unwrap().gear.iter().filter(|g| g.equipped_by.is_none()).count();
    let v = &game.verdicts;
    assert_eq!(v.total(), free);
    assert!(v.discard > 0 && v.leave.contains(&("Non si è letto se è bloccato".into(), 1)), "{v:?}");
    assert_eq!(v.junk, [("r1".to_owned(), "Personaggio B".to_owned(), 1)]);
    assert_eq!(p.worn().iter().filter(|g| g.junk).count(), 1);
}
