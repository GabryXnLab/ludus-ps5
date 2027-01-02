# Verify di `impara-nemico` (2027-01-01, cloud x86_64, Rust 1.99.0)

Commit provato: `7fd043a`. Un rosso del ramo, corretto; il resto è verde.

## Esiti
- `cargo test --workspace --locked --no-fail-fast` (su `7fd043a`): 26 gruppi, 613 passati, 0 falliti, 7 ignorati.
- `cargo clippy --no-deps -p ludus-reflex -p ludusd --all-targets -- -D warnings`: **rosso** su `7fd043a`, poi verde.
- `cargo test --locked -p ludusd --no-fail-fast` (dopo la correzione): 148 passati, 0 falliti.
- `desktop/`: `cargo test -q --locked -p ludus-panel`: 68 passati, 0 falliti.
- `desktop/`: `cargo check -q --locked -p ludus-desktop --tests`: verde (`kosmos` aggiunto in sola lettura).
- `uv run --directory harness ruff check .`: «All checks passed!».
- `uv run --directory harness --group ocr pytest -q` (con bubblewrap): 771 passati (Python 3.13.18).

## Rosso e correzione
`error: very complex type used. Consider factoring parts into type definitions` (`clippy::type_complexity`),
due volte: `crates/ludusd/src/clips.rs`, ritorno di `Ring::push` e `Ring::close`.
Corretto con l'alias `type Closed = (Vec<Still>, Vec<(u64, String)>);`: nessun cambio di comportamento, test intatti.
La correzione è solo su questo ramo: va portata su `impara-nemico` prima di installare.

## Non verificato
L'anello e i ritagli con lo stream vero su `ludus-pc` (serve la PS5); installazione con `scripts/agent/deploy-ludusd.sh`.
Base di `main` non misurata a parte: non c'erano rossi da attribuire.

## Domande
Nessuna.
