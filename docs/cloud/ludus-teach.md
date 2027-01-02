# Consegna ludus-teach: `Engine::teach`

- Provato: `ec9a0c0` (rustc 1.99.0, x86_64). Correzioni al codice: nessuna.
- `cargo test -p ludus-reflex --locked`: 38 verdi (19 unità + 19 integrazione, i 3 `taught` compresi), 0 rossi, 1 ignorato già così (`cross::cost_per_frame`, misura).
- Prima, `origin/main` (`3735fa9`), stesso comando: 28 verdi (19 + 9), 0 rossi.
- `cargo clippy --no-deps -p ludus-reflex --all-targets -- -D warnings`: pulito.
- `cargo check -p ludusd --locked --tests`: **rosso**, non corretto (interruttori: `e4222cd`, unito da `c70c8b4`). Anche senza `--tests` il bin `ludus` non compila.
  - `crates/ludusd/src/bin/ludus.rs:41` E0308 «`match` arms have incompatible types» (atteso `ExitCode`, trovato `Result<_, String>`).
  - `crates/ludusd/src/server/switches_tests.rs` E0624, 4 errori: `set_stream` privato (righe 179, 231, 238), `reflex_press` privato (190).
  - avviso: `server/switches.rs:15` import `Priority` non usato.
- Non verificato: prove e clippy di `ludusd` (`cargo test -p ludusd --locked` dopo la correzione); nulla dal vivo.

## Domande
- `Taught::action`: se `signal_ago_ms` supera il secondo tempo, i due tasti finiscono entrambi a +0 e si sovrappongono
  (il controllo «si toccano» vale solo sui tempi dati). Letto nel codice, non provato. Opzioni: **(consigliata)** decidere in I7
  con un test sul mixer; imporre un tempo minimo in `teach`; lasciare così.
