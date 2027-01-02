# O4 e O5: il verdetto su una richiesta di totale

Partenza `83d8b9c` (ramo O29, che compila da solo: niente preso da `ludus-o29-compila`); finale = il commit di questo file, ultimo codice `8a7362f6`.

**Cosa c'è.** `aim.rs` (verdetto, regola pura `next`), `forecast.rs` (simula la stessa regola), `reach.rs` (limite superiore valido per «impossibile»), `report::judge` (dai
dati salvati al verdetto). `ludus-tour <gioco> --obiettivo <nome> 'crit_rate>=70' ['crit_dmg<=200'…]` non salva niente; `--rapporto` ha una riga di verdetto per ogni obbligatorio.

**Scelte.**
- `reach.rs` a parte perché non è una ricerca sui pezzi: due limiti opposti sulla stessa statistica sono «impossibile» e lo dice.
- `search.rs` taglia anche sulle somme dei minimi: stessa risposta (le prove a forza bruta di prima sono verdi), circa 20 volte meno passi con più minimi.
- Dei pezzi liberi «coi pezzi che hai» conta solo i finiti. Uno di cui non si è letto lo scarto non si potenzia. Un totale calcolato e mai letto è «non certo».
- Il set della guida già intero non si cambia, come nel rapporto. La richiesta sostituisce l'obbligatorio dallo stesso lato; gli altri restano. Con `aims.json` contano i suoi, altrimenti quelli derivati.
- Ciò che inizia con `-` e non è un comando ora è un errore: prima diventava un nome e faceva partire la lettura nel gioco.
- 600 prove invece di 1.000, per stare sotto 1 s: margine fino a ±4 punti, sempre scritto.

**Prove.** `cargo test -p ludus-gear -p ludus-tour --locked --no-fail-fast`:
| | prima | dopo |
|---|---|---|
| gear lib · it | 12 · 183 verdi, 4 rossi | 13 · 212 verdi, gli stessi 4 rossi |
| tour lib · main · it | 38 · 1 · 122 | 42 · 2 · 122 |

Rossi già in `83d8b9c`, non toccati: `limits::{no_limit_is_ever_passed_by_a_single_step, the_daily_limit_counts_the_other_orders_and_slides, without_any_limit_nothing_is_pressed}`, `improve::single::an_interruption_at_any_press_is_resumed_within_the_same_limit`.
`cargo test --workspace --locked --no-fail-fast`: rossi solo quei 4 (il workspace alla partenza non è stato provato). `desktop/`: `cargo check -p ludus-panel --locked` verde.
Clippy `--no-deps -p ludus-gear -p ludus-tour --all-targets`: nessun avviso nei file nuovi (con `-D warnings` è rosso già alla partenza). `impostazioni.py` verde.
**Misure** (MISURE, ultima sezione; inventari finti): completo al più 852 ms; senza simulazione 0-16 ms se bastano i pezzi che ha, 4-56 ms se è impossibile, **fino a 168 ms** altrimenti (obiettivo 50, mancato); memoria al più 24 MB.

**Mutazioni** (21, una per volta, tutte rosse; fra parentesi una prova): pezzo da solo (`the_piece_nothing_can_replace_goes_first`), quota ignorata (`a_cheaper_piece…`), media di ciò che manca e soglia d'arresto
(`a_gap_no_single_piece…`), tetto e numero di pezzi (`the_rule_stays_within_every_limit`), lo sfortunato tiene il turno (`the_unlucky_piece…`), pezzo a metà indossato (`the_spending_is…`), nomi a turno (`two_equal_posts…`),
ordine dei verdetti, peso, set, minimo oltre il massimo (`impossible_says_…`), «già» = «non peggiora» (`already_there`), errore di lettura (`a_value_on_the_edge…`), non finito e non certo (`a_doubt_blocks…`), farm (`a_chance_by_farming…`),
intervallo largo (`a_wide_interval…`), 1 su 10 = mediana (`the_unlucky_case…`), somme troppo strette (`search::it_finds…`). Quattro all'inizio non le vedeva nessuna prova: aggiunte.
## Domande
1. La soglia del 5 % ferma anche a metà strada, e la probabilità scende molto: 25 punti su 5 Echo, 2,5 % con la regola contro 9,8 % senza mai fermarsi, quindi «quasi impossibile». A) tenerla, mostrando accanto il secondo numero (**fatto, consigliata**); B) giudicare sul secondo; C) abbassare la soglia.
2. La disposizione dei set si cerca a piccoli passi: la probabilità è quella della strada trovata, e una migliore può esistere (visto: 10 % contro 28 %). A) lasciare così (**consigliata** finché non decide una spesa); B) simulare le prime tre disposizioni, circa il triplo del tempo.
3. La previsione tratta il limite giornaliero come se si facesse tutto oggi. I giorni sono di O15: va bene fino ad allora? (consigliata: sì)
## Non verificato
- Gli 8 personaggi veri: `for x in 50 70 90; do ludus-tour wuwa --obiettivo <nome> "crit_rate>=$x"; done`; Changli a 90 deve dire «ce l'hai già».
- Quanto si allunga `--rapporto` sui dati veri (un verdetto per obbligatorio, in serie): `time ludus-tour hsr --rapporto`.
- aarch64 (`cargo test --workspace --locked`) e la finestra (`cargo check -p ludus-desktop --locked` in `desktop/`).

FINITO
