# Verifica di O27 (ramo `origin/O1`, commit 3443b8a)

Esito: **verde**. Nessun difetto di impaginazione nelle catture; corretti solo due avvisi di clippy nei test nuovi.
**Da non unire**: l'ultimo commit (catture in `docs/cloud/o27/`).

## Cosa è cambiato
- `test(gear,panel)`: due avvisi di clippy nati con O27 (`ludus-gear/tests/it/tuning.rs`, `desktop/panel/tests/it/settings.rs`).
  Stesse asserzioni, nessun codice di prodotto toccato.

## Test (x86_64, Rust 1.99.0, `cargo test --workspace --locked --no-fail-fast`)
| Workspace | c144e84 | 3443b8a |
|---|---|---|
| radice | 865 verdi, 0 rossi, 11 ignorati | 876 verdi, 0 rossi, 11 ignorati |
| `desktop/` | 129 verdi, 0 rossi | 134 verdi, 0 rossi |

- Dopo la correzione: `-p ludus-gear` 266 verdi (14 + 252, 4 ignorati), `-p ludus-panel` 130 verdi; avvisi dei due file spariti.
- `cargo clippy --workspace --all-targets --locked` nei due workspace, confronto con c144e84: l'unico nuovo per workspace era
  quello sopra. In `desktop/` sparisce anche un avviso di `ranking.rs`. Gli avvisi vecchi restano (non si usa `-D warnings`: rosso già in main).
- `python3 scripts/agent/impostazioni.py`: verde (44 nella finestra, 23 da portare, 18 gruppi di eccezioni).
- `uv run --directory harness pytest -q` (dopo `uv sync --all-extras --all-groups`): 835 verdi, 9 saltati.

## Catture (demo, Xvfb + Vulkan software, Wuthering Waves salvo `squadre-hsr`)
- `squadre-hsr`, `squadre-consigliate`, `squadre-cambia` (con l'elenco dei sostituti), `squadre-aggiungi` (con l'elenco).
- `classifica-tenuti`: «Tieni comunque» premuto su un pezzo e sezione dei tenuti aperta.
- `imp-studio-avanzate`: vista grande, «Avanzate» aperte (alta 9000 px; il fondo a parte in `imp-studio-fondo`).
- `imp-stretta`, `imp-stretta-fondo`: vista piccola, cima e fondo con «Avanzate» aperte.
Niente testo tagliato né pulsanti fuori posto; gli elenchi chiusi mostrano i «+ nome» e vanno a capo bene a 480 px.

## Non verificato
- Finestra vera con dati veri e salvataggio su disco: `LUDUS_DESKTOP_WINDOW=open cargo run -p ludus-desktop` in `desktop/`.
- `tachys controlla` (qui manca) e `scripts/guardia-pubblico.sh` (manca build-kit): `scripts/agent/verify.sh --full`.
- `ludus-tour` e `ludus-gear` su `ludus-pc` e con la PS5 (etichette sul serio): nessuna prova qui.
- A schermo: le voci avanzate di Honkai e Zenless, il tema chiaro, «Aggiungi squadra» confermato e poi salvato.

## Scartato
- Ritocchi alle minuzie delle «Domande»: non sono impaginazione, e il testo nasce dal formato comune o dal catalogo.
- Barra delle schede a capo a 1440 px («Limiti»): c'era già, ed è la domanda aperta di O26.

## Domande
- «Peso dell'ordine consigliato» dice «1 punti». A) lasciare (consigliata: caso unico, si corregge con le unità al singolare);
  B) unità al singolare quando il valore è 1.
- «Terzo set voluto»: l'etichetta dice 0,3333, la casella 0,33. A) lasciare (consigliata; non ho provato se toccando
  la casella il valore si arrotonda); B) due decimali anche nel valore consigliato.
- «Livello per essere pronto: arma» ha la stessa frase del personaggio («un personaggio non si mette in squadra»). A) lasciare
  (consigliata: è corretta, vale per chi porta quell'arma); B) frase propria per l'arma.
