//! Backend uinput (porta di `bench/pad_probe.py`, F0.4): gamepad con identità Xbox 360
//! (045e:028e), la stessa che SDL e chiaki-ng riconoscono senza mappature.

// Su Windows resta solo la parte senza kernel (`PadSink`, `NullPad`): la mappa evdev non ha chi la usi.
#![cfg_attr(not(unix), allow(dead_code))]

#[cfg(unix)]
use std::fs::{File, OpenOptions};
use std::io;
#[cfg(unix)]
use std::io::Write;
#[cfg(unix)]
use std::os::fd::AsRawFd;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use ludus_proto::lan::Button;

use crate::mixer::PadState;

const UI_SET_EVBIT: libc::c_ulong = 0x4004_5564;
const UI_SET_KEYBIT: libc::c_ulong = 0x4004_5565;
const UI_SET_ABSBIT: libc::c_ulong = 0x4004_5567;
const UI_DEV_SETUP: libc::c_ulong = 0x405C_5503;
const UI_ABS_SETUP: libc::c_ulong = 0x401C_5504;
const UI_DEV_CREATE: libc::c_ulong = 0x5501;
const UI_DEV_DESTROY: libc::c_ulong = 0x5502;

const EV_SYN: u16 = 0x00;
const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;

const BTN_SOUTH: u16 = 0x130;
const BTN_EAST: u16 = 0x131;
// 0x133/0x134 si chiamano anche BTN_NORTH/BTN_WEST, ma xpad (e SDL, quindi chiaki-ng) li usano come
// X e Y dello Xbox: 0x133 è il tasto a sinistra (□), 0x134 quello in alto (△). Misurato su HSR il 2026-11-01.
const BTN_X: u16 = 0x133;
const BTN_Y: u16 = 0x134;
const BTN_TL: u16 = 0x136;
const BTN_TR: u16 = 0x137;
const BTN_SELECT: u16 = 0x13A;
const BTN_START: u16 = 0x13B;
const BTN_MODE: u16 = 0x13C;
const BTN_THUMBL: u16 = 0x13D;
const BTN_THUMBR: u16 = 0x13E;

const ABS_X: u16 = 0;
const ABS_Y: u16 = 1;
const ABS_Z: u16 = 2;
const ABS_RX: u16 = 3;
const ABS_RY: u16 = 4;
const ABS_RZ: u16 = 5;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;

/// Fuzz e flat sono a 0: il kernel altrimenti scarta le variazioni piccole (ARCHITETTURA §4).
const AXES: [(u16, i32, i32); 8] = [
    (ABS_X, -32768, 32767),
    (ABS_Y, -32768, 32767),
    (ABS_RX, -32768, 32767),
    (ABS_RY, -32768, 32767),
    (ABS_Z, 0, 255),
    (ABS_RZ, 0, 255),
    (ABS_HAT0X, -1, 1),
    (ABS_HAT0Y, -1, 1),
];

const KEYS: [u16; 11] = [
    BTN_SOUTH, BTN_EAST, BTN_X, BTN_Y, BTN_TL, BTN_TR, BTN_SELECT, BTN_START, BTN_MODE, BTN_THUMBL, BTN_THUMBR,
];

/// Codice evdev di un tasto; `None` per la croce, che va sugli assi hat.
// Scelta provvisoria: lo Xbox 360 non ha il touchpad, TP va su BTN_SELECT.
fn key_code(b: Button) -> Option<u16> {
    Some(match b {
        Button::X => BTN_SOUTH,
        Button::O => BTN_EAST,
        Button::Q => BTN_X,
        Button::T => BTN_Y,
        Button::L1 => BTN_TL,
        Button::R1 => BTN_TR,
        Button::L3 => BTN_THUMBL,
        Button::R3 => BTN_THUMBR,
        Button::OPT => BTN_START,
        Button::PS => BTN_MODE,
        Button::TP => BTN_SELECT,
        Button::UP | Button::DN | Button::LT | Button::RT => return None,
    })
}

fn hat(s: &PadState) -> (i32, i32) {
    let axis = |neg, pos| s.pressed(pos) as i32 - s.pressed(neg) as i32;
    (axis(Button::LT, Button::RT), axis(Button::UP, Button::DN))
}

/// Eventi evdev `(tipo, codice, valore)` per passare da `prev` a `next`, SYN_REPORT escluso.
pub fn diff_events(prev: &PadState, next: &PadState) -> Vec<(u16, u16, i32)> {
    let mut ev = Vec::new();
    for b in Button::ALL {
        if let Some(code) = key_code(b) {
            if prev.pressed(b) != next.pressed(b) {
                ev.push((EV_KEY, code, next.pressed(b) as i32));
            }
        }
    }
    let (px, py) = hat(prev);
    let (nx, ny) = hat(next);
    let abs = [
        (ABS_X, prev.lx as i32, next.lx as i32),
        (ABS_Y, prev.ly as i32, next.ly as i32),
        (ABS_RX, prev.rx as i32, next.rx as i32),
        (ABS_RY, prev.ry as i32, next.ry as i32),
        (ABS_Z, prev.l2 as i32, next.l2 as i32),
        (ABS_RZ, prev.r2 as i32, next.r2 as i32),
        (ABS_HAT0X, px, nx),
        (ABS_HAT0Y, py, ny),
    ];
    for (code, old, new) in abs {
        if old != new {
            ev.push((EV_ABS, code, new));
        }
    }
    ev
}

pub trait PadSink: Send {
    fn write(&mut self, s: &PadState) -> io::Result<()>;
}

/// Backend senza dispositivo: default di `ludusd` e dei test.
pub struct NullPad;

