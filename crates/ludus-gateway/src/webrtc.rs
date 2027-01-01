//! WebRTC con `str0m` (sans-IO). Il video va su una traccia H.264 (packetization-mode 1) alimentata
//! dall'encoder hardware; se l'encoder non parte o muore l'errore è registrato e, se il client ha aperto un
//! data channel, i frame JPEG viaggiano lì come messaggi binari a 5 fps.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use str0m::change::SdpOffer;
use str0m::net::{Protocol, Receive};
use str0m::format::{Codec, PayloadParams};
use str0m::media::{MediaKind, MediaTime, Mid, Pt};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc, RtcError};

use crate::h264::{EncoderFactory, VideoEncoder};

use crate::video::{FrameSource, FPS, H264_FPS};
use crate::Gateway;

pub async fn offer(State(gw): State<Arc<Gateway>>, Query(q): Query<HashMap<String, String>>, body: String) -> Response {
    if q.get("token").and_then(|t| gw.tokens.check(t)).is_none() {
        return (StatusCode::UNAUTHORIZED, "token mancante o non valido").into_response();
    }
    let offer = match SdpOffer::from_sdp_string(&body) {
        Ok(o) => o,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("offer non valida: {e}")).into_response(),
    };
    match accept(offer, gw.ice_ip, gw.video.clone(), gw.encoder.clone()) {
        Ok(answer) => ([("content-type", "application/sdp")], answer).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e).into_response(),
    }
}

/// Accetta l'offer, avvia il thread della sessione e restituisce l'answer in SDP.
fn accept(offer: SdpOffer, ip: IpAddr, video: Arc<dyn FrameSource>, encoder: EncoderFactory) -> Result<String, String> {
    let mut rtc = Rtc::new(Instant::now());
    let socket = UdpSocket::bind(SocketAddr::new(ip, 0)).map_err(|e| format!("UDP: {e}"))?;
    let addr = socket.local_addr().map_err(|e| e.to_string())?;
    rtc.add_local_candidate(Candidate::host(addr, "udp").map_err(|e| e.to_string())?);
    let answer = rtc.sdp_api().accept_offer(offer).map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        if let Err(e) = run(rtc, socket, video, encoder) {
            eprintln!("ludus-gateway: sessione WebRTC chiusa: {e}");
        }
    });
    Ok(answer.to_sdp_string())
}

/// PT H.264 in packetization-mode 1, preferendo il profilo constrained baseline (0x42e0..).
fn h264_pt(rtc: &mut Rtc, mid: Mid) -> Option<Pt> {
    let writer = rtc.writer(mid)?;
    let mut modes: Vec<&PayloadParams> = writer
        .payload_params()
        .filter(|p| p.spec().codec == Codec::H264 && p.spec().format.packetization_mode == Some(1))
        .collect();
    modes.sort_by_key(|p| p.spec().format.profile_level_id.map_or(1, |id| u8::from(id >> 16 != 0x42 || (id >> 8) & 0xe0 != 0xe0)));
    modes.first().map(|p| p.pt())
}

fn run(mut rtc: Rtc, socket: UdpSocket, video: Arc<dyn FrameSource>, make_encoder: EncoderFactory) -> Result<(), RtcError> {
    let local = socket.local_addr()?;
    let period = Duration::from_millis(1000 / FPS);
    let h264_period = Duration::from_millis(1000 / H264_FPS);
    let started = Instant::now();
    let mut channel = None;
    let mut track: Option<(Mid, Pt)> = None;
    let mut encoder: Option<Box<dyn VideoEncoder>> = None;
    let mut connected = false;
    let mut h264_failed = false;
    let mut next_frame = Instant::now();
    let mut send_failed = false;
    let mut buf = vec![0u8; 2000];
    loop {
        let deadline = match rtc.poll_output()? {
            Output::Timeout(t) => t,
            Output::Transmit(t) => {
                // Un candidato del telefono può essere irraggiungibile da qui (altra rete, altra famiglia): è una
                // coppia ICE che non va, non la fine della sessione. Se la rete cade davvero lo dice ICE.
                if let Err(e) = socket.send_to(&t.contents, t.destination) {
                    if !std::mem::replace(&mut send_failed, true) {
                        eprintln!("ludus-gateway: invio a {} fallito: {e}", t.destination);
                    }
                }
                continue;
            }
            Output::Event(Event::IceConnectionStateChange(IceConnectionState::Disconnected)) => return Ok(()),
            // Il telefono ha chiuso: senza uscire qui `rtc` resta inerte e il thread (con l'encoder) gira per sempre.
            Output::Event(Event::Closed) => return Ok(()),
            Output::Event(Event::ChannelOpen(id, _)) => {
                channel = Some(id);
                next_frame = Instant::now();
                continue;
            }
            Output::Event(Event::MediaAdded(m)) => {
                if m.kind == MediaKind::Video && track.is_none() {
                    track = h264_pt(&mut rtc, m.mid).map(|pt| (m.mid, pt));
                    if track.is_none() {
                        eprintln!("ludus-gateway: l'offer ha un video ma senza H.264 packetization-mode 1");
                    }
                }
                continue;
            }
            Output::Event(Event::Connected) => {
                connected = true;
                next_frame = Instant::now();
                continue;
            }
            Output::Event(_) => continue,
        };
        // L'encoder parte a connessione stabilita: i frame scritti prima sarebbero scartati e l'IDR perso.
        if connected && track.is_some() && encoder.is_none() && !h264_failed {
            match make_encoder() {
                Ok(e) => encoder = Some(e),
                Err(e) => {
                    eprintln!("ludus-gateway: encoder H.264 non avviato ({e}); ripiego sul data channel JPEG");
                    h264_failed = true;
                }
            }
        }
        let now = Instant::now();
        if let (Some(enc), Some((mid, pt))) = (encoder.as_mut(), track) {
            let mut failed = None;
            while failed.is_none() {
                match enc.poll(Duration::ZERO) {
                    Ok(Some(au)) => {
                        let time = MediaTime::from_90khz(started.elapsed().as_micros() as u64 * 9 / 100);
                        if let Some(w) = rtc.writer(mid) {
                            w.write(pt, now, time, au.data)?;
                        }
                    }
                    Ok(None) => break,
                    Err(e) => failed = Some(e),
                }
            }
            if now >= next_frame {
                next_frame = now + h264_period;
                if let Ok(frame) = video.rgb() {
                    if let Err(e) = enc.push(&frame) {
                        failed = Some(e);
                    }
                }
            }
            if let Some(e) = failed {
                eprintln!("ludus-gateway: encoder H.264 fermo ({e}); ripiego sul data channel JPEG");
                encoder = None;
                h264_failed = true;
                next_frame = now;
            }
            // L'uscita dell'encoder arriva da un altro thread: la si controlla spesso.
            let wake = deadline.min(Instant::now() + Duration::from_millis(2)).min(next_frame);
            wait_and_handle(&mut rtc, &socket, local, &mut buf, wake)?;
            continue;
        }
        if let Some(id) = channel {
            if now >= next_frame {
                next_frame = now + period;
                if let (Ok(jpeg), Some(mut ch)) = (video.frame(), rtc.channel(id)) {
                    ch.write(true, &jpeg)?;
                }
                continue;
            }
        }
        let wake = match channel {
            Some(_) => deadline.min(next_frame),
            None => deadline,
        };
        wait_and_handle(&mut rtc, &socket, local, &mut buf, wake)?;
    }
}

