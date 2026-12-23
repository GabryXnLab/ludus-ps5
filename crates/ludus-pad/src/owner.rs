//! Il DualSense del proprietario letto da evdev (traccia D, D0.3; misura in MISURE §D0.1): stato del
//! pad, attività active/idle (ARCHITETTURA §4, Modalità) e testo LAN dei suoi fronti.
//! Sola lettura, mai `EVIOCGRAB`: chiaki-ng legge lo stesso nodo e deve continuare a farlo.

// Su Windows resta la logica pura (stato, attività, testo LAN): la lettura evdev è solo Linux.
#![cfg_attr(not(unix), allow(dead_code))]

#[cfg(unix)]
use std::fs::{self, File, OpenOptions};
#[cfg(unix)]
use std::io::{self, Read};
#[cfg(unix)]
use std::os::fd::AsRawFd;
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(unix)]
use std::sync::Arc;
#[cfg(unix)]
use std::thread::JoinHandle;
#[cfg(unix)]
use std::time::Duration;

use ludus_proto::command::OwnerPresence;
use ludus_proto::lan::Button;

use crate::mixer::PadState;

const EV_SYN: u16 = 0x00;
const SYN_DROPPED: u16 = 3;
const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;

const EVIOCGID: libc::c_ulong = 0x8008_4502;
const EVIOCSCLOCKID: libc::c_ulong = 0x4004_45A0;
const NAME_LEN: libc::c_ulong = 256;
const EVIOCGNAME: libc::c_ulong = 0x8000_4506 | (NAME_LEN << 16);

/// Un bit per tasto fino a `KEY_MAX` (0x2ff).
const KEY_BYTES: libc::c_ulong = 96;
const EVIOCGKEY: libc::c_ulong = 0x8000_4518 | (KEY_BYTES << 16);
/// Più il codice dell'asse.
const EVIOCGABS: libc::c_ulong = 0x8018_4540;

const SONY: u16 = 0x054C;
/// DualSense e DualSense Edge.
const DUALSENSE: [u16; 2] = [0x0CE6, 0x0DF2];

/// Soglie di attività di K1 (*[stima]*, tarate in D0.6).
pub const TRIGGER_ACTIVE: u8 = 26; // 0,1 × 255
pub const STICK_ACTIVE: f64 = 0.5;
pub const STICK_SAMPLES: u8 = 2;
pub const IDLE_AFTER_MS: u64 = 3000;
/// Sotto questa tenuta una pressione è un tocco (`X`, 80 ms predefiniti).
pub const TAP_MAX_MS: u32 = 200;

/// Codice evdev di hid_playstation → tasto LAN. △ e □ sono scambiati rispetto al pad virtuale
/// (`uinput.rs`): qui 0x133 è BTN_NORTH = △, 0x134 è BTN_WEST = □. Create (BTN_SELECT) non ha un
/// tasto LAN e si ignora; il clic del touchpad sta su un altro nodo, oggi illeggibile (MISURE §D0.1).
fn button_of(code: u16) -> Option<Button> {
    Some(match code {
        0x130 => Button::X,
        0x131 => Button::O,
        0x133 => Button::T,
        0x134 => Button::Q,
        0x136 => Button::L1,
        0x137 => Button::R1,
        0x13B => Button::OPT,
        0x13C => Button::PS,
        0x13D => Button::L3,
        0x13E => Button::R3,
        _ => return None,
    })
}

fn bit(b: Button) -> u16 {
    1 << Button::ALL.iter().position(|x| *x == b).unwrap()
}

fn set(s: &mut PadState, b: Button, on: bool) {
    if on {
        s.buttons |= bit(b)
    } else {
        s.buttons &= !bit(b)
    }
}

/// Asse del DualSense 0..255 (centro 128) → int16 del `PadState`.
pub fn stick_axis(v: i32) -> i16 {
    ((v - 128) * 257).clamp(i16::MIN as i32, i16::MAX as i32) as i16
}

