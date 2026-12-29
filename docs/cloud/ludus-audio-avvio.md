# cloud/ludus-audio-avvio — scadenza nelle attese dell'OCR, prove su `AudioSource::start`

## Base: leggere prima di integrare
La voce descrive lo stato di `cloud/ludus-prova-sleep`, non di `origin/main` (db21c8a): in `main` la prova audio usa
ancora `start`, `FramedOcr` e `wait_ocr` non esistono. Il ramo nasce da `main`, **unisce `cloud/ludus-prova-sleep`** e
ci lavora sopra. Integrare quel ramo prima (o insieme); se viene scartato, questo non si integra così com'è.

## Cosa è cambiato
- `Cascade::wait_ocr(within)`: una scadenza per tutte le letture in volo, panico se manca una risposta. La chiamano
  solo le prove (`ludusd` e il ciclo veloce no). Le prove passano `STUCK` = 30 s.
- `audio.rs`, due prove: `start` legge in un thread proprio e rilancia una sorgente morta; `drop` ferma una sorgente
  ancora viva. Entrambe controllano `chunks()`; blocchi e `drop` si aspettano su canali con limite, senza sleep.
  Il riavvio attende i 500 ms di produzione (`RESTART_DELAY`).

## Difetto, prima rosso
Prova temporanea con una lettura mai risposta e il vecchio `wait_ocr()`: ancora appesa a 120 s (`timeout`, exit 124).
La prova stabile è `una_lettura_senza_risposta_fa_fallire_invece_di_appendere`.

## Esiti (x86_64 cloud)
- Base (`main` + `prova-sleep`), `cargo test --workspace`: 258 verdi, 0 rossi, 6 ignorati. Dopo: 261, 0, 6.
- `cargo clippy --workspace --all-targets -- -D warnings`: verde.
- `scripts/agent/verify.sh`: **rosso** per un controllo che non dipende da questo ramo: nome di una macchina in
  `docs/tests/windows-2026-12-23.md:3`, già in `origin/main`. Non corretto (fuori perimetro): va sistemato a parte.
- Difetti introdotti apposta, tutti presi: `drop` senza `kill`, `drop` senza `stop`, niente riavvio, blocchi non
  contati, lettura OCR contata due volte. La mutazione «senza `stop`» ha scoperto che la prima versione della prova di
  riavvio si appendeva nel `drop`: corretta prima del commit.

## Non verificato
- Windows (le prove nuove usano `sh`, sono `cfg(unix)`), `ludus-pc`, `tachys controlla` (assente qui), PipeWire vero.

## Scartato
- `recv_timeout` dentro `FramedOcr` e `GatedOcr`: il cancello viene chiuso prima che la cascata si distrugga (ordine
  dei campi), e l'attesa dal lato della prova ora ha la scadenza. Un limite nel motore darebbe una risposta spontanea
  che potrebbe far passare una prova difettosa.
- Prova di uno `start` che leggesse in modo sincrono: difetto implausibile, `start` crea il thread e basta.

## Residuo
- Se un motore OCR non risponde **mai** (non un finto col cancello), il panico di `wait_ocr` si ferma poi nel `join`
  di `OcrWorker::drop`. Le prove attuali non hanno un motore così.
