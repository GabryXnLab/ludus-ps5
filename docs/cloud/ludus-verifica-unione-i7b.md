# Verifica dell'unione `schivata-dal-vivo` (I7b)

Provato `3ca7347` (contiene main `f091ef8`): tutto verde, nessuna correzione (sul ramo c'è solo questo file).

## Conti (cloud x86_64)
- `cargo test --workspace --locked --no-fail-fast`: 750 verdi, 0 rossi, 8 ignorati. Base main `f091ef8`: 737, 0, 8.
- clippy su `ludusd`, `ludus-reflex`, `ludus-settings`, comando della richiesta: pulito.
- `desktop/`: `ludus-panel` 75 verdi, 0 rossi; `cargo check -p ludus-desktop --tests` esce 0, con avvisi
  (un import inutilizzato in `panel/src/state.rs`, variabili inutilizzate in tre viste); non confrontati con main.
- harness: ruff pulito; `pytest --group ocr` con bubblewrap: 837 passati.
- `remoto-test.sh` e `verify-test.sh` tutti ok; `impostazioni.py` esce 0 (12 nella finestra, 42 da portare, 15 eccezioni).
- Ambiente: installati `bubblewrap` e `rsync` (senza `rsync` tre casi di `remoto-test.sh` sono rossi).

## Non verificato
- `scripts/agent/verify.sh --full` (con `scripts/guardia-pubblico.sh`): qui mancano tachys e build-kit.
- aarch64: `cargo test --workspace --locked` sul server di sviluppo.
- Installazione di `ludusd` e prova dal vivo: `scripts/agent/deploy-ludusd.sh`, poi `ludus status --json`.

## Domande
- Nessuna sul codice. Prima del push su main conviene far girare `verify.sh --full` sul server di sviluppo (consigliato).
