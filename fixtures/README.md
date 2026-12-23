# fixtures

Dati per i test senza console. Le immagini e i video stanno fuori da git (`.gitignore`); in git solo gli indici.

- `frames/INDEX.json`: 57 frame 1280×720 (UI di sistema PS5: home, hub dei giochi, libreria, Store, centro di
  controllo, impostazioni; viste di chiaki-ng `chiaki.idle`/`chiaki.connecting`) con la classe della schermata e lo
  sha256. Presi dal collaudo F0.4/F0.5 e da `ludus snap` durante `ludus up` (F1.9, 2026-10-31); copia su
  dev-server in `fixtures/frames/` e su ludus-pc in `/tmp/ludus-collaudo/` (non durevole).
- `unknown/INDEX.json`: schermate che la libreria di `frames/` non conosce e deve dare `unknown` (test
  `schermate_sconosciute_restano_unknown`); oggi la pagina Assignments di Honkai: Star Rail (corsa spazio-3).

Le immagini mancano in un clone: i test di `ludus-sense` che le vogliono lo dichiarano («mancano N fixture su M») e il
resto gira su schermate sintetiche. Dove ci sono: `LUDUS_REQUIRE_FIXTURES=1 cargo test -p ludus-sense` fallisce se ne manca una.
