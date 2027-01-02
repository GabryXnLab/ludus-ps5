//! Encoder H.264 hardware (VAAPI) come processo figlio `ffmpeg` persistente, e parser Annex-B delle access unit.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use ludus_proto::settings::{Held, Reader};
use ludus_proto::Command as Ask;
use serde_json::json;

use crate::video::{ask, HEIGHT, WIDTH};

/// Un'access unit H.264 in Annex-B (start code a 4 byte), con SPS/PPS davanti se è un IDR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessUnit {
    pub data: Vec<u8>,
    pub idr: bool,
}

/// Encoder di frame RGB 640×360 (`WIDTH`×`HEIGHT`, rgb24) in access unit. `push` non aspetta l'uscita.
pub trait VideoEncoder: Send {
    fn push(&mut self, rgb: &[u8]) -> io::Result<()>;
    /// Prossima access unit pronta, aspettando al più `timeout`; `Err` se l'encoder è morto.
    fn poll(&mut self, timeout: Duration) -> io::Result<Option<AccessUnit>>;
}

/// Crea un encoder nuovo per ogni sessione WebRTC.
pub type EncoderFactory = Arc<dyn Fn() -> io::Result<Box<dyn VideoEncoder>> + Send + Sync>;

/// Fabbrica da variabili d'ambiente: `LUDUS_GATEWAY_FFMPEG` (default `ffmpeg`),
/// `LUDUS_GATEWAY_VAAPI_DEVICE` (default `/dev/dri/renderD128`). La qualità si chiede a `ludusd` a ogni collegamento ([`bitrate`]).
pub fn ffmpeg_factory(fps: u64, sock: PathBuf) -> EncoderFactory {
    let program = std::env::var("LUDUS_GATEWAY_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
    let device = std::env::var("LUDUS_GATEWAY_VAAPI_DEVICE").unwrap_or_else(|_| "/dev/dri/renderD128".into());
    let var = std::env::var(BITRATE_VAR).ok();
    Arc::new(move || {
        let bitrate = bitrate(&sock, var.as_deref());
        FfmpegEncoder::spawn(&program, &device, &bitrate, fps).map(|e| Box::new(e) as Box<dyn VideoEncoder>)
    })
}

const BITRATE: &str = "2M";
const BITRATE_VAR: &str = "LUDUS_GATEWAY_H264_BITRATE";

/// La qualità scelta dal proprietario (`video.mbit`), come la vuole `ffmpeg`. La variabile d'ambiente vince, e `ludusd` lo viene a sapere da
/// qui. Se non risponde vale quella iniziale: un video meno nitido non fa danni.
pub fn bitrate(sock: &Path, var: Option<&str>) -> String {
    let held = var.map(|v| Held { setting: "video.mbit".into(), var: BITRATE_VAR.into(), value: mbit(v).map_or(json!(v), |n| json!(n)) });
    let reply = ask(sock, Ask::SettingsList { by: Some(Reader::Gateway), held: held.into_iter().collect() });
    if let Some(v) = var {
        return v.to_owned();
    }
    let chosen = match reply {
        Ok(r) => r.settings.ok_or_else(|| r.error.unwrap_or_default()),
        Err(e) => Err(e.to_string()),
    };
    match chosen {
        Ok(s) => s.rows.iter().find(|r| r.setting == "video.mbit").and_then(|r| r.value.as_f64()).map_or_else(|| BITRATE.into(), |n| format!("{}k", (n * 1000.0).round())),
        Err(e) => {
            eprintln!("ludus-gateway: qualità del video non letta, vale {BITRATE}: {e}");
            BITRATE.into()
        }
    }
}

/// `2M`, `1500k` o `2000000` in Mbit/s.
fn mbit(text: &str) -> Option<f64> {
    let (number, scale) = match text.strip_suffix(['M', 'm']) {
        Some(n) => (n, 1.0),
        None => text.strip_suffix(['k', 'K']).map_or((text, 1e-6), |n| (n, 1e-3)),
    };
    number.parse::<f64>().ok().map(|n| n * scale)
}

/// Oltre questo tempo senza che `ffmpeg` prenda un frame, l'encoder è fermo.
const STALL: Duration = Duration::from_secs(2);
/// Code fra i thread dell'encoder: piene, la lettura di `ffmpeg` si ferma (e con lei `ffmpeg`) invece di far crescere
/// la memoria se nessuno chiama `poll`. 256 access unit sono qualche secondo a 60 fps.
const CHUNK_QUEUE: usize = 64;
const UNIT_QUEUE: usize = 256;

pub struct FfmpegEncoder {
    child: Child,
    /// Verso il thread che scrive lo stdin: la scrittura si blocca se `ffmpeg` non legge, chi spinge no.
    frames: SyncSender<Vec<u8>>,
    accepted: Instant,
    units: Receiver<AccessUnit>,
}

impl FfmpegEncoder {
    pub fn spawn(program: &str, device: &str, bitrate: &str, fps: u64) -> io::Result<Self> {
        let mut child = Command::new(program)
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-vaapi_device", device])
            .args(["-thread_queue_size", "1"])
            .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-video_size", &format!("{WIDTH}x{HEIGHT}")])
            .args(["-framerate", &fps.to_string(), "-i", "-"])
            .args(["-vf", "format=nv12,hwupload", "-c:v", "h264_vaapi", "-profile:v", "constrained_baseline"])
            .args(["-fps_mode", "passthrough", "-async_depth", "1", "-bf", "0", "-g", &(fps * 2).to_string(), "-b:v", bitrate, "-maxrate", bitrate])
            .args(["-bsf:v", "dump_extra=freq=keyframe", "-flush_packets", "1", "-f", "h264", "pipe:1"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let mut stdin = child.stdin.take().ok_or_else(|| io::Error::other("stdin di ffmpeg assente"))?;
        let mut stdout = child.stdout.take().ok_or_else(|| io::Error::other("stdout di ffmpeg assente"))?;

        // Finisce quando l'encoder è lasciato cadere (canale chiuso) o `ffmpeg` muore (la scrittura fallisce).
        let (frames, queued) = mpsc::sync_channel::<Vec<u8>>(1);
        thread::spawn(move || {
            for frame in queued {
                if stdin.write_all(&frame).is_err() {
                    break;
                }
            }
        });

        // Due thread: uno legge i byte, l'altro li segmenta e, se la pipe tace per un attimo, chiude
        // l'access unit in corso (senza il prossimo start code non si saprebbe dove finisce).
        let (chunks_tx, chunks) = mpsc::sync_channel::<Vec<u8>>(CHUNK_QUEUE);
        thread::spawn(move || {
            let mut buf = vec![0u8; 64 * 1024];
            while let Ok(n) = stdout.read(&mut buf) {
                if n == 0 || chunks_tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        let (units_tx, units) = mpsc::sync_channel(UNIT_QUEUE);
        thread::spawn(move || {
            let mut parser = NalParser::default();
            loop {
                match chunks.recv_timeout(Duration::from_millis(3)) {
                    Ok(chunk) => parser.feed(&chunk),
                    Err(RecvTimeoutError::Timeout) => parser.flush(),
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                while let Some(au) = parser.next_unit() {
                    if units_tx.send(au).is_err() {
                        return;
                    }
                }
            }
        });
        Ok(Self { child, frames, accepted: Instant::now(), units })
    }
}

impl VideoEncoder for FfmpegEncoder {
    fn push(&mut self, rgb: &[u8]) -> io::Result<()> {
        if let Some(status) = self.child.try_wait()? {
            return Err(io::Error::other(format!("ffmpeg terminato: {status}")));
        }
        match self.frames.try_send(rgb.to_vec()) {
            Ok(()) => self.accepted = Instant::now(),
            // Ancora occupato col precedente: il frame si salta.
            Err(TrySendError::Full(_)) if self.accepted.elapsed() < STALL => {}
            Err(TrySendError::Full(_)) => return Err(io::Error::other("ffmpeg fermo: non legge più i frame")),
            Err(TrySendError::Disconnected(_)) => return Err(io::Error::other("stdin di ffmpeg chiuso")),
        }
        Ok(())
    }

    fn poll(&mut self, timeout: Duration) -> io::Result<Option<AccessUnit>> {
        match self.units.recv_timeout(timeout) {
            Ok(au) => Ok(Some(au)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(io::Error::other("uscita di ffmpeg chiusa")),
        }
    }
}

impl Drop for FfmpegEncoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Segmenta un flusso Annex-B in access unit. Una nuova AU inizia a un NAL non-VCL (SEI, SPS, PPS, AUD)
/// dopo dei VCL, o a una slice con `first_mb_in_slice` = 0.
#[derive(Default)]
pub struct NalParser {
    buf: Vec<u8>,
    au: Vec<u8>,
    au_has_vcl: bool,
    au_idr: bool,
    ready: VecDeque<AccessUnit>,
}

fn start_codes(buf: &[u8]) -> Vec<usize> {
    let mut at = Vec::new();
    let mut i = 0;
    while i + 3 <= buf.len() {
        if buf[i] == 0 && buf[i + 1] == 0 && buf[i + 2] == 1 {
            at.push(i);
            i += 3;
        } else {
            i += 1;
        }
    }
    at
}

impl NalParser {
    pub fn feed(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
        let codes = start_codes(&self.buf);
        let Some(&last) = codes.last() else { return };
        for pair in codes.windows(2) {
            let mut end = pair[1];
            if end > pair[0] + 3 && self.buf[end - 1] == 0 {
                end -= 1;
            }
            let nal = self.buf[pair[0] + 3..end].to_vec();
            self.push_nal(&nal);
        }
        self.buf.drain(..last);
    }

    /// Chiude l'ultimo NAL e l'AU in corso (fine flusso, o pausa dell'encoder).
    pub fn flush(&mut self) {
        if self.buf.len() > 3 && self.buf[..3] == [0, 0, 1] {
            let mut end = self.buf.len();
            while end > 3 && self.buf[end - 1] == 0 {
                end -= 1;
            }
            let nal = self.buf[3..end].to_vec();
            self.buf.clear();
            self.push_nal(&nal);
        }
        self.close_au();
    }

    pub fn next_unit(&mut self) -> Option<AccessUnit> {
        self.ready.pop_front()
    }

    fn push_nal(&mut self, nal: &[u8]) {
        let Some(&header) = nal.first() else { return };
        let kind = header & 0x1f;
        let vcl = matches!(kind, 1 | 5);
        let new_au = self.au_has_vcl && (matches!(kind, 6..=9) || (vcl && nal.get(1).is_some_and(|b| b & 0x80 != 0)));
        if new_au {
            self.close_au();
        }
        self.au.extend_from_slice(&[0, 0, 0, 1]);
        self.au.extend_from_slice(nal);
        if vcl {
            self.au_has_vcl = true;
        }
        if kind == 5 {
            self.au_idr = true;
        }
    }

    fn close_au(&mut self) {
        if self.au_has_vcl {
            self.ready.push_back(AccessUnit { data: std::mem::take(&mut self.au), idr: self.au_idr });
        } else {
            self.au.clear();
        }
        self.au_has_vcl = false;
        self.au_idr = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPS: &[u8] = &[0x67, 0x42, 0xc0, 0x1f, 0x8c];
    const PPS: &[u8] = &[0x68, 0xce, 0x3c, 0x80];
    const IDR: &[u8] = &[0x65, 0x88, 0x84, 0x00, 0x21];
    const P: &[u8] = &[0x41, 0x9a, 0x24, 0x6c];
    const P_SECOND_SLICE: &[u8] = &[0x41, 0x1a, 0x24];

    fn stream() -> Vec<u8> {
        let mut s = Vec::new();
        for (zero, nal) in [(true, SPS), (false, PPS), (false, IDR), (true, P), (false, P_SECOND_SLICE), (true, P)] {
            if zero {
                s.push(0);
            }
            s.extend_from_slice(&[0, 0, 1]);
            s.extend_from_slice(nal);
        }
        s
    }

    fn units(chunk: usize) -> Vec<AccessUnit> {
        let mut parser = NalParser::default();
        let mut out = Vec::new();
        for c in stream().chunks(chunk) {
            parser.feed(c);
            while let Some(au) = parser.next_unit() {
                out.push(au);
            }
        }
        parser.flush();
        while let Some(au) = parser.next_unit() {
            out.push(au);
        }
        out
    }

    #[test]
    fn splits_access_units_whatever_the_chunking() {
        let expected_idr = [&[0u8, 0, 0, 1][..], SPS, &[0, 0, 0, 1], PPS, &[0, 0, 0, 1], IDR].concat();
        let expected_p = [&[0u8, 0, 0, 1][..], P, &[0, 0, 0, 1], P_SECOND_SLICE].concat();
        let expected_p2 = [&[0u8, 0, 0, 1][..], P].concat();
        for chunk in [1, 2, 3, 7, 1000] {
            let got = units(chunk);
            assert_eq!(got.len(), 3, "chunk {chunk}");
            assert_eq!((got[0].idr, &got[0].data), (true, &expected_idr), "chunk {chunk}");
            assert_eq!((got[1].idr, &got[1].data), (false, &expected_p), "chunk {chunk}");
            assert_eq!((got[2].idr, &got[2].data), (false, &expected_p2), "chunk {chunk}");
        }
    }

    #[test]
    fn flush_releases_the_last_unit_without_next_start_code() {
        let mut parser = NalParser::default();
        parser.feed(&[0, 0, 0, 1, 0x65, 0x88, 0x80, 0, 0]);
        assert!(parser.next_unit().is_none());
        parser.flush();
        let au = parser.next_unit().unwrap();
        assert!(au.idr);
        assert_eq!(au.data, [0, 0, 0, 1, 0x65, 0x88, 0x80]);
    }
}
