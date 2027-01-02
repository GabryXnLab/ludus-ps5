use ludus_react::{Decider, Decision, Reading, Rules, Value};

const RULES: &str = r#"{
  "wait_ms": 60, "attack_gap_ms": 400,
  "facts": {
    "sound": {"signal": true}, "flash": {"signal": true},
    "points": {"max_age_ms": 1000}, "next": {"max_age_ms": 1000}, "safe": {"max_age_ms": 200}
  },
  "lookups": {"next_enters": {"from": "next", "table": {"anna": "parry", "bruno": "evade"}}},
  "actions": {"dodge": {"lan": "R1", "cooldown_ms": 300}, "parry": {"lan": null, "cooldown_ms": 500}},
  "fallback": "dodge",
  "rules": [
    {"id": "safe", "when": [{"fact": "safe", "is": [true]}], "do": null, "why": "già al sicuro"},
    {"id": "parry", "when": [{"fact": "flash", "is": ["gold"]}, {"fact": "points", "min": 1}, {"fact": "next_enters", "is": ["parry"]}], "do": "parry", "why": "si può parare"},
    {"id": "dodge", "when": [{"fact": "flash", "is": ["red", "gold"]}], "do": "dodge", "why": "non si può parare"}
  ]
}"#;

fn text(s: &str) -> Value {
    Value::Text(s.into())
}

/// Tutto letto a 1000 ms: non al sicuro, 3 punti, entra chi para.
fn ready() -> Decider {
    let mut d = Decider::new(Rules::parse(RULES).unwrap());
    d.observe(1000, "safe", Reading::Is(Value::Bool(false))).unwrap();
    d.observe(1000, "points", Reading::Is(Value::Num(3.0))).unwrap();
    d.observe(1000, "next", Reading::Is(text("anna"))).unwrap();
    d
}

fn signal(d: &mut Decider, t: u64, fact: &str, v: &str) -> Option<Decision> {
    d.signal(t, fact, text(v)).unwrap()
}

fn picked(d: &Decision) -> (Option<&str>, Option<&str>) {
    (d.action.as_deref(), d.rule.as_deref())
}

#[test]
fn a_full_reading_decides_at_once() {
    let out = signal(&mut ready(), 1010, "flash", "gold").unwrap();
    assert_eq!(picked(&out), (Some("parry"), Some("parry")));
    assert_eq!((out.waited_ms, out.lan, out.missing.is_empty()), (0, None, true), "tasto non verificato: si registra, non si preme");
    let out = signal(&mut ready(), 1010, "flash", "red").unwrap();
    assert_eq!((picked(&out), out.lan.as_deref()), ((Some("dodge"), Some("dodge")), Some("R1")));
}

#[test]
fn the_sound_waits_for_the_flash_then_falls_back() {
    let mut d = ready();
    assert_eq!(signal(&mut d, 1010, "sound", "cue"), None);
    let out = signal(&mut d, 1030, "flash", "gold").unwrap();
    assert_eq!((picked(&out), out.waited_ms), ((Some("parry"), Some("parry")), 20));

    let mut d = ready();
    signal(&mut d, 1010, "sound", "cue");
    assert_eq!(d.tick(1069), None);
    let out = d.tick(1070).unwrap();
    assert_eq!((picked(&out), out.missing.clone()), ((Some("dodge"), None), vec!["flash".to_string()]));
    assert_eq!(d.tick(1080), None, "una scelta per attacco");
}

#[test]
fn what_is_not_read_is_not_what_is_not_there() {
    let mut d = ready();
    d.observe(1000, "points", Reading::Unread).unwrap();
    let out = signal(&mut d, 1010, "flash", "gold").unwrap();
    assert_eq!((picked(&out), out.missing.clone()), ((Some("dodge"), Some("dodge")), vec!["points".to_string()]));

    let mut d = ready();
    d.observe(1000, "points", Reading::Absent).unwrap();
    let out = signal(&mut d, 1010, "flash", "gold").unwrap();
    assert_eq!((picked(&out), out.missing.len()), ((Some("dodge"), Some("dodge")), 0), "letto: non c'è");

    let mut d = ready();
    d.observe(1000, "next", Reading::Is(text("carla"))).unwrap();
    let out = signal(&mut d, 1010, "flash", "gold").unwrap();
    assert_eq!((out.action.as_deref(), out.missing), (Some("dodge"), vec!["next_enters".to_string()]), "fuori tabella = ignoto");
}

#[test]
fn an_old_reading_does_not_count() {
    let mut d = ready();
    let out = signal(&mut d, 2001, "flash", "gold").unwrap();
    assert_eq!((out.action.as_deref(), out.missing), (Some("dodge"), vec!["safe".into(), "points".into(), "next_enters".into()]));
}

#[test]
fn nothing_is_a_choice_with_a_reason() {
    let mut d = ready();
    d.observe(1005, "safe", Reading::Is(Value::Bool(true))).unwrap();
    let out = signal(&mut d, 1010, "sound", "cue").unwrap();
    assert_eq!((picked(&out), out.why.as_str()), ((None, Some("safe")), "già al sicuro"));
}

#[test]
fn one_decision_per_attack_and_cooldowns_hold() {
    let mut d = ready();
    assert_eq!(signal(&mut d, 1010, "flash", "gold").unwrap().action.as_deref(), Some("parry"));
    assert_eq!(signal(&mut d, 1409, "flash", "gold"), None, "stesso attacco");
    let out = signal(&mut d, 1410, "flash", "gold").unwrap();
    assert_eq!((out.action.as_deref(), out.cooling), (Some("dodge"), vec!["parry".to_string()]), "parata in ricarica");
}

#[test]
fn signals_of_the_previous_attack_are_forgotten() {
    let mut d = ready();
    signal(&mut d, 1010, "flash", "gold");
    assert_eq!(signal(&mut d, 1500, "sound", "cue"), None, "il lampo di prima non vale: si aspetta quello nuovo");
}

#[test]
fn wrong_names_are_rejected() {
    let mut d = ready();
    assert!(d.observe(0, "pionts", Reading::Absent).is_err());
    assert!(d.signal(0, "points", Value::Num(1.0)).is_err(), "non è un segnale");
    for (from, to) in [
        (r#""fallback": "dodge""#, r#""fallback": "x""#),
        (r#""do": "parry""#, r#""do": "x""#),
        (r#"{"fact": "points", "min": 1}"#, r#"{"fact": "x", "min": 1}"#),
        (r#"{"fact": "points", "min": 1}"#, r#"{"fact": "points"}"#),
        (r#""from": "next""#, r#""from": "x""#),
        (r#""id": "safe""#, r#""id": "dodge""#),
        (r#""lan": null, "#, ""),
    ] {
        assert!(RULES.contains(from), "{from}");
        assert!(Rules::parse(&RULES.replacen(from, to, 1)).is_err(), "accettato {to}");
    }
}
