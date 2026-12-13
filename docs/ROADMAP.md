# Roadmap di Ludus

> Il **quando**. Le tre macrofasi del proprietario sono le fasi **1, 2, 3**; la fase **0** prepara il
> terreno, le fasi **4-6** sono il futuro già previsto dall'architettura. Ogni microfase ha un id
> (`F2.4`), cosa produce, il **criterio di fine verificabile** e chi la fa (vedi
> [`WORKFLOW-AGENTI.md`](WORKFLOW-AGENTI.md): nucleo = agente principale, contorno = subagente).
> Si passa alla fase dopo solo con il **cancello** della fase chiuso. Lo stato vivo delle voci sta in
> `handoff/<fase>/voci.json`, non qui: questo documento si cambia quando cambia il piano.

## Mappa

| Fase | Obiettivo | Cancello d'uscita (misura) |
|---|---|---|
| 0 | Fondamenta: misure, contratti, scheletro, toolchain | 6 misure sul PC registrate; `verify.sh --full` verde; contratti in `proto/` |
| 1 | Accendere PC, avviare chiaki-ng, entrare nella PS5 | da PC spento a home PS5 «vista» da Ludus senza mani, 10 volte su 10 |
| 2 | Navigare sistema, impostazioni, store, notifiche | 30 compiti di navigazione dal set di prova, ≥ 90 % riusciti, ≤ 0,05 $ per compito |
| 3 | Aprire/chiudere giochi, azioni semplici | Honkai: Star Rail: avvio, salto filmati e dialoghi, menu, camminata a un punto, interazione, un combattimento a turni: ≥ 80 % |
| 4 | Autoestensione matura | ≥ 20 artefatti creati dall'agente promossi e riusati in sessioni successive |
| 5 | Micromodelli e levette | locomozione appresa che batte il controllore classico sul set di percorsi |
| 6 | Giochi complessi e azioni simultanee | sequenze di combattimento semplice con movimento + camera + tasti in parallelo |

---

## Fase 0 — Fondamenta

Obiettivo: non costruire su stime. Le ricerche lasciano ~15 numeri *[stima]*: si misurano qui.

