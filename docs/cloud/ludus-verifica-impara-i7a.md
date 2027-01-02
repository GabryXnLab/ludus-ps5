# Verifica di `impara-nemico` (I7, prima parte)

Provato `e52fe64` (x86_64, rustc 1.99.0). Compila: nessuna correzione al codice, solo questo file.

## Esiti
- `cargo test -p ludusd --locked learned` / `listen` / `clip`: 5, 6 e 13 + 1 verdi, `every_press_of_a_sequence_is_a_fact` compreso.
- Controprova (copia usa e getta: rimesso il ramo `ActionStarted` di `why`, tolto `clip_output` da `tracks.rs`):
  lo stesso test è ROSSO dopo 60 s, `test_support.rs:46: due pressioni`.
- `cargo test --workspace --locked --no-fail-fast`: 629 verdi, 0 rossi, 7 ignorati.
- `uv run --directory harness ruff check .`: pulito; `uv run --directory harness --group ocr pytest -q`: 802 verdi.
- `desktop/`: `cargo test -q --locked -p ludus-panel` 68 verdi; `cargo check -q --locked -p ludus-desktop --tests` riuscito
  (`kosmos` aggiunto in sola lettura per la dipendenza git).
- `cargo clippy --no-deps -p ludus-sense -p ludus-reflex -p ludusd --all-targets`: solo i 3 avvisi vecchi
  `chunks_exact_to_as_chunks` in `sound.rs`. Con `-- -D warnings` esce 101 su quelli e si ferma in `ludus-sense`,
  quindi il giro completo è quello senza `-D`.

## Non verificato
- Dal vivo su `ludus-pc` con la PS5 (riconoscimento del capo in ombra, ritagli dai tasti veri): non provabile qui.

## Domande
Nessuna.
