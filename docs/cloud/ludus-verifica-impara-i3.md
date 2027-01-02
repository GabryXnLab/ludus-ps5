# Verifica di `impara-nemico` prima di installare `ludusd`

Commit provato: `7440bbf` (x86_64, Rust 1.99.0). Esito: **tutto verde, nessuna correzione**.

| Comando | Esito |
|---|---|
| `cargo test --workspace --locked --no-fail-fast` | 621 passati, 0 falliti, 7 ignorati (26 binari) |
| `cargo clippy --no-deps -p ludus-reflex -p ludusd --all-targets --locked -- -D warnings` | pulito |
| `desktop/`: `cargo test -q --locked -p ludus-panel` | 68 passati, 0 falliti |
| `desktop/`: `cargo check -q --locked -p ludus-desktop --tests` | compila |
| `uv run --directory harness ruff check .` | pulito |
| `uv run --directory harness --group ocr pytest -q` (con bubblewrap) | 775 passati, 0 falliti |

Rossi: nessuno. La base di main non è stata misurata: non c'è alcun rosso da attribuire.

Non verificato: `ludusd` dal vivo con lo stream della PS5 su `ludus-pc` (anello, ritagli su disco, ascolto).
Il workspace intero con `-D warnings` non è stato lanciato (richiesta del compito).

## Domande

Nessuna.
