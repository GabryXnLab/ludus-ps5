# Verifica di `impara-nemico` (I7, seconda parte)

Provato `ba97d56` (x86_64, rustc 1.99.0), cioè `cdf7f16` più i documenti. Compila al primo colpo: **nessuna correzione al codice**, solo questo file.

## Esiti
- `cargo test -p ludus-reflex -p ludusd --locked --no-fail-fast`: tutto verde (reflex 19 e 20 + 1 ignorato, ludusd 127 + 50), `learned_tests.rs` compreso.
- `cargo test --workspace --locked --no-fail-fast`: 653 verdi, 0 rossi, 7 ignorati.
- `uv run --directory harness ruff check .`: pulito; `--group ocr pytest -q`: 799 verdi, 9 saltati (`bwrap` assente qui).
- `desktop/`: `cargo test -q --locked -p ludus-panel` 68 verdi; `cargo check -q --locked -p ludus-desktop --tests` riuscito (`kosmos` in sola lettura).
- `cargo clippy --no-deps --all-targets -- -D warnings`: `ludus-reflex` pulito; `ludusd` pulito su `--lib --bins`, **esce 101** sui test (vedi Domande).
  Con in più `-A clippy::chunks-exact-to-as-chunks` passa anche `--all-targets`.

## Prove contrarie (non committate)
- Senza `self.learned_apply(s, now)` in `assist_set` e `switches_poll`: 3 rossi (`a_learned_plan_moves_the_dodges_and_goes_with_its_boss`,
  `an_anchor_without_times_leaves_nothing_to_press`, `parry_keeps_the_gold_and_the_switch_keeps_the_last_word`).
- Senza `let _ = teach(engine, &rules, None);` in `learned_give`: rosso solo `a_plan_refused_by_one_rule_changes_none`.

## Ordine dei lock (riletto)
Rispettato: `learned_apply` gira con `switches` in mano; `clips.learned` è rilasciato subito dopo il clone, `owner` dentro `switches_armed`,
poi solo `reflex`. `clips.taught` usa `try_send`. Nessun percorso trovato che prenda `switches` avendo già `reflex` o `owner`.

## Non verificato
- Dal vivo su `ludus-pc` con la PS5: piano di un capo vero, tempi al tasto, ritardo del giro. Non provabile qui; niente aarch64.

## Domande
1. `clippy -D warnings` su `ludusd` si ferma su `server/switches_tests.rs:53` (`chunks_exact_mut(4)`, riga di `e4222cd5`, precedente a `cdf7f16`):
   fuori perimetro, non toccata. Opzioni: **`as_chunks_mut::<4>()` in una voce a parte (consigliata)**; lasciarlo (i 3 di `sound.rs` restano comunque).
2. Due attese minime vicine al ciclo veloce, lette e non misurate: `switches_frame` aspetta `switches`, e chi lo tiene aspetta `clips.learned`,
   che scrive anche il filo d'ascolto a `nice` 19; l'`eprintln!` di un piano rifiutato avviene con `reflex` in mano.
   Opzioni: **lasciare e misurare dal vivo (consigliata)**; `try_lock` su `clips.learned` e stampa dopo il rilascio.
