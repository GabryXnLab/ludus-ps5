//! `fired`: il primo segnale di una serie contro i seguenti.

use ludus_reflex::{Engine, Rule};

use crate::support::*;

fn series(order: [usize; 2]) -> Engine {
    let rules = [
        r#"{"id":"first","owner":"system","scope":"ps5","when":{"all":[{"event":"x"},{"not":{"any":[{"fired":"first","within_ms":1500},{"fired":"next","within_ms":1500}]}}]},"do":"R1","group":"g"}"#,
        r#"{"id":"next","owner":"system","scope":"ps5","when":{"all":[{"event":"x"},{"any":[{"fired":"first","within_ms":1500},{"fired":"next","within_ms":1500}]}]},"do":"R1","group":"g"}"#,
    ];
    let mut e = Engine::new();
    for i in order {
        e.add(Rule::parse(rules[i]).unwrap(), 0, &mut no_sounds).unwrap();
    }
    e
}

#[test]
fn first_and_next_split_a_series_in_any_load_order() {
    for order in [[0, 1], [1, 0]] {
        let mut e = series(order);
        // 2499 è a meno di 1500 ms dal precedente, 3999 a 1500 esatti: comincia una serie nuova
        for (t, want) in [(0, "first"), (1000, "next"), (2499, "next"), (3999, "first"), (4000, "next")] {
            let got = fires(e.on_event(t, "x"));
            assert_eq!(got.iter().map(|f| f.rule.as_str()).collect::<Vec<_>>(), [want], "a {t} ms, ordine {order:?}");
            assert_eq!(got[0].group.as_deref(), Some("g"));
        }
    }
}

#[test]
fn fired_needs_another_signal_and_a_loaded_rule() {
    let mut e = Engine::new();
    assert!(e.add(rule(r#"{"fired":"r","within_ms":10}"#, ""), 0, &mut no_sounds).is_err());
    e.add(rule(r#"{"all":[{"event":"x"},{"fired":"refuso","within_ms":10}]}"#, ""), 0, &mut no_sounds).unwrap();
    assert_eq!(e.unknown_fired(), ["refuso"]);
}