| Id | Voce | Criterio di fine | Chi |
|---|---|---|---|
| F0.1 | Decisioni aperte del proprietario chiuse (§Domande in fondo) | risposte annotate in `docs/STATUS.md` | proprietario |
| F0.2 | Impostazioni PS5: Remote Play attivo, «resta connesso a Internet» e «accendi da rete» in riposo, utente senza PIN o PIN noto a Ludus | `cli discover` mostra `standby` con la PS5 a riposo e `wakeup` la sveglia | proprietario + principale |
| F0.3 | Banco di misura su `ludus-pc` (`bench/`): matchTemplate su ROI 200×120, RapidOCR su ROI 400×60, YOLO-n 320 ONNX, MobileCLIP-S0, decode VAAPI con carico CPU, latenza cattura PipeWire ([R2] §Implicazioni 17) | tabella in `docs/MISURE.md` con p50/p95 e CPU; le *[stima]* di ARCHITETTURA §5.2 e §13 sostituite | subagente sonnet (script) + principale (lettura) |
| F0.4 | Prova del gamepad uinput dentro il Flatpak: SDL vede l'hotplug? i valori int16 arrivano? | script `bench/pad_probe` che muove la levetta e chiaki-ng la mostra nel suo test controller; esito in `MISURE.md` | principale (decide piano A/B) |
| F0.5 | Latenza input→schermo: pad uinput preme ✕ su un menu PS5, timestamp del primo frame cambiato | p50/p95 in `MISURE.md` (attesa ~40-100 ms, da confermare) | principale |
| F0.6 | DeepSeek V4.1 Flash: token reali per immagine, qualità di lettura su 20 frame PS5 a 512×288, tool strict con thinking, cache del prefisso ([R4] §Implicazioni 17) | report in `MISURE.md`; decisione «immagini a DeepSeek sì/no» | subagente sonnet |
| F0.7 | Jev su frame PS5: accuratezza di `choice` su 50 frame etichettati a mano (schermata), latenza da `ludus-pc` | accuratezza e p95 in `MISURE.md` | subagente sonnet |
| F0.8 | Scheletro del repo: workspace Cargo (`crates/ludus-proto`, `ludus-pad`, `ludus-sense`, `ludus-reflex`, `ludus-rec`, `ludusd`), progetto uv `harness/`, `proto/` con JSON Schema di LAN, eventi, osservazione, regole, artefatti | `cargo check` e `uv run pytest` verdi; schemi validano gli esempi di ARCHITETTURA | principale (contratti) + subagente (scaffolding) |
| F0.9 | Toolchain di sviluppo: `scripts/agent/remoto.sh` (modello Athena) per compilare e provare su `ludus-pc`; `flake.nix` con devShell; `verify.sh` col blocco Rust/Python reale | `remoto.sh -- cargo test` gira su `ludus-pc` e torna l'esito | subagente sonnet |
| F0.11 | System One raggiungibile da `ludus-pc`: bind del router/System One sull'IP mesh o su `wg-home` con chiave, regola di firewall, client con ripiego su Jev — leggere prima `PORTE.md` e `AI_LOCALE.md` della wiki, aggiornarla dopo | `curl` da `ludus-pc` a `/v1/systemone` risponde; wiki aggiornata | principale (infrastruttura) |
| F0.12 | Chiavi su `ludus-pc`: `.env` di Ludus copiato in `~/.config/ludus/` (600), mai nei log | client di prova da `ludus-pc` chiama DeepSeek e Jev | principale |
| F0.10 | Fixtures: 30 min di registrazione manuale (video+audio) di menu PS5 e di un gioco, per i test senza console | `fixtures/` (fuori git se grande; indice in git) | proprietario gioca, principale registra |

**Cancello 0**: `MISURE.md` completo, piano A o B del pad deciso con evidenza, scheletro verde.

---

## Fase 1 — Accendere, avviare, connettersi (macrofase 1)

Obiettivo: un comando, `ludus up`, porta da tutto spento alla home della PS5 vista da Ludus; `ludus
down` rimette tutto a riposo.

| Id | Voce | Criterio di fine |
|---|---|---|
| F1.1 | `ludus-proto`: tipi di comandi/eventi, socket JSON Lines, CLI `ludus status` | test di serializzazione andata/ritorno; `ludus status` risponde con `ludusd` vivo |
| F1.2 | `life`: WoL del PC (da `dev-server` via router, rispettando la finestra 08:00-01:00) e attesa di `ssh ludus-pc` | da PC spento a `ludusd` attivo, misurato |
| F1.3 | Sessione grafica senza login a mano (greetd `initial_session` → Hyprland) in `/etc/nixos`; **wiki aggiornata** | riavvio di `ludus-pc` → Hyprland attivo senza tastiera |
| F1.4 | `ludusd` come servizio utente systemd, con permessi `/dev/uinput` (regola udev o gruppo `input` dichiarati in NixOS) | `systemctl --user status ludusd` attivo dopo il login automatico |
| F1.5 | Console: `discover`/`wakeup` con chiave da `secrets/`, stato `ready/standby/assente` come evento | PS5 a riposo → `ready` in < 30 s, 10/10 |
| F1.6 | Stream: avvio di chiaki-ng con le opzioni CLI, sorveglianza (processo + frame), riconnessione con backoff | caduta simulata (kill di chiaki-ng) → stream di nuovo attivo da solo |
| F1.7 | `pad` v1: gamepad uinput, mixer a tracce 125 Hz, priorità, sicurezza minima (tetto input/s, `ludus stop`), LAN per tasti/croce/grilletti | test unitari del mixer; da CLI `ludus act "X"` preme ✕ sulla PS5 (collaudatore) |
| F1.8 | `sense` v0: sorgente PipeWire (finestra chiaki-ng) + monitor audio, anello di frame, `ludus snap` | screenshot dalla CLI; fps e latenza misurati |
| F1.9 | Riconoscimento delle schermate d'ingresso: selezione utente, PIN, home, «console in standby», errori di connessione (dHash + template) | 5 schermate riconosciute sulle fixtures con ≥ 0,95 di precisione |
| F1.10 | Login utente PS5 automatico (selezione profilo, PIN dal file segreti se presente) | dalla schermata utenti alla home senza intervento |
| F1.11 | `ludus up` / `ludus down` (riposo PS5 dal menu energia, chiusura chiaki-ng, riavvio del runner CI) + modalità gioco che sospende runner e build remote | 10 cicli completi su 10, tempi registrati |
| F1.12 | Registrazione v0 (`rec`): video ridotto + audio + log degli input con un orologio | una sessione si riapre in un replay sincronizzato |

