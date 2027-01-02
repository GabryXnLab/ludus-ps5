//! I dati veri di Zenless: finché punti e squadra non si leggono, ogni attacco finisce in schivata.

use ludus_react::{Decider, Reading, Rules, Value};

fn decider() -> Decider {
    Decider::new(Rules::parse(include_str!("../../../../games/zzz/reactions.json")).unwrap())
}

fn flash(d: &mut Decider, colour: &str) -> ludus_react::Decision {
    d.signal(1000, "flash", Value::Text(colour.into())).unwrap().unwrap()
}

#[test]
fn without_the_slow_state_every_attack_is_dodged() {
    for colour in ["gold", "red", "purple", "x"] {
        assert_eq!(flash(&mut decider(), colour).action.as_deref(), Some("dodge"), "{colour}");
    }
}

#[test]
fn gold_is_parried_only_by_who_can() {
    let with = |next: &str, points: f64, colour: &str| {
        let mut d = decider();
        d.observe(900, "points", Reading::Is(Value::Num(points))).unwrap();
        d.observe(900, "switch_ready", Reading::Is(Value::Bool(true))).unwrap();
        d.observe(900, "next", Reading::Is(Value::Text(next.into()))).unwrap();
        flash(&mut d, colour).action.unwrap()
    };
    assert_eq!(with("nicole", 3.0, "gold"), "parry");
    assert_eq!(with("nicole", 3.0, "red"), "dodge");
    assert_eq!(with("nicole", 0.0, "gold"), "dodge");
    assert_eq!(with("billy", 3.0, "gold"), "dodge");
    assert_eq!(with("sconosciuto", 3.0, "gold"), "dodge");
}
