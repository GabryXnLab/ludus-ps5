# O29 compila e prova (consegna cloud)

Partenza 5aa0133; unito origin/O29 ef8fc10 (due commit); ultimo commit di codice 396d9a1. Compilava già: `cargo check --workspace --tests --locked` e, in `desktop/`, `-p ludus-panel --tests` senza errori.

## Corretto
- `genera_hsr.py` non scriveva `squad` e `builds` (aggiunti a mano nel JSON): rigenerare il profilo li cancellava. Senza, niente squadre (rossa la prova demo di `ludus-panel`, verde su 54f1523) e niente piano di potenziamento in Star Rail. Ora li scrive il generatore; il profilo differisce da 54f1523 solo per i crediti.
- `limits.rs`, solo il gioco finto: `owned()` non restituiva nessuna risorsa del preventivo («le scorte non si leggono»); il pezzo «a metà» era al 12% in Wuthering Waves, e nessun pezzo stava nel residuo del giorno; `offer` andava in panico su un pezzo al massimo. Nessuna asserzione cambiata.
- `aims.rs`: tre avvisi di clippy nuovi (`from_ref`).

## Prove
- Su 5aa0133, `ludus-gear` `it`: 183 verdi, 4 rosse (3 in `limits`, più `single::an_interruption_at_any_press…`, sanata da ef8fc10).
- Ora: `cargo test --locked --workspace --no-fail-fast` 792 verdi, 0 rosse, 8 ignorate; `ludus-panel` 76 verdi.
- `cargo clippy --no-deps -p ludus-gear -p ludus-tour -p ludus-settings --all-targets`: nessun avviso nuovo rispetto a 54f1523. `impostazioni.py`: esce 0.
- Prove `limits`: 9 in 88 s (profilo di sviluppo, 4 vCPU).

## Mutazioni (su tutta `--test it`, poi annullate)
- `raise.rs` di 83d8b9c: rosse `a_lost_press_does_not_count_twice` e `single::an_interruption_at_any_press…`.
- `allows` senza livellamenti: `no_limit_is_ever_passed…` e `the_daily_limit…`. Senza `day`: `the_daily_limit…`. `of_the_day` che ignora `at` assente: `the_daily_limit…`.
- `check` senza `limits.allows`: solo `single::a_cap_too_low_stops_halfway_and_wears_nothing`.

## Non verificato
- Crediti di Star Rail e Zenless a schermo (stima 1,5 per punto esperienza): al primo livellamento vero sulla PS5.
- Guardie del progetto, non lanciate qui: `scripts/agent/verify.sh --full`. Windows e clippy di `desktop/`: non provati.

## Domande
- Con più pezzi, nessuna prova di `limits.rs` cade se `check` perde `limits.allows`. Aggiungerne una con costo a schermo sopra il profilo (consigliato), o basta quella del pezzo singolo?
FINITO
