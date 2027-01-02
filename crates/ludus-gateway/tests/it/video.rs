//! Video del gateway: ripiego MJPEG e handshake WebRTC su loopback, con una sorgente finta.

use std::io::Cursor;
use std::net::UdpSocket;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ludus_gateway::h264::{AccessUnit, EncoderFactory, VideoEncoder};
use ludus_gateway::tokens::Tokens;
use ludus_gateway::video::{encode_jpeg, FrameSource, HEIGHT, WIDTH};
use ludus_gateway::{router, Gateway};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::net::{Protocol, Receive};
use str0m::format::Codec;
use str0m::media::{Direction, MediaKind};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct Fake(Vec<u8>);

impl Fake {
    fn new() -> Self {
        let img = image::RgbImage::from_fn(1280, 720, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90]));
        let mut png = Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        Fake(encode_jpeg(png.get_ref()).unwrap())
    }
}

impl FrameSource for Fake {
    fn frame(&self) -> std::io::Result<Vec<u8>> {
        Ok(self.0.clone())
    }
}

async fn start() -> String {
    start_with(Arc::new(|| Err(std::io::Error::other("nessun encoder")))).await
}

async fn start_with(encoder: EncoderFactory) -> String {
    let mut tokens = Tokens::default();
    tokens.insert("telefono", "segreto");
    let sock = std::env::temp_dir().join(format!("ludus-gw-video-{}.sock", std::process::id()));
    let gw = Gateway { tokens, sock, video: Arc::new(Fake::new()), encoder, ice_ip: [127, 0, 0, 1].into(), owner: Default::default() };
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = tcp.local_addr().unwrap();
    let app = router(Arc::new(gw));
    tokio::spawn(async move { axum::serve(tcp, app).await });
    addr.to_string()
}

