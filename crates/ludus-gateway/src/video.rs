//! Video verso l'app: sorgente dei frame, ripiego MJPEG e overlay (ARCHITETTURA §14).

use std::io;
#[cfg(unix)]
use std::io::{BufReader, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use ludus_proto::{Command, Reply};
#[cfg(unix)]
use ludus_proto::Request;
use std::collections::HashMap;

use crate::Gateway;

pub const WIDTH: u32 = 640;
pub const HEIGHT: u32 = 360;
pub const FPS: u64 = 5;
/// Frequenza con cui si alimenta l'encoder H.264 (la sorgente `snap` regge poco più di FPS).
pub const H264_FPS: u64 = 10;
const BOUNDARY: &str = "ludusframe";

/// Frame JPEG 640×360 dello stream. Sincrono: lo chiamano `spawn_blocking` e il thread WebRTC.
pub trait FrameSource: Send + Sync {
    fn frame(&self) -> io::Result<Vec<u8>>;

    /// Frame rgb24 `WIDTH`×`HEIGHT` per l'encoder H.264; di default ridecodifica il JPEG.
    fn rgb(&self) -> io::Result<Vec<u8>> {
        let img = image::load_from_memory(&self.frame()?).map_err(invalid)?;
        Ok(img.to_rgb8().into_raw())
    }
}

fn invalid(e: image::ImageError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

/// Frame via `snap` di `ludusd` (PNG su file, riletto e ricompresso).
pub struct DaemonFrames {
    pub sock: PathBuf,
    seq: AtomicU64,
}

impl DaemonFrames {
    pub fn new(sock: PathBuf) -> Self {
        Self { sock, seq: AtomicU64::new(0) }
    }
}

/// Una richiesta a `ludusd` sul socket Unix, una risposta.
#[cfg(unix)]
pub fn ask(sock: &std::path::Path, cmd: Command) -> io::Result<Reply> {
    let mut stream = UnixStream::connect(sock)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let line = ludus_proto::to_line(&Request { id: 1, cmd });
    stream.write_all(format!("{line}\n").as_bytes())?;
    let reply = ludus_proto::read_line_max(&mut BufReader::new(stream), ludus_proto::MAX_DAEMON_LINE)?.unwrap_or_default();
    serde_json::from_str(&reply).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Su Windows non c'è un `ludusd` da raggiungere.
#[cfg(not(unix))]
pub fn ask(_: &std::path::Path, _: Command) -> io::Result<Reply> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "il demone ludusd è solo Linux"))
}

impl DaemonFrames {
    fn snap(&self) -> io::Result<Vec<u8>> {
        let n = self.seq.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("ludus-gw-snap-{}-{n}.png", std::process::id()));
        let reply = ask(&self.sock, Command::Snap { path: path.display().to_string() });
        let png = reply.and_then(|r| {
            if r.ok {
                std::fs::read(&path)
            } else {
                Err(io::Error::other(r.error.unwrap_or_else(|| "snap rifiutato".into())))
            }
        });
        let _ = std::fs::remove_file(&path);
        png
    }
}

impl FrameSource for DaemonFrames {
    fn frame(&self) -> io::Result<Vec<u8>> {
        encode_jpeg(&self.snap()?)
    }

    fn rgb(&self) -> io::Result<Vec<u8>> {
        Ok(resized(&self.snap()?)?.into_raw())
    }
}

fn resized(png: &[u8]) -> io::Result<image::RgbImage> {
    let img = image::load_from_memory(png).map_err(invalid)?;
    Ok(image::imageops::resize(&img.to_rgb8(), WIDTH, HEIGHT, FilterType::Triangle))
}

/// PNG (o altra immagine) → JPEG 640×360.
pub fn encode_jpeg(png: &[u8]) -> io::Result<Vec<u8>> {
    let rgb = resized(png)?;
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 70).encode_image(&rgb).map_err(invalid)?;
    Ok(out)
}

fn authorized(gw: &Gateway, q: &HashMap<String, String>) -> bool {
    q.get("token").and_then(|t| gw.tokens.check(t)).is_some()
}

fn unauthorized() -> Response {
    (StatusCode::UNAUTHORIZED, "token mancante o non valido").into_response()
}

pub async fn mjpeg(State(gw): State<Arc<Gateway>>, Query(q): Query<HashMap<String, String>>) -> Response {
    if !authorized(&gw, &q) {
        return unauthorized();
    }
    let state = (gw.video.clone(), tokio::time::interval(Duration::from_millis(1000 / FPS)));
    let stream = futures_util::stream::unfold(state, |(source, mut tick)| async move {
        loop {
            tick.tick().await;
            let src = source.clone();
            match tokio::task::spawn_blocking(move || src.frame()).await {
                Ok(Ok(jpeg)) => {
                    let mut part = format!("--{BOUNDARY}\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n", jpeg.len()).into_bytes();
                    part.extend_from_slice(&jpeg);
                    part.extend_from_slice(b"\r\n");
                    return Some((Ok::<_, io::Error>(part), (source, tick)));
                }
                // Nessun frame ancora (stream spento): si riprova al battito successivo.
                Ok(Err(_)) => continue,
                Err(_) => return None,
            }
        }
    });
    Response::builder()
        .header(header::CONTENT_TYPE, format!("multipart/x-mixed-replace; boundary={BOUNDARY}"))
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from_stream(stream))
        .unwrap()
}

/// Schermata e stato percepiti da `ludusd`; `focus` non è nel contratto `Status` (resta da definire).
pub async fn overlay(State(gw): State<Arc<Gateway>>, Query(q): Query<HashMap<String, String>>) -> Response {
    if !authorized(&gw, &q) {
        return unauthorized();
    }
    let sock = gw.sock.clone();
    let reply = tokio::task::spawn_blocking(move || ask(&sock, Command::Status)).await;
    match reply {
        Ok(Ok(Reply { ok: true, status: Some(s), .. })) => axum::Json(serde_json::json!({
            "screen": s.screen,
            "frames": s.frames,
            "console": s.console,
            "stream": s.stream,
            "paused": s.paused,
            "goal": s.goal,
        }))
        .into_response(),
        Ok(Ok(r)) => (StatusCode::BAD_GATEWAY, r.error.unwrap_or_else(|| "status vuoto".into())).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_GATEWAY, format!("ludusd non raggiunto: {e}")).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}
