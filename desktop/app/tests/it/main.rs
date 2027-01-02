use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Le viste usano solo token e primitive di Kosmos; i conteggi non salgono.
#[test]
fn kosmos_guard() {
    kosmos::guard::Guard::new(env!("CARGO_MANIFEST_DIR")).views(["src/views"]).ratchet("tests/kosmos_guard.toml").check();
}

/// `cx.open_window` di GPUI non registra lo stato dei componenti: la finestra si apre e si chiude da sola alla prima conferma.
#[test]
fn windows_open_with_the_state_of_the_components() {
    let mut folders = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    let mut read = 0;
    while let Some(folder) = folders.pop() {
        for path in std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(!text.contains("cx.open_window("), "{}: usare gpui_kit::open_window", path.display());
            read += 1;
        }
    }
    assert!(read > 5);
}

/// La pagina «Impostazioni» nasce dal catalogo: una voce nominata nella grafica vorrebbe codice nuovo per ogni voce nuova. Che una voce
/// mai vista compaia e funzioni lo prova `a_new_entry_of_any_kind_shows_up_and_works_without_more_code`, nel pannello.
#[test]
fn no_setting_is_named_in_the_views() {
    let page = include_str!("../../src/views/settings.rs");
    let sources = [page, include_str!("../../src/views/limits.rs"), include_str!("../../src/shell.rs"), include_str!("../../src/studio.rs")];
    for setting in ludus_settings::catalog() {
        assert!(sources.iter().all(|s| !s.contains(&format!("\"{}\"", setting.id))), "{}", setting.id);
        assert!(!page.contains(&setting.name), "«{}» è scritta a mano nella pagina", setting.name);
    }
}

/// Restava appesa: GPUI senza schermo parte e non finisce.
#[test]
fn without_a_display_it_says_so_and_ends() {
    let dir = env!("CARGO_MANIFEST_DIR");
    for wayland in [None, Some("assente")] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ludus-desktop"));
        command.arg("--demo").env_remove("DISPLAY").env_remove("WAYLAND_SOCKET").env_remove("WAYLAND_DISPLAY");
        command.env("XDG_RUNTIME_DIR", dir).env("XDG_DATA_HOME", dir).stderr(Stdio::piped());
        if let Some(name) = wayland {
            command.env("WAYLAND_DISPLAY", name);
        }
        let mut child = command.spawn().unwrap();
        let start = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() > Duration::from_secs(20) {
                child.kill().unwrap();
                panic!("resta appesa (WAYLAND_DISPLAY: {wayland:?})");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let output = child.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{said}");
        assert!(said.contains("nessuno schermo"), "{said}");
    }
}