async fn http(addr: &str, req: String, until: impl Fn(&[u8]) -> bool) -> Vec<u8> {
    let mut tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    tcp.write_all(req.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && !until(&out) {
        match tokio::time::timeout(Duration::from_millis(500), tcp.read(&mut chunk)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => out.extend_from_slice(&chunk[..n]),
            Ok(Err(_)) => break,
            Err(_) => {}
        }
    }
    out
}

fn count(hay: &[u8], needle: &[u8]) -> usize {
    hay.windows(needle.len()).filter(|w| *w == needle).count()
}

#[test]
fn jpeg_is_640x360() {
    let jpeg = Fake::new().0;
    let img = image::load_from_memory(&jpeg).unwrap();
    assert_eq!((img.width(), img.height()), (WIDTH, HEIGHT));
}

#[tokio::test]
async fn mjpeg_requires_token() {
    let addr = start().await;
    let out = http(&addr, "GET /v1/video.mjpeg HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n".into(), |_| false).await;
    assert!(out.starts_with(b"HTTP/1.1 401"), "{}", String::from_utf8_lossy(&out));
}

#[tokio::test]
async fn mjpeg_streams_jpeg_parts() {
    let addr = start().await;
    let req = "GET /v1/video.mjpeg?token=segreto HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n".to_string();
    let out = http(&addr, req, |b| count(b, b"--ludusframe") >= 2).await;
    let text = String::from_utf8_lossy(&out);
    assert!(text.starts_with("HTTP/1.1 200"), "{text}");
    assert!(text.contains("multipart/x-mixed-replace"), "{text}");
    assert!(count(&out, b"Content-Type: image/jpeg") >= 2, "parti JPEG: {}", count(&out, b"Content-Type: image/jpeg"));
    assert!(count(&out, &[0xFF, 0xD8, 0xFF]) >= 2);
}

fn client_loop(mut rtc: Rtc, socket: UdpSocket, deadline: Instant) -> Option<Vec<u8>> {
    let local = socket.local_addr().unwrap();
    let mut buf = vec![0u8; 2000];
    while Instant::now() < deadline {
        let wake = match rtc.poll_output().unwrap() {
            Output::Timeout(t) => t,
            Output::Transmit(t) => {
                socket.send_to(&t.contents, t.destination).unwrap();
                continue;
            }
            Output::Event(Event::ChannelData(d)) => return Some(d.data),
            Output::Event(_) => continue,
        };
        let wait = wake.saturating_duration_since(Instant::now());
        if wait.is_zero() {
            rtc.handle_input(Input::Timeout(Instant::now())).unwrap();
            continue;
        }
        socket.set_read_timeout(Some(wait)).unwrap();
        let input = match socket.recv_from(&mut buf) {
            Ok((n, source)) => Input::Receive(
                Instant::now(),
                Receive { proto: Protocol::Udp, source, destination: local, contents: buf[..n].try_into().unwrap() },
            ),
            Err(_) => Input::Timeout(Instant::now()),
        };
        rtc.handle_input(input).unwrap();
    }
    None
}

#[tokio::test]
async fn webrtc_offer_answer_and_frame_over_datachannel() {
    let addr = start().await;

    let mut rtc = Rtc::new(Instant::now());
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    rtc.add_local_candidate(Candidate::host(socket.local_addr().unwrap(), "udp").unwrap());
    let mut api = rtc.sdp_api();
    api.add_channel("video".into());
    let (offer, pending): (_, SdpPendingOffer) = api.apply().unwrap();
    let sdp = offer.to_sdp_string();

    let post = |token: &str| format!("POST /v1/webrtc/offer?token={token} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/sdp\r\nContent-Length: {}\r\n\r\n{sdp}", sdp.len());
    let denied = http(&addr, post("no"), |_| false).await;
    assert!(denied.starts_with(b"HTTP/1.1 401"));

    let out = http(&addr, post("segreto"), |_| false).await;
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("HTTP/1.1 200"), "{text}");
    let answer = SdpAnswer::from_sdp_string(text.split("\r\n\r\n").nth(1).unwrap()).expect("answer SDP valida");
    rtc.sdp_api().accept_answer(pending, answer).unwrap();

    let frame = tokio::task::spawn_blocking(move || client_loop(rtc, socket, Instant::now() + Duration::from_secs(10)))
        .await
        .unwrap()
        .expect("nessun frame dal data channel");
    assert_eq!(&frame[..3], &[0xFF, 0xD8, 0xFF]);
}

/// Encoder finto: a ogni frame spinto restituisce un IDR (SPS, PPS, slice) di prova.
struct FakeEncoder(usize);

impl VideoEncoder for FakeEncoder {
    fn push(&mut self, rgb: &[u8]) -> std::io::Result<()> {
        assert_eq!(rgb.len(), (WIDTH * HEIGHT * 3) as usize);
        self.0 += 1;
        Ok(())
    }

    fn poll(&mut self, _timeout: Duration) -> std::io::Result<Option<AccessUnit>> {
        if self.0 == 0 {
            return Ok(None);
        }
        self.0 -= 1;
        let mut data = vec![0, 0, 0, 1, 0x67, 0x42, 0xe0, 0x1f, 0x8c, 0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80, 0, 0, 0, 1, 0x65, 0x88, 0x84];
        data.extend((0..300).map(|i| (i % 200) as u8 + 1));
        Ok(Some(AccessUnit { data, idr: true }))
    }
}

/// Offer con video (e opzionalmente un data channel); restituisce client, socket e SDP dell'answer.
async fn video_offer(addr: &str, with_channel: bool) -> (Rtc, UdpSocket, String) {
    let mut rtc = Rtc::new(Instant::now());
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    rtc.add_local_candidate(Candidate::host(socket.local_addr().unwrap(), "udp").unwrap());
    let mut api = rtc.sdp_api();
    api.add_media(MediaKind::Video, Direction::RecvOnly, None, None, None);
    if with_channel {
        api.add_channel("video".into());
    }
    let (offer, pending) = api.apply().unwrap();
    let sdp = offer.to_sdp_string();
    let req = format!("POST /v1/webrtc/offer?token=segreto HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/sdp\r\nContent-Length: {}\r\n\r\n{sdp}", sdp.len());
    let text = String::from_utf8(http(addr, req, |_| false).await).unwrap();
    assert!(text.starts_with("HTTP/1.1 200"), "{text}");
    let answer_sdp = text.split("\r\n\r\n").nth(1).unwrap().to_string();
    let answer = SdpAnswer::from_sdp_string(&answer_sdp).expect("answer SDP valida");
    rtc.sdp_api().accept_answer(pending, answer).unwrap();
    (rtc, socket, answer_sdp)
}