**Cancello 1**: `ludus up` da PC spento → evento `screen=ps5.home` 10/10, tempo mediano annotato;
`ludus down` lascia PS5 in riposo e `ludus-pc` col runner riattivato.

---

## Fase 2 — Navigare la PS5 (macrofase 2)

Obiettivo: l'agente va dove gli si chiede nel sistema della PS5 (impostazioni, libreria, store,
notifiche, centro di controllo, download) leggendo lo schermo, con osservazioni da poche decine di
token.

| Id | Voce | Criterio di fine |
|---|---|---|
| F2.1 | Percezione v1: cascata livelli 0-2 (diff, dHash, template, colore, OCR su ROI in thread), budget misurato | ciclo a 30 Hz entro il budget di `MISURE.md` |
| F2.2 | Rilevatore del **focus** (riquadro evidenziato della UI PS5: bordo/ingrandimento) — è il «cursore» della console | posizione del focus corretta su 200 frame etichettati ≥ 95 % |
| F2.3 | Libreria schermate PS5 (`workspace/ps5/screens`, 30-50 voci) e strumento `ludus screen learn` per aggiungerne | 30 schermate riconosciute sulle fixtures |
| F2.4 | Osservazione compatta (contratto §8.3) e delta; misura dei token | ≤ 150 token medi per osservazione sul set di prova |
| F2.5 | Harness v1: client DeepSeek (OpenAI-compatibile, cache del prefisso), tool fissi `act/observe/look/wait/note/ask_owner`, ciclo a eventi, metriche di costo | un obiettivo di prova completato con log di token, latenza e costo |
| F2.6 | Client Jev (timeout 0,6 s, soglie, ripiego) e i suoi tre usi: gating, verifica d'esito, classificazione di schermata | ripiego provato con Jev spento; accuratezza annotata |
| F2.7 | Grafo di navigazione `nav.json` (schermata → azione → schermata) costruito dalle esplorazioni dell'agente; `ludus.nav.goto()` come pathfinder | `goto` verso 10 destinazioni senza LLM, ≥ 90 % |
| F2.8 | Notifiche: rilevazione del toast (ROI + OCR + suono), evento `notif` con testo; centro notifiche | 20 notifiche reali lette correttamente |
| F2.9 | Store in sola lettura: cercare un titolo, leggere prezzo e descrizione; **guardrail acquisto** (schermata di conferma riconosciuta → `ask_owner` obbligatorio, input bloccati nel runtime) | test: il guardrail blocca ✕ sulla schermata di conferma nelle fixtures |
| F2.10 | Tastiera a schermo della PS5: skill per digitare testo (ricerche, nomi) | 20 stringhe digitate senza errori |
| F2.11 | REPL `py` in sandbox (bubblewrap, niente rete, limiti) con la libreria `ludus` documentata da `help()` | l'agente scrive e usa una funzione nuova in una sessione |
| F2.12 | Primi artefatti dell'agente: macro e regole con ciclo bozza→provato→promosso, `registry.jsonl`, commit in `workspace/` | 5 artefatti promossi e riusati in una sessione successiva |
| F2.13 | Set di prova della fase (30 compiti: «apri impostazioni di rete», «leggi lo spazio libero», «trova X nello store»…) e corridore automatico | report riproducibile con successo, tempo e costo per compito |

