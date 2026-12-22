use ludus_proto_ffi::{encode_request, parse_line, Command, EventKind, Line, SafetyReason};

fn lines(text: &'static str) -> impl Iterator<Item = &'static str> {
    text.lines().filter(|l| !l.trim().is_empty())
}

#[test]
fn every_valid_reply_and_event_is_recognised() {
    let replies = lines(include_str!("../../../../proto/examples/valid/command.jsonl")).filter(|l| !l.contains("\"cmd\""));
    let mut n = 0;
    for line in replies {
        assert!(matches!(parse_line(line.into()), Line::Reply { .. }), "{line}");
        n += 1;
    }
    for line in lines(include_str!("../../../../proto/examples/valid/event.jsonl")) {
        assert!(matches!(parse_line(line.into()), Line::Event { .. }), "{line}");
        n += 1;
    }
    assert!(n > 10, "pochi esempi letti: {n}");
}

#[test]
fn gateway_lines_outside_the_contract_become_other() {
    let ask = r#"{"type":"owner_ask","ask_id":"a1","kind":"approve","question":"compro?"}"#;
    assert_eq!(parse_line(ask.into()), Line::Other { type_tag: Some("owner_ask".into()), raw: ask.into() });
    assert_eq!(parse_line("non json".into()), Line::Other { type_tag: None, raw: "non json".into() });
}

#[test]
fn stop_reply_and_safety_event_carry_their_fields() {
    match parse_line(r#"{"id":7,"ok":true}"#.into()) {
        Line::Reply { reply } => assert!(reply.id == 7 && reply.ok && reply.status.is_none()),
        other => panic!("{other:?}"),
    }
    match parse_line(r#"{"t":3.5,"type":"safety","reason":"stop"}"#.into()) {
        Line::Event { event } => assert_eq!(event.kind, EventKind::Safety { reason: SafetyReason::Stop, detail: None }),
        other => panic!("{other:?}"),
    }
}

#[test]
fn encoded_requests_are_read_back_by_ludus_proto() {
    let cases = [
        (Command::Stop, ludus_proto::Command::Stop),
        (Command::Pause, ludus_proto::Command::Pause),
        (Command::Resume, ludus_proto::Command::Resume),
        (Command::Status, ludus_proto::Command::Status),
        (Command::Goal { text: "apri le impostazioni".into() }, ludus_proto::Command::Goal { text: "apri le impostazioni".into() }),
    ];
    for (i, (ffi, proto)) in cases.into_iter().enumerate() {
        let line = encode_request(i as u64, ffi);
        let back: ludus_proto::Request = serde_json::from_str(&line).unwrap();
        assert_eq!(back, ludus_proto::Request { id: i as u64, cmd: proto }, "{line}");
    }
}
