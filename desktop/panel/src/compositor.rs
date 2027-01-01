//! Ciò che si chiede a Hyprland per la vista grande. Una finestra affiancata che si apre toglie lo schermo intero a quella che
//! c'è (`misc:on_focus_under_fullscreen`, predefinito 2), e chiudendosi non glielo ridà; una fluttuante le sta sopra e basta.
//! GPUI non sa chiedere una finestra fluttuante senza genitore, quindi lo dice una regola, nella sessione e non nei file dell'utente.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// L'`app_id` della vista grande: la regola vale solo per lei.
pub const STUDIO: &str = "ludus-vista";

/// Da ripetere a ogni apertura: ricaricare la configurazione di Hyprland toglie la regola, e con lo stesso nome si sostituisce.
/// `runtime` è `XDG_RUNTIME_DIR`. Senza Hyprland non c'è nulla da chiedere.
pub fn float_studio(runtime: &Path) -> Result<(), String> {
    let Some(socket) = socket(runtime) else { return Ok(()) };
    let fail = |e: std::io::Error| format!("{}: {e}", socket.display());
    let mut stream = UnixStream::connect(&socket).map_err(fail)?;
    // Si chiede dal filo della finestra: Hyprland risponde in millisecondi, o si apre lo stesso.
    let wait = Some(Duration::from_millis(300));
    stream.set_read_timeout(wait).and_then(|()| stream.set_write_timeout(wait)).map_err(fail)?;
    // Una scrittura sola: Hyprland legge la richiesta una volta, e `write!` la manderebbe a pezzi.
    let rule = format!(r#"eval hl.window_rule({{ name = "{STUDIO}", match = {{ class = "^{STUDIO}$" }}, float = true, center = true }})"#);
    stream.write_all(rule.as_bytes()).map_err(fail)?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).map_err(fail)?;
    if answer.trim() == "ok" { Ok(()) } else { Err(format!("Hyprland: {}", answer.trim())) }
}

/// La sessione più recente, come in `guardia_stream.py`: il servizio che apre la finestra può non averne il nome nell'ambiente.
fn socket(runtime: &Path) -> Option<PathBuf> {
    let sessions = std::fs::read_dir(runtime.join("hypr")).ok()?.flatten();
    let found = sessions.map(|s| s.path().join(".socket.sock")).filter(|p| p.exists());
    found.max_by_key(|p| p.parent().and_then(|d| d.metadata().ok()?.modified().ok()))
}