fn wait_event<T>(mut rtc: Rtc, socket: UdpSocket, mut pick: impl FnMut(Event) -> Option<T>) -> Option<T> {
    let local = socket.local_addr().unwrap();
    let mut buf = vec![0u8; 2000];
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let wake = match rtc.poll_output().unwrap() {
            Output::Timeout(t) => t,
            Output::Transmit(t) => {
                socket.send_to(&t.contents, t.destination).unwrap();
                continue;
            }
            Output::Event(e) => {
                if let Some(v) = pick(e) {
                    return Some(v);
                }
                continue;
            }
        };
        let wait = wake.saturating_duration_since(Instant::now());
        if wait.is_zero() {
            rtc.handle_input(Input::Timeout(Instant::now())).unwrap();
            continue;
        }
        socket.set_read_timeout(Some(wait)).unwrap();
        let input = match socket.recv_from(&mut buf) {
            Ok((n, source)) => Input::Receive(
                Instant::now(),
                Receive { proto: Protocol::Udp, source, destination: local, contents: buf[..n].try_into().unwrap() },
            ),
            Err(_) => Input::Timeout(Instant::now()),
        };
        rtc.handle_input(input).unwrap();
    }
    None
}

#[tokio::test]
async fn webrtc_negotiates_h264_and_delivers_encoded_video() {
    let addr = start_with(Arc::new(|| Ok(Box::new(FakeEncoder(0)) as Box<dyn VideoEncoder>))).await;
    let (rtc, socket, answer) = video_offer(&addr, false).await;
    assert!(answer.contains("H264"), "{answer}");
    assert!(answer.contains("packetization-mode=1"), "{answer}");
    let (codec, data) = tokio::task::spawn_blocking(move || {
        wait_event(rtc, socket, |e| match e {
            Event::MediaData(d) => Some((d.params.spec().codec, d.data)),
            _ => None,
        })
    })
    .await
    .unwrap()
    .expect("nessun video H.264 ricevuto");
    assert_eq!(codec, Codec::H264);
    assert_eq!(&data[..5], &[0, 0, 0, 1, 0x67]);
    assert!(data.windows(5).any(|w| w == [0, 0, 0, 1, 0x65]), "manca l'IDR");
}

#[tokio::test]
async fn webrtc_falls_back_to_jpeg_when_encoder_does_not_start() {
    let addr = start().await;
    let (rtc, socket, answer) = video_offer(&addr, true).await;
    assert!(answer.contains("H264"), "{answer}");
    let frame = tokio::task::spawn_blocking(move || {
        wait_event(rtc, socket, |e| match e {
            Event::ChannelData(d) => Some(d.data),
            _ => None,
        })
    })
    .await
    .unwrap()
    .expect("nessun frame dal data channel di ripiego");
    assert_eq!(&frame[..3], &[0xFF, 0xD8, 0xFF]);
}

