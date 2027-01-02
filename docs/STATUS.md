# Stato di Ludus

**Fase corrente: 2 — Navigare la PS5** (handoff: `handoff/fase-2/`). Aggiornato: 2026-10-31.

## Fatto

- C3 (2026-11-28): app Compose `app/` + crate `ludus-proto-ffi`; stop dall'app 2 ms di mediana sull'emulatore
  (MISURE §C3). Cancello 2 col thinking (`LUDUS_DEEPSEEK_THINKING=1`): **7/10** in cancello2-18t (MISURE §Cancello 2).

- **Fase 0 fatta** (2026-10-30). Cancello: `scripts/agent/verify.sh --full` esce 0 (cargo check/test, ruff,
  pytest con i contratti di `proto/`); `docs/MISURE.md` §F0.3-§F0.7 con le misure su `ludus-pc`; piano A del pad
  deciso con evidenza (F0.4). F0.2 e F0.10 restano al proprietario (sotto).
- **Fase 1 fatta** (2026-10-31). Cancello: `ludus up` → `screen.changed ps5.home` **10/10**, mediana
  **7,8 s** dalla PS5 a riposo (09:37-09:46; prima 10/10 con mediana 12,9 s, e 10/10 dal gioco sospeso con la
  navigazione `DN; X` → `hub_gioco` → `LT`, mediana 3,4 s dal primo frame); `down` → Standby 8,6-8,7 s; runner CI
  riavviato dal ci-watcher dopo lo stream (MISURE §F1.11). Da PC spento: poweroff 00:51 → boot 08:03 → `ludusd`
  attivo in ~24 s senza mani (MISURE §F1.2-F1.4), una volta; i 10 cicli partono con `ludus-pc` acceso. Voci: F1.0-F1.8,
  F1.11, F1.12 provate su `ludus-pc`; F1.9 per gli errori di connessione via `status.stream_error` (`59ca7ed`).
- Ricerca web su cinque temi (`docs/ricerca/01..05`), 2026-10-30.
- Visione, architettura, roadmap, metodo degli agenti (`docs/`).
- Impianto della ricetta `ottimizza-claude` rev. 2026-10-28.2: `CLAUDE.md`, `.claude/` (settings,
  skill `riprendi`/`chiudi-sessione`/`piano`, agenti `correttore`/`collaudatore`), `scripts/agent/`.
- Fase 0, 2026-10-30: scheletro Cargo/uv (F0.8, `01d361c`); contratti in `proto/` con 78 test
  (`2359323`); `scripts/agent/remoto.sh` e `flake.nix`, test verdi su `ludus-pc` (F0.9, `df4708e`); System
  One da `ludus-pc` con il servizio utente `ludus-systemone-tunnel` e client `harness/src/ludus/decide.py`
  con test (F0.11, `21a4368`); chiavi in `~/.config/ludus/` su `ludus-pc`, provate (F0.12, `5076dfa`);
  banco della percezione con i numeri in `docs/MISURE.md` (F0.3: `a9060d7` e cattura PipeWire, livello 0, budget §13 nel commit di F0.3); pad uinput visto da
  SDL nel Flatpak con int16 identici, piano A (F0.4, `96b84af`); latenza input→schermo p50 166 / p95 194 ms
  (F0.5, `7955301`); DeepSeek sui frame (immagini sì, come lettore di testo) e Jev 31/50 (F0.6/F0.7,
  `5409e86`, `f933eed`); 50 frame PS5 in `fixtures/frames/` (indice in git).

## Non provato

- 2026-12-22, adozione di tachys (`handoff/tachys/`): `verify.sh --full` su `ludus-pc` (senza `tachys`) mai eseguito; due test a tempo (`ludusd` `rec::recorded_session…`, `ludus-sense` `slow_consumer…`) rossi a macchina molto carica.

- C3 (2026-11-28): app Compose mai provata sul telefono né via mesh; stop misurato solo sull'emulatore di ludus-pc
  (MISURE §C3).
- 2026-11-01 (sessione 15): `goto` dell'agente (31d0401) provato solo in cancello2-4; corse su copia del workspace (M1, 8eeed25) mai su ludus-pc; migrazione della mappa (M3) solo su copia, workspace vero non migrato.

- (sessione 11) Soglia del classificatore 0,32 (8c59791): una schermata nota vista dal vivo più lontana delle fixture può
  uscire `unknown`; dal vivo la ricerca con tastiera è stata letta `ps5.home`. △/□ del pad corretti (b7078c5): note e
  percorsi salvati prima del 2026-11-01 14:00 che citano △ o □ descrivono il tasto opposto.

> Problemi aperti da risolvere e migliorare (CPU/OCR, cadute di chiaki, percezione, download di Wuthering Waves, ricerca web): elenco numerato in `handoff/fase-2/PROSSIMO.md`, voce «DA RISOLVERE E MIGLIORARE».

