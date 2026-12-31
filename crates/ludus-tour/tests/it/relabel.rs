//! Le etichette dall'inventario finto di [`crate::shelf`], coi verdetti calcolati prima.

use image::RgbImage;
use ludus_gear::labels::{Label, Wanted};
use ludus_gear::{GameProfile, Gear, Inventory, Role, RoleGuide};
use ludus_tour::{absorb, unlabeled, Known, Lap, Outcome, ShelfScreens, Shot, Visit, Walk};

use crate::shelf::Bag;

const SCREENS: &str = r#"{"size":[400,300],"tap_ms":60,"cursor":{"color":[180,132,66],"near":50},"enter":[],"leave":[],"turn":["R1","L1"],"labels":{"lock":"L3","discard":"L2"},
"pages":[{"id":"p","kind":"gear","title":{"zone":[0,0,50,10],"text":"Bag"},"count":[300,0,60,10],
"grid":{"first":[20,20,40,40],"step":45.0,"columns":4,"height":190},
"panel":{"head":[[250,100,100,20]],"main":[250,122,60,12],"worn":[[250,140,60,10],"Worn"],"rarity":{"zone":[250,20,60,20],"hues":{"5":36,"4":265}},
"locked":{"zone":[330,60,10,10],"on":[200,255],"off":[60,120]},"discarded":{"zone":[350,60,10,10],"on":[200,255],"off":[60,120]}},"least_rarity":1}]}"#;

/// Quanto si aspetta un tasto perso in fondo alla griglia: il gioco finto risponde subito.
const QUICK: std::time::Duration = std::time::Duration::from_millis(300);

/// Pari: principale voluta (ATK). Dispari: HP, che nessuno vuole.
fn gear(id: u32) -> Gear {
    let main = if id % 2 == 0 { "atk_pct" } else { "hp_pct" };
    Gear { id: id.to_string(), name: format!("n{id}"), set: "S".into(), slot: "cost1".into(), rarity: 5, level: 0, main: main.into(), subs: vec![], locked: None, discarded: None, equipped_by: None, pile: Some(1) }
}

struct End {
    end: Result<usize, String>,
    visits: Vec<Visit>,
    why: Vec<(String, usize)>,
}

