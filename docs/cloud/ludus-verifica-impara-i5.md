# Verify di impara-nemico (I1, I3, I5)

Provato: 2eed8a5 più due correzioni (ultimo commit di codice 6fd776d). Toolchain 1.99.0, x86_64.

## Correzioni
- `ludusd` **non compilava**: in `clips.rs` (`heard`) il pattern non copriva `Note::Face` (E0005). Aggiunto.
- clippy `useless_vec` in `face.rs:81`, dentro un test: `&vec![..]` → `&[..]`, stessa asserzione.

## Esiti
- `cargo test --workspace --locked --no-fail-fast`: 623 verdi, 0 rossi, 7 ignorati (dopo la correzione di `face.rs` rifatto `-p ludus-sense`: 80 verdi, 5 ignorati).
- `desktop/`: `cargo test -p ludus-panel` 68 verdi; `cargo check -p ludus-desktop --tests` esce 0.
- `ruff check .` pulito; `pytest -q` (gruppo ocr, con bubblewrap) 790 verdi.
- clippy `-D warnings` (sense, reflex, ludusd): **esce 101** per 3 `chunks_exact_to_as_chunks` in `sound.rs` (righe 289 e 631), presenti anche su `origin/main` 3735fa9: non corretti. Senza `-D` non restano altri avvisi nei tre crate.
- Base dei test di main non misurata: nessun rosso di test da confrontare.

## Non verificato
- `ludusd` sul PC con lo stream vero: `scripts/agent/deploy-ludusd.sh`, poi il dal vivo.
- `origin/impara-nemico` è avanzato (4c7d87a, solo handoff): non unito; all'integrazione servono le due correzioni.

## Domande
- Correggere i 3 avvisi di `sound.rs` su main? Opzioni: `as_chunks` in una voce a parte (consigliata) oppure lasciarli.