impl PadSink for NullPad {
    fn write(&mut self, _: &PadState) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(unix)]
pub struct UinputPad {
    file: File,
    last: PadState,
}

#[cfg(unix)]
fn ioctl(file: &File, req: libc::c_ulong, arg: libc::c_ulong) -> io::Result<()> {
    // SAFETY: `file` è un fd valido; le richieste con puntatore ricevono sempre il puntatore a un
    // buffer vivo e della taglia attesa (vedi `create`).
    if unsafe { libc::ioctl(file.as_raw_fd(), req, arg) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(unix)]
impl UinputPad {
    pub fn create() -> io::Result<Self> {
        let file = OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open("/dev/uinput")?;
        ioctl(&file, UI_SET_EVBIT, EV_KEY as _)?;
        for k in KEYS {
            ioctl(&file, UI_SET_KEYBIT, k as _)?;
        }
        ioctl(&file, UI_SET_EVBIT, EV_ABS as _)?;
        for (code, min, max) in AXES {
            ioctl(&file, UI_SET_ABSBIT, code as _)?;
            // struct uinput_abs_setup: code, pad, input_absinfo {value, min, max, fuzz, flat, resolution}
            let mut setup = [0u8; 28];
            setup[0..2].copy_from_slice(&code.to_ne_bytes());
            setup[8..12].copy_from_slice(&min.to_ne_bytes());
            setup[12..16].copy_from_slice(&max.to_ne_bytes());
            ioctl(&file, UI_ABS_SETUP, setup.as_ptr() as libc::c_ulong)?;
        }
        // struct uinput_setup: input_id {bustype USB, vendor, product, version}, name[80], ff_effects_max
        let mut setup = [0u8; 92];
        for (i, v) in [0x03u16, 0x045E, 0x028E, 0x0110].into_iter().enumerate() {
            setup[i * 2..i * 2 + 2].copy_from_slice(&v.to_ne_bytes());
        }
        let name = b"Microsoft X-Box 360 pad";
        setup[8..8 + name.len()].copy_from_slice(name);
        ioctl(&file, UI_DEV_SETUP, setup.as_ptr() as libc::c_ulong)?;
        ioctl(&file, UI_DEV_CREATE, 0)?;
        Ok(UinputPad { file, last: PadState::default() })
    }
}

#[cfg(unix)]
impl PadSink for UinputPad {
    fn write(&mut self, s: &PadState) -> io::Result<()> {
        let events = diff_events(&self.last, s);
        if events.is_empty() {
            return Ok(());
        }
        // Un solo write per l'intero pacchetto: il kernel lo vede atomico fino al SYN_REPORT.
        let mut buf = Vec::with_capacity((events.len() + 1) * 24);
        for (ty, code, value) in events.into_iter().chain([(EV_SYN, 0, 0)]) {
            buf.extend_from_slice(&[0u8; 16]); // timeval: lo compila il kernel
            buf.extend_from_slice(&ty.to_ne_bytes());
            buf.extend_from_slice(&code.to_ne_bytes());
            buf.extend_from_slice(&value.to_ne_bytes());
        }
        self.file.write_all(&buf)?;
        self.last = *s;
        Ok(())
    }
}

#[cfg(unix)]
impl Drop for UinputPad {
    fn drop(&mut self) {
        let _ = ioctl(&self.file, UI_DEV_DESTROY, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(buttons: &[Button]) -> PadState {
        let mut s = PadState::default();
        for b in buttons {
            s.buttons |= 1 << Button::ALL.iter().position(|x| x == b).unwrap();
        }
        s
    }

    #[test]
    fn unchanged_state_emits_nothing() {
        assert!(diff_events(&PadState::default(), &PadState::default()).is_empty());
    }

    #[test]
    fn buttons_map_to_codes_and_only_changes_are_written() {
        let ev = diff_events(&PadState::default(), &with(&[Button::X, Button::PS, Button::TP]));
        assert_eq!(ev, vec![(EV_KEY, BTN_SOUTH, 1), (EV_KEY, BTN_MODE, 1), (EV_KEY, BTN_SELECT, 1)]);
        let ev = diff_events(&with(&[Button::X, Button::O]), &with(&[Button::O]));
        assert_eq!(ev, vec![(EV_KEY, BTN_SOUTH, 0)]);
    }

    #[test]
    fn square_is_xbox_x_and_triangle_is_xbox_y() {
        assert_eq!(key_code(Button::Q), Some(0x133));
        assert_eq!(key_code(Button::T), Some(0x134));
    }

    #[test]
    fn dpad_goes_on_hat_axes() {
        let ev = diff_events(&PadState::default(), &with(&[Button::UP, Button::RT]));
        assert_eq!(ev, vec![(EV_ABS, ABS_HAT0X, 1), (EV_ABS, ABS_HAT0Y, -1)]);
        let ev = diff_events(&with(&[Button::DN]), &with(&[Button::DN, Button::UP]));
        assert_eq!(ev, vec![(EV_ABS, ABS_HAT0Y, 0)]);
    }

    #[test]
    fn sticks_and_triggers_map_to_axes() {
        let next = PadState { lx: -32768, ly: 32767, rx: 5, ry: -5, l2: 255, r2: 1, ..Default::default() };
        let ev = diff_events(&PadState::default(), &next);
        assert_eq!(
            ev,
            vec![
                (EV_ABS, ABS_X, -32768),
                (EV_ABS, ABS_Y, 32767),
                (EV_ABS, ABS_RX, 5),
                (EV_ABS, ABS_RY, -5),
                (EV_ABS, ABS_Z, 255),
                (EV_ABS, ABS_RZ, 1),
            ]
        );
    }
}