/// `known`: gli id fotografati nel giro prima, in quell'ordine.
fn relabel(bag: &mut Bag, known: &[u32], apply: bool, most: u32, change: impl Fn(&mut Known)) -> End {
    let screens = ShelfScreens::parse(SCREENS).unwrap();
    let profile = GameProfile::parse(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/wuwa/profile.json")).unwrap()).unwrap();
    let mut photos: Vec<RgbImage> = Vec::new();
    let end = Walk::new(&mut Bag::new(known.to_vec()), &screens, &screens.pages[0]).unwrap().patient(QUICK).run(&mut |_: Shot, photo| {
        photos.push(photo);
        Ok(())
    });
    assert_eq!(end, Ok(known.len()));
    // Il giro è a serpentina: la seconda riga si fotografa da destra.
    let order = |n: usize| if n / 4 % 2 == 1 { (n / 4 * 4 + 3 - n % 4).min(known.len() - 1) } else { n };
    let mut pieces: Vec<Known> = (0..known.len()).map(|n| Known { gear: gear(known[order(n)]), clear: true }).collect();
    pieces.iter_mut().for_each(change);
    let role = Role { id: "a".into(), name: "A".into(), tracks: Default::default(), weapon: None, filled: None };
    let inventory = Inventory { roles: vec![role], roles_complete: true, ..Default::default() };
    let guide = RoleGuide { role: "a".into(), sets: vec!["S".into()], mains: [("cost1".to_owned(), vec!["atk_pct".to_owned()])].into(), ..Default::default() };
    let wanted = Wanted::new(&profile, &[guide], &inventory, &[]);
    let lap = Lap { profile: &profile, wanted: &wanted, roles_complete: true, known: &pieces, photo: &|n| Ok(photos[n].clone()), apply, most };
    let mut visits = Vec::new();
    let end = Walk::new(bag, &screens, &screens.pages[0]).unwrap().patient(QUICK).relabel(&lap, &mut |v| visits.push(v));
    End { end, why: unlabeled(&wanted, &visits).into_iter().collect(), visits }
}

const LOCKED: [bool; 2] = [true, false];
const DISCARDED: [bool; 2] = [false, true];

#[test]
fn one_lap_puts_every_label_and_presses_only_where_it_changes() {
    let ids: Vec<u32> = (1..=12).collect();
    let mut bag = Bag::new(ids.clone());
    (bag.marks[0], bag.marks[1], bag.marks[2], bag.marks[3]) = (DISCARDED, LOCKED, LOCKED, DISCARDED);
    let t = relabel(&mut bag, &ids, true, u32::MAX, |_| {});
    assert_eq!((t.end, t.why), (Ok(12), vec![]));
    assert_eq!(bag.marks, ids.iter().map(|id| if id % 2 == 0 { LOCKED } else { DISCARDED }).collect::<Vec<_>>());
    assert_eq!(bag.marked.len(), 10, "i primi due erano giusti");
}

#[test]
fn without_apply_nothing_is_pressed_and_the_limit_holds() {
    let ids = [1, 2, 3];
    let mut bag = Bag::new(ids.to_vec());
    let t = relabel(&mut bag, &ids, false, u32::MAX, |_| {});
    assert_eq!((t.end, bag.marked.len(), t.why), (Ok(3), 0, vec![("da etichettare: era una prova".to_owned(), 3)]));
    let mut bag = Bag::new(ids.to_vec());
    let t = relabel(&mut bag, &ids, true, 1, |_| {});
    assert_eq!((t.end, bag.marked.len(), t.why), (Ok(3), 1, vec![("oltre il tetto".to_owned(), 2)]));
}

/// Dal giro delle foto l'inventario è cambiato: pezzi in un altro ordine, e uno nuovo, che non si tocca e si dice.
#[test]
fn pieces_are_recognized_in_any_order_and_a_new_one_is_left_alone() {
    let mut bag = Bag::new(vec![4, 9, 1, 2]);
    let t = relabel(&mut bag, &[1, 2, 3, 4], true, u32::MAX, |_| {});
    assert_eq!(t.end, Ok(4));
    assert_eq!(bag.marks, [LOCKED, [false; 2], DISCARDED, LOCKED]);
    assert_eq!(t.why, [("non riconosciuto: da fotografare di nuovo".to_owned(), 1)]);
}

#[test]
fn worn_doubtful_and_grown_pieces_are_left_alone() {
    let mut bag = Bag::new(vec![1, 3, 5]);
    let t = relabel(&mut bag, &[1, 3, 5], true, u32::MAX, |k| match k.gear.name.as_str() {
        "n1" => k.gear.equipped_by = Some("?".into()),
        "n3" => k.clear = false,
        _ => k.gear.level = 5,
    });
    assert_eq!((t.end, bag.marked.len()), (Ok(3), 0));
    assert_eq!(t.why.iter().map(|w| w.1).sum::<usize>(), 2, "{:?}", t.why);
}

#[test]
fn a_lost_label_button_is_pressed_again_once() {
    let mut bag = Bag::new(vec![2]);
    bag.deaf = 1;
    assert_eq!((relabel(&mut bag, &[2], true, 9, |_| {}).end, bag.marks[0]), (Ok(1), LOCKED));
    let mut bag = Bag::new(vec![2, 4]);
    bag.deaf = 9;
    let t = relabel(&mut bag, &[2, 4], true, 9, |_| {});
    assert!(t.end.unwrap_err().contains("due pressioni"));
    let last = t.visits.last().unwrap().tagged.as_ref().unwrap();
    assert_eq!((bag.marked.len(), t.visits.len(), last.gear.locked), (0, 1, None));
}

#[test]
fn any_surprise_after_a_label_stops() {
    let surprises: [(&str, fn(&mut Bag)); 4] = [
        ("un altro pezzo", |b| b.ids[0] = 77),
        ("lo stesso nome in un altro set", |b| b.sets[0] = 2),
        ("il cursore altrove", |b| b.at = 1),
        ("tutte e due le icone", |b| b.marks[0] = [true; 2]),
    ];
    for (name, then) in surprises {
        let mut bag = Bag::new(vec![2, 4, 6]);
        bag.then = Some(then);
        let t = relabel(&mut bag, &[2, 4, 6], true, 9, |_| {});
        assert!(t.end.is_err(), "{name}");
        assert_eq!(bag.marked.len(), 1, "{name}");
    }
}

/// Due caselle con gli stessi pezzi, una bloccata e una no: ognuna aggiorna il suo.
#[test]
fn what_was_seen_goes_back_to_the_inventory_one_by_one() {
    let state = |locked, discarded| Gear { locked: Some(locked), discarded: Some(discarded), ..gear(1) };
    let mut inventory = Inventory { gear: vec![state(false, false), state(true, false), gear(3)], ..Default::default() };
    let visit = |g: Gear| Visit { n: 0, known: Some(0), tagged: Some(ludus_tour::Tagged { gear: g, label: Label::Keep, outcome: Outcome::Nothing }) };
    absorb(&mut inventory, &[visit(state(true, false)), visit(state(false, true))]);
    assert_eq!(inventory.gear, [state(false, true), state(true, false), gear(3)]);
}
