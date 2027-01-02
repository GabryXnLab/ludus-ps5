# Verifica di O15a (`origin/O1`, commit 565befc)

Esito: **tutto verde, si può unire a `main`**. Nessuna modifica al codice.

Commit provato: **565befc**. Base: `origin/main` e4e37c1, che è antenato di 565befc: l'unione è un avanzamento semplice.
Ambiente: VM cloud x86_64, Rust 1.99.0 (radice) e 1.100.1 (`desktop/`), Python 3.13.18.

| Comando | `main` (e4e37c1) | `O1` (565befc) |
|---|---|---|
| `cargo test --workspace --locked --no-fail-fast`, radice | 914 verdi, 0 rossi, 11 ignorati | 925 verdi, 0 rossi, 11 ignorati |
| lo stesso in `desktop/` (app compresa) | 148 verdi, 0 rossi | 149 verdi, 0 rossi |
| `uv run --directory harness --group ocr pytest` | 854 verdi, 9 saltati | 854 verdi, 9 saltati |
| `cargo clippy --workspace --all-targets --locked`, radice | 29 avvisi unici | 29 avvisi unici |
| lo stesso in `desktop/` | 12 avvisi unici | 12 avvisi unici |
| `python3 scripts/agent/impostazioni.py` | verde | verde: 63 nella finestra, 13 da portare, 29 gruppi di eccezioni |

- Clippy confrontato per file e messaggio: **nessun avviso nuovo** (nessuno sparito), e nei file di
  `git diff origin/main...origin/O1` non ce n'è nessuno. Con `-D warnings` fallirebbe per gli avvisi già presenti in `main`.
- Per `desktop/`: `kosmos` aggiunto in sola lettura, `libxkbcommon-dev` e `libxkbcommon-x11-dev` installati nella VM,
  `CARGO_NET_GIT_FETCH_WITH_CLI=true`.
- Le due corse di `cargo test` e `pytest` sono girate insieme, per ciascun commit, in worktree separati; clippy e impostazioni dopo, in serie.

## Non verificato

- I 9 test saltati da `pytest` e gli 11 `#[ignore]` di Rust, in numero uguale nei due commit (`bwrap` e hardware o servizi veri).
- La finestra a schermo (niente catture), `ludus-pc`, PS5.
- La correttezza delle stime di resa sui dati veri di gioco: qui si sono fatte solo le prove automatiche.

## Scartato

- Nessuna correzione e nessun `-D warnings` come cancello: l'incarico chiede solo prove e il confronto con `main`.

## Domande

Nessuna.
