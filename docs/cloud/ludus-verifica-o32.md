# Verifica di O32 (`origin/O1`, commit 316bdf4)

Esito dei punti 1-3: **tutto verde, si può unire a `main`**. Nessuna modifica al codice.
`origin/main` (b0f9c30) è antenato di 316bdf4: l'unione è un avanzamento semplice.
Ambiente: VM cloud x86_64; radice con Rust 1.99.0, `desktop/` con Rust 1.100.1.

| Comando | `main` (b0f9c30) | `O1` (316bdf4) |
|---|---|---|
| `cargo test --workspace --locked --no-fail-fast`, radice | 899 verdi, 0 rossi, 11 ignorati | 909 verdi, 0 rossi, 11 ignorati |
| lo stesso in `desktop/` (app compresa) | 137 verdi, 0 rossi | 137 verdi, 0 rossi |
| `cargo clippy --workspace --all-targets --locked`, radice | 29 avvisi (file:riga unici) | 29 avvisi |
| lo stesso in `desktop/` | 12 avvisi | 12 avvisi |
| `python3 scripts/agent/impostazioni.py` | verde | verde: 61 nella finestra, 13 da portare, 29 gruppi di eccezioni |

- Clippy confrontato per file e messaggio: **nessun avviso nuovo, nessuno sparito**. Nei file di
  `git diff origin/main...origin/O1` non ce n'è nessuno.
- I 10 test in più sono i sei di `tries::` e quattro di `queue::`; nessun nome di test sparito.
- Per `desktop/`: `kosmos` aggiunto in sola lettura; nella VM `libxkbcommon-dev` e `libxkbcommon-x11-dev`.
- Radice e `desktop/` compilati uno dopo l'altro, non insieme (un solo processo cargo alla volta).

## Non verificato

- La finestra aperta a schermo (il «da fare» del piano di farm che segue il consiglio): qui solo compilazione e test,
  e la voce non chiede catture.
- Nulla su `ludus-pc` o sulla PS5; `verify.sh` e `tachys` non lanciati.

## Domande

Nessuna.
