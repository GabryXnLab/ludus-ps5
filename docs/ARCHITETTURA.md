# Architettura di Ludus

> Il **come**. Il perché delle scelte sta nelle ricerche (`ricerca/0N-*.md`, citate come [R1]…[R5]),
> il quando in [`ROADMAP.md`](ROADMAP.md). Le sezioni marcate **contratto** sono congelate: si
> cambiano solo con una decisione esplicita e un commit dedicato, perché le usano gli artefatti
> creati dagli agenti. Ogni numero marcato *[stima]* va sostituito da una misura (fase 0).

## 1. Vista d'insieme: tre velocità

```
                    ┌─────────────────────────── harness (Python, uv) ───────────────────────────┐
  secondi           │  Agente principale DeepSeek V4.1 Flash  ◄── osservazione compatta (≤150 tok)│
  (strategia)       │   tool fissi: act · observe · look · py · wait · note · ask_owner           │
                    │  REPL Python in sandbox ── libreria `ludus` (pad, sense, reflex, skills…)   │
  ~0,3 s (tattica)  │  Decisore rapido Jev (noul/choice/score) ── gating, verifica d'esito, scelte│
                    └───────────────▲──────────────────────────────┬─────────────────────────────┘
                                    │ eventi (risvegli)            │ piani, regole, obiettivi
                    ┌───────────────┴────────── ludusd (Rust, tempo reale) ─▼──────────────────────┐
  10-100 ms         │  skills: micromodelli ONNX (locomozione, camera, schivata) ← obiettivi      │
  (abilità)         │  reflex: motore di trigger (pixel/template/OCR/audio → azione)               │
  1-10 ms           │  sense: cascata percettiva → stato simbolico + bus eventi                    │
  (riflessi)        │  pad: mixer a tracce 125 Hz + arbitro + sicurezza → gamepad virtuale uinput │
                    │  rec: registrazione allineata (video ridotto, audio, tick input, eventi)     │
                    │  life: supervisore (WoL, sessione, chiaki-ng discover/wakeup/stream)         │
                    └───────▲──────────────────────────────────────────────┬──────────────────────┘
                            │ frame + PCM (PipeWire → poi tap in memoria condivisa)  │ /dev/uinput
                    ┌───────┴────────── chiaki-ng (Flatpak, poi build con patch «tap») ◄┘
                    └───── Remote Play (LAN, LAN_IP) ───── PS5
```

Regola d'oro: **l'LLM non sta mai nel ciclo veloce e il ciclo veloce non chiama mai la rete**
([R1] §Implicazioni 1, [R4] §Implicazioni 1-2). Il cervello consegna *oggetti dichiarativi*
(azioni con durata, regole, obiettivi con condizioni di uscita) e dorme fino al prossimo evento.

## 2. Processi e linguaggi

| Componente | Linguaggio | Dove gira | Perché questo linguaggio |
|---|---|---|---|
| `ludusd` (+ CLI `ludus`) | Rust | `ludus-pc`, servizio utente systemd | latenza prevedibile senza GC, un solo binario, `ort` per ONNX, `opencv`/`image` per il hot path |
| `harness` | Python 3.12+ (uv) | `ludus-pc` | il codice che l'agente scrive è Python (CodeAct, [R4] §8): stesso linguaggio per harness, REPL e skill |
| `forge` (fabbrica di micromodelli) | Python (uv, PyTorch CPU) | addestra su `dev-server` o `ludus-pc` di notte, esporta ONNX | ecosistema ML; l'inferenza resta in `ludusd` |
| `ludus-gateway` | Rust (axum, str0m) | `ludus-pc`, servizio utente | controllo remoto (§14) |
| `app/` | Kotlin + Jetpack Compose (+ `ludus-proto` via uniffi) | telefono | app di controllo remoto (§14) |
| `bridge/chiaki-tap` | patch C/C++ a chiaki-ng | build Flatpak propria | prelievo di frame/PCM e log input allineato al frame ([R2] §1, [R3] §6) |
| contratti | `proto/` (JSON Schema + doc) | — | unica fonte dei formati fra Rust, Python e artefatti |

Comunicazione: `ludusd` espone un **socket Unix** (`$XDG_RUNTIME_DIR/ludus.sock`) con messaggi JSON
Lines (comandi, risposte, flusso di eventi su sottoscrizione); i frame passano per **memoria
condivisa** (anello di N frame ridotti), mai sul socket. Il formato JSON tiene il debug a `socat`.

**Impostazioni (2027-01-02, voce O28)**: ludusd custodisce le sue e quelle di agente e gateway, così la finestra le cambia anche da un altro
computer. Nomi, limiti e valori iniziali stanno in `crates/ludus-settings/catalog.json` (`place: daemon`), le scelte del proprietario in
`~/.config/ludus/settings.json`, che scrive solo ludusd.
- `settings_list{by?, held?}`, `settings_set{setting, value}`, `settings_reset{setting}` → `reply.settings{rows, safeguards}` (CLI: `ludus settings`).
  Le ultime due sono del proprietario, mai dell'harness.
- Vale, nell'ordine: argomento del comando, variabile `LUDUS_*`, scelta del proprietario, valore iniziale (catalogo, `ludusd.json`, `clips.json`).
  Di agente e gateway ludusd non vede l'ambiente: glielo dicono loro con `by` e `held` a ogni lettura, quindi la finestra sa ciò che comandava
  all'ultima; dopo un riavvio di ludusd non lo sa finché non rileggono.
