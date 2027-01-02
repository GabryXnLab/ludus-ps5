# Verifica di O28 (ramo `origin/O1`, commit 3f7c2bc)

Esito: **da non unire così com'è: la radice non passa `cargo test --workspace`**. Un test di `ludus-gear` non si compila e non l'ho toccato,
come da consegna (riga da cambiare in «Domande»). Il resto è verde, dopo tre correzioni.
**Da non unire**: l'ultimo commit (catture in `docs/cloud/o28/`).

## Cosa è cambiato
- `fix(desktop)`: mancava una graffa in fondo a `views/settings.rs`; la finestra non si compilava.
- `fix(desktop)`: «Cambia» e «Aggiungi voce» erano al centro della scheda; ora a sinistra come gli altri pulsanti.
- `refactor(proto)`: `Reply.settings` è `Option<Box<Settings>>`, per l'unico avviso di clippy nuovo (`large_enum_variant` su
  `ServerLine`). Il JSON è lo stesso; `proto/` e i test non sono toccati.
- `desktop/Cargo.lock` era già completo.

## Test (x86_64, `cargo test --workspace --locked --no-fail-fast`)
| Workspace | f1bbd56 | 3f7c2bc | questo ramo |
|---|---|---|---|
| radice | 876 verdi, 0 rossi, 11 ignorati | non si compila (esce 101) | non si compila, stesso errore |
| radice, con la riga di «Domande» applicata solo in locale | – | – | 887 verdi, 0 rossi, 11 ignorati |
| `desktop/` | 134 verdi, 0 rossi | non si compila (esce 101) | 136 verdi, 0 rossi |

- Errore: `E0004`, `&Kind::Text` non coperto in `crates/ludus-gear/tests/it/tuning.rs:36`. In locale O28 non aveva provato `ludus-gear`.
- `cargo clippy --workspace --all-targets --locked`, confronto con f1bbd56: nessun avviso nuovo né sparito, 30 nella radice (con la
  stessa riga locale, altrimenti si ferma) e 12 in `desktop/`.
- `uv run --directory harness pytest -q` (dopo `uv sync --all-extras --all-groups`): 852 verdi, 9 saltati; su f1bbd56 835 e 9.
- `python3 scripts/agent/impostazioni.py`: verde (61 nella finestra, 13 da portare, 29 gruppi di eccezioni).

## Catture (demo, Wuthering Waves, Xvfb + Vulkan software, «Avanzate» aperte)
- `grande` e `grande-fondo`; `stretta` (cima, prima della correzione di «Cambia», che lì non compare), `stretta-ludusd`, `stretta-fondo`.
  Le voci di ludusd e «Sicurezze» si vedono intere nelle due viste.
- `comandata`: il riquadro «Comanda una variabile d'ambiente» su «Usa le strade già imparate».
- `testo-aperto`, `testo-scritto`, `testo-salvato`: «Indirizzo della PS5» aperto, scritto e salvato (diventa «Scelta tua», con «Ripristina»).
- `difetto-spesa`: «Spesa dell'agente» dopo un solo «+» (sotto).

## Non verificato
- Finestra con un `ludusd` vero e salvataggio in `settings.json`: `LUDUS_DESKTOP_WINDOW=open cargo run -p ludus-desktop` in `desktop/`.
- Bitrate del gateway col telefono, `LUDUS_OWNER` e scelta sul controller con il DualSense vero: su `ludus-pc`.
- aarch64, app Android (`scripts/agent/app-gradle.sh`), `tachys controlla` e `guardia-pubblico.sh`: `scripts/agent/verify.sh --full`.
- Tema chiaro e voci di Honkai e Zenless a schermo.

## Scartato
- Correggere il test di `ludus-gear`: la consegna vieta di toccare un test per renderlo verde.
- Correggere passo e decimali della spesa: è logica, e la regola `number_step` vale per tutte le voci.

## Domande
- Test di `ludus-gear`, `tuning.rs:49`. A) `Kind::Text | Kind::Screen { .. } => unreachable!(),` (consigliata: nessuna voce di testo è
  di un gioco, nessuna asserzione cambia, provata qui); B) dare a `Kind::Text` un valore di prova.
- «Spesa dell'agente» (0,01–5 $, consigliato 0,05): `number_step` in `views/settings.rs` le dà passo 0,5 e un decimale. La casella mostra
  0,1, l'intervallo «0,0 – 5 $» e **un solo «+» porta la spesa da 0,05 a 0,6 $, dodici volte tanto**; ogni valore passa da
  `snap_number`, che arrotonda al decimo, quindi 0,05 si riottiene solo con «Ripristina». A) passo e decimali anche dal minimo: se è
  sotto 0,1, passo 0,01 e due decimali (consigliata); B) passo scritto nel catalogo, voce per voce.
