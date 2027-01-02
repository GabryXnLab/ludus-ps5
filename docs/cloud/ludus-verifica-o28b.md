# Seconda verifica di O28 (`origin/O1`, commit 9baac00)

Esito: **tutto verde**, coi numeri attesi e nessun avviso di clippy nuovo. Nessuna modifica al codice.
**Da non unire**: l'ultimo commit (catture in `docs/cloud/o28b/`).
Ambiente: VM cloud x86_64, Rust 1.99.0 nella radice e 1.100.1 in `desktop/`.

## Prove

| Comando | `main` (f1bbd56) | `O1` (9baac00) |
|---|---|---|
| `cargo test --workspace --locked --no-fail-fast`, radice | 876 verdi, 0 rossi, 11 ignorati | 887 verdi, 0 rossi, 11 ignorati |
| lo stesso in `desktop/` | 134 verdi, 0 rossi | 137 verdi, 0 rossi |
| `cargo clippy --workspace --all-targets --locked`, radice | 30 avvisi unici | 30 avvisi unici |
| lo stesso in `desktop/` | 12 avvisi unici | 12 avvisi unici |
| `uv run --directory harness pytest -q` | non rifatto qui | 852 verdi, 9 saltati |
| `python3 scripts/agent/impostazioni.py` | non rifatto qui | verde: 61 nella finestra, 13 da portare, 29 gruppi di eccezioni |

- Avvisi di clippy confrontati per file e messaggio (senza riga e colonna): nessuno nuovo, nessuno sparito.
- pytest dopo `uv sync --all-extras --all-groups --directory harness`.
- I test della radice sono partiti insieme a `uv sync` e al primo tentativo su `desktop/`, che si è fermato subito.
- Per `desktop/` sono serviti la dipendenza privata `kosmos` (aggiunta al repo della sessione in sola lettura) e, nella VM,
  `libxkbcommon-dev` e `libxkbcommon-x11-dev` (senza, il collegamento fallisce: è l'ambiente, non il codice).

## Cattura di «Spesa dell'agente»

Demo, Wuthering Waves, vista grande, «Avanzate» aperte, ricerca «spesa dell», Xvfb 1400×1000 con Vulkan software.

- `docs/cloud/o28b/prima.png`: 0,05 $, «Consigliato», intervallo «0,01 – 5 $».
- `docs/cloud/o28b/dopo.png`: dopo un solo «+», 0,06 $, «Scelta tua», con «Ripristina» e «Consigliato: 0,05 $».

Il difetto della prima verifica (da 0,05 a 0,6 con un «+») non c'è più.

## Non verificato

- Finestra con un `ludusd` vero e salvataggio in `settings.json`: in `desktop/`, `LUDUS_DESKTOP_WINDOW=open cargo run -p ludus-desktop`.
- Bitrate del gateway col telefono, `LUDUS_OWNER` e scelta sul controller col DualSense vero: a mano su `ludus-pc`.
- App Android: `scripts/agent/app-gradle.sh <task>`.
- aarch64, `tachys controlla`, `guardia-pubblico.sh`: `scripts/agent/verify.sh --full`.
- Tema chiaro, colonna stretta e voci di Honkai e Zenless a schermo (fuori da questa consegna).

## Scartato

- Rifare pytest su `main`: la prima verifica dava 835 verdi e 9 saltati su f1bbd56, e la consegna chiede solo il numero su `O1`.

## Domande

- Problema visto nella cattura, non toccato: l'etichetta in testa dice «1 scelte tue» (`desktop/app/src/views/settings.rs:177`).
  A) al singolare «1 scelta tua» (consigliata); B) lasciare così.