/// Encoder vero su VAAPI: `scripts/agent/remoto.sh -- cargo test -p ludus-gateway --release -- --ignored --nocapture`.
#[test]
#[ignore = "richiede ffmpeg con h264_vaapi (ludus-pc)"]
fn ffmpeg_vaapi_encodes_synthetic_frames_with_idr() {
    use ludus_gateway::h264::ffmpeg_factory;
    let mut enc = ffmpeg_factory(30, "/manca".into())().expect("ffmpeg non parte");
    let frame = |n: u32| -> Vec<u8> {
        (0..WIDTH * HEIGHT)
            .flat_map(|i| {
                let (x, y) = (i % WIDTH, i / WIDTH);
                [((x + n * 8) % 256) as u8, ((y + n * 4) % 256) as u8, (n * 7 % 256) as u8]
            })
            .collect()
    };
    let (mut units, mut latency_ms) = (Vec::new(), Vec::new());
    let start = Instant::now();
    for n in 0..30u32 {
        let sent = Instant::now();
        enc.push(&frame(n)).expect("push");
        if let Some(au) = enc.poll(Duration::from_millis(500)).expect("poll") {
            latency_ms.push(sent.elapsed().as_secs_f64() * 1000.0);
            units.push(au);
        } else {
            println!("nessuna AU entro 500 ms dopo il frame {n}");
        }
        std::thread::sleep(Duration::from_millis(1000 / 30).saturating_sub(sent.elapsed()));
    }
    while let Some(au) = enc.poll(Duration::from_millis(500)).expect("poll") {
        units.push(au);
    }
    println!("access unit: {} in {:.2}s, IDR: {}", units.len(), start.elapsed().as_secs_f64(), units.iter().filter(|u| u.idr).count());
    println!("ms push->AU: {latency_ms:.1?}");
    assert_eq!(units.len(), 30);
    assert!(units[0].idr, "la prima AU deve essere un IDR");
    assert!(units[0].data.windows(5).any(|w| w == [0, 0, 0, 1, 0x67]), "SPS mancante nell'IDR");
}

/// Offer con un data channel; `edit` ritocca l'SDP prima di spedirlo.
async fn channel_offer(addr: &str, edit: impl FnOnce(String) -> String) -> (Rtc, UdpSocket) {
    let mut rtc = Rtc::new(Instant::now());
    // ermetico: solo loopback, porta scelta dal sistema
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    rtc.add_local_candidate(Candidate::host(socket.local_addr().unwrap(), "udp").unwrap());
    let mut api = rtc.sdp_api();
    api.add_channel("video".into());
    let (offer, pending) = api.apply().unwrap();
    let sdp = edit(offer.to_sdp_string());
    let req = format!("POST /v1/webrtc/offer?token=segreto HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/sdp\r\nContent-Length: {}\r\n\r\n{sdp}", sdp.len());
    let text = String::from_utf8(http(addr, req, |_| false).await).unwrap();
    assert!(text.starts_with("HTTP/1.1 200"), "{text}");
    let answer = SdpAnswer::from_sdp_string(text.split("\r\n\r\n").nth(1).unwrap()).expect("answer SDP valida");
    rtc.sdp_api().accept_answer(pending, answer).unwrap();
    (rtc, socket)
}

/// Un candidato a cui il socket del gateway non può scrivere (qui da loopback verso TEST-NET: `send_to` fallisce)
/// è solo una coppia ICE che non va: le altre restano buone.
#[tokio::test]
async fn an_unreachable_candidate_does_not_close_the_session() {
    let addr = start().await;
    let (rtc, socket) = channel_offer(&addr, |sdp| {
        let at = sdp.find("a=candidate:").expect("offer senza candidati");
        format!("{}a=candidate:999 1 udp 2130706431 203.0.113.1 9 typ host\r\n{}", &sdp[..at], &sdp[at..])
    })
    .await;
    // ermetico: orologio solo come limite di attesa
    let frame = tokio::task::spawn_blocking(move || client_loop(rtc, socket, Instant::now() + Duration::from_secs(10)))
        .await
        .unwrap()
        .expect("nessun frame: il candidato irraggiungibile ha chiuso la sessione");
    assert_eq!(&frame[..3], &[0xFF, 0xD8, 0xFF]);
}

/// Encoder che avvisa quando viene lasciato cadere, cioè quando il thread della sessione finisce.
struct DropSignal(FakeEncoder, std::sync::mpsc::Sender<()>);

impl VideoEncoder for DropSignal {
    fn push(&mut self, rgb: &[u8]) -> std::io::Result<()> {
        self.0.push(rgb)
    }