/// Applica un evento evdev allo stato. `true` a fine pacchetto (`SYN_REPORT`): lo stato è un campione.
pub fn apply(s: &mut PadState, ty: u16, code: u16, value: i32) -> bool {
    match (ty, code) {
        (EV_SYN, 0) => return true,
        (EV_KEY, c) => {
            if let Some(b) = button_of(c) {
                set(s, b, value != 0)
            }
        }
        (EV_ABS, 0x00) => s.lx = stick_axis(value),
        (EV_ABS, 0x01) => s.ly = stick_axis(value),
        (EV_ABS, 0x03) => s.rx = stick_axis(value),
        (EV_ABS, 0x04) => s.ry = stick_axis(value),
        (EV_ABS, 0x02) => s.l2 = value.clamp(0, 255) as u8,
        (EV_ABS, 0x05) => s.r2 = value.clamp(0, 255) as u8,
        (EV_ABS, 0x10) => {
            set(s, Button::LT, value < 0);
            set(s, Button::RT, value > 0);
        }
        (EV_ABS, 0x11) => {
            set(s, Button::UP, value < 0);
            set(s, Button::DN, value > 0);
        }
        _ => {}
    }
    false
}

/// Il nodo è il pad del proprietario? Esclude i nodi Motion/Touchpad dello stesso DualSense, il pad
/// virtuale di ludusd (045e:028e), i pad di Steam (28de) e ogni altro dispositivo.
pub fn is_owner_pad(vendor: u16, product: u16, name: &str) -> bool {
    vendor == SONY && DUALSENSE.contains(&product) && !name.contains("Motion") && !name.contains("Touchpad")
}

fn magnitude(x: i16, y: i16) -> f64 {
    ((x as f64).powi(2) + (y as f64).powi(2)).sqrt() / 32767.0
}

/// Attività del proprietario: active a un tasto, a un grilletto oltre 0,1 o a una levetta oltre 0,5
/// per due campioni di fila; idle dopo 3 s senza nulla di tutto ciò. Il pad a riposo non emette
/// (MISURE §D0.1), quindi il passaggio a idle lo dà `poll` col solo orologio.
#[derive(Debug, Clone)]
pub struct Activity {
    presence: OwnerPresence,
    last_active_ms: u64,
    stick_run: u8,
}

impl Default for Activity {
    fn default() -> Self {
        Activity { presence: OwnerPresence::Idle, last_active_ms: 0, stick_run: 0 }
    }
}

impl Activity {
    pub fn presence(&self) -> OwnerPresence {
        self.presence
    }

    /// Un campione al tempo `t_ms`; `Some` quando la presenza cambia.
    pub fn sample(&mut self, t_ms: u64, s: &PadState) -> Option<OwnerPresence> {
        let stick = magnitude(s.lx, s.ly).max(magnitude(s.rx, s.ry)) > STICK_ACTIVE;
        self.stick_run = if stick { self.stick_run.saturating_add(1) } else { 0 };
        let active = s.buttons != 0
            || s.l2 >= TRIGGER_ACTIVE
            || s.r2 >= TRIGGER_ACTIVE
            || self.stick_run >= STICK_SAMPLES;
        if active {
            self.last_active_ms = t_ms;
            return self.switch_to(OwnerPresence::Active);
        }
        self.poll(t_ms)
    }

    /// Solo il passare del tempo: active → idle dopo `IDLE_AFTER_MS`.
    pub fn poll(&mut self, t_ms: u64) -> Option<OwnerPresence> {
        if self.presence == OwnerPresence::Active && t_ms.saturating_sub(self.last_active_ms) >= IDLE_AFTER_MS {
            return self.switch_to(OwnerPresence::Idle);
        }
        None
    }

    /// Il pad è sparito (`absent`) o ricomparso (`idle`).
    pub fn connected(&mut self, yes: bool) -> Option<OwnerPresence> {
        self.stick_run = 0;
        match (yes, self.presence) {
            (false, _) => self.switch_to(OwnerPresence::Absent),
            (true, OwnerPresence::Absent) => self.switch_to(OwnerPresence::Idle),
            _ => None,
        }
    }

    fn switch_to(&mut self, p: OwnerPresence) -> Option<OwnerPresence> {
        (self.presence != p).then(|| {
            self.presence = p;
            p
        })
    }
}

fn unit(v: f64) -> String {
    let r = (v.clamp(0.0, 1.0) * 10.0).round() / 10.0;
    if r == 1.0 { "1".into() } else { format!("{r:.1}") }
}

/// Angolo a bussola (0 = su, 90 = destra) quantizzato a passi di 45°.
fn compass45(x: i16, y: i16) -> u32 {
    let deg = (x as f64).atan2(-(y as f64)).to_degrees().rem_euclid(360.0);
    ((deg / 45.0).round() as u32 % 8) * 45
}