- Se il file non si legge: le richieste rispondono con un errore e l'agente non parte (spenderebbe senza i tetti scelti); ludusd resta su coi valori
  iniziali, ma non cancella registrazioni.
- `safeguards` sono le sicurezze in vigore, dalle costanti del codice: nessun comando le cambia. Chiave di registrazione e PIN non escono mai.

## 3. Ciclo di vita (`life`) — fase 1

1. **PC**: se `ludus-pc` è spento, WoL dal router o da `dev-server` (procedura in infra-wiki,
   `Dispositivi/ludus-pc/README.md`). `ludus-pc` è fuori rete 01:00–08:00 (presa Shelly): fuori finestra
   Ludus non promette nulla.
2. **Sessione grafica**: greetd con `initial_session` su Hyprland come utente `gabry` (o sessione
   dedicata), così chiaki-ng ha un display senza login a mano ([R3] §3). Cambio di `/etc/nixos` →
   aggiornare la wiki nella stessa sessione.
3. **Console**: `flatpak run … cli discover -h LAN_IP` → `State: ready|standby`; se
   standby `cli wakeup -5 -h <ip> -r <regist-key>` ([R3] §3). La chiave di registrazione sta in
   `secrets/` (fuori da git).
4. **Stream**: `chiaki-ng --fullscreen --passcode … stream <nick> <ip>` (con `stream`,
   `--exit-app-on-stream-exit` non ha effetto e il processo sopravvive alla fine della sessione: [R3] §3);
   il supervisore sorveglia processo e frame (nessun frame per 3 s = caduta), riconnette con backoff,
   e sa riconoscere le schermate di login/PIN dell'utente PS5.
5. **Modalità gioco**: durante una sessione Ludus il runner GitHub e le build remote su `ludus-pc` vanno
   sospesi (il carico medio arriva a 12 su 8 thread con le build): `ludus session start` li ferma e
   `stop` li riprende; il come (unità systemd, file di lock letto da `remoto.sh` degli altri
   progetti) si decide in fase 1 e si documenta nella wiki.
   **Deciso in fase 1**: il runner lo ferma il `ci-watcher` di `ludus-pc` (timer da 30 s, chiaki-ng fra i
   processi di gioco; wiki `Dispositivi/ludus-pc/runner-github.md`) e lo riavvia dopo `down`; le build remote
   degli altri progetti restano da sospendere (lock da leggere nei loro script, residuo del proprietario).
6. **Come è fatto (fase 1)**: `ludusd` servizio utente con config `~/.config/ludus/ludusd.json`
   (`LUDUS_CONFIG`: host, nick, key_file, chiaki_cmd, sleep_cmd, passcode) e libreria schermate da
   `LUDUS_SCREENS`; chiaki-ng di Ludus parte da `bench/chiaki_ludus.sh` con una config propria
   (`disconnect_action=sleep`): `down` = `chiaki_ludus.sh --dormi` (chiude la finestra → GoToBed), senza pad.
   Dopo `stream Up` ludusd naviga fino a `ps5.home` (`crates/ludusd/src/nav.rs`, timeout 45 s, `notif`
   «up: home raggiunta»; uno `stop` la ferma e un altro `up` la rifà, a navigazione finita no); gli errori di connessione si leggono dal log di chiaki-ng (su stdout) in
   `status.stream_error`.

## 4. Controller virtuale (`pad`) — contratto