/// Aspetta un pacchetto fino a `wake` e lo passa a `rtc`; allo scadere passa il timeout.
fn wait_and_handle(rtc: &mut Rtc, socket: &UdpSocket, local: SocketAddr, buf: &mut [u8], wake: Instant) -> Result<(), RtcError> {
    let now = Instant::now();
    let wait = wake.saturating_duration_since(now);
    if wait.is_zero() {
        rtc.handle_input(Input::Timeout(now))?;
        return Ok(());
    }
    socket.set_read_timeout(Some(wait))?;
    let input = match socket.recv_from(buf) {
        // Un datagramma che non è STUN, DTLS né RTP (chiunque raggiunga la porta può mandarlo) si ignora.
        Ok((n, source)) => match buf[..n].try_into() {
            Ok(contents) => Input::Receive(Instant::now(), Receive { proto: Protocol::Udp, source, destination: local, contents }),
            Err(_) => Input::Timeout(Instant::now()),
        },
        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => Input::Timeout(Instant::now()),
        Err(e) => return Err(e.into()),
    };
    rtc.handle_input(input)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stray_datagram_does_not_close_the_session() {
        // ermetico: solo loopback, porta scelta dal sistema
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let local = socket.local_addr().unwrap();
        // ermetico: solo loopback, porta scelta dal sistema
        let stranger = UdpSocket::bind("127.0.0.1:0").unwrap();
        stranger.send_to(b"ciao", local).unwrap();
        let mut rtc = Rtc::new(Instant::now());
        let mut buf = vec![0u8; 2000];
        let result = wait_and_handle(&mut rtc, &socket, local, &mut buf, Instant::now() + Duration::from_secs(1));
        assert!(result.is_ok(), "{result:?}");
    }

    /// Un'offerta che non si connette mai non lascia il thread vivo: `run` esce perché `str0m` dichiara ICE caduta
    /// (candidati irraggiungibili) o fallisce il DTLS (nessun candidato). Se un aggiornamento di `str0m` smette di
    /// farlo serve una scadenza in `run`. Il tempo è simulato: niente attese.
    #[test]
    fn a_never_connected_offer_ends_the_session() {
        // ermetico: orologio solo come origine del tempo simulato
        let start = Instant::now();
        for candidate in [Some("203.0.113.1:9"), None] {
            let mut client = Rtc::new(start);
            if let Some(addr) = candidate {
                client.add_local_candidate(Candidate::host(addr.parse().unwrap(), "udp").unwrap());
            }
            let mut api = client.sdp_api();
            api.add_channel("video".into());
            let (offer, _pending) = api.apply().unwrap();
            let mut rtc = Rtc::new(start);
            rtc.add_local_candidate(Candidate::host("127.0.0.1:9".parse().unwrap(), "udp").unwrap());
            rtc.sdp_api().accept_offer(offer).unwrap();
            let mut now = start;
            loop {
                match rtc.poll_output() {
                    Err(_) | Ok(Output::Event(Event::IceConnectionStateChange(IceConnectionState::Disconnected))) => break,
                    Ok(Output::Timeout(t)) => {
                        now = t.max(now + Duration::from_millis(1));
                        assert!(now - start < Duration::from_secs(120), "sessione ancora viva (candidato {candidate:?})");
                        if rtc.handle_input(Input::Timeout(now)).is_err() {
                            break;
                        }
                    }
                    Ok(_) => {}
                }
            }
        }
    }
}
