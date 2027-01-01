use std::io::{Read, Write};
use std::os::unix::net::UnixListener;

use ludus_panel::compositor::float_studio;

/// Un Hyprland finto: riferisce la richiesta e risponde `answer`.
fn fake(runtime: &std::path::Path, answer: &'static str) -> std::thread::JoinHandle<String> {
    let session = runtime.join("hypr/abc_1");
    std::fs::create_dir_all(&session).unwrap();
    let listener = UnixListener::bind(session.join(".socket.sock")).unwrap();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let n = stream.read(&mut request).unwrap();
        stream.write_all(answer.as_bytes()).unwrap();
        String::from_utf8_lossy(&request[..n]).into_owned()
    })
}

#[test]
fn the_large_view_is_asked_to_float_so_the_stream_stays_full_screen() {
    let dir = tempfile::tempdir().unwrap();
    let hyprland = fake(dir.path(), "ok");
    assert_eq!(float_studio(dir.path()), Ok(()));
    let rule = r#"eval hl.window_rule({ name = "ludus-vista", match = { class = "^ludus-vista$" }, float = true, center = true })"#;
    assert_eq!(hyprland.join().unwrap(), rule);
}

#[test]
fn a_refusal_is_said_and_another_compositor_is_not_an_error() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(float_studio(dir.path()), Ok(()), "nessun Hyprland");
    let hyprland = fake(dir.path(), "eval is only supported with the lua config manager");
    assert_eq!(float_studio(dir.path()), Err("Hyprland: eval is only supported with the lua config manager".into()));
    hyprland.join().unwrap();
}