**Cancello 2** (rivisto il 2026-11-01, decisione del proprietario): **10 compiti mai visti**, scritti prima della corsa e
assenti dal set dei 30 e dai percorsi salvati, di cui almeno 3 nei menu di un gioco (HSR): successo ≥ 7/10, costo medio
≤ 0,05 $, zero input su schermate protette; tempo e turni per compito riportati (non vincolanti). Il set dei 30 compiti
(F2.13) resta solo regressione: non deve scendere sotto l'80 % (corsa 7: 24/30).
Fase 3 parte appena il cancello passa: F2.8 (notifiche) e la traccia C (C3, C4) non lo bloccano e proseguono in parallelo.

---

## Fase 3 — Giochi e azioni semplici (macrofase 3)

Obiettivo: aprire e chiudere giochi, superare l'avvio (filmati, avvisi, «premi un tasto»), usare i
menu di gioco e compiere azioni semplici non di combattimento: camminare verso un punto, guardarsi
intorno, interagire, raccogliere, seguire un percorso breve. Gioco di riferimento: **Honkai: Star Rail** (account usa e getta); altri giochi
si aggiungono come specializzazioni (`workspace/games/<id>/`).

| Id | Voce | Criterio di fine |
|---|---|---|
| F3.1 | Avvio/chiusura giochi dalla home e dal centro di controllo; riconoscimento «gioco in corso» | 3 giochi aperti e chiusi 10/10 |
| F3.0 | Censimento di Honkai: Star Rail su PS5 prima di costruire logica: funzioni native (combattimento Auto, velocità 2×, salto dialoghi), schermate ricorrenti, comandi da controller ([R6]) | `games/hsr/knowledge/` con l'elenco verificato sulla PS5 |
| F3.2 | Cartella di conoscenza per gioco (`workspace/games/<id>/`: `knowledge/` preparata in anticipo da un agente con accesso al web, `teams/`, playbook nel prefisso dell'agente) | caricata alla sessione dopo senza riesplorare |
| F3.3 | Riflessi v1: motore `reflex` completo (contratto §6) con `ludus reflex test` su clip | regola «salta dialogo» provata su clip e poi dal vivo |
| F3.4 | Trigger audio v1: «registra 2 s», correlazione su log-mel, taratura su 3-5 occorrenze | un suono di gioco riconosciuto ≥ 95 % con ≤ 1 falso/ora sulle fixtures |
| F3.5 | Levette v1: LAN completa (polare, archi, rampe, cerchi, flick, tracce parallele) | test del mixer: forme d'onda int16 attese per ogni primitiva |
| F3.6 | Calibrazione per gioco: dead-zone, curva della levetta, gradi/s della camera (procedura guidata: gira la camera di N° e misura il flusso ottico) | `calib.json` per i 3 giochi; «gira di 90°» con errore ≤ 15° |
| F3.7 | Locomozione classica: obiettivo `locomote to=screen(x,y)/marker` con pure pursuit su bersaglio tracciato (template/flusso ottico), condizioni di stop e `goal.failed(stuck)` | raggiungere 20 punti indicati a schermo, ≥ 80 % |
| F3.8 | Camera classica: `look at=`/`yaw=` con calibrazione | centrare 20 bersagli, errore ≤ 10 % della larghezza |
| F3.9 | Interazione: riconoscere i prompt di tasto del gioco («△ Apri») per OCR/template e agire | 20 interazioni riuscite su 3 giochi |
| F3.9b | Skill di calcolo puro per il combattimento a turni (ordine dei turni, danno, scelta del bersaglio) con test su casi noti | test verdi su 20 casi |
| F3.13 | «Builda il personaggio X» (decisione 9, [R7] §5): stato persistente di personaggi posseduti, inventario relic e fabbisogno per personaggio (build da sito catalogo con browser headless); calcolo fabbisogno − inventario → run → stamina → giorni; ciclo di domini in auto (R1); potenziamento e scelta dei relic con punteggio massimo su tutti i posseduti; tutto costruito dall'agente sopra gli strumenti generali | un personaggio portato al livello e alla build indicati senza mani; nessun relic utile a un posseduto scartato; nessun acquisto |
| F3.10 | Antiloop e ritorno a stato sicuro (menu di pausa / home) dopo N fallimenti | nessun ciclo oltre 3 tentativi uguali nel set di prova |
| F3.11 | Patch `chiaki-tap` (frame/PCM in memoria condivisa + log input allineato al frame), Flatpak costruito in proprio; PipeWire resta ripiego | latenza percettiva ridotta e misurata; update di chiaki-ng provato con rebase |
| F3.12 | Set di prova di gioco (30 compiti sui 3 giochi) e corridore | report riproducibile |

**Cancello 3**: ≥ 80 % sul set di gioco, latenza riflesso (evento→input) p95 ≤ 150 ms, nessuna azione
fuori guardrail.

---

## Traccia C — Controllo remoto (in parallelo alle fasi 1-3)

| Id | Voce | Quando | Criterio di fine |
|---|---|---|---|
| C1 | `ludus-pc` nodo della mesh Headscale (NixOS `services.tailscale`, `accept-routes` spento; fatto 2026-10-30: `MESH_IP`, nodo 18), poi ACL telefono → gateway; wiki aggiornata | fase 1 | dal telefono in 4G `curl` all'IP mesh di `ludus-pc` |
| C2 | `ludus-gateway` v1: WebSocket eventi/stato/comandi (pausa, stop, obiettivo) + token per dispositivo | fase 1 | `websocat` dal telefono riceve eventi e ferma l'agente |
| C3 | App Compose v1 (`app/`): stato, eventi, pausa/stop; `ludus-proto` via uniffi + cargo-ndk; build con `android-ci` | fase 2 | APK installato, stop dall'app in < 1 s |
| C4 | Video live WebRTC (`str0m`) 640×360 + overlay della percezione; ripiego MJPEG | fase 2 | video sul telefono con ritardo misurato |
| C5 | Chat con l'agente, risposte ad `ask_owner`, approvazioni di artefatti; notifiche via bot Telegram | fase 2-3 | un'approvazione data dall'app sblocca l'agente |
| C6 | Pad manuale nell'app (priorità `owner`), replay e metriche delle sessioni | fase 3 | l'umano prende il controllo e lo restituisce senza conflitti |

## Traccia D — Dimostrazioni e assistenza (in parallelo alla fase 2, dal 2026-11-27)

Il proprietario gioca col DualSense su `ludus-pc`: **(A)** Ludus registra le sue azioni come percorsi che l'agente riusa
ad anello chiuso senza LLM (Honkai: Star Rail, build e relic); **(B)** riflessi in assistenza mentre gioca (Zenless
Zone Zero, suono → schivata). Piano, voci e prove in `handoff/traccia-d/` (README, `voci.json`). Anticipa F3.4 (tutta),
parte di F3.3 (motore dei riflessi e rilevatore di suoni; restano template/hash/ocr, macro/skill/goal) e, se serve,
il PCM di F3.11. Contratti: K1 (§4 Modalità, comandi `assist`/`demo`), K2 (§9.1 `route.exec`), K3 (§6 `assist`,
campione audio, kind `sound`).

| Id | Voce | Criterio di fine |
|---|---|---|
| D0 | base comune: misura evdev, K1, lettore, registrazione, modalità in ludusd, seduta S1 | `docs/MISURE.md` §D0.1 e §D0.6; `act` rifiutato in `demo`/`assist` con test |
| D-A | demo → distillatore → camminatore → build di tutti i personaggi, relic | MISURE §DA.6 e §DA.9 (≥ 90 % dei personaggi, 0 turni LLM di navigazione) |
| D-B | rilevatore di suoni, finestra della schivata, motore dei riflessi, ombra, assistenza | MISURE §DB.4 e §DB.8 (≥ 80 % su ≥ 30 attacchi, p95 ≤ 150 ms, o causa misurata) |

**Esiti (chiusura 2026-12-10, decisione del proprietario: sedute S1/S2/S3 rinviate).** Fatto e provato su fixture o demone
finto: base D0.1-D0.5, D-A fino a DA.2, DA.4, DA.5, DA.7, DA.8; D-B: DB.1-DB.3, DB.5, DB.6, DB.9 (PCM da chiaki-tap, sfasamento
+187 → +2 ms), meccanismo di DB.10. F3.4 chiusa; di F3.3 il motore dei riflessi e il rilevatore di suoni. Aperte, in attesa
delle sedute (STATUS §Residui): D0.6, DB.4, DB.5 su audio vero (S1); DA.3, DA.6, DA.9, DA.10 e la clip di DB.10 (S2);
DB.7, DB.8 (S3). Passo successivo: `handoff/traccia-d/PASSO-SUCCESSIVO.md`.

## Fase 4 — Autoestensione matura

Obiettivo: l'agente crea da sé, con verifica, ciò che gli manca — ed è il modo normale di lavorare.

| Id | Voce | Criterio di fine |
|---|---|---|
| F4.1 | Skill Python dell'agente con test su clip e su replay, varianti versionate, ritiro automatico per tasso di successo | ≥ 20 artefatti promossi e riusati |
| F4.2 | «Rilevatore su misura»: l'agente definisce ROI + template/OCR/colore da un'immagine che ha visto, lo prova sulle clip, lo promuove | 5 rilevatori creati dall'agente in uso |
| F4.3 | Critico opzionale a intervalli e riassunto/compattazione della memoria per partite lunghe | sessione di 2 h senza loop né contesto oltre la soglia |
| F4.4 | Curatela: deduplica, ritiro, report degli artefatti per gioco; proprietario approva in blocco | report settimanale generato |
| F4.5 | Distillazione «LLM scrive policy, poi si rende veloce» ([R1] §Implicazioni 18): una skill scritta dall'agente diventa regola/macro senza LLM | 3 comportamenti spostati dal cervello ai riflessi |

## Fase 5 — Micromodelli di gameplay e levette apprese

Obiettivo: abilità apprese dai dati registrati, eseguite in locale, comandate a obiettivi.

| Id | Voce | Criterio di fine |
|---|---|---|
| F5.0 | GPU a consumo per i lavori pesanti: confronto prezzi aggiornato (marketplace tipo Vast.ai, RunPod community e simili), script che avvia l'istanza, copia dataset dal bucket, addestra, riporta ONNX e spegne; tetto di spesa per job | un job di prova completato e spento da solo, costo registrato |
| F5.1 | Dataset: esportazione LeRobot v3 dalle registrazioni, filtri, split, versionamento; 20-60 min di dimostrazioni del proprietario col DualSense vero per abilità *[stima R5]* | dataset v1 di locomozione per 1 gioco |
| F5.2 | `forge` v1: `spec.yaml` → dataset → training CPU (coda su `dev-server`) → valutazione → ONNX int8 → registro → promozione approvata | un classificatore di schermata addestrato e promosso end-to-end |
| F5.3 | Micromodello di locomozione (CNN piccola su 128×72 + obiettivo) per imitazione, poi 2-4 cicli DAgger con correzioni del proprietario, modalità ombra prima dell'attivazione | batte il pure pursuit di F3.7 sul set di percorsi |
| F5.4 | Micromodello di camera / tracciamento bersaglio | errore inferiore al controllore classico |
| F5.5 | Esecutori generalisti a pesi aperti (NitroGen o successori): misura della latenza per chunk sul 2400G e uso come insegnante offline per etichettare/pre-addestrare | decisione con misura: insegnante / scartato |
| F5.6 | L'agente propone specifiche di micromodelli (quando un comportamento fallisce spesso o costa troppi risvegli) | 1 micromodello proposto dall'agente e promosso dal proprietario |

## Fase 6 — Giochi complessi e azioni simultanee

| Id | Voce | Criterio di fine |
|---|---|---|
| F6.1 | Arbitro avanzato: riflessi di schivata che interrompono la locomozione e la riprendono | sequenza muovi-schiva-riprendi senza intervento dell'LLM |
| F6.2 | Combinazioni: movimento + camera + tasti in tracce coordinate (LAN parallela generata da skill) | combo di prova del gioco eseguite ≥ 80 % |
| F6.3 | Schivata appresa da audio+video (micromodello reattivo) | schivate riuscite superiori alla regola manuale |
| F6.4 | Partite lunghe (obiettivi di ore): memoria per gioco, ripresa da sessioni precedenti | 3 sessioni consecutive sullo stesso obiettivo |
| F6.5 | Hardware: valutare se serve una GPU (eGPU/mini PC) — decisione con le misure di F5 | nota di decisione con costi |

---

## Decisioni del proprietario (F0.1, 2026-10-30)

1. **Gioco di prova**: Honkai: Star Rail su PS5 con un account di gioco usa e getta (combattimento a
   turni: ideale per le fasi 3-4 perché ogni turno è una scelta chiusa adatta a Jev).
2. **Utente PS5**: quello del proprietario, con cui chiaki-ng entra già.
3. **Chiavi**: `DEEPSEEK_API_KEY` e `TYPESAFE_API_KEY` dal `.env` di Hermes, copiate nel `.env` di
   Ludus (ignorato); uso autorizzato per i test lungo tutto il percorso.
4. **System One verso `ludus-pc`**: sì (F0.11).
5. **Login automatico**: utente `gabry`.
6. **Modalità gioco**: sì, CI e build su `ludus-pc` si sospendono durante le sessioni.
7. **Controllo remoto**: app Compose per gestire, monitorare e interagire a distanza (traccia C).
8. **GPU in cloud a consumo**: ammessa per lavori una tantum di addestramento, dal provider che costa
   meno al momento (prezzi confrontati quando serve, voce F5.0); mai per l'inferenza in gioco.
9. **Primo obiettivo in Honkai: Star Rail (2026-10-30)**: «builda il personaggio X». L'agente legge a
   schermo i materiali necessari, calcola quanti ne mancano, quanti ne rende una battaglia e quante
   battaglie (e quanta stamina) servono, poi potenzia e sceglie i relic. Il combattimento non è il
   problema: con R1 il gioco combatte da solo, e dove l'automatico non c'è i turni sono senza limite di
   tempo (scelte chiuse per Jev). Comandi e azioni sono scritti a schermo col tasto da premere. Si
   costruisce il **sistema base generalista** (lettura dello schermo, tool, skill di calcolo puro,
   cartella di conoscenza): le regole specifiche del gioco le aggiunge l'agente DeepSeek con l'uso,
   non si scrivono a mano. Le build consigliate (stat, tracce, relic per personaggio) l'agente le legge da
   siti catalogo come Game8 e le tiene con data; tiene sempre aggiornati personaggi posseduti, inventario
   relic e fabbisogno di ognuno, e non scarta un relic utile a un altro personaggio posseduto dello stesso
   set. Ricerca: [R7] `docs/ricerca/07-honkai-star-rail.md` §5.
10. **Notte senza rete (2026-10-30)**: il wifi di palazzo si stacca dalle 01:00 alle 08:00. Alle 00:50
   la PS5 va in riposo e `ludus-pc` si spegne; dopo le 08:10 `ludus-pc` si riaccende con Wake-on-LAN. La PS5
   in riposo resta connessa e si sveglia dalla rete; l'utente PS5 non ha PIN né password (F0.2).
