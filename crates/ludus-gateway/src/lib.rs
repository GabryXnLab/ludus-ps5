//! Gateway di controllo remoto (ARCHITETTURA §14): WebSocket verso il telefono, socket Unix verso `ludusd`.

pub mod h264;
pub mod owner;
pub mod tokens;
pub mod video;
pub mod webrtc;

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use ludus_proto::{to_line, Reply, Request};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

use tokens::Tokens;

/// Id della `subscribe` del gateway: la sua risposta non va al telefono.
const SUBSCRIBE_ID: u64 = u64::MAX;

pub struct Gateway {
    pub tokens: Tokens,
    pub sock: PathBuf,
    pub video: Arc<dyn video::FrameSource>,
    /// Encoder H.264 per le sessioni WebRTC; se non parte, il video ripiega sul data channel JPEG.
    pub encoder: h264::EncoderFactory,
    /// Indirizzo annunciato come candidato ICE (l'IP mesh del gateway).
    pub ice_ip: IpAddr,
    /// Domande dell'agente in attesa di risposta dal telefono (C5).
    pub owner: owner::Owner,
}

pub fn router(gateway: Arc<Gateway>) -> Router {
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/ws", get(ws))
        .route("/v1/video.mjpeg", get(video::mjpeg))
        .route("/v1/overlay", get(video::overlay))
        .route("/v1/webrtc/offer", post(webrtc::offer))
        .route("/v1/ask", post(owner::ask))
        .with_state(gateway)
}

async fn ws(State(gw): State<Arc<Gateway>>, Query(q): Query<HashMap<String, String>>, upgrade: WebSocketUpgrade) -> Response {
    let device = q.get("token").and_then(|t| gw.tokens.check(t)).map(str::to_string);
    let Some(device) = device else {
        return (StatusCode::UNAUTHORIZED, "token mancante o non valido").into_response();
    };
    upgrade.on_upgrade(move |socket| async move {
        if let Err(e) = session(socket, &gw).await {
            eprintln!("ludus-gateway: sessione di {device} chiusa: {e}");
        }
    })
}

/// Risposta del gateway a una riga del telefono che `ludusd` non può ricevere.
fn local_reply(gw: &Gateway, text: &str) -> Result<Option<Reply>, ()> {
    let value: serde_json::Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => return Ok(Some(Reply::err(0, format!("JSON non valido: {e}")))),
    };
    let id = value.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
    if value.get("type").and_then(|t| t.as_str()) == Some("owner_answer") {
        let ask_id = value.get("ask_id").and_then(|v| v.as_u64());
        let answer = serde_json::from_value::<owner::Answer>(value.clone());
        return Ok(Some(match (ask_id, answer) {
            (Some(ask_id), Ok(a)) => match gw.owner.answer(ask_id, a) {
                true => Reply::ok(id),
                false => Reply::err(id, format!("domanda {ask_id} non aperta (già risposta o scaduta)")),
            },
            (None, _) => Reply::err(id, "owner_answer senza ask_id"),
            (_, Err(e)) => Reply::err(id, format!("owner_answer non valido: {e}")),
        }));
    }
    match serde_json::from_value::<Request>(value.clone()) {
        Ok(req) if matches!(req.cmd, ludus_proto::Command::Subscribe) => Ok(Some(Reply::ok(id))),
        Ok(_) => Err(()),
        Err(e) => Ok(Some(Reply::err(id, format!("richiesta non valida: {e}")))),
    }
}

#[cfg(unix)]
async fn connect(sock: &std::path::Path) -> std::io::Result<(tokio::net::unix::OwnedReadHalf, tokio::net::unix::OwnedWriteHalf)> {
    Ok(tokio::net::UnixStream::connect(sock).await?.into_split())
}

/// Su Windows non c'è un `ludusd` da raggiungere: il telefono riceve l'errore al posto degli eventi.
#[cfg(not(unix))]
async fn connect(_: &std::path::Path) -> std::io::Result<(tokio::io::Empty, tokio::io::Sink)> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "il demone ludusd è solo Linux"))
}

