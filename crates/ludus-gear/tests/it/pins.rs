//! I pezzi scelti a mano: si tengono comunque valgano, si riconoscono anche dopo una lettura nuova, e a nessuno si propongono al posto loro.

use ludus_gear::aims::AimValue;
use ludus_gear::choices::BASE;
use ludus_gear::effect::{effect, Side};
use ludus_gear::labels::{review, Doubt, Label, Roster, Wanted};
use ludus_gear::pins::{imposed, Pin};
use ludus_gear::{Catalog, Choices, GameProfile, Gear, Inventory, RoleGuide};

use super::build::{body, boost, gear, guide, picked, propose, strings, wuwa};
use super::lead::owning;

/// Di un set che nessuna guida vuole: senza la scelta è uno scarto.
fn odd(id: &str, level: u32) -> Gear {
    let subs = if level == 0 { vec![] } else { gear("", "cost4", "", "", 6.0, None).subs };
    Gear { level, subs, name: "odd".into(), locked: Some(false), discarded: Some(false), ..gear(id, "cost4", "Z", "def_pct", 6.0, None) }
}

/// Le guide dopo che l'utente ha imposto `pieces` ad «a», nella modalità `mode`.
fn guides(pieces: &[Gear], second: bool) -> Vec<RoleGuide> {
    let mut choices = Choices::default();
    let was = [guide("a", &["S"])];
    let mode = if second { choices.add_mode("a", "altra", BASE).unwrap() } else { BASE.to_owned() };
    choices.set_aim("a", &mode, AimValue::Gear(pieces.iter().map(Pin::of).collect()), None).unwrap();
    choices.guides(&was)
}

fn labels(p: &GameProfile, guides: &[RoleGuide], bag: &Inventory, g: &Gear) -> (Label, Label) {
    (Wanted::new(p, guides, bag, &[]).fresh(p, g), review(p, &Roster::new(p, guides, bag, &[]), g, 0.05).label)
}

#[test]
fn a_piece_chosen_by_hand_is_never_discarded() {
    let mut p = wuwa();
    (p.labels.discard_is_label, p.labels.discard_below) = (true, Some(5));
    for (level, rarity) in [(0, 5), (0, 4), (15, 5)] {
        let piece = Gear { rarity, ..odd("x", level) };
        let bag = owning(&["a"], vec![piece.clone()]);
        let free = labels(&p, &[guide("a", &["S"])], &bag, &piece);
        assert_eq!(free.1, Label::Discard, "senza la scelta è uno scarto");
        for second in [false, true] {
            let all = guides(std::slice::from_ref(&piece), second);
            assert_eq!(labels(&p, &all, &bag, &piece), (Label::Lock, Label::Lock), "anche se la modalità non è in uso");
            let locked = Gear { locked: Some(true), ..piece.clone() };
            assert_eq!(labels(&p, &all, &bag, &locked), (Label::Keep, Label::Keep));
            let unread = Gear { locked: None, ..piece.clone() };
            assert_eq!(labels(&p, &all, &bag, &unread), (Label::Leave, Label::Leave));
            // Anche se chi l'ha scelto non è fra i personaggi letti.
            assert_eq!(labels(&p, &all, &Inventory { roles: vec![], ..bag.clone() }, &piece), (Label::Lock, Label::Lock));
        }
        let (before, after) = (vec![guide("a", &["S"])], guides(std::slice::from_ref(&piece), false));
        let catalog = |guides: &[RoleGuide]| Catalog { guides: guides.to_vec(), ..Default::default() };
        let (before, after) = (catalog(&before), catalog(&after));
        let side = |catalog| Side { catalog, more: &[], others: &[] };
        let told = effect(&p, &bag, side(&before), side(&after), 0.05);
        assert_eq!(told.labels.iter().map(|l| l.after).collect::<Vec<_>>(), [Label::Lock], "l'anteprima lo dice prima di salvare");
    }
}

/// L'id dice dove il pezzo è stato letto: dopo una lettura nuova lo stesso id è di un altro, e il pezzo può essere cresciuto.
#[test]
fn a_chosen_piece_is_found_again_wherever_it_is_read() {
    let mut p = wuwa();
    p.labels.discard_is_label = true;
    let all = guides(&[odd("relics#7", 5)], false);
    let other = Gear { subs: vec![], level: 0, name: "other".into(), ..odd("relics#7", 0) };
    let mut grown = odd("relics#9", 15);
    grown.subs[0].value += 5.0;
    let bag = owning(&["a"], vec![other.clone(), grown.clone()]);
    assert_eq!(imposed(&all, &bag.gear)["a"], ["relics#9".to_owned()].into());
    assert_eq!(labels(&p, &all, &bag, &grown), (Label::Lock, Label::Lock));
    assert_eq!(labels(&p, &all, &bag, &other).0, Label::Discard, "stesso id, altro pezzo");
    // Non c'è più, o è stato letto male: un pezzo così non si scarta, e chi lo vuole indossare si ferma.
    let bag = owning(&["a"], vec![other.clone()]);
    assert_eq!(labels(&p, &all, &bag, &other).0, Label::Leave);
    assert_eq!(Wanted::new(&p, &all, &bag, &[]).doubt(&other), Some(Doubt::Imposed(strings(&["a"]))));
    assert!(imposed(&all, &bag.gear)["a"].iter().all(|id| bag.gear.iter().all(|g| g.id != *id)));
    // Due che possono esserlo diventati: si tengono tutti e due, e non si sceglie.
    let twin = Gear { id: "relics#8".into(), level: 10, ..grown.clone() };
    let bag = owning(&["a"], vec![grown.clone(), twin.clone()]);
    assert_eq!((labels(&p, &all, &bag, &grown).0, labels(&p, &all, &bag, &twin).0), (Label::Lock, Label::Lock));
    assert!(!imposed(&all, &bag.gear)["a"].contains("relics#9"));
}

#[test]
fn a_build_keeps_the_chosen_piece_and_leaves_alone_those_of_others() {
    let p = boost();
    let worn = body("mine", "S", 6.0, Some("a"));
    let best = body("best", "S", 21.0, None);
    // Due posti per due pezzi migliori: il suo resterebbe fuori.
    let bag = || vec![worn.clone(), best.clone(), body("good", "S", 20.0, None)];
    let has = |guides: Vec<RoleGuide>, role: &str, id: &str| {
        let all = propose(&p, guides, &[("a", 80), ("b", 80)], bag());
        picked(all.iter().find(|p| p.role == role).unwrap()).contains(&id)
    };
    let with = |role: &str, piece: &Gear| RoleGuide { gear: vec![Pin::of(piece)], ..guide(role, &["S"]) };
    assert!(has(vec![guide("a", &["S"])], "a", "best") && !has(vec![guide("a", &["S"])], "a", "mine"));
    assert!(has(vec![with("a", &worn)], "a", "mine"), "il suo resta, anche se ce n'è di migliori");
    assert!(!has(vec![guide("a", &["S"]), with("b", &best)], "a", "best"), "è di un altro");
}
