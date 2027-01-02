//! Le etichette dall'inventario finto di [`crate::shelf`], coi verdetti calcolati prima.

use image::RgbImage;
use ludus_gear::labels::{Label, Wanted};
use ludus_gear::{GameProfile, Gear, Inventory, Role, RoleGuide, Sub};
use ludus_tour::{absorb, astray, enough, unlabeled, Kept, Known, Lap, Outcome, ShelfScreens, Shot, Visit, Walk};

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
    lap(bag, known, (apply, most), false, change)
}

fn lap(bag: &mut Bag, known: &[u32], limits: (bool, u32), undoubt: bool, change: impl Fn(&mut Known)) -> End {
    keeping(bag, known, limits, undoubt, (&[], false), change)
}

fn keeping(bag: &mut Bag, known: &[u32], limits: (bool, u32), undoubt: bool, kept: (&[Kept], bool), change: impl Fn(&mut Known)) -> End {
    let profile = GameProfile::parse(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/wuwa/profile.json")).unwrap()).unwrap();
    playing(&profile, bag, known, limits, undoubt, kept, &|| false, change)
}

#[allow(clippy::too_many_arguments)]
fn playing(profile: &GameProfile, bag: &mut Bag, known: &[u32], (apply, most): (bool, u32), undoubt: bool, (kept, only_kept): (&[Kept], bool), stop: &dyn Fn() -> bool, change: impl Fn(&mut Known)) -> End {
    let screens = ShelfScreens::parse(SCREENS).unwrap();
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
    let guide = RoleGuide { role: "a".into(), sets: vec!["S".into()], mains: ["cost1", "cost3", "feet"].map(|slot| (slot.to_owned(), vec!["atk_pct".to_owned()])).into(), ..Default::default() };
    let wanted = Wanted::new(profile, &[guide], &inventory, &[]);
    let lap = Lap { profile, wanted: &wanted, roles_complete: true, known: &pieces, photo: &|n| Ok(photos[n].clone()), apply, most, undoubt, kept, only_kept, stop };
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

/// Dal vivo il 31/12: le foto col mondo scuro dietro il pannello, il giro delle etichette col mondo verde.
#[test]
fn pieces_are_recognized_on_another_background() {
    let mut bag = Bag::new(vec![1, 2, 3]);
    bag.ground = [30, 100, 110];
    let t = relabel(&mut bag, &[1, 2, 3], true, u32::MAX, |_| {});
    assert_eq!((t.end, t.why), (Ok(3), vec![]));
    assert_eq!(bag.marks, [DISCARDED, LOCKED, DISCARDED]);
}

/// Dal vivo il 31/12: il cursore appena arrivato si ingrandisce per qualche fotogramma, e il giro si fermava.
#[test]
fn a_swelling_cursor_is_waited_for() {
    let mut bag = Bag::new(vec![2]);
    relabel(&mut bag, &[2], true, 9, |_| {}).end.unwrap();
    // L'ultimo fotogramma prima del tasto è quello che decide se premere.
    let last = bag.given_at_mark;
    let mut bag = Bag::new(vec![2]);
    bag.swells = Box::new(move |n| if (last..last + 4).contains(&n) { 6 } else { 0 });
    assert_eq!((relabel(&mut bag, &[2], true, 9, |_| {}).end, bag.marks[0], bag.marked.len()), (Ok(1), LOCKED, 1));
}

/// Dal vivo il 31/12, all'etichetta 207: pezzo riconosciuto col riquadro grande, tasto perso, e il riquadro tornato a misura
/// passava per un'altra casella invece di far ripremere.
#[test]
fn a_piece_recognized_while_the_cursor_swells_is_still_the_same() {
    let mut bag = Bag::new(vec![2, 4]);
    (bag.marks[0], bag.deaf) = (LOCKED, 1);
    // Cresce in due passi mentre ci si arriva, e torna piccolo dopo il primo tasto, che si perde.
    bag.swells = Box::new(|n| match n { 1 => 4, 2..=4 => 8, _ => 0 });
    assert_eq!((relabel(&mut bag, &[2, 4], true, 9, |_| {}).end, bag.marks[1], bag.marked.len()), (Ok(2), LOCKED, 1));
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

/// Il 30/12 Ludus aveva scartato 10 pezzi con una principale di cui la guida non dà la soglia: si riportano senza etichetta, e gli
/// scarti certi e quelli potenziati restano.
#[test]
fn a_doubtful_discard_is_taken_off_only_when_asked() {
    let energy = |k: &mut Known| {
        if k.gear.name != "n1" {
            (k.gear.slot, k.gear.main) = ("cost3".into(), "energy".into());
        }
        k.gear.level = if k.gear.name == "n5" { 5 } else { 0 };
    };
    for (undoubt, left) in [(false, DISCARDED), (true, [false; 2])] {
        let mut bag = Bag::new(vec![1, 3, 5]);
        bag.marks = vec![DISCARDED; 3];
        let t = lap(&mut bag, &[1, 3, 5], (true, 9), undoubt, energy);
        assert_eq!((t.end, &bag.marks[..]), (Ok(3), &[DISCARDED, left, DISCARDED][..]));
        assert!(t.why.iter().any(|(why, n)| why.contains("Floor") && *n == 1), "{:?}", t.why);
    }
}

/// I 12 Echo potenziati che il proprietario tiene (31/12): senza scarto e senza blocco, e il gemello con altre secondarie resta scarto.
#[test]
fn kept_pieces_lose_the_discard_and_nothing_else_changes() {
    let subs = |v: f64| vec![Sub { stat: "crit_rate".into(), value: v }, Sub { stat: "atk".into(), value: 40.0 }];
    let grown = |k: &mut Known| match k.gear.name.as_str() {
        "n1" | "n3" => (k.gear.subs, k.gear.name, k.gear.level) = (subs(if k.gear.name == "n1" { 6.3 } else { 8.1 }), "twin".into(), 25),
        _ => {}
    };
    let mut other_way = subs(6.3);
    other_way.reverse();
    let kept = [Kept { set: "S".into(), name: "twin".into(), slot: "cost1".into(), main: "hp_pct".into(), subs: other_way, why: String::new() }];
    let mut bag = Bag::new(vec![1, 2, 3, 5]);
    // Il 2 andrebbe bloccato e il 5 scartato: coi soli tenuti non si toccano.
    bag.marks = vec![DISCARDED, [false; 2], DISCARDED, [false; 2]];
    let t = keeping(&mut bag, &[1, 2, 3, 5], (false, 9), false, (&kept, true), grown);
    assert_eq!((t.end, bag.marked.len()), (Ok(4), 0), "a secco");
    let after = [[false; 2], [false; 2], DISCARDED, [false; 2]];
    for pressed in [1, 1] {
        // Chi riapre la pagina riparte dalla prima casella.
        bag.at = 0;
        let t = keeping(&mut bag, &[1, 2, 3, 5], (true, 9), false, (&kept, true), grown);
        assert_eq!((t.end, &bag.marks[..], bag.marked.len()), (Ok(4), &after[..], pressed), "il secondo giro non preme");
    }
    // Nel giro normale il tenuto resta com'è, gli altri si etichettano.
    bag.at = 0;
    keeping(&mut bag, &[1, 2, 3, 5], (true, 9), false, (&kept, false), grown).end.unwrap();
    assert_eq!(bag.marks, [[false; 2], LOCKED, DISCARDED, DISCARDED]);
}

#[test]
fn a_kept_piece_that_is_missing_or_doubled_is_named() {
    let piece = gear(1);
    let kept = [Kept { set: "S".into(), name: "n1".into(), slot: "cost1".into(), main: "hp_pct".into(), subs: vec![], why: String::new() }];
    assert_eq!(astray(&kept, [piece.clone()].iter()), Vec::<String>::new());
    assert_eq!((astray(&kept, [].iter()).len(), astray(&kept, [piece.clone(), piece].iter()).len()), (1, 1));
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

/// Dal vivo il 31/12: due Tempest Mephis uguali tranne la rarità, e nell'inventario lo scarto di quello a 4 stelle finiva su quello a 5.
#[test]
fn the_same_piece_of_another_rarity_keeps_its_own_label() {
    let piece = |rarity, locked, discarded| Gear { rarity, locked: Some(locked), discarded: Some(discarded), ..gear(1) };
    let mut inventory = Inventory { gear: vec![piece(5, true, false), piece(4, true, false)], ..Default::default() };
    let seen = |g: Gear| Visit { n: 0, known: Some(0), tagged: Some(ludus_tour::Tagged { gear: g, label: Label::Keep, outcome: Outcome::Nothing }) };
    absorb(&mut inventory, &[seen(piece(4, false, true)), seen(piece(5, true, false))]);
    assert_eq!(inventory.gear, [piece(5, true, false), piece(4, false, true)]);
}

/// Star Rail: i pezzi nascono con 3 o 4 secondarie, non fanno pile e un potenziato che serve si blocca.
fn born(k: &mut Known) {
    let subs = ["hp", "atk", "def"].map(|stat| Sub { stat: stat.into(), value: 20.0 });
    (k.gear.slot, k.gear.subs, k.gear.pile) = ("feet".into(), subs.to_vec(), None);
    if k.gear.name == "n5" || k.gear.name == "n6" {
        k.gear.level = 15;
    }
}

fn star_rail(discard_is_label: bool) -> GameProfile {
    let mut profile = GameProfile::parse(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/hsr/profile.json")).unwrap()).unwrap();
    assert!(!profile.labels.discard_is_label, "non provato dal vivo che il segno si toglie");
    profile.labels.discard_is_label = discard_is_label;
    profile
}

#[test]
fn star_rail_locks_first_and_discards_only_once_it_is_proved() {
    let ids: Vec<u32> = (1..=8).collect();
    let mut bag = Bag::new(ids.clone());
    let round = |bag: &mut Bag, proved, most| {
        bag.at = 0;
        playing(&star_rail(proved), bag, &ids, (true, most), false, (&[], false), &|| false, born)
    };
    // Prova su un pezzo solo, poi tutti i blocchi.
    assert_eq!((round(&mut bag, false, 1).end, bag.marked.len()), (Ok(8), 1));
    assert_eq!((round(&mut bag, false, 99).end, bag.marked.len()), (Ok(8), 4));
    assert_eq!(bag.marks, ids.iter().map(|id| [id % 2 == 0, false]).collect::<Vec<_>>(), "nessuno scarto");
    // Gli scarti per ultimi; il potenziato che non serve resta da guardare.
    assert_eq!((round(&mut bag, true, 99).end, bag.marked.len()), (Ok(8), 7));
    assert_eq!(bag.marks, ids.iter().map(|id| [id % 2 == 0, id % 2 == 1 && *id != 5]).collect::<Vec<_>>());
}

#[test]
fn a_stopped_lap_is_finished_by_the_next_one_without_undoing_it() {
    let ids: Vec<u32> = (1..=8).collect();
    let mut bag = Bag::new(ids.clone());
    let seen = std::cell::Cell::new(0);
    let stop = || seen.replace(seen.get() + 1) == 4;
    let t = playing(&star_rail(true), &mut bag, &ids, (true, 99), false, (&[], false), &stop, born);
    assert_eq!((t.end, t.visits.len(), bag.marked.len()), (Err(ludus_tour::STOPPED.to_owned()), 4, 4));
    bag.at = 0;
    let t = playing(&star_rail(true), &mut bag, &ids, (true, 99), false, (&[], false), &|| false, born);
    assert_eq!((t.end, bag.marked.len()), (Ok(8), 7));
    let all: std::collections::BTreeSet<usize> = bag.marked.iter().map(|m| m.1).collect();
    assert_eq!(all.len(), 7, "nessuna casella premuta due volte");
}

/// Star Rail, 2/1: un pezzo indossato e uno libero segnati a scarto per sbaglio, e uno bloccato che nessuno vuole e che il proprietario non ha
/// ancora visto.
#[test]
fn named_pieces_lose_the_mark_even_if_worn_and_a_named_lock_stays() {
    let ids = [1, 2, 3, 4];
    let worn = |k: &mut Known| {
        born(k);
        if k.gear.name == "n1" {
            k.gear.equipped_by = Some("?".into());
        }
    };
    let named = |ids: &[u32]| ids.iter().map(|id| {
        let mut k = Known { gear: gear(*id), clear: true };
        born(&mut k);
        Kept { set: k.gear.set, name: k.gear.name, slot: k.gear.slot, main: k.gear.main, subs: k.gear.subs, why: String::new() }
    }).collect::<Vec<_>>();
    let mut bag = Bag::new(ids.to_vec());
    bag.marks = vec![DISCARDED, DISCARDED, LOCKED, [false; 2]];
    let wrong = named(&[1, 2]);
    let t = playing(&star_rail(false), &mut bag, &ids, (true, 9), false, (&wrong, true), &|| false, worn);
    assert_eq!((t.end, &bag.marks[..]), (Ok(4), &[[false; 2], [false; 2], LOCKED, [false; 2]][..]));
    assert!(enough(&t.visits[..2], 9, &wrong, true) && !enough(&t.visits[..1], 9, &wrong, true) && !enough(&t.visits, 9, &wrong, false));
    assert!(enough(&t.visits, 2, &[], false), "il lotto è finito");

    bag.at = 0;
    let t = playing(&star_rail(true), &mut bag, &ids, (true, 9), false, (&named(&[3]), false), &|| false, worn);
    assert_eq!((t.end, &bag.marks[..]), (Ok(4), &[[false; 2], LOCKED, LOCKED, LOCKED][..]));
}
