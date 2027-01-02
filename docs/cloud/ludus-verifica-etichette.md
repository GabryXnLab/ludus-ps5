ROSSO su 753ec54 così com'è. Correzioni: `a8cddcc5` (scelte non dichiarate), `e759251b` (avviso clippy nuovo).

# Prova intera di 753ec54 (base main 3160c26), x86_64 cloud

- `python3 scripts/agent/impostazioni.py`: **rosso** su 753ec54 (`FUTURES`, `hints.json`, `lock_grown`, `prized`), verde su 3160c26 e dopo `a8cddcc5`: due eccezioni, due voci da fare di O27.
- `cargo test --workspace --locked --no-fail-fast` (753ec54): 790 verdi, 0 rossi, 8 ignorati.
- `desktop/`: `ludus-panel` 77 verdi, `ludus-desktop` 3 verdi (con `kosmos_guard`).
- `cargo clippy --no-deps ... --all-targets`, senza `-D`: workspace 33 avvisi su entrambi, desktop 14 su entrambi. Uno nuovo (`sheet.rs`, `unlit` dopo il modulo di test), corretto spostando la funzione; uno di main (`files.rs`, `clone` su `Label`) non c'è più.
- Dopo `e759251b`: `ludus-tour` 164 verdi, `ludus-panel` verde, clippy di `ludus-tour` senza avvisi su `sheet.rs`.
- `harness`: `ruff check` pulito; `pytest -q --group ocr` 841 verdi (753ec54).
- `remoto-test.sh`, `verify-test.sh`: verdi. `guardia-pubblico.sh` (su `a8cddcc5`, `BUILD_KIT_DIR` da un clone di build-kit): nessuna occorrenza.

## Non verificato
- Modelli personali della guardia: `PUBLIC_SYNC_PATTERNS_FILE=<file> scripts/guardia-pubblico.sh`.
- PS5 vera, `ludus-pc`, Windows e gli 8 test ignorati (`cargo test --workspace -- --ignored`, dove c'è ciò che chiedono).

## Domande
Nessuna.

FINITO
