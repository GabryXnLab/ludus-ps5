# Video dimostrativo: scaletta e registrazione

Durata 60-90 s. La registra il proprietario su `ludus-pc` (il PC di casa; il nome vero sta in `.ludus-local.env`,
non tracciato) con la PS5 vera. Stato: **procedura non provata** (serve la PS5; nessun passo è stato eseguito qui).
Cosa mostrare e cosa no: rapporto legale nel diario (articolo in ergon) e `README.md`.

## Scaletta (secondi)

| s | Inquadratura | Cosa si vede | Cosa si dice (testo a schermo) |
|---|---|---|---|
| 0-8 | terminale | `ludus status`: PS5 in standby | «Console in standby. Nessuna API: solo video e audio dello stream.» |
| 8-25 | terminale + stream | `ludus up`: sveglia, connessione, arrivo alla home; contatore | «Da standby alla home: 7,8 s (mediana su 10 cicli).» |
| 25-50 | terminale + stream | **riuscita**: `ludus.agent` con «Apri la pagina della lingua nelle impostazioni di sistema, senza cambiare nulla.» (compito c04); si vede l'osservazione compatta e i tasti | «Osservazione: ~40 token. Costo: ~0,002 $.» |
| 50-72 | terminale + stream | **fallita**: compito c03 («Risparmio energetico»), l'agente si ferma su Impostazioni | «Stesso codice, 7 compiti su 10. Questo è uno dei 3 falliti.» |
| 72-85 | terminale | `ludus down`, poi tabella: latenza p50 166 ms, p95 194 ms; navigazione 7/10 | «Latenza input→schermo 166 ms. Cosa non fa ancora: giocare.» |

Se l'esito di una corsa dal vivo non è quello previsto (l'agente è non deterministico: c04 può fallire, c03 riuscire),
si registrano più prese e si usano le due vere; mai montare una riuscita come se fosse la fallita o viceversa. Dire a
schermo che è un montaggio di prese, se lo è.

## Prima di registrare (sull'host del PC)

1. PS5 accesa o in standby, account di prova (usa e getta), nessun gioco aperto, proprietario non in partita. Controller
   vero non necessario.
2. `systemctl --user is-active ludusd` deve dare `active`; `ludus status` mostra la console. Le chiavi (`.env`,
   `secrets/`) restano fuori campo: non aprire quei file nel terminale ripreso.
3. Nasconde l'host e i percorsi: prompt corto (`PS1='$ '`), cartella `~/ludus-remoto/main`, niente `history`.
4. Un solo uso della PS5 alla volta: i comandi sotto prendono il lock `~/.cache/ludus-ps5.lock`; se un autopilota la
   usa (uscita 75) aspettare.
5. Dichiarare il collaudo: `export LUDUS_COLLAUDO=1`.

## Registrare

Lo schermo: `wf-recorder -f ludus-demo.mp4` (Hyprland, fornito dal sistema) con una finestra del terminale e una
finestra con lo stream. Lo stream della PS5 è la finestra di chiaki-ng sul workspace `ludus`; con `chiaki-tap` quel
workspace non è visibile sul monitor, quindi o si porta la finestra su un workspace visibile per la durata della
ripresa, o si usa `bench/specchio.sh` (richiede l'uscita headless `LUDUS` di `bench/uscita_ludus.sh crea`, oggi non
in uso: **non provato** con la configurazione attuale). In alternativa, la sola traccia dello stream:
`ludus rec ~/demo` e, a fine, `ludus rec-stop` (320×180, 10 fps, troppo bassa per un video: serve solo ai tempi).

```bash
export LUDUS_COLLAUDO=1
ludus status                       # 0-8 s
ludus up                           # 8-25 s: sveglia e connessione (`ludus events` in un secondo terminale mostra «up: home raggiunta»)
cd ~/ludus-remoto/main
uv run --directory harness python -m ludus.agent \
  "Apri la pagina della lingua nelle impostazioni di sistema, senza cambiare nulla." --ocr --max-turns 25 --max-cost 0.05
uv run --directory harness python -m ludus.agent \
  "Apri le impostazioni di Risparmio energetico della PS5, senza cambiare nulla." --ocr --max-turns 25 --max-cost 0.05
ludus down                         # PS5 a riposo
```

Il `--workdir` dell'agente ha un log JSONL (token, latenza, costo per chiamata): un `tail` di quel file mostra i numeri
da citare. Per una corsa completa dei 10 compiti, non da riprendere in diretta: `scripts/agent/cancello.sh <etichetta>`
(registra anche il video in `~/.cache/ludus-agent/<etichetta>-rec/video.mp4`).

## Dopo

- Rivedere il filmato fotogramma per fotogramma per: nome utente PSN, ID, avatar, notifiche di amici, titoli di giochi
  non voluti (la home della PS5 mostra l'attività dell'account). Sfocare o tagliare. I fotogrammi sono di Sony
  e dei publisher: tenere le schermate brevi e di sistema, non di gioco.
- Nessun input a PS5 con il proprietario in partita; nessun acquisto o modifica nel filmato.
- Prima di pubblicare: leggere il rapporto legale (termini PlayStation 10.7, AGPL di chiaki-ng).

## Nota legale (verificata il 2026-12-12 sulle fonti, non è un parere legale)

- **chiaki-ng** è AGPL-3.0 (`COPYING`, GNU AGPL v3; SPDX AGPL-3.0 secondo GitHub). `bridge/chiaki-tap/chiaki_tap.c` è
  copiato dentro l'albero di chiaki-ng e linkato nel suo binario (`default.nix`): è un'opera derivata, quindi se si
  distribuisce il binario o si offre il programma via rete va rilasciata con AGPL-3.0. Pubblicare il sorgente della
  sola patch è compatibile; non lo è metterla sotto una licenza proprietaria o incompatibile. Il resto di Ludus
  comunica con chiaki-ng tramite FIFO e processi separati: non è, per questo solo fatto, coperto dall'AGPL.
- **Termini PlayStation** (versione «April 2026», playstation.com/en-us/legal/psn-terms-of-service): §10.7 «You may not
  use viruses, spyware, or automated methods, such as bots or scripts to interact with Content, or otherwise in
  connection with your Account»; §10.6 vieta di aggirare meccanismi di sicurezza o autenticazione. Remote Play non è
  nominato. Un agente che comanda la console con l'account del proprietario ricade plausibilmente in §10.7: rischio
  di sospensione dell'account, non di illecito penale. Per questo restano l'account usa e getta e la sola PvE.
- **Frame dell'interfaccia PS5**: le immagini (`fixtures/frames/*.png`, 174 file in `fixtures/` in totale) sono
  ignorate da git (`.gitignore`) e non sono mai state in nessun commit: in git ci sono solo gli indici con gli sha256.
  Sono schermate di Sony e di publisher di giochi: non vanno aggiunte a un ramo pubblico. In un video, tenerle brevi.