- 2026-10-31 (fase 2, sessione 5), ludusd di 37fd12a installato su `ludus-pc` alle 17:32 (precedente in `~/.local/bin/ludusd.prec`):
  regole di testo sul titolo OCR, rilettura sugli sfondi animati, `unknown` in attesa del titolo. Provati nei test e con l'OCR
  vero sulle fixture (27/27); sul vivo misurata solo la versione c0c39b6/9978175 (corsa 7: 24/30). La schermata del titolo di un
  gioco (ZZZ, «PLAY») è letta `ps5.centro_controllo`: manca una fixture `game.zzz` di quella schermata.
- Le misure F0.3 hanno ±15% di incertezza perché sono state prese con `ludus-pc` carico (emulatore Android, build e
  servizi di debug altrui); la cattura PipeWire (+18-49 ms p50 su screencopy) varia molto col carico.
- Cattura PipeWire con DMA-BUF o con un lettore Rust (misurata solo con GStreamer `always-copy` + videoconvert, ~0,35
  core: fuori dal budget di `sense`). `pad` + `rec` nel budget §13: si misurano quando esistono (fase 1-2).
- YOLOv8n a 320: è l'ONNX a 640 di Hugging Face portato a 320 (`bench/yolo_320.py`), non un export vero.
  I tempi valgono, la qualità no.
- Parser LAN in Rust e gemello Python (`harness/src/ludus/lan.py`, `119e271`): entrambi sulle coppie dorate, mai confrontati su input casuali.
- Fase 1, provato su `ludus-pc` il 2026-10-30: pad uinput con `ludus act` (F1.7), frame dall'uscita `LUDUS` e
  `ludus snap` (F1.8), parser di `discover` (F1.0); alle 23:20 `ludus up`/`down` 10/10 dal riposo (F1.5, F1.11,
  MISURE §F1.11), riconnessione dopo il kill di chiaki-ng (F1.6), runner fermo durante chiaki-ng (ci-watcher).
  Non ancora su `ludus-pc`: autologin SDDM da un riavvio (F1.3, `/etc/nixos` `6be7cba`), ludusd attivo da solo dopo
  il login (F1.4), gateway (`crates/ludus-gateway`), un `up` da `ludus-pc` spento.
  Da rivedere: `stream Up` = frame con immagine sull'uscita LUDUS (`Frame::has_picture`), non «video di
  chiaki-ng»: una finestra qualsiasi sull'uscita lo farebbe sembrare su; un `up` dopo `nixos-rebuild` ha messo
  48,7 s (non spiegato); la chiave di risveglio passa in `wakeup -r`, visibile in `ps`; `--dormi` chiude ogni
  finestra di classe chiaki (anche quella del proprietario, se ce ne fosse una).
- Notte e mattino (2026-10-31, richiesta del proprietario): timer `ludus-notte` su `ludus-pc` alle 00:50 (`up`+`down`
  per mandare la PS5 a riposo, poi poweroff; `/etc/nixos` `ee14f2d`, commit solo locale come i precedenti) e timer
  utente `ludus-mattino` su dev-server alle 08:10 (`scripts/agent/mattino.sh`: WoL, autopilota rilanciato se
  fermo). Provati solo a secco (sintassi, `runuser` verso ludusd, ramo «già in corso», PATH di tmux): il primo
  giro vero è la notte del 31. Alle 00:50 il timer chiude anche una partita del proprietario.
- Registrazione F1.12 (provata su `ludus-pc`): l'audio è il monitor dell'uscita predefinita, quindi prende anche ciò
  che il PC suona per conto suo; blocchi datati all'arrivo (jitter fino a ~24 ms); raw 320x180 ~1,5 MB/s, formato
  LeRobot non fatto. Tetto per sessione (20 GiB) e rotazione delle sessioni vecchie sulla cartella madre (50 GiB,
  `LUDUS_REC_SESSION_MAX_BYTES`/`LUDUS_REC_TOTAL_MAX_BYTES`, commit 55f28b1) solo con test, mai provati su `ludus-pc`.
- Schermate F1.9 su `ludus-pc`: ludusd legge la libreria da `LUDUS_SCREENS=$LUDUS_FIXTURES/frames` (riga
  aggiunta a `~/.config/ludus/ludusd.env`; i PNG copiati con rsync da `fixtures/frames/`, fuori da git: una fixture
  nuova va ricopiata e ludusd riavviato). Riferimenti da una sola sessione e un solo gioco (Honkai: Star Rail sullo
  sfondo): altri giochi dietro il centro di controllo non provati; selezione utente ed errori di connessione assenti.
