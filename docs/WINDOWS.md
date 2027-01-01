# Ludus su Windows

Stato al 2026-12-23. **Provato** su Windows (`windows-latest` di GitHub): `cargo test --workspace`, 166 superati,
0 falliti, 6 ignorati, e `ludus version` ([`tests/windows.md`](tests/windows.md)). Il resto è «compila»: nessuna
prova con un telefono, una PS5 o un PC Windows di casa.

## Prova su Windows vero (2026-12-23)

Commit 8676917: 166 test verdi su il PC Windows di prova. Ciò che non è elencato in [`tests/windows-2026-12-23.md`](tests/windows-2026-12-23.md) come verde resta non provato; dove dice diversamente il resto di questa pagina, vale il rapporto.

## Cosa vale dove

| Parte | Windows | Nota |
|---|---|---|
| `ludus`: `version`, `reflex test`, `sound cut/scan/tune`, `screen learn <etichetta> <file.png>` | compila, test su Windows | comandi offline su sessioni e immagini |
| `ludus`: gli altri comandi | compila, rispondono «il demone ludusd è solo Linux» | parlano con `ludusd` sul socket Unix locale |
| `ludus-gateway` | compila, test su Windows di token, H.264/WebRTC con sorgenti finte | senza `ludusd` il telefono riceve solo errori: `token add` è l'unica funzione completa |
| `ludus-proto`, `-proto-ffi`, `-sense`, `-reflex`, `-rec`, parte pura di `-pad` | compila, test su Windows | la cattura vera (`wf-recorder`, PipeWire) è Linux |
| `ludusd` | **solo Linux** (il binario lo dice ed esce) | uinput, evdev, socket Unix, gruppi di processi, chiaki-ng con VAAPI |
| `ludus-life` | **solo Linux** (crate vuoto) | supervisione dei processi di chiaki-ng |
| `harness/` (Python) | **solo Linux**, non provato | socket `AF_UNIX` (`daemon.py`), sandbox `bwrap` senza ripiego (`sandbox.py`), `os.killpg` |
| `bridge/chiaki-tap`, `scripts/` | **solo Linux** | patch di chiaki-ng e script bash/Nix |

Differenze su Windows: senza `HOME` si usa `USERPROFILE`; il file dei token del gateway non ha il modo
0600 (contiene solo hash ed eredita i permessi della cartella dell'utente).

Usare il gateway o la CLI da un PC Windows verso un `ludusd` su un'altra macchina richiederebbe un
trasporto di rete al posto del socket Unix: è un cambio di contratto e di sicurezza, non fatto.

## Compilare

```bash
rustup target add x86_64-pc-windows-gnu   # serve anche mingw-w64 (linker)
cargo clippy --target x86_64-pc-windows-gnu --workspace --all-targets -- -D warnings
cargo build --release --target x86_64-pc-windows-gnu -p ludusd --bin ludus
cargo build --release --target x86_64-pc-windows-gnu -p ludus-gateway
```

Non ci sono installazione né aggiornamento per Windows, per scelta: Ludus non è distribuito (uso personale),
il demone resta Linux e la CLI utile su Windows è solo quella offline, che si compila coi comandi sopra.

## Primo controllo (WIN-01), prima delle correzioni

Compilavano: `ludus-proto`, `ludus-proto-ffi`, `ludus-sense`, `ludus-reflex`. Primo errore degli altri:

| Crate | Primo errore |
|---|---|
| `ludus-pad` | `src/owner.rs:7` (`std::os::fd`), `src/uinput.rs:6-7`, `src/owner.rs:229` (`libc::clock_gettime`) |
| `ludus-life` | `src/stream.rs:1` (`std::os::unix`), `:417` (`libc::kill`) |
| `ludus-rec` | gli errori di `ludus-pad` (dipendenza) |
| `ludusd` | gli errori di `ludus-pad` e `ludus-life` (dipendenze) |
| `ludus-gateway` | `src/lib.rs:22` (`tokio::net::UnixStream`), `src/video.rs:4`, `src/tokens.rs:68` |
