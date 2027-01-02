//! Gateway contro un `ludusd` in-process.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use ludus_gateway::tokens::Tokens;
use ludus_gateway::{router, Gateway};
use serde_json::{json, Value};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

struct NoFrames;
impl ludus_gateway::video::FrameSource for NoFrames {
    fn frame(&self) -> std::io::Result<Vec<u8>> {
        Err(std::io::Error::other("nessun frame"))
    }
}

async fn start(name: &str) -> String {
    let sock = std::env::temp_dir().join(format!("ludus-gw-test-{}-{name}.sock", std::process::id()));
    let listener = ludusd::server::bind(&sock).unwrap();
    let daemon = ludusd::server::Daemon::new();
    std::thread::spawn(move || ludusd::server::run(daemon, listener));

    let mut tokens = Tokens::default();
    tokens.insert("telefono", "segreto");
    let encoder = ludus_gateway::h264::ffmpeg_factory(10, sock.clone());
    let app = router(Arc::new(Gateway { tokens, sock, video: Arc::new(NoFrames), encoder, ice_ip: [127, 0, 0, 1].into(), owner: Default::default() }));
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = tcp.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(tcp, app).await });
    format!("127.0.0.1:{}", addr.port())
}

async fn next_json<S>(ws: &mut S) -> Value
where
    S: StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.expect("timeout").unwrap().unwrap();
        if let Message::Text(t) = msg {
            return serde_json::from_str(t.as_str()).unwrap();
        }
    }
}

#[tokio::test]
async fn rejects_missing_or_wrong_token() {
    let addr = start("401").await;
    for url in [format!("ws://{addr}/ws"), format!("ws://{addr}/ws?token=sbagliato")] {
        match connect_async(url).await {
            Err(tokio_tungstenite::tungstenite::Error::Http(r)) => assert_eq!(r.status(), 401),
            other => panic!("atteso 401, ottenuto {other:?}"),
        }
    }
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut tcp = tokio::net::TcpStream::connect(&addr).await.unwrap();
    tcp.write_all(b"GET /health HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").await.unwrap();
    let mut out = String::new();
    tcp.read_to_string(&mut out).await.unwrap();
    assert!(out.starts_with("HTTP/1.1 200"), "{out}");
}