/// Testo LAN di ciò che si accende passando da `prev` a `next` e resta per `hold_ms`: tocco → `X`,
/// tenuta ≥ 200 ms → `X:400`, croce → `UP`/`DN`/`LT`/`RT`, grilletto → `L2 1 300`, levetta →
/// `L 90 1 500`; più cose insieme → `[X; O]`. `None` se non si accende niente.
pub fn owner_lan(prev: &PadState, next: &PadState, hold_ms: u32) -> Option<String> {
    let ms = hold_ms.clamp(1, ludus_proto::lan::MAX_MS);
    let mut parts = Vec::new();
    for b in Button::ALL {
        if next.pressed(b) && !prev.pressed(b) {
            parts.push(if ms < TAP_MAX_MS { b.name().to_string() } else { format!("{}:{ms}", b.name()) });
        }
    }
    for (name, p, n) in [("L2", prev.l2, next.l2), ("R2", prev.r2, next.r2)] {
        if n >= TRIGGER_ACTIVE && p < TRIGGER_ACTIVE {
            parts.push(format!("{name} {} {ms}", unit(n as f64 / 255.0)));
        }
    }
    for (name, (px, py), (nx, ny)) in [
        ("L", (prev.lx, prev.ly), (next.lx, next.ly)),
        ("R", (prev.rx, prev.ry), (next.rx, next.ry)),
    ] {
        let m = magnitude(nx, ny);
        if m > STICK_ACTIVE && magnitude(px, py) <= STICK_ACTIVE {
            parts.push(format!("{name} {} {} {ms}", compass45(nx, ny), unit(m)));
        }
    }
    match parts.len() {
        0 => None,
        1 => parts.pop(),
        _ => Some(format!("[{}]", parts.join("; "))),
    }
}

#[cfg(unix)]
/// Millisecondi di `CLOCK_MONOTONIC`, lo stesso orologio di `Instant` e dei tempi degli eventi.
pub fn monotonic_ms() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `ts` è un timespec valido e vivo.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as u64 * 1000 + ts.tv_nsec as u64 / 1_000_000
}

#[cfg(unix)]
fn ioctl_ptr<T>(file: &File, req: libc::c_ulong, arg: *mut T) -> io::Result<()> {
    // SAFETY: `file` è un fd valido e `arg` punta a un buffer vivo della taglia codificata in `req`.
    if unsafe { libc::ioctl(file.as_raw_fd(), req, arg) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(unix)]
/// Apre il primo nodo `/dev/input/event*` che è il pad del proprietario, con l'orologio monotono.
fn open_owner_pad() -> Option<File> {
    let mut paths: Vec<_> = fs::read_dir("/dev/input").ok()?.flatten().map(|e| e.path()).collect();
    paths.retain(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("event")));
    paths.sort();
    for p in paths {
        let Ok(file) = OpenOptions::new().read(true).open(&p) else { continue };
        let mut id = [0u16; 4]; // bustype, vendor, product, version
        let mut name = [0u8; NAME_LEN as usize];
        if ioctl_ptr(&file, EVIOCGID, id.as_mut_ptr()).is_err() || ioctl_ptr(&file, EVIOCGNAME, name.as_mut_ptr()).is_err() {
            continue;
        }
        let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        if is_owner_pad(id[1], id[2], &String::from_utf8_lossy(&name[..end])) {
            let mut clock = libc::CLOCK_MONOTONIC;
            ioctl_ptr(&file, EVIOCSCLOCKID, &mut clock).ok()?;
            return Some(file);
        }
    }
    None
}

#[cfg(unix)]
/// Thread che legge il DualSense; si ferma col `Drop`.
pub struct OwnerReader {
    stop: Arc<AtomicBool>,
    connected: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

#[cfg(unix)]
const RESCAN: Duration = Duration::from_secs(1);
#[cfg(unix)]
const POLL_MS: i32 = 200;

#[cfg(unix)]
impl OwnerReader {
    /// `on_sample(t_ms, stato)` a ogni `SYN_REPORT`, con `t_ms` in `CLOCK_MONOTONIC` (vedi `monotonic_ms`);
    /// a ogni scollegamento uno stato neutro, poi la ricerca riparte.
    pub fn start(on_sample: impl Fn(u64, &PadState) + Send + 'static) -> OwnerReader {
        let stop = Arc::new(AtomicBool::new(false));
        let connected = Arc::new(AtomicBool::new(false));
        let (st, co) = (stop.clone(), connected.clone());
        let thread = std::thread::Builder::new()
            .name("owner-pad".into())
            .spawn(move || {
                while !st.load(Ordering::Relaxed) {
                    let Some(file) = open_owner_pad() else {
                        std::thread::sleep(RESCAN);
                        continue;
                    };
                    co.store(true, Ordering::Relaxed);
                    let _ = read_events(file, &st, &on_sample, pad_state);
                    co.store(false, Ordering::Relaxed);
                    on_sample(monotonic_ms(), &PadState::default());
                }
            })
            .expect("thread owner-pad");
        OwnerReader { stop, connected, thread: Some(thread) }
    }