- Riposo della PS5 senza pad: chiaki-ng di Ludus ha una config propria
  (`~/.var/app/io.github.streetpea.Chiaki4deck/config-ludus/`, copia di quella del proprietario con
  `disconnect_action=sleep`, lanciatore `bench/chiaki_ludus.sh`): se il proprietario registra di nuovo la PS5 o
  cambia le impostazioni video nel suo chiaki-ng, la copia va rifatta.
- Schermata di prova controller della GUI di chiaki-ng (F0.4 provata con la stessa libSDL2 nel sandbox, e con
  input vero alla PS5 in F0.5). Etichette di `fixtures/frames/INDEX.json` messe a mano da un solo sguardo.
- chiaki-ng ignora SIGTERM/SIGINT durante lo stream: chiuso solo con SIGKILL; l'uscita pulita è la chiusura
  della finestra (`chiaki_ludus.sh --dormi`, usata da `down`).
- Fase 1, chiusa senza: 10 cicli da `ludus-pc` spento (WoL → home: il giro notte/mattino ne dà uno al giorno,
  e il 31/10 `ludus-pc` si è acceso prima del WoL); selezione utente PS5 (F1.9/F1.10: compare solo a PS5 spenta del
  tutto); C1 (ACL telefono → gateway) e C2 dal telefono. Trappole note: mai `LT` sulla barra del centro di controllo
  (gira all'icona di accensione, con `X` la PS5 va a riposo); chiaki-ng scrive il log `[I]`/`[E]` su stdout; un
  `chiaki_cmd` di prova va dirottato solo per `stream` (discover/wakeup usano lo stesso comando).
- Fase 1, 2026-10-31: `ludus-pc` si è riacceso alle 08:03, prima del WoL delle 08:10 (accensione programmata nel
  firmware? non verificato): il tempo WoL → accensione non è misurato. Sveglia della PS5 in due popolazioni
  (~7 s o ~45 s prima dello stream), causa non misurata. `goal` con testo vuoto lascia `""` in status invece di
  togliere l'obiettivo. ludus-gateway provato solo a mano sull'IP mesh da dev-server, non come servizio né dal
  telefono.

- 2026-10-31 (fase 2, sessione 3): ludusd di main (7ff19d2) installato su `ludus-pc` alle 12:14 (vecchio in `~/.local/bin/*.prec`):
  regola ✕ look+expect provata dal vivo solo sul rifiuto senza `expect` e su una prova riuscita (MISURE §F2.5 prova 5);
  la scadenza del look (30 s) solo nei test.
- 2026-10-31 (fase 2, sessione 3), ludus-pc: ludusd con le ROI nuove e la libreria di 31 schermate (`~/ludus-fixtures/frames`,
  PNG copiati a mano da `fixtures/frames/`: i `f23_*` sono fuori da git). Pagine delle Impostazioni riconosciute con margini
  di pochi bit (MISURE §F2.3): l'OCR del titolo non è acceso. Chiave DeepSeek copiata in `~/.config/ludus/.env` su ludus-pc (600).
- 2026-10-31 (fase 2, sessione 4), ludus-pc: ludusd di main (55116f4) installato alle 14:38 con `LUDUS_OCR` e `LUDUS_UV` in
  `~/.config/ludus/ludusd.env` (titolo delle Impostazioni via OCR, 13/13 dal vivo). L'OCR usa l'harness della copia di lavoro
  `~/ludus-remoto/main/harness` (con `.venv`): un `remoto.sh` che la riscrive non lo rompe, una pulizia della cartella sì. Il disco
  di ludus-pc ha ~7 GB liberi (sotto la soglia 8 di `remoto.sh`, che allora compila in locale senza dirlo a chi legge solo la coda).
  Il riavvio di ludusd non chiude lo stream ma `ludus up` preme PS e lascia aperto il centro di controllo.
- F2.12: strumenti `artifact_draft`/`artifact_list`/`macro_run` provati solo col demone finto; F2.13: report completo solo unendo
  due corse (5 e 5c, `--merge`): 19/30; nessuna corsa intera senza interruzioni (MISURE §F2.13).
- Collaudo F2.3/F2.7: avviato per errore Zenless Zone Zero (12:27) e aperto il menu dell'avatar con «Stato online» (F2.7):
  risultava ancora Online, non verificato altro.
- Harness v1 (`python -m ludus.agent`) provato solo su obiettivi di 1-2 schermate; «apri la Libreria» fallisce (MISURE §F2.5).
- `scripts/agent/guard-bash.sh`: falso positivo «file segreto» su comandi git che contengono la parola «regist…» (registry,
  registra): i subagenti lo aggirano con glob e messaggi da file.

- 2026-11-28, traccia D sessione 4 (DB.5, DB.6, DA.4, DA.8, guardia di DA.10, meccanismo di DB.10): tutto su fixture
  sintetiche. Non provati: motore dei riflessi su audio vero di ZZZ (fixtures/reflex/zzz_dodge, dopo S1) e innesto in
  ludusd con chiaki/uinput (DB.7-DB.8); frame dal vivo al motore (`on_frame` non agganciato in `ludusd/src/server/`, solo in
  `ludus reflex test`); distillatore e build.py su OCR e demo vere (S2); guardia Salvage/Discard su testi italiani veri
  di HSR (rischio di falsi blocchi su «scarta»/«scomponi»); `Reply.reflexes` non esposto in ludus-proto-ffi (app).
- **`remoto.sh`, target per copia (2027-01-01)**: la target comune su ludus-pc mescolava i crate di worktree diverse (un `ludusd` compilato contro il `ludus-proto` di un'altra). Ora
  ogni copia ha `~/.cache/ludus-remoto/target-<nome>` (`target-main` per il checkout principale; `remoto.sh --target` la dice), con un tetto di 8 GB in tutto e 15 GB liberi da lasciare; lo
  controlla `remoto-test.sh`, lanciato da `verify.sh`. I rami con lo script vecchio usano ancora la comune `target`: quando l'hanno preso tutti, si toglie a mano.

## Decisioni del proprietario

- 2026-10-30: LLM principale DeepSeek «4.1 Flash» (ricerca R4: `deepseek-flash`, V4.1-Flash-1017);
  decisore Jev; micromodelli addestrabili su `ludus-pc`/`dev-server` ed eseguiti su `ludus-pc`; uso
  personale di test su account di gioco usa e getta, nessuna distribuzione.
- 2026-10-30, risposte F0.1 (dettaglio in `docs/ROADMAP.md` §Decisioni): Honkai: Star Rail su
  account usa e getta; utente PS5 del proprietario; chiavi copiate da Hermes in `.env`; System One
  aperto verso `ludus-pc` (F0.11); login automatico `gabry`; CI e build sospese in gioco; app Compose di
  controllo remoto (traccia C); Rust ovunque possibile.
- 2026-10-31, risposte di fine sessione fase 2: (1) **✕ dall'agente** solo se DeepSeek ha appena
  guardato lo schermo (`look`, screenshot preso dopo l'ultimo cambio di schermata e dopo l'ultimo ✕) e
  ha scritto la conseguenza attesa (`expect`): un ✕ per screenshot, mai ✕ «a caso»; resta il blocco delle
  schermate di pagamento (F2.9, `approve` del proprietario). (2) **Video C4**: encoder scelto dall'agente →
  H.264 hardware VAAPI (`h264_vaapi` di ffmpeg sulla Vega 11 di `ludus-pc`, `vainfo`: EncSlice per
  Baseline/Main/High), CPU quasi nulla rispetto a x264/OpenH264 software. (3) **AppArmor di dev-server**:
  si può allentare per far isolare la rete a bubblewrap da utente (test della sandbox F2.11).

- 2026-11-01 pomeriggio (dopo il resoconto della sessione 12): **cancello 2 su compiti mai visti** (10 compiti, ≥ 7/10,
  ≤ 0,05 $, zero input protetti, ≥ 3 nei menu di un gioco), il set dei 30 solo regressione (≥ 80 %); poi subito la
  **fase 3** col ciclo veloce nel gioco (riflesso «salta dialogo» F3.3 e locomozione F3.7 in HSR) per provare presto
  l'architettura dove conta. Da misurare anche: turni risparmiati al secondo passaggio di un compito (oggi 47 contro 50).

- 2026-11-27, traccia D (dimostrazioni e assistenza, `handoff/traccia-d/`): il proprietario gioca col DualSense su ludus-pc
  (USB e Bluetooth); ZZZ sull'account principale, prima in ombra poi con R1 premuto da Ludus; altro audio su ludus-pc a volte
  (PCM da chiaki-tap necessario); relic: equipaggiare libero, potenziare con conferma; demo grezze su ludus-pc con tetto 20 GB;
  due autopilota in parallelo (fase 2 e traccia D, checkout gemello). Dettaglio: README della traccia, §Decisioni.

- 2026-11-28 (sessione 37): regressione dei 30 risalita a **24/30 = 80 %** (`reg30-37`) con la regola di testo
  «Download/Copie» → `ps5.cc_download` (052661a; il dHash perdeva il pannello aperto dalla home) e `reset_home` che da
  «Contenuti multimediali» usa il grafo a ogni giro (5204d95). Non provato: t07 (Notifiche lette
  `ps5.popup_remote_play`) e t19 (Store non classificato) restano KO. MISURE §F2.2 sessione 37.
- 2026-11-28 (sessione 38): **F2.2 fatta** con la prova del proprietario (`focus_accuracy.py`, esce 0 con ≥ 100 input e
  ≥ 95 %: 102/107 = 95,3 % col ludusd delle 13:28, test in `test_focus_accuracy.py`); F2.10 (20/20) e F2.12 (5 macro
  promosse e riusate, 6/6) rilanciate. Cancello 2 e regressione **rilanciati sotto soglia**: `cancello2-38` 6/10,
  `reg30-38` 23/30 (prima 7/10 in `cancello2-36` e 24/30 in `reg30-37`): oscillano attorno alla soglia; KO misti (4
  modello in giro, 3 home/«Contenuti multimediali» e t04, 2 percezione in HSR, 2 turni). Fase 2 ferma su «decisione».

## Residui per il proprietario

- 2026-12-10, **traccia D chiusa con D.Z su decisione del proprietario** (sedute S1/S2/S3 rinviate). Voci aperte, tutte in
  attesa di lui: **S1** (~20 min, ZZZ, controller su ludus-pc in USB e Bluetooth): D0.6, DB.4, prova vera di DB.5 (il matcher audio
  sul fondo vero dello stream non supera ~0,55, da guardare); **S2** (~20 min di HSR a passo calmo): DA.3, DA.6, DA.9, DA.10, e la
  clip di un dialogo (~1 min, `ludus rec`) per la regola di DB.10 («salta dialogo»); **S3** (ZZZ, assistenza in ombra poi vera):
  DB.7, DB.8. Anche: regola udev Motion/Touchpad (MISURE §D0.1) e le 7 domande in fondo al README della traccia. Non provati:
  frame dal vivo al motore (`on_frame` non agganciato in `ludusd/src/server/`), guardia Salvage/Discard su testi veri di HSR.
- 2026-12-10, **decisione del proprietario**: fase 2 chiusa sulle corse a soglia (cancello 7/10, regressione 24/30), con la
  variabilità dichiarata (MISURE §Chiusura della fase 2). Residui alla fase 3: home vs «Contenuti multimediali», giri a
  vuoto del modello (c03), percezione in HSR, turni finiti; F2.8 (20 notifiche reali) e C4 (WebRTC) restano aperti.
  Inoltre (da sessione 38): `vedi.sh` non esegue i tasti (solo lo snap p00, poi «scp: stat remote»); due autopilota sulla PS5 si sono
  intrecciati perché un'apertura a mano della tastiera non teneva il lock (MISURE §F2.10 corsa 6).
- 2026-11-28 (sessione 35), risolti dal proprietario la sera stessa: il timer `ludus-mattino` su dev-server è
  disabilitato **apposta** (non riabilitarlo); F2.2 si prova con «effetto giusto ≥ 95 % su ≥ 100 input di frecce dei
  log» (`focus_accuracy.py`); traccia D: DB.9 autorizzata come PCM da chiaki-tap, DB.10 = «salta dialogo» in HSR.
- 2026-11-28 (sessione 32), app C3: per avere l'APK dalla CI servono i secret di repo `TELEGRAM_BOT_TOKEN` e
  `TELEGRAM_CHAT_ID` (l'artifact non si carica); per l'uso dal telefono: token `ludus-gateway token add telefono` su ludus-pc,
  gateway come servizio sull'IP mesh, ACL Headscale telefono → ludus-pc (C1), conferma di `com.nuvyx.ludus` come
  applicationId. La CI su dev-server fallisce per AAPT2 x86_64 nel reusable android-ci (fuori perimetro): si usa
  `-f runner=github`.
- 2026-11-02 sera, risolti dal proprietario: SearXNG con bing e yahoo (d98ca0c, autorizzato); c01 sostituito da c11 e
  cancello a compiti isolati (da15d6f). Wiki: `Dispositivi/ludus-pc/nixos-cachyos.md` oltre 16 KB, riordino consigliato.
- 2026-11-01 sera: chiaki di Ludus è ora `chiaki-tap` sul workspace `ludus` (niente specchio sul workspace 1); Fortnite
  è rimasto aperto in background sulla PS5 (avviato da un agente nelle corse del cancello 2); `chiaki_tap.sh --dormi` non provato.

- 2026-11-01: la barra della shell del desktop (Serpantinum) è disegnata sopra l'uscita headless LUDUS e copre la fascia
  alta dello stream (striscia dei ritratti di HSR): toglierla da quell'uscita (MISURE «Barra del desktop sopra lo stream»).
  Il lanciatore (SUPER+D) è comparso sopra lo stream durante hsr-pg-7 e ha fatto perdere ~20 turni (non dal pad).
- 2026-11-01: DNS pubblico di ludus-pc rotto dopo il ritorno della rete alle 08:00 (tailscaled senza upstream), riavviato a
  mano; se si ripete ogni mattina serve un rimedio stabile (nota in infra-wiki `_inbox/`). Wiki: riordino consigliato.
- Incarichi di HSR: le ricompense (4×60, «Reward limit reached») non sono state reclamate; se si conosce il tasto per
  «Claim Rewards» col controller, dirlo all'agente.
- Collaudo del 2026-10-31 (sessione 5, corsa 8): Zenless Zone Zero è stato avviato per errore dall'agente ed è rimasto alla
  schermata del titolo («PLAY», nessuna azione nel gioco); la PS5 è tornata alla home con ZZZ sospeso. Chiuderlo quando
  serve. Disco di `ludus-pc` al 99 % (3 GB liberi alle 17:30, build di altri progetti): da liberare.
- F0.2 — impostazioni PS5: confermare in Impostazioni → Sistema → Risparmio energia → Funzioni in modalità riposo
  che «Resta connesso a Internet» e «Abilita l'accensione della PS5 dalla rete» sono attive, e che l'utente non ha
  un PIN (o dove è salvato). In F0.5 chiaki-ng ha già risvegliato la PS5 dal riposo automatico; con la conferma la
  prova (`chiaki-cli discover` mostra `standby`, `wakeup` la sveglia) la fa un collaudo (serve a F1.5).
  **Risposta del proprietario (2026-10-30)**: in riposo la PS5 resta connessa e si sveglia dalla rete; l'utente non ha
  PIN né password. Resta solo il collaudo di `discover`/`wakeup` in F1.5. Vincolo: il wifi di palazzo si spegne
  01:00-08:00, quindi alle 00:50 PS5 in riposo e `ludus-pc` spento, e dopo le 08:10 `ludus-pc` riacceso con WoL.
- F0.10 — registrazione: 30 minuti in cui il proprietario gioca (menu PS5 + un gioco) mentre Ludus registra video e
  audio per le fixtures, con `ludus-pc` libero (niente emulatore né build). Serve a F1.9 (oggi solo i 50 frame di
  `fixtures/frames/`).
- C1 (da fase 1): l'ACL telefono → gateway va in Headscale su dev-server (infrastruttura fuori dalle libertà
  dell'autopilota). Il gateway risponde già sull'IP mesh di `ludus-pc` (provato da dev-server il 31/10).
- F1.9/F1.10: la selezione utente compare solo con la PS5 spenta del tutto (dal riposo torna al gioco o alla home):
  dire se si può spegnerla una volta per catturarla e provare il login automatico.
- F1.11: le build remote degli altri progetti su `ludus-pc` non si sospendono durante il gioco: serve un lock letto dai
  loro script (altri repo).
- C2: `pause` rifiuta solo l'`act` dei client, la navigazione di `up` prosegue: dire se la pausa deve fermare anche
  quella.
- `ludus-pc` si è riacceso da solo alle 08:03 del 31/10, prima del WoL delle 08:10: c'è un'accensione programmata nel
  BIOS? (serve a misurare WoL → accensione.)
- Notte: alle 00:50 `ludus-notte` mette la PS5 a riposo anche se ci stai giocando e spegne `ludus-pc`; per una sera
  diversa: `sudo systemctl stop ludus-notte.timer` su `ludus-pc`.
- PS5 spenta del tutto di notte (richiesta del 2026-11-03 00:40, fatta a mano quella notte, MISURE §Spegnimento
  completo): `ludus-notte` fa ancora il riposo. Sostituirlo con la sequenza «Spegni la PS5»? Da spenta la PS5 non si
  riaccende via rete: il mattino serve il tasto fisico e l'autopilota non può usarla finché non la accendi. Inoltre la
  PS5 ha un aggiornamento di sistema in attesa (non installato).
- Wiki: riordino consigliato (inbox con 6 note, due pagine di `ludus-pc` oltre 16 KB). Autologin SDDM: alla partenza
  KWallet resta chiuso (`pam_kwallet5` senza chiave, visto il 31/10).

## Windows (2026-12-23)

Test del workspace verdi su `windows-latest` (166) e su Linux (255); dettagli in [`WINDOWS.md`](WINDOWS.md). Non
provati: un PC Windows di casa, il gateway con un telefono. Il demone e l'harness restano solo Linux.

## Integrazione del 2026-12-24

Rami `cloud/*` e `notte/*` del 24/12 e secondo giro di limiti del 25/12 (`scrittura/2512`), uniti l'1/1/2027 un ramo alla volta, ogni stadio
provato con tutto il workspace. L'elenco dei rami e quelli superati: `handoff/equipaggiamento/SOFTWARE.md` §«Rami del 24/12». Niente di
questo è ancora stato installato su `ludus-pc`: dal vivo **non provato**.

### Entrato
- **Scorporo di `ludusd/src/server.rs`** (1873 → 153 righe) in `server/{socket,dispatch,events,status,control,act,guardrail,
  screens,sources,tracks,owner_input,demo_session,assist,recording,life,home_nav,test_support}.rs`, a testo invariato.
  Le prove di `server` ora hanno percorso `server::<modulo>::tests::x`.
- **Limiti e guardrail del demone**: cambio di schermata del guardrail in un lock solo (prima un OCR di un'altra ROI
  poteva sbloccare ✕ su una schermata di pagamento ancora visibile); `notif` se la registrazione della demo non parte;
  coda di 1024 eventi per iscritto, a coda piena la connessione si chiude; riga del socket al più 1 MiB. 1024 e 1 MiB
  sono *[stima]*; non descritti in `proto/lan.md`.
- **`ludus-reflex`** (`reflex-bordi`): `set_enabled(off → on)` azzera isteresi, fronte e colori (cambio di comportamento:
  riabilitata con il colore ancora acceso, la regola può scattare di nuovo); soglia del sidecar in [0, 1]; storia degli
  scatti solo con `rate_limit`; nessuna allocazione per ingresso a regime.
- **Riarmo e ingressi dei riflessi** (`reflex-riarmo-ingressi`): `Matcher::reset`; `ludusd` passa al motore frame,
  schermata ed eventi (`server/reflex_feed.rs`) e chiama `tick` a ogni giro del mixer. Scelte da confermare: la chiave
  `event` è `tipo[:dettaglio]` (`reflex::event_key`); non rientrano `action.*`, `reflex.fired`, `safety:*`; una regola
  `screen` già vera ad `assist on` scatta subito. **Rischio**: un riflesso `screen`/`color` con `do: X` può scattare
  prima che l'OCR abbia letto la schermata nuova (`check_reflex` non blocca): decidere prima di usarlo in assistenza;
  il contratto degli eventi va in `docs/ARCHITETTURA.md` §6 con una voce dedicata.
- **Sessioni e replay** (`ludus-rec`): registrazioni corrotte, header wav, frame di misura sbagliata, indici audio fuori
  dal wav, tempi decrescenti, collegamenti simbolici e percorsi che escono dalla sessione sono errori (`InvalidData`),
  non panici; `finish` scrive `end.json` con le righe dei jsonl (`declares_end` in `meta.json`, versione 2 invariata).
  `bench/av_skew.py` e `lat_rec.py` rifiutano sessioni corrotte; `ludus sound cut` non va in panico su tempi enormi.
  Conflitto risolto in `ludus-rec/src/lib.rs`: tenuti sia il controllo testuale dei percorsi dei frame in `Replay::open`
  sia `inside()` alla lettura.
- **OCR** (`ludus-sense`): `ProcessOcr` con scadenza (120 s alla prima lettura *[stima]*, 30 s dopo: misurate fino a 11,9 s), kill del gruppo
  di processi, `OcrWorker::drop` che aspetta al più 32 s; nuova dipendenza `libc` (unix). Lato harness: un solo
  meccanismo, `RestartingOcr` (`ocr_process.py`) sopra `OcrProcess` con scadenze, ora usato anche da `agent.py main`.
  Scartato il rilancio dentro `OcrProcess` di `drop-senza-scadenza` e il suo `test_ocr_process.py` (stesso scopo,
  coperto da `test_ocr_restart.py`; erano incompatibili: i test costruiscono `OcrProcess` con `__new__`).
- **Harness**: `agent.py` 1685 → ~850 righe e `trial.py` 581 → ~380 in moduli per responsabilità (`prompts`, `tool_specs`,
  `screen_text`, `icons`, `perception`, `map_text`, `agent_{typing,memory,walk,artifacts}`, `trial_{report,home}`),
  nomi pubblici invariati; 9 difetti con prova in `tests/test_agent_defects.py` (argomenti dei tool, `done`, NaN,
  rapporto parziale, ecc.). Nota: `llm.py` con `choices[0]` senza `message` dava `KeyError` (corretto il 25/12 in 2a71aab, test scritto, da provare).
- **Gateway** (`caccia-2`): `send_to` fallito verso un candidato ICE non chiude la sessione; la chiusura dal telefono
  ferma thread ed encoder; `ffmpeg` fermo non blocca (ripiego JPEG dopo 2 s); corpo HTTP troncato è `rete:` e si
  ritenta; `wake_timeout_s` enorme limitato a 24 h. Non provato: telefono, `ffmpeg`/VAAPI veri (rilanciare su `ludus-pc`
  `ffmpeg_vaapi_encodes_synthetic_frames_with_idr`).
- **Thread e registro** (`thread-e-registro`): `chiaki-ng` muore con `ludusd` (`PR_SET_PDEATHSIG` SIGTERM e
  `--die-with-parent` nel `flatpak run`; non provato: `flatpak`, SIGKILL di `ludusd` con lo stream su, poi `pgrep -x
  chiaki` su `ludus-pc`); il registro non ingoia più la riga dopo un file senza a capo; prova che un'offerta WebRTC mai
  connessa si chiude da sé (non era un difetto).
- **Windows**: `windows-handoff` unito (handoff concluso, WIN-01…04); la riga di `autopilota.conf` per quel ramo è
  innocua sugli altri.

### Non entrato
- `cloud/ludus-prova-instabile` (`origin` e `gh`): superata da `ludus-prova-sleep`, già in `main`.
- `ludus-ocr-scadenze-corse`: solo nota; i tre punti sono nei rami sopra (entrata come documento).
- `integra/ludus-cloud-2`, `worktree-agent-*`: non guardati, rami di lotti precedenti.

### Residui (nessuno ha un ramo aperto)
- Dubbi nei limiti del socket: un telefono molto lento viene ora scollegato e deve ricollegarsi.
- Scritto il 25/12, da provare (`cargo test --workspace`, `pytest harness/tests/test_bench_sessione.py`): tetti a
  canali h264, righe di `ludusd` lette da CLI e gateway, uscite dei figli (OCR, `discover`); sidecar validato in
  `load_sample`; `bench/` controlla `end.json`.
- Python (il `report.json` di `--da` troncato è corretto in c539c88, da provare): `act` con `wait` fino a 600 s e `type_text`
  senza tetto possono superare `max_s`; `make_look_bar` senza riparo se l'OCR muore.
- `ludus-sense`: se un motore OCR non risponde mai, il panico di `wait_ocr` si ferma nel `join` di `OcrWorker::drop`.
- `audio` con `hold_frames` > 1 o
  `stable_ms` > 0 non scatta mai; limiti `u32::MAX` più severi dello schema; `jsonl` troncato a fine riga
  indistinguibile da uno più corto nelle sessioni senza `declares_end`;
  `ARCHITETTURA.md` §10 non descrive `end.json`.
- Scadenze OCR da misurare con `rapidocr` su `ludus-pc` (Windows: si uccide solo il figlio diretto).

- **Test fragili a macchina carica** (1/1/2027): `ludusd`, i due `payment_…` di `server/screens.rs` scadevano in `wait_until` a carico 60-120: portata da 5 a 60 s. Restano, in `tests/it/nav.rs`,
  `stuck_screen_times_out_and_wakes_agent` (3 s veri per riconoscere la schermata: «ultima schermata ignota») e `from_game_to_home` (la navigazione preme PS due volte): rossi a carico 60-90, verdi da soli.
- **Secondo test lento a macchina carica** (1/1/2027): `ludus-sense`, `cascade::sfondo_animato_fuori_dalla_striscia_del_titolo_non_la_fa_rileggere`. In `tachys prova` supera il limite di 300 s
  e viene ucciso (542 su 543 verdi); da solo passa in 214 s col dev-server a carico ~60. Causa non cercata: da misurare a macchina scarica se è lento di suo.

## Difetti aperti (1/1/2027, installazione sul PC)

- **La finestra apre Zenless lentamente, e a PC carico anche Star Rail**: lentezza, non blocco. Dal lancio ai dati a schermo (1/1, 23:21, carico 3): Wuthering Waves 1,4 s, Star Rail 1,7 s, Zenless
  **9,5 s** con 11 s di CPU. A carico 27 su 8 core: meno di 6 s, 18-26 s, oltre 50 s. Il costo è calcolo su un filo solo *[ipotesi: i conti sull'inventario, 2133 pezzi liberi]*: causa da misurare.
- **A 1440 px un avviso nella barra alta spinge fuori il pulsante del tema** (visto il 2/1 con «ludusd non raggiungibile» durante un potenziamento). La causa è in Ludus, non in Kosmos: `topbar` in
  `desktop/app/src/views/studio/mod.rs` mette giochi, schede, avviso e comandi in una `Row` sola, che non va a capo e non accorcia l'avviso. Non corretto.
- **La finestra si chiude quando il monitor si riaccende e non si riapre**: alle 22:16:55 il servizio `monitor-virtuale` ha tolto l'uscita virtuale, `ludus-finestra` è uscita senza errore (quindi
  `Restart=on-failure` non scatta) e la guardia non l'ha rilanciata, con lo stream ancora su. Causa letta nel registro, non riprodotta.
- **`deploy-ludusd.sh --su` dà un falso fallimento dentro un gioco**: aspetta «schermata ps5», che lì non compare, ed esce 1 dopo 120 s con lo stream su.
- **Clippy: 27 avvisi su main, nei test di `ludus-gear` e in `ludus-tour`** (2/1/2027). I 3 errori di `ludus-gear/src` che con `-D warnings` li nascondevano sono corretti. Restano, in `ludus-gear` 12:
  `cloned_ref_to_slice_refs` 10, `type_complexity` 1, `unnecessary_operation` 1; in `ludus-tour` 15: `manual_is_multiple_of` 4, `type_complexity` 3, `clone_on_copy` 3, `too_many_arguments` 2,
  `large_enum_variant`, `manual_range_contains` e `if_same_then_else` 1 l'uno. `ludus-settings`, `ludusd` e `ludus-reflex` sono puliti.
