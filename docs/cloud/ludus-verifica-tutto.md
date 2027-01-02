# Verify intero di `schivata-dal-vivo`

Provato `f0d20d4`: tutto verde, nessuna correzione al codice (su questo ramo c'è solo questo file).

## Conti
- `cargo test --workspace --locked --no-fail-fast`: 657 verdi, 0 rossi, 8 ignorati. Base main `a3885fa`: 618, 0, 8.
- clippy sui quattro crate, comando della richiesta: pulito.
- `desktop/`: `ludus-panel` 68 verdi, 0 rossi; `cargo check -p ludus-desktop --tests` pulito.
- harness: ruff pulito; pytest con `--group ocr` e bubblewrap: 812 passati.
- Lock dell'ascolto: `clips.rs`, `server/clip_feed.rs` e `listen.rs` non prendono `switches`. In `server/sources.rs`
  `clips.frame`/`audio` partono senza lock in mano (`reflex_frame`, che lo prende, è già tornato); `clip_press` e
  `clip_output` dopo aver lasciato `owner` e `mixer`. Controllo a lettura, senza prova di carico nuova.

## Non verificato
- `scripts/agent/verify.sh --full` (con `scripts/guardia-pubblico.sh`): qui mancano tachys e build-kit.
- aarch64: `cargo test --workspace --locked` sul server di sviluppo.
- Installazione di `ludusd` e prova dal vivo: `scripts/agent/deploy-ludusd.sh`, poi `ludus status --json`.

## Domande
- `schivata-dal-vivo` è avanzato a `bf8ab48` («main unito, da provare»): sopra `f0d20d4` cambia solo
  `handoff/traccia-d/PROSSIMO.md`, quindi i conti valgono anche lì. (a) Portare su main `bf8ab48`, consigliata; (b) `f0d20d4`.
