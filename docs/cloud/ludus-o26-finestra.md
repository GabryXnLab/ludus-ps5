# O26 · finestra: pagina «Impostazioni» e limiti a tre stati

I due commit di Antigravity compilavano già (`cargo check --locked` verde, 3 avvisi che main ha già); `Cargo.lock` scritto a mano è accettato. L'aspetto è il suo.
**Da non unire**: il commit delle catture `docs/cloud/o26/` (10 PNG, 0,5 MB). Il resto si unisce tutto.

## Difetti corretti (prova in `desktop/panel/tests/it`, salvo «a schermo»)
- Scrittura fallita al rilascio: restava in vigore il valore non salvato → `a_dragged_limit_is_written_on_release_or_goes_back`, `a_dragged_setting_…`
- Cambio di gioco col cursore in mano: il valore finiva sul gioco nuovo → `another_game_opened_while_dragging_is_not_touched`. Lo stesso per l'aggiunta a un elenco e i numeri scritti a metà: corretti in `studio.rs` e negli id, senza prova.
- «Con limite» o «Imposta numero» ripremuto azzerava il numero, e svuotare il campo per riscriverlo toglieva il limite: corretti nella grafica, senza prova. Il primo numero non è mai 0 → `a_first_number_is_sensible_and_allowed`, `a_new_cap_starts_from_whole_pieces_…`
- Conferma e corsa tacevano le risorse non dichiarate, o le dicevano «senza tetto» → `the_confirmation_says_the_three_states`, `the_run_says_what_it_does_not_spend`
- Il massimo annunciato superava il tetto delle 24 ore, che in «Prima» non compariva → la stessa prova della conferma
- Valore rifiutato: testo falso sul valore usato e nessun «Ripristina» → `a_refused_value_says_what_is_used_and_can_be_reset`
- `settings.json` di tutto Ludus illeggibile: mai detto → `an_unreadable_file_of_all_ludus_is_said_when_a_game_opens`
- Schermata sconosciuta nel catalogo = pulsante morto → `every_screen_of_the_catalog_exists`
- A 480 px il pulsante di «Avanzate» finiva fuori (non si apriva) e «Sintonizzatori 3/4 stelle» erano troncati uguali → a schermo
- Migliaia senza punto in «Migliora», occhiello tagliato in «Limiti» → a schermo. Tolto codice doppio (`set_day_levelings`, set/reset).
- Prove di cose già giuste: limiti illeggibili col cursore, energia in bozza scartata, nessuna voce nominata nella grafica (`app/tests/it`).

## Testi del costo cambiati in `views/improve`
- Prima: «Senza limite: …» (era «Senza tetto»); «Non dichiarate, non le spende: …»; riga sul tetto delle 24 ore; pezzi esclusi: «dichiara le risorse non dichiarate, o alza un cursore».
- Conferma: «X: non dichiarata nei limiti, non la spende. I pezzi che la costano restano fuori.»; «nessun limite, ma questo giro non la spende»; «al più N nelle ultime 24 ore».
- Corsa: «N · nessun limite», «non dichiarata · non la spende», «N · non dichiarata»; barra solo con un tetto.

## Esiti
| Comando | Prima | Dopo |
|---|---|---|
| `cargo test --locked --no-fail-fast` in desktop/ | main 82, O26 105 | 118 verdi, 0 rossi |
| `cargo test --workspace --locked --no-fail-fast` | main non misurato | 854 verdi, 0 rossi, 9 ignorati (crates/ non toccato da qui) |
| clippy `--all-targets` in desktop/ | avvisi di main: panel 8+3, app 3 | 7+3 e 3: nessuno nuovo (con `-D warnings` è rosso anche main) |
| `impostazioni.py` · pytest harness · `guardia-pubblico.sh` | – | verde · 844 verdi · nessuna occorrenza |

Visti a schermo (Xvfb, Vulkan software, dati finti): gli stati nuovi di `catture-finestra.sh`, più, col mouse simulato, cursore trascinato, «Con limite», conferma aperta; cinque voci finte avanzate (interruttore, numero, vuoto, scelta, elenco) a 480 px.

## Non provato
- Finestra vera con dati veri e file non scrivibile: `LUDUS_DESKTOP_WINDOW=open cargo run -p ludus-desktop`. A schermo non ho visto: limiti illeggibili, tetto 24 ore su risorsa non dichiarata, elenco in Studio.

## Domande
- «Avanzate» oggi è vuota: il catalogo non ha voci avanzate. Resta visibile senza pulsante (consigliato) o si nasconde?
- In Studio a 1440 px «Limiti» va a capo nella barra: si legge, non l'ho ridisegnata. Va bene (consigliato) o si accorciano i nomi?
FINITO
