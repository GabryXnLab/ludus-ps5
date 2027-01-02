# Verifica dell'unione I7
Provato: commit 5b931f5 (x86_64, cloud). Esito: tutto verde, nessuna correzione al codice.

| Comando | Esito |
|---|---|
| `cargo test --workspace --locked --no-fail-fast` | 749 verdi, 0 rossi, 8 ignorati |
| `cargo clippy --no-deps -p ludusd -p ludus-reflex -p ludus-settings --all-targets -- -D warnings` | pulito |
| `desktop/`: `cargo test -q --locked -p ludus-panel` | 75 verdi |
| `desktop/`: `cargo check -q --locked -p ludus-desktop --tests` | passa, con avvisi di import e variabili non usati (non confrontati con main) |
| `uv run --directory harness ruff check .` | pulito |
| `uv run --directory harness --group ocr pytest -q` | 823 verdi |
| `scripts/agent/remoto-test.sh` | 10 ok (al primo giro 2 ROTTO: nella VM mancava `rsync`; installato e rilanciato) |
| `scripts/agent/verify-test.sh` | esce 0 |
| `python3 scripts/agent/impostazioni.py` | esce 0 (12 nella finestra, 42 da portare, 15 gruppi di eccezioni) |

## Non verificato
- Test ignorati: `cargo test --workspace --locked -- --ignored` (dove ci sono i loro requisiti).
- Prova dal vivo su PS5 e PC di casa: non rientra in questa verifica.
- Guardia dei file pubblici (manca build-kit nella VM): `bash scripts/guardia-pubblico.sh`.

## Domande
Nessuna.
