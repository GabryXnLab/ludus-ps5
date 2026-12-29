//! Senza uno schermo GPUI parte lo stesso, non apre nulla e non finisce mai: lo si controlla prima.

use std::ffi::OsString;
use std::os::unix::net::UnixStream;
use std::path::Path;

/// Perché non si può aprire una finestra, date le variabili d'ambiente.
pub fn missing(var: impl Fn(&str) -> Option<OsString>) -> Option<String> {
    let set = |name: &str| var(name).filter(|v| !v.is_empty());
    if set("WAYLAND_SOCKET").is_some() || set("DISPLAY").is_some() {
        return None;
    }
    let Some(name) = set("WAYLAND_DISPLAY") else {
        return Some("nessuno schermo: WAYLAND_DISPLAY e DISPLAY non sono impostate (via ssh: quelle della sessione grafica)".into());
    };
    let socket = Path::new(&set("XDG_RUNTIME_DIR").unwrap_or_default()).join(&name);
    UnixStream::connect(&socket).err().map(|error| format!("nessuno schermo: {} non risponde ({error})", socket.display()))
}