**Dispositivo**: gamepad uinput con identità Xbox 360 generica; chiaki-ng lo legge via SDL e copia
l'int16 delle levette in `left_x/left_y/right_x/right_y` senza dead-zone né curva, e fonde i pad con
`chiaki_controller_state_or` ([R3] §1, §Raccomandazione). Nessuna patch serve per l'input.
Piano B (se SDL nel Flatpak non vede l'hotplug): socket nella patch `chiaki-tap` che scrive
`ChiakiControllerState` direttamente.

**Code senza buchi**: un chunk d'azione successivo si accoda prima che finisca quello in corso
(l'esecuzione in tempo reale dei chunk di «Real-Time Execution of Action Chunking Flow Policies»,
arXiv 2506.07339, [R6]): nessun tick a levetta ferma tra una decisione e l'altra.

**Mixer a tracce**: a ogni tick (125 Hz, 8 ms) l'esecutore compone lo stato finale dalle tracce
attive; ogni traccia ha una **priorità** (`safety` > `owner` > `reflex` > `skill` > `plan`) e possiede
uno o più *canali* (`btn:X`, `stick:L`, `stick:R`, `trig:L2`…). Un canale conteso va alla priorità
più alta; la traccia perdente riceve l'evento `preempted`. Ogni azione ha durata, è annullabile e
genera eventi `started/done/cancelled/preempted` — è ciò che rende possibili le azioni simultanee e
la crescita verso giochi complessi ([R4] §Implicazioni 15).

**Sicurezza (nel runtime, non nel prompt)**: tetto di input al secondo; tasti e combinazioni
vietati senza conferma (PS lungo = menu di spegnimento; ✕ su schermate riconosciute come
*conferma acquisto*, *elimina*, *esci dall'account*); **precedenza del proprietario**: vedi
«Modalità» qui sotto; `ludus stop` azzera tutto in un tick. **Limiti di sessione**: durata massima (predefinita 2 h), budget di costo per sessione,
pausa automatica (con evento all'app) quando la confidenza della percezione resta sotto soglia o
l'agente fallisce N obiettivi di fila ([R6] §Cosa manca).

**Modalità (contratto K1, traccia D, 2026-11-27)**: chi gioca. Il DualSense del proprietario si legge da evdev
sull'host (sola lettura, mai `EVIOCGRAB`) e si fonde col pad virtuale dentro chiaki-ng; `status` riporta `mode`
(`agent|demo|assist`) e `owner` (`absent|idle|active`). Attività = un tasto premuto, un grilletto oltre 0,1 o una
levetta oltre 0,5 per due campioni *[stima, tarata in D0.6]*; riposo = 3 s senza attività.
- `agent` (predefinita): con `LUDUS_OWNER=precedence`, all'attività → `owner_input active`, le tracce
  `reflex`/`skill`/`plan` annullate con `preempted` (`by: owner`) e `act` rifiutato con `safety{reason: owner}`
  fino a `owner_input idle`. Con `LUDUS_OWNER=observe` (predefinito) si registra soltanto; `off` non legge.
- `demo` (`demo{scope,name}` … `demo_stop`, note con `demo_mark{text}`): gioca il proprietario, ludusd registra i
  suoi passi e non emette input; `act` rifiutato.
- `assist` (`assist{on:true, rules?, shadow?, ttl_s?}`): gioca il proprietario; restano attive le sole regole
  `owner: "owner"` con `assist: true`, limitate a tasti e grilletti (mai `stick:*`), durata totale ≤ 1 s, soggette
  al guardrail; `act` rifiutato. La accende solo il proprietario (CLI su `ludus-pc` o app, mai l'harness); si spegne a
  `ttl_s` (predefinito e massimo 7200), a stream giù, a `stop`, ad `assist{on:false}`. Con `shadow` i riflessi
  emettono `reflex.fired{shadow: true}` senza premere; `lat_ms` = inizio del segnale → submit al mixer.

**Interruttori (contratto, 2027-01-01)**: nella finestra il proprietario accende e spegne per ogni gioco tre azioni, `dodge` (schivata),
`parry` (parata) e `assist` (assist). Tempi, soglie e strategie non si mostrano: li regola il sistema che impara.
- Comando `assist_set{game, action, on}` (CLI: `ludus assist set game.zzz dodge on`): si salva in `~/.config/ludus/assist.json`, vale
  subito, risponde con lo `status` nuovo. Predefinito: tutto spento. Non ha scadenza.
- Stato in `status.assist[]`: per ogni azione `on` (la scelta salvata) e `state` (ciò che fa adesso): `off`, `on`, `paused`, `unavailable`,
  con `reason`. La finestra disegna l'interruttore da `on` e il testo da `state` e `reason`; un gioco che non c'è non ha regole.
- Motivi: `no_stream`, `no_audio`, `not_playing` (schermata della PS5), `other_game`, `unknown_game` (dopo un riavvio di ludusd o uno stream giù
  da oltre 2 minuti: riprende al primo schermo riconosciuto o riaccendendo), `out_of_battle`, `too_many_fires` (riprende dopo 10 s),
  `stopped` (`stop` o `assist off`: riprende riaccendendo), `busy` (demo o `assist on --rules`), `no_rules`, `fault` (con `detail`).
- `games/<gioco>/assist.json` elenca le regole: ognuna compie una sola `action`, con `with`/`without` = altre azioni che devono essere accese o
  spente, e `buttons` = i tasti ammessi per azione. Una regola la cui azione è spenta non si carica. `learns` (`cue`, `perfect` o `again`, solo per `dodge`): al
  posto dei tempi del suo `do` la regola può usare quelli imparati per quel segnale; il tasto resta il suo. Una strategia imparata cambia come agisce
  un'azione accesa, mai quali sono accese; gli interruttori li scrive solo ludusd.
- Spegnere annulla anche i tasti in attesa. Mentre le regole sono armate la modalità è `assist`, quindi `act` è rifiutato; in pausa per un altro
  gioco, per una schermata della PS5 o dopo `stop` torna `agent`.
- Limite noto: il gioco si riconosce dalle schermate, non dal combattimento 3D. Passando a un gioco mai riconosciuto restano a fermare le regole
  solo le zone della barra di battaglia.

### 4.1 Linguaggio delle azioni (LAN, *Ludus Action Notation*) — contratto

Un testo compatto, pensato per costare pochi token all'LLM e per essere generato da codice:

```
X                     tocca ✕ (80 ms predefiniti)        tasti: X O Q T L1 R1 L3 R3 UP DN LT RT OPT PS TP
X:400                 tieni ✕ 400 ms
L2 0.6 300            grilletto sinistro al 60 % per 300 ms
L 90 1 800            levetta sinistra: angolo 90° (bussola: 0=su, 90=destra), intensità 1, 800 ms
L 0>90 0.8 600        arco da 0° a 90° a intensità 0.8 in 600 ms
L 45 0>1 300          rampa d'intensità
R circle 0.5 1200 cw  cerchio con la levetta destra
R flick 270           colpo secco (va e torna)
[ L 90 1 2000 ; +500 X ; +1200 O:200 ]     tracce parallele: corsa in avanti, salto a 0,5 s, ✕ dopo
wait screen=ps5.home 3000                   attende un evento (o il timeout, che è un fallimento)
```

- Coordinate **polari** (angolo, intensità 0–1 sul cerchio) e non x/y: è come ragiona chi gioca e
  come fanno i dispositivi di macro (`set_polar` di Cronus, [R3] §5). L'intensità è *logica*: la
  **calibrazione per gioco** (dead-zone, curva, gradi/s della camera) la converte in int16.
- Il parser vive in `ludusd` (Rust) e ha gemello in `harness` per la validazione prima dell'invio.
- Dalla LAN si sale: **macro** (sequenze LAN con nome e parametri), **skill** (codice Python),
  **obiettivi** ai micromodelli (§7).

## 5. Percezione (`sense`)

### 5.1 Sorgenti

| Fase | Video | Audio | Latenza aggiunta |
|---|---|---|---|
| 1-2 (prototipo) | screencast PipeWire (portale xdph) dell'uscita di chiaki-ng, ~26 fps misurati | monitor PipeWire | +18-49 ms p50 rispetto a screencopy diretto (`docs/MISURE.md` §F0.3, riga 6) |
| 2+ (definitiva) | patch `chiaki-tap`: piano Y + colore ridotti (640×360) in memoria condivisa da `chiaki_ffmpeg_decoder_pull_frame()` | PCM s16 da `AudioFrameCb` su socket | < 2 ms *[stima]* [R2] §1.1 |

Decodifica hardware VAAPI (radeonsi) per lasciare la CPU alla percezione; riduzione prima della copia.
La patch segue la regola delle patch di Serpantinum: **minima e tutto-o-niente**, un solo punto
d'aggancio, rebase a ogni versione di chiaki-ng; il ripiego PipeWire resta sempre funzionante.

### 5.2 Cascata a costo crescente

| Livello | Strumento | Costo sul 2400G (misurato in `docs/MISURE.md` §F0.3; *[stima, R2]* dove indicato) | Uso |
|---|---|---|---|
| 0 | differenza di frame, colore medio su ROI, dHash | diff 640×360 0,03 ms, colore medio 0,01 ms, dHash 0,08 ms (1,5 ms la diff su 1280×720 BGR) | «è cambiato qualcosa?», schermate note |
| 1 | template matching su ROI | 0,4 ms in grigio, 1,5 ms in BGR (p50, ROI 200×120) | icone, pulsanti, prompt di tasti |
| 2 | OCR (RapidOCR ONNX) solo su ROI, in un thread a parte | 78 ms p50 su ROI 400×60 con `det_limit_type=max` e senza cls (3 s col default) | testo di menu, notifiche, dialoghi |
| 3 | embedding piccolo (MobileCLIP-S0) / rivelatore (YOLO-n 320) | YOLOv8n@320 57 ms, MobileCLIP-S0 131 ms (p50, 1 thread; 35/76 ms a 2 thread), ≤ 10 Hz | schermate nuove, oggetti a scala variabile |
| 4 | Jev su immagine | ~300 ms + rete | classificazione semantica, verifica |
| 5 | DeepSeek con immagine (`look`) | secondi | solo l'imprevisto |

Budget del ciclo a 30 Hz: ~5 ms per frame su un core per i livelli 0-1 ([R2] §Implicazioni 4).
ROCm/MIGraphX non supportano la Vega gfx902: inferenza su **CPU** (ONNX Runtime), Vulkan via ncnn
solo come ottimizzazione misurata dopo ([R2] §3).

### 5.3 Audio

Riconoscimento **a campione** (i suoni di gioco sono identici a ogni occorrenza): log-mel +
cross-correlazione su finestra scorrevole di 100-250 ms aggiornata ogni 20-50 ms, rilevamento a
60-300 ms dall'inizio del suono *[stima]*. Un suono nuovo si registra con «registra 2 s» e si tara su
3-5 occorrenze ([R2] §4). Classificatori generici (YAMNet, CLAP) solo per etichettare, mai per riflessi.

### 5.4 Stato simbolico e libreria delle schermate

`sense` mantiene il **mondo**: schermata corrente (`ps5.home`, `ps5.store.product`, `game.<id>.pause`…)
con confidenza, elemento a fuoco, elementi numerati, eventi recenti. Le schermate note sono artefatti
(`screens/*.json`: ROI, hash, template, testo atteso, transizioni note). Una schermata non
riconosciuta → domanda a Jev su un elenco chiuso → se ancora ambigua, evento `unknown_screen` che
sveglia l'agente, che la descrive e la salva. La libreria della PS5 (fase 2) diventa la mappa
navigabile: grafo schermata → azione → schermata, con cui `ludus.nav.goto("ps5.settings.network")`
calcola il percorso come un pathfinder ([R1] §Implicazioni 7).

## 6. Riflessi (`reflex`) — contratto del formato

Regole JSON sul modello di MaaFramework/ALAS ([R2] §5), validate con JSON Schema prima del carico:

```json
{"id": "skip_dialog", "owner": "agent", "scope": "game.astrobot",
 "when": {"template": "skip_icon", "roi": [1180, 20, 90, 60], "threshold": 0.85, "stable_ms": 80},
 "do": "T", "cooldown_ms": 1500, "max_fires": 200, "ttl_s": 3600, "priority": "reflex",
 "wake_agent": false}
```

- Condizioni: `template`, `color`, `red_cross`, `hash`, `ocr` (regex), `audio` (campione + soglia), `screen`,
  `event`, `fired`, combinate con `all`/`any`/`not`; `stable_ms`/`hold_frames` per l'isteresi, `release_frames`
  per il riarmo, `cooldown_ms`, `rate_limit`.
- `color`: vera se almeno `min_share` (in (0, 1], predefinito 0.5) dei pixel campionati della roi sta entro
  `tolerance` per canale (predefinito 16). Sotto 0.5 i campioni passano da ~4 mila a ~65 mila, perché un lampo
  piccolo non cada fra un campione e l'altro (passo di 6 px sulla roi intera di un 1920×1080).
- `red_cross`: punto [x, y]; vera se almeno due rette rosse sottili, a 12 gradi o più fra loro, passano vicino al punto
  (entro 120 px) e sono accese per almeno `threshold` (obbligatoria) della loro lunghezza dentro la roi. `tilt`: gradi
  minimi e massimi fra ogni retta e l'asse più vicino (predefinito [0, 45]; da 10 in su esclude le croci dritte).
- `fired`: id di una regola e `within_ms`; vera se quella regola (anche questa stessa) è scattata da meno di tanto, contando
  gli scatti prima dell'ingresso in esame. Da sola non fa scattare niente. Distingue il primo segnale di una serie dai seguenti.
- `group` (sulla regola): uno scatto annulla ciò che resta da premere dello scatto precedente dello stesso gruppo.
- Azioni: una stringa LAN, una macro, l'avvio di una skill o di un obiettivo, oppure solo un evento
  (`emit`) che sveglia l'agente.
- Obbligatori per le regole dell'agente: `ttl_s`, `max_fires`, `scope`. Oltre `max_fires` o con
  raffiche anomale la regola si sospende e l'agente riceve `rule_suspended` (come `maxTimes`/
  `exceededNext` di MAA).
- Una regola si prova su **clip registrate** (`ludus reflex test <regola> <clip>`: quante volte
  scatta, quando) prima di entrare in uso.
- **Assistenza** (`"assist": true`, traccia D, K3): solo `owner: "owner"`, `max_fires` e `cooldown_ms`
  obbligatori, `do` testo LAN di soli tasti e grilletti (niente levette, niente `PS`, niente `wait`), durata
  ≤ 1 s; ogni azione di riflesso passa dal guardrail (✕ mai su una schermata di pagamento). Schema per
  i primi tre vincoli, codice (`registry.py`, poi ludusd) per gli altri. Lo scope in `agent` è la
  schermata corrente; in `assist` lo dichiara il proprietario elencando le regole in
  `ludus assist on --rules …` (la classificazione dHash non regge sul gameplay 3D).
- **Campione audio**: `"audio": "<nome>"` si risolve in `<scope>/sounds/<nome>.wav` (48 kHz, mono, s16,
  ≤ 2 s) con accanto il sidecar `<nome>.json` (`proto/schemas/sound.schema.json`): `id`, `duration_ms`,
  `prefix_ms` (40-500, la parte su cui si correla), `threshold`, `bands` [Hz min, Hz max], `method`
  (facoltativo, K7: `mel` predefinito, `wave` = forma d'onda), `calibrated`
  {`occurrences`, `false_per_hour`, `at`}. La soglia della regola vince su quella del sidecar. Nel
  registro (§9) è un artefatto di kind `sound` il cui file è il sidecar; il `.wav` con lo stesso nome lo
  scrive `ludus sound cut`.

## 7. Abilità e micromodelli (`skills`)

**Interfaccia a obiettivi — contratto**: l'agente non muove la levetta frame per frame, consegna
un obiettivo con condizioni di uscita e riceve eventi di stato:

```
goal locomote  to=screen(820,410) | to=marker(door) | dir=45 dist=short | path=[...]
               stop=[reach, screen!=game.*, event:damage, timeout:8000]  style=walk|run
goal look      at=screen(600,300) | yaw=+90 | track=marker(enemy)
→ eventi: goal.progress(d=…) · goal.done · goal.failed(reason=stuck|lost_target|timeout|preempted)
```

Esecutori, in ordine di costo ([R5]): (1) **controllori classici** — pure pursuit/PID verso un
bersaglio stimato a schermo (marker, template, flusso ottico), calibrati per gioco; (2)
**micromodelli** ONNX piccoli (CNN su 128×72, pochi MB, 20-60 Hz su CPU *[stima]*) addestrati per
imitazione sulle sessioni registrate e corretti con DAgger dal proprietario (1-3 ms per inferenza
su un core *[stima]*, [R5]). Niente RL online: la PS5 non accelera né si resetta ([R5]). Gli
esecutori generalisti a pesi aperti come **NitroGen** (493M parametri, licenza non commerciale) non
reggono 20-60 Hz su CPU: valgono come formato dello spazio d'azione e, al più, come insegnante
offline ([R1] §Implicazioni 12-14, [R5]).

Ogni micromodello dichiara il **budget** (ms per inferenza, Hz, core) e `ludusd` lo fa rispettare.

## 8. Harness dell'agente

### 8.1 Ciclo a eventi

L'agente **dorme** e viene svegliato da: obiettivo del proprietario, `goal.done/failed`, evento
marcato `wake_agent`, schermata sconosciuta, timeout di sorveglianza, regola sospesa. Prima di
svegliare DeepSeek, un **gating** con Jev («serve una decisione?») filtra i risvegli inutili. Stima di
costo: ~150 risvegli/ora → 0,1-0,6 $/ora con DeepSeek V4.1 Flash e cache del prefisso ([R4] §1).

### 8.2 Strumenti fissi (pochi, nel prefisso in cache)

| Tool | Cosa fa |
|---|---|
| `act(lan)` | esegue LAN/macro, ritorna esito ed eventi principali |
| `observe(detail=0..2)` | osservazione compatta; `detail` aggiunge elementi e testo |
| `look(roi?, grid?)` | immagine (512×288 o ritaglio con griglia/marche) — l'unico tool che porta pixel all'LLM |
| `wait(until, timeout)` | attende eventi senza turni dell'LLM |
| `py(code)` | REPL Python persistente in sandbox con la libreria `ludus` |
| `note(section, text)` | memoria su file (obiettivi, lezioni, stato del gioco) |
| `ask_owner(question)` | domanda al proprietario (azioni delicate, approvazioni) |

Tutto il resto (navigazione, regole, skill, forge, schermate, calibrazione) è **codice nella libreria
`ludus`** scoperto a richiesta dal REPL (`help(ludus.reflex)`), non definizioni di tool nel prompt:
è il modello «code execution» che porta da ~150k a ~2k token ([R4] §8). I tool non si aggiungono né
tolgono a sessione aperta (invaliderebbe la cache): si **mascherano** per stato.

### 8.3 Osservazione compatta — contratto

```
scr=ps5.home focus=3
el: 1"Astro Bot" 2"Gran Turismo 7" 3"Store" 4"Libreria" 5"Impostazioni"
ev: +notif"Download completato" · reflex skip_dialog×3 · audio:notify
last: act"RT" → focus 2→3 ok
```

Il testo non porta né il tempo né la confidenza in cifre (restano nel JSON dello schema): a temperatura 0 bastavano
a far divergere le scelte di DeepSeek fra due corse a schermo uguale; `scr=<id>?` = confidenza sotto 0,7 (voce
F2.14 di fase 2, MISURE §Varianza). ~60-150 token; solo **delta** rispetto alla precedente quando lo stato non cambia schermata; mai più
di 1-2 immagini nel contesto. Prefisso immutabile (system + tool + playbook del gioco), stato volatile
in coda, obiettivi «recitati» in coda a ogni risveglio; finestra utile di poche decine di migliaia di
token nonostante 1M disponibili, con compattazione a soglia ([R4] §2, §Implicazioni 4-6).

### 8.4 Dove entra Jev (sempre con soglia, timeout ~0,6 s e ripiego)

- **gating** dei risvegli; **verifica d'esito** («dopo ✕ il menu è cambiato come atteso?»);
- **scelte chiuse** tra opzioni calcolate dalla percezione, come `jev-pokemon` che ha finito Pokémon
  Red scegliendo fra N opzioni con fatti calcolati ([R1] §Implicazioni 2-3);
- **classificazione di schermata** sull'immagine quando hash/template non bastano;
- **etichettatura** per i dataset dei micromodelli.

Ripiego: regola deterministica o risveglio di DeepSeek. **System One locale** (gratis, ~0,7 s) viene
raggiungibile da `ludus-pc` su `127.0.0.1:11436` con l'inoltro SSH del servizio utente
`ludus-systemone-tunnel` (voce F0.11, nessuna porta aperta su `dev-server`; client
`harness/src/ludus/decide.py`): Jev resta per le immagini e
come ripiego veloce, System One per le decisioni su testo.
Mai a Jev dati personali o credenziali (i frame di gioco vanno bene; schermate dell'account PSN no).

### 8.5 Agenti a più livelli senza multi-agente

Un solo agente strategico a thread unico; i «sotto-agenti» sono chiamate stateless (Jev, rilevatori,
micromodelli) o un **critico** opzionale a intervalli (ogni ~25 risvegli, disattivabile), come la
guida di Gemini Plays Pokémon ([R4] §Implicazioni 14). Antiloop: azioni già tentate marcate,
ritorno a uno stato sicuro noto (home PS5 o menu di pausa) dopo N fallimenti ([R1] §Implicazioni 9).

## 9. Artefatti creati dagli agenti — contratto

Repository git separato **`workspace/`** sul disco di `ludus-pc` (fuori dal repo del motore, backup con
`ops-kit` da decidere): il comportamento cresce lì senza ricompilare.

```
workspace/
├── ps5/            screens/, nav.json (grafo), macros/, triggers/   ← sistema della console
├── games/<id>/     screens/, triggers/, macros/, skills/*.py, calib.json, notes.md, models/ (puntatori),
│                   knowledge/ (meccaniche, nemici, formule — preparata prima del primo avvio), teams/ (squadre, build)
├── shared/         skills e macro valide ovunque
└── registry.jsonl  un record per artefatto: id, tipo, versione, autore, stato, test, successi/fallimenti
```

Ciclo di vita: **bozza** → **provato** (test su clip o esecuzione in sandbox riuscita) → **promosso**
(usabile dall'agente senza conferma) → **ritirato** (tasso di successo basso, disuso, duplicato). Mai
sovrascrivere: una variante nuova ha una versione nuova ([R4] §Implicazioni 10, Voyager/CRAFT/DGM).
Ogni promozione è un commit in `workspace/` con autore `ludus-agent`.

### 9.1 Mappa: memoria durevole dell'agente (2026-11-01, voce M0 di `handoff/memoria`)

La conoscenza che l'agente scopre (pagine, cammini, lezioni, dati letti) vive in `<ambito>/map/<kind>/<nome>.md`,
dove `<ambito>` è `ps5`, `shared` o `games/<id>`.
- **Prima riga del file**: intestazione JSON (`proto/schemas/map.schema.json`). Sotto: testo libero per chi legge.
- **Quattro tipi**:
  - `page`: schermata col titolo e le voci visibili; la scrive l'harness dall'OCR, senza LLM;
  - `route`: sottocompito con i passi descritti col testo visibile e `<segnaposto>`;
  - `lesson`: regola generale con l'evidenza;
  - `fact`: dato letto con la data `read_at`, perché invecchia.
- **Registry**: ciclo di vita e affidabilità stanno in `registry.jsonl` con i campi `successes`, `failures`,
  `fail_streak`, `last_ok`, `ps5_version` e `recheck`.
- **Verifica**: una voce passa `tested` solo con una verifica indipendente dall'agente che l'ha scritta (giudizio
  del corridore, `expect_text`, uso riuscito).
- **Invalidazione**: a `fail_streak` 2, o con una versione PS5 nuova, la voce va `recheck` (esce dall'indice ma resta
  leggibile).
- **Lettura**:
  - nel prompt di sistema c'è solo l'indice: una riga `id — title` per le voci `route` e `lesson` `tested`/`promoted`
    senza `recheck`, al più 6 (le più affidabili), ordinate per id, più il numero delle altre voci verificate
    (page, fact, route e lesson oltre il tetto), che si raggiungono con `ricorda` (2026-11-01, voce M8b: con una riga
    per voce il prompt cresceva del 247 % a 200 voci, `docs/MISURE.md` §Mappa);
  - le voci intere arrivano con `ricorda(query)` (BM25 su SQLite FTS5) e `leggi(id)`;
  - `ricorda(obiettivo)` entra nel primo messaggio utente.
- **Indice SQLite**: `map.sqlite` è derivato dai file, ignorato da git e ricostruibile. Non è mai la verità.
- **Corse di misura**: girano su una copia del workspace.
- **Navigazione**: `nav.json` resta il grafo eseguibile di `goto`, e i `route` promossi sono la sua descrizione
  per l'LLM.
- **Route eseguibili** (2026-11-27, contratto K2, voce DA.1 della traccia D): una `route` può avere `exec`, gli
  stessi passi di `steps` per il camminatore (`percorri`, senza LLM). I passi sono di tre tipi:
  - `{"do": LAN, "expect": {title|text|effect}, "risk": "none"|"confirm"}`: un do con ✕ ha sempre `expect`;
    `confirm` chiede al proprietario (`ask_owner`) prima del passo (potenziare);
  - `{"focus": regex, "via": "UP"|"DN"|"LT"|"RT", "max", "n"}`: muove il fuoco finché il testo a fuoco
    corrisponde. Si va per etichetta, non per conteggio; `n` è il conteggio registrato, ripiego se il fuoco
    non si legge;
  - `{"read": nome}`: legge un blocco della schermata.

  Altri due campi: `params` elenca i `<segnaposto>` di `exec` e `steps`, `source` dice da dove viene la route
  (es. `demo:<nome>`). `steps` resta la descrizione per l'LLM, mai coordinate in nessuno dei due. Una route con
  `exec` diventa `tested` solo dopo un replay ad anello chiuso riuscito, `promoted` dopo tre. `exec`, `params` e
  `source` valgono solo per le `route`.

**Sandbox del REPL**: processo separato con bubblewrap, senza rete, CPU/RAM/tempo limitati
(`systemd-run --scope`), accesso al controller solo tramite il socket di `ludusd` (che applica i
limiti di §4), nessuna chiave API visibile ([R4] §Implicazioni 11).

## 10. Registrazione e dataset (`rec`)

Ogni sessione produce, con un unico orologio (monotono di `ludusd`): video ridotto (es. 640×360,
H.264 a segmenti), audio, **tick del mixer** (stato del pad a 125 Hz con la traccia d'origine), eventi
di percezione e dell'agente. Formato compatibile **LeRobot** (parquet + mp4) per riusare strumenti
e policy ([R5]). Le sessioni in cui gioca il proprietario col DualSense vero registrano il suo input
(evdev, poi la patch `chiaki-tap` per l'allineamento al frame, [R3] §6): sono le dimostrazioni.
Oggi il video è RGB non compresso, 320×180 a 10 fps; `LUDUS_REC_VIDEO=<L>x<A>@<fps>` (letta all'avvio di
`ludusd`, al più 1920×1080@60) lo alza quando serve vedere segnali brevi, e il tetto di sessione arriva prima.
Tetto di disco con rotazione (il disco di `ludus-pc` ha ~90 GB liberi condivisi); i dataset scelti si
spostano sul bucket condiviso. Le demo grezze (traccia D, `ludus demo`) stanno su `ludus-pc` in
`~/.local/share/ludus/demos/` con un tetto di 20 GB e rotazione delle più vecchie. In git non entrano: vanno in
`fixtures/demo/` solo estratti piccoli, e ciò che se ne impara è una `route` con `exec` (§9.1).

## 11. Fabbrica di micromodelli (`forge`)

Specifica dichiarativa (`models/<nome>/spec.yaml`: ingresso — ROI, risoluzione, frame impilati;
uscita — classi, levetta, tasti; dati — sessioni e filtri; metrica e soglia di promozione; budget) →
estrazione del dataset dalle registrazioni → addestramento CPU (coda di job su `dev-server`, o su
`ludus-pc` fuori dalle sessioni; GPU in affitto a consumo per i job pesanti, con tetto di spesa) → valutazione su set tenuto da parte e su replay → esportazione ONNX
int8 → registro → **ombra** (il modello gira accanto all'esecutore in uso senza agire e se ne
confrontano le uscite) → **promozione approvata dal proprietario** → caricamento a caldo in
`ludusd`, con ritorno istantaneo alla versione prima. Reti da modelli fissi (CNN piccole, MLP), non
architetture libere: l'agente sceglie fra modelli provati, non disegna reti. Ogni riaddestramento
mescola una quota di dati vecchi (`rehearsal_ratio`) e deve superare un set d'oro fisso
(`golden_eval`) oltre al set nuovo: un modello non peggiora su ciò che sapeva già fare. Un tipo di job
`distill` usa Jev o DeepSeek come insegnante per etichettare frame ([R6]). Le registrazioni portano
dal primo giorno il flag *intervento umano* (per DAgger) e l'obiettivo attivo (per rietichettare a
posteriori i tentativi dell'agente come dimostrazioni di ciò che è davvero successo, GCSL).
L'agente può proporre e lanciare una specifica; la promozione di un modello che agisce sul pad
richiede il sì del proprietario. Dettagli e numeri di fattibilità: [R5].

## 12. Osservabilità e misure

Metriche per sessione (file JSONL + riepilogo): latenza percezione→input (p50/p95), tick persi del
mixer, CPU per componente, risvegli/ora, token per ora e hit di cache, costo, successo per azione/skill
/obiettivo, regole sospese. Ogni fase della roadmap ha una misura di uscita fra queste.

## 13. Budget di risorse su `ludus-pc` (misurato in fase 0: `docs/MISURE.md` §F0.3, Budget)

| Voce | Budget |
|---|---|
| chiaki-ng (decodifica VAAPI + rendering) | ≤ 1 core (misurati 0,42-0,48 sulla home) |
| `sense` livelli 0-1 a 30 Hz | ≤ 0,2 core (0,07 col piano di `chiaki-tap`; ~0,35 via PipeWire+GStreamer: fuori, in fase 1 lettore Rust) |
| OCR/embedding a richiesta | ≤ 1 core, a raffiche |
| micromodelli attivi | ≤ 1 core in totale (YOLOv8n@320 a 10 Hz 0,57; MobileCLIP-S0 al massimo 5 Hz) |
| `pad` + `rec` | ≤ 0,3 core *[stima: si misura in fase 1-2, quando esistono]* |
| harness Python a riposo | ~0 |
| **margine** per il sistema | ≥ 1,5 core: niente build, runner CI, emulatore Android né servizi di debug di altri progetti durante le sessioni (insieme valgono 2-3 core, misurato) |

## 14. Controllo remoto: gateway e app Compose

Il proprietario deve poter **seguire, comandare e correggere** l'agente anche fuori casa.

**Backend: `ludus-gateway`** (Rust, axum + tokio), binario separato da `ludusd` così un suo crash
non tocca il ciclo in tempo reale; parla con `ludusd` e `harness` sul socket Unix e li espone:

| Canale | Contenuto |
|---|---|
| WebSocket `/ws?token=` (JSON; nel gateway reale, non `/v1/ws`) | eventi e stato (schermata, focus, trigger che scattano, goal), flusso dell'agente (piano, risvegli, azioni, costo), chat con l'agente, comandi: pausa / riprendi / **stop** / obiettivo nuovo / risposte ad `ask_owner` / approvazioni di artefatti e modelli |
| WebRTC (crate `str0m`, sans-IO) | video 640×360 H.264 riusando l'encoder di `rec` (+ audio Opus opzionale); ripiego MJPEG a 5 fps |
| REST `/v1/…` | sessioni, metriche, artefatti (`registry.jsonl`), replay |
| `POST /v1/ask` (C5) | l'harness chiede `{question, kind: question\|approval, timeout_s}` e resta in attesa; il telefono riceve `{"type":"owner_ask",ask_id,kind,question}` (anche le domande aperte al collegamento), risponde `{"type":"owner_answer",ask_id,text?,approve?}`; a tutti `owner_ask_closed{ask_id,reason: answered\|timeout\|gone}`; l'harness riceve `{ask_id, answer\|null}` (`harness/src/ludus/owner.py`, token del dispositivo `harness`) |
| pad manuale | joystick e tasti a schermo dell'app come traccia con priorità `owner` (§4): l'umano scavalca sempre l'agente |

**Rete**: nessuna porta pubblica. `ludus-pc` entra nella mesh Headscale come nodo e il gateway ascolta
solo sull'IP mesh, con token per dispositivo oltre alle ACL della mesh. `ludus-pc` era già raggiungibile
come `LAN_IP` attraverso il subnet router `home-router`; è anche nodo diretto `MESH_IP` (2026-10-30,
`accept-routes` spento perché sta dentro la LAN annunciata) per non dipendere dal container del router.
**Notifiche** quando l'app è chiusa (`ask_owner`, regola sospesa, sessione caduta): bot Telegram già
esistente (topic dedicato nel supergruppo), poi eventualmente FCM.

**App**: Android nativa **Kotlin + Jetpack Compose** (`app/`), build con il reusable `android-ci` di
`build-kit`. I tipi del protocollo stanno in Rust (`ludus-proto`) e arrivano a Kotlin con **uniffi +
cargo-ndk** (lo schema di Riftgate `android-native/`): un solo contratto per demone, gateway e app.
Schermate: *Live* (video + overlay della percezione), *Agente* (piano, chat, costo/ora),
*Controlli* (pausa/stop, pad manuale), *Approvazioni*, *Sessioni* (replay, metriche).
