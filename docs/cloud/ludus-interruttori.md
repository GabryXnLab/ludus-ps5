# Interruttori dell'assistenza: compilati e provati

Partenza `e4222cd`; provato `b287d44` (qui sopra c'è solo questo file). `interruttori` intanto è avanzato a `c70c8b4`: l'unione non ha
conflitti e i cinque crate toccati (ludusd, sense, reflex, proto, proto-ffi) danno 297 verdi, 0 rossi. Unione provata, non committata.
## Correzioni
1. **Compilazione** (`145921e`): `set_stream` e `reflex_press` visibili ai test; `ludus assist set` con un'azione sbagliata stampa l'uso ed esce
   con 2 (i due rami avevano tipi diversi); tolto un import.
2. **Difetto vero nel rilevatore di suoni** (`c80fd7b`, `ludus-sense/src/sound.rs`, già su main): nel silenzio digitale la varianza è solo errore di
   arrotondamento ma passava la guardia `1e-12`. Punteggio fino a 3,72 (una correlazione sta in [-1, 1]) e la regola scattava senza suono. Ora sotto
   `FLAT = 1e-3` vale 0, dal vivo e offline, con un test. Un rumore continuo di ±1 su s16 sta sopra (minimo 0,005 con prefisso di 50 ms).
3. **Preparazione dei test** (`b287d44`), nessuna asserzione toccata: le note pure arrivavano a 0,57 con soglia 0,6, ora sono glissandi con
   soglia 0,5 (giusto ≥ 0,70, sbagliato ≤ 0,20); dopo la riaccensione si dà un'immagine, perché il motore nuovo non ne ha viste.
## Esiti
- I quattro crate: prima non compilavano; poi 209 verdi e 4 rossi (tutti in `switches_tests.rs`); ora 213 verdi, 0 rossi.
- `cargo test --workspace --locked --no-fail-fast`: 625 verdi, 0 rossi, 7 ignorati. Base di main (`994742e`): 603, 0, 7.
- clippy con i parametri chiesti, più `-p ludus-sense`: pulito. `ludus-panel`: 68 verdi. `cargo check -p ludus-desktop --tests`: pulito.
- harness: ruff pulito, pytest 776 verdi.

## Prove contrarie (non committate)
- Senza `stop_tracks` in `assist_end`: rosso `switching_off_drops_the_presses_still_to_come` («assist off: restano tasti in attesa»). Il caso
  «interruttore» resta verde perché con l'assist acceso passa da `assist_arm`, che ha il suo `stop_tracks`; `stop` ha il proprio.
- Senza `with`/`without` in `Kit::pick`: rosso `every_combination_presses_only_what_is_on` (scattano `dodge_all` e `dodge_else` insieme).
- Soglia piatta tolta solo dal ramo dal vivo: rosso `digital_silence_scores_zero`.

## Deadlock: nessuno trovato
- Letti tutti i chiamanti. `switches_*` e `status()` partono sempre senza lock in mano (`assist_set` lascia `switches` prima di `status()`).
  `assist_end` e `assist_arm` non prendono `switches`, quindi vanno bene sia sotto quel lock sia da `set_stream`, che `down` chiama tenendo `life`.
- Prova temporanea di 30 s, 12 thread (frame, audio, status, assist_set, stop, assist off, prova, stream, giro, schermate, lista, act) più il
  mixer vero: 324 armature, 133 scatti, nessun thread fermo.

## Limiti visti, non corretti
- `switches_apply` legge regole e wav, e `assist_set` scrive il file, col lock `switches` preso: intanto `switches_frame` ferma il thread dei frame.
- Se lo stream cade mentre un giro sta armando, le regole possono restare armate fino al giro dopo (circa 100 ms).

## Non verificato
- Dal vivo, con i suoni veri e la PS5: `ludus assist set game.zzz dodge on`, poi `ludus status --json`. Il punto 2 cambia solo le finestre piatte.
- aarch64, e `scripts/agent/verify.sh --full` con `scripts/guardia-pubblico.sh` (qui mancano tachys e build-kit).

## Domande
- Il punto 2 tocca un crate fuori dagli interruttori. (a) Tenerlo, consigliata: senza, il test delle otto combinazioni è rosso. (b) Portarlo a parte su main.
