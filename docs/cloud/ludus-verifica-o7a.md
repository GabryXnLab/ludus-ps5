# Verifica di O7a e O3 (`origin/O1`, commit 8af5bac)

Esito: **tutto verde, si può unire a `main`**. Nessuna modifica al codice.

Commit provato: **8af5bac**, non 856092b: un'altra sessione (`ludus-obiettivi-15`) ha chiesto di provare la testa nuova,
che corregge il file di riferimento di `ludus-tour`. 856092b qui non è stato provato.
Base: `origin/main` bfb6f10. A prove finite `main` è a 317a69c (un commit in più, solo `handoff/orchestratore/README.md`):
l'unione non è più un avanzamento semplice, ma `git merge-tree` la dà senza conflitti.
Ambiente: VM cloud x86_64, Rust 1.99.0, Python 3.13.

| Comando | `main` (bfb6f10) | `O1` (8af5bac) |
|---|---|---|
| `cargo test --workspace --locked --no-fail-fast`, radice | 909 verdi, 0 rossi, 11 ignorati | 914 verdi, 0 rossi, 11 ignorati |
| lo stesso in `desktop/` (app compresa) | 143 verdi, 0 rossi | 148 verdi, 0 rossi |
| `uv run --directory harness --group ocr pytest` | 852 verdi, 9 saltati | 854 verdi, 9 saltati |
| `cargo clippy --workspace --all-targets --locked`, radice | 29 avvisi unici | 29 avvisi unici |
| lo stesso in `desktop/` | 12 avvisi unici | 12 avvisi unici |
| `python3 scripts/agent/impostazioni.py` | verde | verde: 63 nella finestra, 13 da portare, 29 gruppi di eccezioni |

- Clippy confrontato per file e messaggio: **nessun avviso nuovo**, e nei file di `git diff origin/main...origin/O1` non ce n'è nessuno.
  Con `-D warnings` fallirebbe per gli avvisi già presenti in `main`.
- `pytest` vuole `--group ocr` (come `verify.sh`): senza, la raccolta si ferma su `numpy` mancante (6 errori).
- Per `desktop/`: `kosmos` aggiunto in sola lettura, `libxkbcommon-dev` e `libxkbcommon-x11-dev` installati nella VM,
  `CARGO_NET_GIT_FETCH_WITH_CLI=true`.

## Non verificato

- I 9 test saltati da `pytest` e gli 11 `#[ignore]` di Rust, uguali nei due commit (`bwrap` e hardware o servizi veri).
- La finestra a schermo (niente catture, come chiesto), `ludus-pc`, PS5.

## Domande

Nessuna.
