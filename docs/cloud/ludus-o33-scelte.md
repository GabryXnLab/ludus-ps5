# O5 e O33: `--obiettivo` e `--rapporto` usano gli obiettivi scelti dall'utente

**A, su `69e1949` com'è.** Compila. `cargo test --workspace --locked --no-fail-fast`: 838 verdi, **1 rosso**, 9 ignorati: `swaps::tests::the_aims_are_read_in_one_place`, perché `aim.rs` (codice e prove) costruiva da sé il percorso di `aims.json`.
Corretto con `Files::aims_path` in `swaps.rs`; asserzione intatta. In `desktop/`: `ludus-panel` 79 verdi, `ludus-desktop` 3 verdi, prima e dopo.

**B, cosa è cambiato.** La regola sta in `Choices::aim` (`ludus-gear/src/aims.rs`), chiamata solo da `report::wanted`, che serve sia `judge` sia il rapporto: partenza da `aims.json` o, per chi non c'è, obiettivo ricavato dalla guida; sopra, le scelte.
- `judge` non riceve più l'obiettivo da fuori; `Data` ha due campi in più, `start` e `choices` (aggiunti anche nelle 3 costruzioni di `tests/it/report.rs`, asserzioni intatte).
- `aims.json` assente = nessuna partenza scritta; illeggibile = errore in tutti e due i comandi.
- I set riempiti dalla guida si tolgono se non li ha scelti nessuno: resta la regola del set intero. `Choices::aims`, usata da `--scambi`, non cambia.
- Un minimo tolto sparisce anche dalle soglie «solo indicativo», che altrimenti continuavano a frenare gli scambi consigliati.
- Con `aims.json` presente il rapporto cambia anche senza scelte: prima lo ignorava. È la regola chiesta.

**Conti.** Workspace: 844 verdi, 0 rossi, 9 ignorati; poi una prova in più in `ludus-tour` (lib 43 → 49 in tutto, 6 nuove), rifatta solo su quella lib. Clippy sui tre crate: 31 righe di avviso prima e dopo, nessuno nuovo. `impostazioni.py` verde.
Il testo di confronto (`tests/fixtures/report_without_choices.md`) è quello scritto da `69e1949` sugli stessi dati finti: uguale riga per riga.

**Mutazioni** (11, una per volta, tutte rosse; prove in `aim::tests`): verdetto senza scelte e rapporto senza scelte (`a_minimum_of_the_user_counts…`, `a_minimum_the_user_removed…`), set riempiti dalla guida e set scelti ignorati (`a_whole_set_stays…`), obiettivi rifatti senza scelte (`without_choices…`),
minimi della guida rimessi e minimo di battaglia che resta (`a_minimum_the_user_removed…`), `aims.json` ignorato o illeggibile preso per assente (`written_aims…`), «se possibile» reso obbligatorio (`a_minimum_of_the_user_counts…`), regola del set intero tolta da `judge`: all'inizio non la vedeva nessuna prova, aggiunta `a_whole_set_of_the_guide…`.

**Non verificato.** Dati veri: `ludus-tour wuwa --rapporto`, `ludus-tour hsr --rapporto`, prima e dopo, e `--obiettivo` su un personaggio con un minimo scelto. aarch64: `cargo test --workspace --locked`. `guardia-pubblico.sh`: qui manca build-kit.
## Domande
1. Se l'utente cambia un minimo (non lo toglie) e la guida ne ha uno di battaglia sulla stessa statistica, quello indicativo resta e frena ancora gli scambi consigliati. A) lasciarlo (**fatto, consigliata**: è un'altra informazione); B) toglierlo.
2. Il rapporto usa sempre l'1 % come guadagno minimo per scambio e ignora `min_gain` delle scelte. A) usarlo, con una voce a parte (**consigliata**); B) lasciare così.
3. Il rapporto può consigliare a uno un pezzo che l'utente ha imposto a un altro; `--obiettivo` e `--scambi` no. C'era già, non toccato: farne una voce? (consigliata: sì)
4. Chi ha i set scritti in `aims.json` e ne indossa intero un altro: valgono quelli scritti, come già faceva `--obiettivo`, ora anche nel rapporto. Va bene? (consigliata: sì)

FINITO