#[tokio::test]
async fn stop_gets_reply_and_safety_event() {
    let addr = start("stop").await;
    let (mut ws, _) = connect_async(format!("ws://{addr}/ws?token=segreto")).await.unwrap();
    ws.send(Message::text(r#"{"id":1,"cmd":"stop"}"#)).await.unwrap();

    let (mut reply, mut safety) = (None, None);
    while reply.is_none() || safety.is_none() {
        let v = next_json(&mut ws).await;
        if v.get("type").is_some() {
            if v["type"] == "safety" {
                safety = Some(v);
            }
        } else {
            reply = Some(v);
        }
    }
    assert_eq!(reply.unwrap(), json!({"id": 1, "ok": true}));
    assert_eq!(safety.unwrap()["reason"], "stop");
}

#[tokio::test]
async fn pause_goal_resume_reach_ludusd() {
    let addr = start("pausa").await;
    let (mut ws, _) = connect_async(format!("ws://{addr}/ws?token=segreto")).await.unwrap();
    for (id, line) in [(7, r#"{"id":7,"cmd":"pause"}"#), (8, r#"{"id":8,"cmd":"goal","text":"home"}"#)] {
        ws.send(Message::text(line)).await.unwrap();
        let mut reply = None;
        while reply.is_none() {
            let v = next_json(&mut ws).await;
            if v["id"] == id {
                reply = Some(v);
            }
        }
        assert_eq!(reply.unwrap()["ok"], true);
    }
    ws.send(Message::text(r#"{"id":9,"cmd":"act","lan":"X"}"#)).await.unwrap();
    loop {
        let v = next_json(&mut ws).await;
        if v["id"] == 9 {
            assert_eq!(v["ok"], false);
            assert!(v["error"].as_str().unwrap().contains("pausa"));
            break;
        }
    }
    ws.send(Message::text(r#"{"id":10,"cmd":"status"}"#)).await.unwrap();
    loop {
        let v = next_json(&mut ws).await;
        if v["id"] == 10 {
            assert_eq!(v["status"]["paused"], true);
            assert_eq!(v["status"]["goal"], "home");
            break;
        }
    }
}

#[tokio::test]
async fn invalid_commands_get_clear_error() {
    let addr = start("invalido").await;
    let (mut ws, _) = connect_async(format!("ws://{addr}/ws?token=segreto")).await.unwrap();
    ws.send(Message::text(r#"{"id":7,"cmd":"pausa"}"#)).await.unwrap();
    let v = next_json(&mut ws).await;
    assert_eq!(v["id"], 7);
    assert_eq!(v["ok"], false);
    assert!(v["error"].as_str().unwrap().contains("richiesta non valida"));
}

async fn post_ask(addr: String, body: Value) -> Value {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let body = body.to_string();
    let mut tcp = tokio::net::TcpStream::connect(&addr).await.unwrap();
    let req = format!(
        "POST /v1/ask?token=segreto HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    tcp.write_all(req.as_bytes()).await.unwrap();
    let mut out = String::new();
    tcp.read_to_string(&mut out).await.unwrap();
    assert!(out.starts_with("HTTP/1.1 200"), "{out}");
    serde_json::from_str(out.split("\r\n\r\n").nth(1).unwrap()).unwrap()
}

async fn next_typed<S>(ws: &mut S, kind: &str) -> Value
where
    S: StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    loop {
        let v = next_json(ws).await;
        if v["type"] == kind {
            return v;
        }
    }
}

#[tokio::test]
async fn approval_from_phone_unblocks_ask() {
    let addr = start("ask").await;
    let (mut ws, _) = connect_async(format!("ws://{addr}/ws?token=segreto")).await.unwrap();
    let pending = tokio::spawn(post_ask(addr.clone(), json!({"question": "posso cancellare la cache?", "kind": "approval", "timeout_s": 5})));

    let ask = next_typed(&mut ws, "owner_ask").await;
    assert_eq!(ask["kind"], "approval");
    assert_eq!(ask["question"], "posso cancellare la cache?");
    let ask_id = ask["ask_id"].as_u64().unwrap();
    ws.send(Message::text(json!({"id": 7, "type": "owner_answer", "ask_id": ask_id, "approve": true, "text": "sì"}).to_string())).await.unwrap();

    let got = tokio::time::timeout(Duration::from_secs(5), pending).await.unwrap().unwrap();
    assert_eq!(got["ask_id"], ask_id);
    assert_eq!(got["answer"], json!({"approve": true, "text": "sì"}));
    let (mut reply, mut closed) = (None, None);
    while reply.is_none() || closed.is_none() {
        let v = next_json(&mut ws).await;
        if v["type"] == "owner_ask_closed" {
            closed = Some(v);
        } else if v.get("type").is_none() && v["id"] == 7 {
            reply = Some(v);
        }
    }
    assert_eq!(reply.unwrap()["ok"], true);
    assert_eq!(closed.unwrap()["reason"], "answered");

    ws.send(Message::text(json!({"id": 8, "type": "owner_answer", "ask_id": ask_id, "text": "di nuovo"}).to_string())).await.unwrap();
    let again = loop {
        let v = next_json(&mut ws).await;
        if v.get("type").is_none() && v["id"] == 8 {
            break v;
        }
    };
    assert_eq!(again["ok"], false, "{again}");
}

#[tokio::test]
async fn unanswered_ask_times_out_and_late_phone_sees_open_asks() {
    let addr = start("ask-timeout").await;
    let pending = tokio::spawn(post_ask(addr.clone(), json!({"question": "ci sei?", "timeout_s": 1.0})));
    tokio::time::sleep(Duration::from_millis(200)).await;
    let (mut ws, _) = connect_async(format!("ws://{addr}/ws?token=segreto")).await.unwrap();
    let ask = next_typed(&mut ws, "owner_ask").await;
    assert_eq!(ask["kind"], "question");

    let got = tokio::time::timeout(Duration::from_secs(5), pending).await.unwrap().unwrap();
    assert_eq!(got["answer"], Value::Null);
    let closed = next_typed(&mut ws, "owner_ask_closed").await;
    assert_eq!((closed["ask_id"].clone(), closed["reason"].clone()), (ask["ask_id"].clone(), json!("timeout")));
}

/// JSON valido su più righe: sul socket di ludusd, che è a righe, deve arrivare come una richiesta sola.
#[tokio::test]
async fn multiline_json_is_one_request() {
    let addr = start("righe").await;
    let (mut ws, _) = connect_async(format!("ws://{addr}/ws?token=segreto")).await.unwrap();
    ws.send(Message::text("{\n  \"id\": 7,\n  \"cmd\": \"status\"\n}")).await.unwrap();
    let v = next_json(&mut ws).await;
    assert_eq!((&v["id"], &v["ok"]), (&json!(7), &json!(true)), "{v}");
}

/// La qualità del video viene dall'impostazione di un ludusd vero; la variabile vince e lui lo sa.
#[test]
fn the_video_quality_is_the_one_chosen_in_ludusd() {
    use ludus_gateway::h264::bitrate;
    use ludus_gateway::video::ask;
    use ludus_proto::Command;
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("s");
    assert_eq!(bitrate(&sock, None), "2M", "senza ludusd vale quella iniziale");
    let listener = ludusd::server::bind(&sock).unwrap();
    let daemon = ludusd::server::Daemon::new();
    daemon.attach_settings(ludusd::settings::Desk::new(dir.path().join("settings.json"), None, None, &|_| None).unwrap()).unwrap();
    std::thread::spawn(move || ludusd::server::run(daemon, listener));
    assert_eq!(bitrate(&sock, None), "2000k");
    assert!(ask(&sock, Command::SettingsSet { setting: "video.mbit".into(), value: json!(3.5) }).unwrap().ok);
    assert_eq!(bitrate(&sock, None), "3500k");
    assert_eq!(bitrate(&sock, Some("1500k")), "1500k");
    let rows = ask(&sock, Command::SettingsList { by: None, held: vec![] }).unwrap().settings.unwrap().rows;
    let held = rows.into_iter().find(|r| r.setting == "video.mbit").unwrap().held.unwrap();
    assert_eq!((held.var.as_str(), held.value), ("LUDUS_GATEWAY_H264_BITRATE", json!(1.5)));
}