    pub fn connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }
}

#[cfg(unix)]
/// Stato attuale del pad chiesto al kernel: tasti (`EVIOCGKEY`) e assi (`EVIOCGABS`).
fn pad_state(file: &File) -> io::Result<PadState> {
    let mut keys = [0u8; KEY_BYTES as usize];
    ioctl_ptr(file, EVIOCGKEY, keys.as_mut_ptr())?;
    let mut s = PadState::default();
    for code in 0x130..=0x13E {
        apply(&mut s, EV_KEY, code, i32::from(keys[code as usize / 8] >> (code % 8) & 1));
    }
    for code in [0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x10, 0x11] {
        let mut abs = [0i32; 6]; // struct input_absinfo: il primo campo è il valore
        ioctl_ptr(file, EVIOCGABS + libc::c_ulong::from(code), abs.as_mut_ptr())?;
        apply(&mut s, EV_ABS, code, abs[0]);
    }
    Ok(s)
}

#[cfg(unix)]
/// Legge fino a errore (`ENODEV` allo scollegamento) o a stop. A `SYN_DROPPED` (coda del kernel piena, eventi persi)
/// lo stato si richiede con `query`: un rilascio perso lascerebbe il tasto premuto per sempre.
fn read_events(
    mut file: File,
    stop: &AtomicBool,
    on_sample: &impl Fn(u64, &PadState),
    query: impl Fn(&File) -> io::Result<PadState>,
) -> io::Result<()> {
    const SIZE: usize = std::mem::size_of::<libc::input_event>();
    let mut state = PadState::default();
    let mut buf = [0u8; SIZE * 64];
    while !stop.load(Ordering::Relaxed) {
        let mut pfd = libc::pollfd { fd: file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: un solo pollfd valido.
        if unsafe { libc::poll(&mut pfd, 1, POLL_MS) } <= 0 {
            continue;
        }
        if pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
            return Err(io::Error::from_raw_os_error(libc::ENODEV));
        }
        let n = file.read(&mut buf)?;
        for chunk in buf[..n].as_chunks::<SIZE>().0 {
            // SAFETY: `chunk` è lungo esattamente un input_event; la lettura non allineata è esplicita.
            let ev: libc::input_event = unsafe { std::ptr::read_unaligned(chunk.as_ptr().cast()) };
            let dropped = (ev.type_, ev.code) == (EV_SYN, SYN_DROPPED);
            if dropped {
                state = query(&file)?;
            }
            if apply(&mut state, ev.type_, ev.code, ev.value) || dropped {
                let t = ev.time.tv_sec as u64 * 1000 + ev.time.tv_usec as u64 / 1000;
                on_sample(t, &state);
            }
            if dropped {
                break; // il resto del blocco è più vecchio dello stato appena letto
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
impl Drop for OwnerReader {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // La ricerca dorme al più `RESCAN`, la lettura al più `POLL_MS`.
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Righe `(t_ms, tipo, codice, valore)` di una cattura di `bench/owner_probe.py`.
    fn tsv(name: &str) -> Vec<(u64, u16, u16, i32)> {
        let path = format!("{}/../../fixtures/owner/{name}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        text.lines()
            .skip(1)
            .map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f[0].parse::<f64>().unwrap() as u64, f[2].parse().unwrap(), f[3].parse().unwrap(), f[4].parse().unwrap())
            })
            .collect()
    }

    /// La sonda non salva i `SYN_REPORT`: ogni riga è un campione.
    fn replay(rows: &[(u64, u16, u16, i32)]) -> Vec<PadState> {
        let mut s = PadState::default();
        rows.iter()
            .map(|&(_, ty, code, v)| {
                apply(&mut s, ty, code, v);
                s
            })
            .collect()
    }

    fn with(buttons: &[Button]) -> PadState {
        let mut s = PadState::default();
        for &b in buttons {
            set(&mut s, b, true);
        }
        s
    }

    #[test]
    fn synthetic_capture_gives_expected_states() {
        let states = replay(&tsv("sintetico-tasti.tsv"));
        let pressed = |i: usize| Button::ALL.into_iter().filter(|b| states[i].pressed(*b)).collect::<Vec<_>>();
        assert_eq!(pressed(0), [Button::X]);
        assert_eq!(states[1], PadState::default());
        assert_eq!(pressed(2), [Button::T], "0x133 del DualSense è △, non □ come sul pad virtuale");
        assert_eq!(pressed(4), [Button::Q], "0x134 del DualSense è □");
        assert_eq!(pressed(6), [Button::R1]);
        assert_eq!(states[8].l2, 255);
        assert_eq!(pressed(10), [Button::UP]);
        assert_eq!(pressed(12), [Button::RT]);
        assert_eq!(states[14].lx, -32768, "0 → int16 saturato");
        assert_eq!(states[16].ly, 127 * 257, "255 → 127 × 257: il massimo positivo resta sotto 32767");
        assert_eq!(*states.last().unwrap(), PadState::default());
    }

    #[test]
    fn real_capture_is_stick_noise_only() {
        let states = replay(&tsv("2026-11-27-bt-stream-aperto.tsv"));
        assert!(states.iter().all(|s| s.buttons == 0 && s.l2 == 0 && s.r2 == 0));
        let max_rx = states.iter().map(|s| s.rx).max().unwrap();
        assert_eq!(max_rx, 5 * 257, "drift 133 al massimo");
        let mut a = Activity::default();
        for (s, (t, ..)) in states.iter().zip(tsv("2026-11-27-bt-stream-aperto.tsv")) {
            assert_eq!(a.sample(t, s), None, "il drift non è attività");
        }
    }

    #[test]
    fn axes_convert_and_saturate() {
        assert_eq!(stick_axis(128), 0);
        assert_eq!(stick_axis(0), i16::MIN);
        assert_eq!(stick_axis(255), 32639);
        assert_eq!(stick_axis(129), 257);
    }

    #[test]
    fn syn_report_closes_a_sample() {
        let mut s = PadState::default();
        assert!(!apply(&mut s, EV_KEY, 0x130, 1));
        assert!(apply(&mut s, EV_SYN, 0, 0));
        assert!(s.pressed(Button::X));
        assert!(!apply(&mut s, EV_KEY, 0x13A, 1), "Create si ignora");
        assert_eq!(s, with(&[Button::X]));
    }

    /// Il kernel ha perso eventi (qui il rilascio di ✕): lo stato si richiede e il resto del blocco, più vecchio, si scarta.
    #[cfg(unix)]
    #[test]
    fn dropped_events_resync_the_state() {
        fn bytes(evs: &[(u16, u16, i32)]) -> Vec<u8> {
            let time = libc::timeval { tv_sec: 1, tv_usec: 0 };
            evs.iter()
                .flat_map(|&(type_, code, value)| {
                    let ev = libc::input_event { time, type_, code, value };
                    // SAFETY: input_event è un POD senza padding, lungo quanto l'array.
                    unsafe { std::mem::transmute::<libc::input_event, [u8; std::mem::size_of::<libc::input_event>()]>(ev) }
                })
                .collect()
        }
        let (reader, mut writer) = io::pipe().unwrap();
        let first = [(EV_KEY, 0x130, 1), (EV_SYN, 0, 0), (EV_SYN, 3, 0), (EV_KEY, 0x133, 1), (EV_SYN, 0, 0)];
        io::Write::write_all(&mut writer, &bytes(&first)).unwrap();
        let (stop, seen) = (AtomicBool::new(false), std::cell::RefCell::new(Vec::new()));
        let on_sample = |_: u64, s: &PadState| {
            seen.borrow_mut().push(*s);
            match seen.borrow().len() {
                2 => io::Write::write_all(&mut &writer, &bytes(&[(EV_KEY, 0x137, 1), (EV_SYN, 0, 0)])).unwrap(),
                3 => stop.store(true, Ordering::Relaxed),
                _ => {}
            }
        };
        let file = File::from(std::os::fd::OwnedFd::from(reader));
        read_events(file, &stop, &on_sample, |_| Ok(with(&[Button::O]))).unwrap();
        assert_eq!(*seen.borrow(), [with(&[Button::X]), with(&[Button::O]), with(&[Button::O, Button::R1])]);
    }

    #[test]
    fn only_the_dualsense_pad_node_is_the_owner() {
        assert!(is_owner_pad(0x054C, 0x0CE6, "DualSense Wireless Controller"));
        assert!(is_owner_pad(0x054C, 0x0DF2, "DualSense Edge Wireless Controller"));
        assert!(!is_owner_pad(0x054C, 0x0CE6, "DualSense Wireless Controller Motion Sensors"));
        assert!(!is_owner_pad(0x054C, 0x0CE6, "DualSense Wireless Controller Touchpad"));
        assert!(!is_owner_pad(0x045E, 0x028E, "Microsoft X-Box 360 pad"), "il pad virtuale di ludusd");
        assert!(!is_owner_pad(0x28DE, 0x11FF, "Steam Virtual Gamepad"));
        assert!(!is_owner_pad(0x05D6, 0x000A, "Eubiq BTS"));
    }

    #[test]
    fn activity_follows_thresholds() {
        let mut a = Activity::default();
        assert_eq!(a.presence(), OwnerPresence::Idle);
        assert_eq!(a.sample(0, &with(&[Button::O])), Some(OwnerPresence::Active));
        assert_eq!(a.sample(10, &PadState::default()), None);
        assert_eq!(a.poll(2999), None);
        assert_eq!(a.poll(3010), Some(OwnerPresence::Idle));

        let trig = |v| PadState { l2: v, ..Default::default() };
        assert_eq!(a.sample(4000, &trig(25)), None, "sotto 0,1");
        assert_eq!(a.sample(4010, &trig(26)), Some(OwnerPresence::Active));
        a.poll(8000);

        let stick = PadState { lx: 20000, ..Default::default() }; // 0,61
        assert_eq!(a.sample(9000, &stick), None, "un solo campione di levetta non basta");
        assert_eq!(a.sample(9010, &stick), Some(OwnerPresence::Active));
        let half = PadState { lx: 16000, ..Default::default() }; // 0,49
        a.poll(13000);
        assert_eq!(a.sample(13010, &half), None);
        assert_eq!(a.sample(13020, &half), None);

        assert_eq!(a.connected(false), Some(OwnerPresence::Absent));
        assert_eq!(a.connected(true), Some(OwnerPresence::Idle));
        assert_eq!(a.connected(true), None);
    }

    #[test]
    fn owner_lan_describes_edges() {
        let none = PadState::default();
        assert_eq!(owner_lan(&none, &with(&[Button::X]), 90).as_deref(), Some("X"));
        assert_eq!(owner_lan(&none, &with(&[Button::X]), 400).as_deref(), Some("X:400"));
        assert_eq!(owner_lan(&none, &with(&[Button::DN]), 60).as_deref(), Some("DN"));
        assert_eq!(owner_lan(&with(&[Button::X]), &with(&[Button::X]), 90), None, "nessun fronte");
        assert_eq!(owner_lan(&none, &PadState { l2: 255, ..none }, 300).as_deref(), Some("L2 1 300"));
        assert_eq!(owner_lan(&none, &PadState { r2: 128, ..none }, 300).as_deref(), Some("R2 0.5 300"));
        assert_eq!(owner_lan(&none, &PadState { lx: 32767, ..none }, 500).as_deref(), Some("L 90 1 500"));
        // 30° a destra della verticale, verso l'alto → 45°.
        assert_eq!(owner_lan(&none, &PadState { rx: 16000, ry: -28000, ..none }, 500).as_deref(), Some("R 45 1 500"));
        assert_eq!(owner_lan(&none, &PadState { ly: 32767, ..none }, 500).as_deref(), Some("L 180 1 500"));
        assert_eq!(owner_lan(&none, &with(&[Button::X, Button::O]), 90).as_deref(), Some("[X; O]"));
    }

    #[test]
    fn owner_lan_text_parses() {
        let none = PadState::default();
        let both = PadState { l2: 200, lx: -32768, ..with(&[Button::T]) };
        for s in [with(&[Button::X]), both, PadState { rx: 30000, ry: 30000, ..none }] {
            for ms in [50, 400] {
                let text = owner_lan(&none, &s, ms).unwrap();
                ludus_proto::lan::parse(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
            }
        }
    }
}