/// Prossima riga di `ludusd`, con un tetto; `None` a flusso chiuso. Si può annullare (`select!`): i byte già
/// letti restano in `partial` per la chiamata seguente.
async fn next_line<R: AsyncBufRead + Unpin>(reader: &mut R, partial: &mut Vec<u8>, max: u64) -> std::io::Result<Option<String>> {
    let invalid = |e: String| std::io::Error::new(std::io::ErrorKind::InvalidData, e);
    let left = (max + 1).saturating_sub(partial.len() as u64);
    reader.take(left).read_until(b'\n', partial).await?;
    if partial.is_empty() {
        return Ok(None);
    }
    if partial.ends_with(b"\n") {
        partial.pop();
        if partial.ends_with(b"\r") {
            partial.pop();
        }
    } else if partial.len() as u64 > max {
        return Err(invalid(format!("riga di ludusd più lunga di {max} byte")));
    }
    String::from_utf8(std::mem::take(partial)).map(Some).map_err(|e| invalid(e.to_string()))
}

async fn session(mut socket: WebSocket, gw: &Gateway) -> std::io::Result<()> {
    let mut asks = gw.owner.subscribe();
    for line in gw.owner.pending_lines() {
        if socket.send(Message::text(line)).await.is_err() {
            return Ok(());
        }
    }
    let (read, mut write) = match connect(&gw.sock).await {
        Ok(s) => s,
        Err(e) => {
            let reply = Reply::err(0, format!("ludusd non raggiunto: {e}"));
            let _ = socket.send(Message::text(to_line(&reply))).await;
            return Err(e);
        }
    };
    let mut reader = BufReader::new(read);
    let mut partial = Vec::new();
    let sub = to_line(&Request { id: SUBSCRIBE_ID, cmd: ludus_proto::Command::Subscribe });
    write.write_all(format!("{sub}\n").as_bytes()).await?;

    loop {
        tokio::select! {
            line = next_line(&mut reader, &mut partial, ludus_proto::MAX_DAEMON_LINE) => {
                let Some(line) = line? else { break };
                let is_sub_reply = serde_json::from_str::<serde_json::Value>(&line)
                    .map(|v| v.get("id").and_then(|i| i.as_u64()) == Some(SUBSCRIBE_ID))
                    .unwrap_or(false);
                if !is_sub_reply && socket.send(Message::text(line)).await.is_err() {
                    break;
                }
            }
            ask = asks.recv() => {
                match ask {
                    Ok(line) => if socket.send(Message::text(line)).await.is_err() { break },
                    // Il telefono è rimasto indietro: le domande ancora aperte gli arrivano di nuovo.
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        for line in gw.owner.pending_lines() {
                            if socket.send(Message::text(line)).await.is_err() { break }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            msg = socket.recv() => {
                let text = match msg {
                    Some(Ok(Message::Text(t))) => t,
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    Some(Ok(_)) => continue,
                };
                match local_reply(gw, text.as_str()) {
                    Ok(Some(reply)) => {
                        if socket.send(Message::text(to_line(&reply))).await.is_err() {
                            break;
                        }
                    }
                    Ok(None) => {}
                    // Il socket è a righe: gli a capo di un JSON valido sono solo spazi fra i token.
                    Err(()) => write.write_all(format!("{}\n", text.as_str().trim().replace(['\n', '\r'], " ")).as_bytes()).await?,
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::next_line;

    #[tokio::test]
    async fn una_riga_del_demone_oltre_il_tetto_chiude_la_sessione() {
        let mut r: &[u8] = b"abcd\nfine";
        let mut partial = Vec::new();
        assert_eq!(next_line(&mut r, &mut partial, 4).await.unwrap().as_deref(), Some("abcd"));
        assert_eq!(next_line(&mut r, &mut partial, 4).await.unwrap().as_deref(), Some("fine"));
        assert_eq!(next_line(&mut r, &mut partial, 4).await.unwrap(), None);
        let mut r: &[u8] = b"abcdefgh";
        assert_eq!(next_line(&mut r, &mut partial, 4).await.unwrap_err().kind(), std::io::ErrorKind::InvalidData);
    }
}