    fn poll(&mut self, timeout: Duration) -> std::io::Result<Option<AccessUnit>> {
        self.0.poll(timeout)
    }
}

impl Drop for DropSignal {
    fn drop(&mut self) {
        let _ = self.1.send(());
    }
}

/// Il telefono chiude la `PeerConnection` (DTLS `close_notify`): l'encoder si ferma, non resta a girare per sempre.
#[tokio::test]
async fn closing_the_peer_connection_ends_the_session() {
    let (tx, ended) = std::sync::mpsc::channel();
    let addr = start_with(Arc::new(move || Ok(Box::new(DropSignal(FakeEncoder(0), tx.clone())) as Box<dyn VideoEncoder>))).await;
    let (rtc, socket, _) = video_offer(&addr, false).await;
    tokio::task::spawn_blocking(move || {
        let local = socket.local_addr().unwrap();
        let mut rtc = rtc;
        let mut buf = vec![0u8; 2000];
        // ermetico: orologio solo come limite di attesa
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut closed = false;
        while Instant::now() < deadline && rtc.is_alive() {
            let wake = match rtc.poll_output().unwrap() {
                Output::Timeout(t) => t,
                Output::Transmit(t) => {
                    socket.send_to(&t.contents, t.destination).unwrap();
                    continue;
                }
                Output::Event(Event::MediaData(_)) if !closed => {
                    rtc.close().unwrap();
                    closed = true;
                    continue;
                }
                Output::Event(_) => continue,
            };
            socket.set_read_timeout(Some(wake.saturating_duration_since(Instant::now()).max(Duration::from_millis(1)))).unwrap();
            let input = match socket.recv_from(&mut buf) {
                Ok((n, source)) => Input::Receive(
                    Instant::now(),
                    Receive { proto: Protocol::Udp, source, destination: local, contents: buf[..n].try_into().unwrap() },
                ),
                Err(_) => Input::Timeout(Instant::now()),
            };
            rtc.handle_input(input).unwrap();
        }
        assert!(closed, "nessun video prima della chiusura");
    })
    .await
    .unwrap();
    let ended = tokio::task::spawn_blocking(move || ended.recv_timeout(Duration::from_secs(10))).await.unwrap();
    assert!(ended.is_ok(), "l'encoder gira ancora dopo la chiusura del telefono");
}

/// Un `ffmpeg` che smette di leggere (driver VAAPI appeso) non blocca chi spinge i frame: è il thread della sessione
/// WebRTC, che altrimenti non vede più né la chiusura del telefono né la caduta di ICE.
#[cfg(unix)]
#[test]
fn push_does_not_block_when_ffmpeg_stops_reading() {
    use std::os::unix::fs::PermissionsExt;
    // ermetico: script finto in un file temporaneo proprio del processo
    let script = std::env::temp_dir().join(format!("ludus-gw-ffmpeg-fermo-{}.sh", std::process::id()));
    std::fs::write(&script, "#!/bin/sh\nexec sleep 30\n").unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut enc = ludus_gateway::h264::FfmpegEncoder::spawn(script.to_str().unwrap(), "x", "1M", 10).unwrap();
    let (tx, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let frame = vec![0u8; (WIDTH * HEIGHT * 3) as usize];
        // Dopo un po' di frame non letti `push` deve dire che l'encoder è fermo, così la sessione ripiega sul JPEG.
        let error = (0..200).find_map(|_| {
            std::thread::sleep(Duration::from_millis(50));
            enc.push(&frame).err()
        });
        drop(enc);
        let _ = tx.send(error.map(|e| e.to_string()));
    });
    let outcome = done.recv_timeout(Duration::from_secs(15));
    let _ = std::fs::remove_file(&script);
    let error = outcome.expect("push è rimasto bloccato sullo stdin di ffmpeg");
    assert!(error.expect("nessun errore: l'encoder fermo resta in uso").contains("fermo"));
}
