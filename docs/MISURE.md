# Misure su ludus-pc

Numeri reali su `ludus-pc` (Ryzen 5 2400G, 4c/8t, Vega 11, NixOS) che sostituiscono le *[stima]* di ARCHITETTURA.
CPU% = tempo CPU del processo / tempo di parete (100 = un core). Tutte le misure a un thread salvo dove scritto.

## F0.3 — percezione

Data 2026-10-30, sera. Sull'host giravano il desktop del proprietario (emulatore Android ~20%, quickshell,
browser); le misure Python sono lanciate con `nice -n 10`. Il carico medio nelle note è quello letto dal banco
all'avvio: è gonfiato da attività di altri (build di altri progetti nei minuti precedenti) e, per il VAAPI, dalla
generazione dei clip con x264/x265 fatta dallo stesso script. Con host quasi fermo (`vmstat`: ~85% idle) i tempi
di MobileCLIP sono risultati ~15% più bassi che col carico a 5: i p50 sotto vanno letti come ±15%.

| # | Misura | p50 | p95 | CPU% | Carico medio all'avvio | Note |
|---|---|---|---|---|---|---|
| 1 | `cv2.matchTemplate` TM_CCOEFF_NORMED, ROI 200×120, template 64×64, **grigio** | 0,39 ms | 0,63 ms | vedi nota | 2,0 | n=200; 0,39-0,44 ms in 4 lanci |
| 1 | come sopra, **BGR** 3 canali | 1,48 ms | 2,54 ms | 97 | 2,0 | n=200; p50 1,5-2,2 ms nei lanci |
| 2 | RapidOCR, ROI 400×60, configurazione **di default** | 3034 ms | 3240 ms | 99 | 2,0 | n=15: il default ingrandisce la ROI (limit_type=min, lato 736) |
| 2 | RapidOCR, ROI 400×60, `det_limit_type=max`, `det_limit_side_len=400`, senza cls | **78 ms** | 100 ms | 99 | 2,0 | n=200; testo letto correttamente |
| 3 | YOLOv8n @320, ORT CPU, fp16, 1 thread | 56,6 ms | 62,1 ms | 99 | 5,6 | n=200; 2 thread: 34,7 / 39,3 ms, 196% |
| 4 | MobileCLIP-S0 image encoder @256, ORT CPU, 1 thread | 130,5 ms | 152,6 ms | 99 | 1,6 | n=200; 2 thread: 76,3 / 85,2 ms, 198% |
| 5 | Decode H.264 1080p60, VAAPI (radeonsi) | 292 fps | — | 35 | 8,7 (*) | clip da 1200 frame |
| 5 | Decode HEVC 1080p60, VAAPI | 253 fps | — | 42 | 8,0 (*) | |
| 5 | H.264, software 1 thread (riferimento) | 189 fps | — | 101 | 8,2 (*) | |
| 5 | HEVC, software 1 thread (riferimento) | 110 fps | — | 99 | 7,3 (*) | |
| 5 | H.264 VAAPI con 4 core saturati (`yes`) | 287 fps | — | 43 | 7,3 (*) | il carico CPU non lo rallenta |
| 5 | HEVC VAAPI con 4 core saturati | 259 fps | — | 47 | 7,1 (*) | |
| 0 | Differenza di frame 640×360 grigio (absdiff + soglia + countNonZero) | 0,03 ms | 0,04 ms | 100 | 4,7 | n=500; il formato di `chiaki-tap` |
| 0 | Differenza di frame 1280×720 BGR, idem | 1,48 ms | 3,07 ms | 94 | 4,7 | n=500; il frame pieno della via PipeWire |
| 0 | Riduzione 1280×720 BGR → 640×360 grigio | 0,64 ms | 0,73 ms | 100 | 4,7 | n=500; solo per la via PipeWire |
| 0 | Colore medio su ROI 200×120 | 0,01 ms | 0,02 ms | 100 | 4,7 | n=500 |
| 0 | dHash 64 bit su ROI 200×120 | 0,08 ms | 0,09 ms | 100 | 4,7 | n=500 |
| 6 | Cattura PipeWire (portale xdph) **in più** rispetto a wlr-screencopy, appaiata | 18-49 ms | 24-62 ms | 22 + 3 | 2,3-6,4 | 3 serie, 80 pressioni; ~26 fps; vedi sotto |

(*) Gonfiato dalla generazione dei clip nello stesso script. I fps VAAPI sono a decode puro, senza rendering né
copia verso la memoria di sistema (`-hwaccel_output_format vaapi`, uscita `null`): in chiaki-ng c'è il costo in più
del display.

Note:

- **1, CPU% del grigio**: `process_time` ha dato 179-298% con `cv2.setNumThreads(1)` (il resto del banco rispetta il
  limite); non so se la causa sia un thread interno di OpenCV (IPP/FFT) o l'artefatto di misura, quindi il dato di CPU
  del caso grigio non è affidabile. I tempi di parete sì.
- **2, OCR**: il default di RapidOCR è inutilizzabile su ROI strette (3 s); con la ROI non ingrandita e senza il
  classificatore d'angolo (`use_cls=False`) sta nella stima ARCHITETTURA §5.2 (20-60 ms) solo con un margine: 78 ms
  a un thread, thread ORT non provati.
- **3, YOLO**: ONNX scaricato da <https://huggingface.co/unity/inference-engine-yolo> (`models/yolov8n.onnx`, fp16,
  statico a 640) e portato a 320 con `bench/yolo_320.py` (ingresso, Reshape e costanti di ancore/stride riscritte;
  uscita `[1,84,2100]`). Un export vero con `imgsz=320` non è stato fatto (richiede torch + ultralytics, la rete
  di ludus-pc scarica a ~0,3 MB/s). Il grafo è fp16 e ORT CPU converte: un export fp32 potrebbe essere più veloce. A 640
  lo stesso modello: 206 ms (1 thread), 131 ms (2 thread).
- **4, MobileCLIP**: ONNX da <https://huggingface.co/Xenova/mobileclip_s0> (`onnx/vision_model.onnx`, fp32, ingresso
  256, uscita 512). Ingresso casuale: il tempo non dipende dai valori.
- **0, livello 0**: misurato il 2026-10-30 alle 22:00 (`vision_bench.py --solo livello0 --n 500`), frame casuali.
  Col piano ridotto di `chiaki-tap` tutto il livello 0 sta sotto 0,1 ms; con il frame pieno della via PipeWire la
  sola riduzione costa 0,64 ms. Lo stesso lancio ha rifatto il template: 0,37 / 1,24 ms (grigio / BGR), come sopra.
- **6, PipeWire**: collaudo dichiarato del 2026-10-30, 21:48-21:55, stream come in §F0.5 (uscita headless `LUDUS`,
  home PS5). `bench/pw_cattura.py` apre una sessione del portale ScreenCast (`jeepney`) e legge il nodo con
  `gst-launch-1.0 pipewiresrc always-copy=true ! videoconvert ! BGRx ! fdsink` (GStreamer da `nix shell`, non
  installato); il picker di xdph è sostituito per il collaudo da `bench/xdph_picker.sh` via un
  `~/.config/hypr/xdph.conf` temporaneo, tolto a fine misura. `bench/latenza_input.py --pipewire` misura le due
  catture sulla **stessa** pressione: la differenza appaiata pw−wf toglie la parte PS5/rete e resta il costo della
  via PipeWire.

  | Serie | n | wf p50/p95 | pw p50/p95 | pw−wf p50/p95 (min-max) | fps wf / pw | carico medio |
  |---|---|---|---|---|---|---|
  | 21:48 | 30 | 186 / 213 ms | 219 / 251 ms | 34 / 46 ms (22-48) | — | 2,3→5,9 |
  | 21:52 | 30 | 186 / 205 ms | 231 / 257 ms | 49 / 62 ms (12-65) | 31 / 26 | 5,8-6,4 |
  | 21:54 | 20 | 177 / 203 ms | 192 / 219 ms | 18 / 24 ms (9-26) | 30 / 26 | 6,4 |

  La via PipeWire arriva **18-49 ms dopo** la cattura screencopy diretta (p50; p95 fino a 62 ms) e a ~26 fps
  contro ~30: sta nella stima di ARCHITETTURA §5.1 (35-70 ms) solo se si conta anche il frame di screencopy che
  wf-recorder stesso aggiunge. La forte variazione fra le serie viene dal carico di altri progetti (riftgate
  ~1 core, emulatore Android 0,4-1,3 core). CPU della cattura: `gst-launch` 22% (copia + videoconvert), xdph 3%,
  il lettore Python 15% (estrae la regione, comprende il banco); Hyprland sale a ~55% con tre client screencopy
  (specchio, wf-recorder, xdph): non separato. Non provato: DMA-BUF senza `always-copy`, un lettore in Rust.
- I modelli stanno su ludus-pc in `~/.cache/ludus-modelli/` (fuori da git); `.gitignore` copre anche `/bench/models/`.
- Il progetto `bench/` ha `opencv-python-headless` come dipendenza diretta, ma `rapidocr-onnxruntime` tira dentro
  anche `opencv-python`: le due coesistono nel venv, e `cv2` caricato può essere quello non headless.

### Budget di ARCHITETTURA §13 con i numeri misurati

Unità: 1 core = 100% di un thread hardware (ludus-pc ne ha 8 su 4 core fisici). Fonti: righe sopra, §F0.5 e il
campionamento di `/proc/<pid>/stat` su 30 s durante il collaudo PipeWire (2026-10-30 21:52).

| Voce | Budget (stima) | Misurato | Esito |
|---|---|---|---|
| chiaki-ng, decodifica + rendering, stream sulla home | ≤ 1 core | 0,42-0,48 core | dentro; in un gioco con molto moto non misurato |
| `sense` livelli 0-1 a 30 Hz, via `chiaki-tap` (640×360) | ≤ 0,2 core | diff 0,03 + 5 ROI (colore, dHash) 0,5 + 5 template grigi 1,9 ms ≈ 2,4 ms/frame → **0,07 core** | dentro |
| `sense` livelli 0-1 a 30 Hz, via PipeWire (fasi 1-2) | ≤ 0,2 core | cattura gst 0,22 + xdph 0,03 + riduzione 0,64 ms×30 (0,02) + livelli 0-1 0,07 ≈ **0,35 core**, più il lettore | **fuori**: la via PipeWire con GStreamer non sta nel budget; in fase 1 un lettore Rust senza videoconvert, poi `chiaki-tap` |
| OCR a richiesta | ≤ 1 core a raffiche | 78 ms su 1 core per ROI | dentro |
| micromodelli / rivelatori | ≤ 1 core in totale | YOLOv8n@320 a 10 Hz 0,57 core; MobileCLIP-S0 a 10 Hz 1,3 core | YOLO dentro; MobileCLIP **≤ 5 Hz** (0,65 core) o solo su schermata nuova |
| `pad` + `rec` | ≤ 0,3 core | non misurato (non esistono ancora: F1.x per `pad`, fase 2 per `rec`) | resta *[stima]* fino alla fase 1 |
| margine per il sistema | ≥ 1,5 core | desktop del proprietario: Hyprland 0,55, quickshell 0,6, emulatore Android 0,25-1,3, riftgate di un altro progetto 1,0-1,25 core; carico medio 2-6 | il margine c'è solo se emulatore e build di altri progetti sono fermi |

Totale di Ludus in sessione (chiaki + sense via PipeWire + un micromodello a 10 Hz + OCR a raffiche): ~1,5-2,5
core su 8 thread. Il collo di bottiglia non è Ludus ma il resto di ludus-pc: con l'emulatore e riftgate attivi il carico
medio sale a 6 e le latenze peggiorano (§F0.5, serie a carico 18). La regola «niente build né runner CI durante
le sessioni» va estesa ad emulatore e servizi di debug di altri progetti, o le misure di sessione vanno lette col
carico accanto.

### Rifare le misure

Livello 0 e template: `scripts/agent/remoto.sh -- uv run --directory bench python vision_bench.py --solo livello0`.
PipeWire: stream aperto come in §F0.5, poi su ludus-pc `~/.config/hypr/xdph.conf` con
`screencopy { custom_picker_binary = <bench>/xdph_picker.sh }`, `echo LUDUS > $XDG_RUNTIME_DIR/ludus-picker`,
`systemctl --user restart xdg-desktop-portal-hyprland` e, dentro
`nix shell nixpkgs#gst_all_1.gstreamer.bin nixpkgs#gst_all_1.gst-plugins-base nixpkgs#pipewire` con `GST_PLUGIN_PATH`
sulle tre `lib/gstreamer-1.0` (gstreamer.out, plugins-base, pipewire),
`LUDUS_COLLAUDO=1 uv run --no-project --with jeepney python latenza_input.py --pipewire -n 30`. Dopo: togliere
`xdph.conf` e il file segnale, `systemctl --user stop xdg-desktop-portal-hyprland`.

```bash
scripts/agent/remoto.sh -- uv run --directory bench python vision_bench.py          # 1-4, ~10 min
scripts/agent/remoto.sh -- uv run --directory bench --with onnx python yolo_320.py \
  ~/.cache/ludus-modelli/yolov8n.onnx ~/.cache/ludus-modelli/yolov8n-320.onnx        # solo la prima volta (percorsi assoluti)
scripts/agent/remoto.sh -- bash bench/vaapi_bench.sh                                 # 5
```

Prima: `ssh ludus-pc uptime` con carico < 2 e niente build in `ps`. Il primo `uv run` scarica ~200 MB (≈20 min a 0,3
MB/s): il tetto di 1500 s di `remoto.sh` può scattare, il rilancio riparte dalla cache di uv.

## F0.4 — gamepad uinput dentro il Flatpak di chiaki-ng

Data 2026-10-30, 20:40-20:47, collaudo dichiarato (`LUDUS_COLLAUDO=1`) **senza stream aperto**: nessun valore è
arrivato alla PS5. `bench/pad_probe.sh` lancia `bench/sdl_reader.py` dentro il Flatpak
(`flatpak run --command=python3 io.github.streetpea.Chiaki4deck -`, con la stessa `/app/lib/libSDL2-2.0.so.0` che
usa `chiaki`: è sdl2-compat 2.32.68 sopra SDL3), poi crea con `bench/pad_probe.py` un pad uinput con identità Xbox
360 (`045e:028e`, assi `fuzz=0 flat=0`) e invia 56 valori noti; `pad_probe.py --confronta` dà l'esito. 5 giri.

| Domanda | Esito |
|---|---|
| `/dev/uinput` scrivibile da `gabry` | sì, ACL `user:gabry:rw-` (uaccess del seat), nessuna regola udev né modifica a `/etc/nixos` |
| SDL nel Flatpak vede l'hotplug (senza `/run/udev`, che nel sandbox manca) | sì, 5/5: `Xbox 360 Controller`, `SDL_IsGameController` vero; anche la rimozione |
| Latenza di hotplug (creazione uinput → evento SDL) | 112-126 ms (5 giri, carico medio 2-13) |
| Levette int16 | identiche su LEFTX/LEFTY/RIGHTX/RIGHTY: −32768, −16384, −1000, −1, 0, 1, 7, 1000, 12345, 32767 arrivano uguali, nessuna dead-zone né curva |
| Grilletti 0..255 | arrivano come `v·32767//255`; il valore 1 (→128) **non arriva** (SDL filtra il primo gradino); 128 e 255 esatti |
| Tasto ✕ (`BTN_SOUTH`) | down/up come tasto 0 (A) del GameController |

**Decisione: piano A** (ARCHITETTURA §4): il pad uinput basta, la patch `chiaki-tap` per l'input non serve.
Note:
- Il DualSense del proprietario resta collegato e visibile a SDL accanto al pad virtuale: chiaki-ng fonde i due
  (`chiaki_controller_state_or`), quindi in sessione il proprietario può sempre intervenire (priorità `owner`).
- Non provato qui: la schermata di prova controller della GUI di chiaki-ng (il desktop è del proprietario); la
  prova SDL usa la stessa libreria nello stesso sandbox. Il passaggio fino alla PS5 lo chiude F0.5 con lo stream.
- I grilletti a 1/255 sono persi: il mixer non deve contare su pressioni sotto ~2/255.

Rifare: `scp bench/pad_probe.{py,sh} bench/sdl_reader.py ludus-pc:.cache/ludus-f04/ && ssh ludus-pc 'cd ~/.cache/ludus-f04 && LUDUS_COLLAUDO=1 ./pad_probe.sh'`
(il Flatpak non vede la home del repo: il lettore arriva da stdin).

## F0.5 — latenza input→schermo

Data 2026-10-30 20:53, collaudo dichiarato. chiaki-ng (`stream PS5-563`, risveglio dal riposo automatico) gira a
schermo intero su un'uscita **headless** di Hyprland (`hyprctl output create headless LUDUS`, 1280×720, posta
lontano dal monitor del proprietario; workspace `ludus`), audio su un null sink `ludus` (`SDL_AUDIODRIVER=pulseaudio
PULSE_SINK=ludus`): il desktop del proprietario non viene toccato. **Il pad uinput pilota la PS5 anche con la finestra
di chiaki senza fuoco** (chiaki-ng lo apre come «Controller 1: Xbox 360 Controller»). `bench/latenza_input.py` preme
D-pad destra/sinistra alternati sulla fila dei giochi; `wf-recorder` cattura la regione della fila (frame ogni ~21 ms)
e il primo frame cambiato dà la latenza.

| n | p50 | p95 | min | max | carico medio |
|---|---|---|---|---|---|
| 20 | 183 ms | 204 ms | 148 ms | 218 ms | 18 (build Java/Rust di altri progetti) |
| 30 | 166 ms | 194 ms | 134 ms | 211 ms | 2,8-4 (21:37; residuo: chiaki 42%, specchio 45%, emulatore Android 25%) |

Comprende: input SDL→chiaki→rete→PS5, animazione della UI PS5 fino al primo pixel che cambia, codifica, decodifica
Vulkan, composizione e cattura (+0-21 ms). Con lo stream aperto il carico non scende sotto ~3 (chiaki e specchio
sono parte del collaudo): la seconda riga è la condizione realistica e la cifra da usare nel budget (§13), **p50 ~165
ms**, ben sopra l'attesa di 40-100 ms. In fase 1 si rifà con la cattura in Rust (timestamp per frame, senza la pipe
di `wf-recorder`) per separare la parte PS5/rete da quella locale.
Il proprietario guarda da `bench/specchio.sh` (finestra ffplay di sola lettura sul suo workspace 1).

## F0.6 — DeepSeek sui frame PS5

Data 2026-10-30, da `ludus-pc`, `bench/llm/deepseek_frames.py` (`deepseek-flash`, `https://api.deepseek.com`, ~48 chiamate). Frame:
**20 scelti su 30 disponibili** (non 50), ridotti a 512×288 JPEG q85. Dati grezzi in `~/.cache/ludus-bench-llm/ds.json` su ludus-pc.

- **L'API accetta le immagini** (`image_url` con data URL, formato OpenAI). Token: stesso prompt di 101 token solo testo, 294 con un frame
  512×288 (thinking attivo di default) → **~193 token per immagine**; con `thinking: disabled` il prompt è 268 (→ ~167). Costante su tutti i frame.
- **Qualità**, domanda «che schermata è e che testo leggi», classi come in `fixtures/frames/INDEX.json`:
  senza thinking **13/20** classi giuste (completion media 105 token, p50 1,05 s, max 3,6 s); con thinking **11/20** (completion media
  1506 token, p50 1,19 s, max 3,0 s). Errori quasi tutti `store`/`hub_gioco`/`centro_controllo` letti come `home`. Il **testo** letto è
  corretto e abbondante (titoli, voci di menu, orologio, descrizioni). Con thinking `max_tokens` basso (300) consuma tutto il budget e
  la risposta esce vuota: servono ≥ ~2000.
- **Tool `strict`**: funziona, anche con thinking attivo, su `https://api.deepseek.com/beta` (200, 0,84 s, `tool_calls` con enum rispettato, `reasoning_content` presente) e anche su `/` senza `/beta` (200, 2,5 s). Nessun errore.
- **Cache del prefisso**: prefisso di 10 855 token: 1ª chiamata `prompt_cache_hit_tokens` 0 / miss 10 855; 2ª e 3ª hit **10 624** / miss 231 (blocchi da 128). Campi: `prompt_cache_hit_tokens`, `prompt_cache_miss_tokens`, `prompt_tokens_details.cached_tokens`. Anche il prompt con immagine ha avuto 128 token in cache alla ripetizione.

**Decisione: immagini a DeepSeek — sì**, come lettore di testo/UI nel ciclo lento dell'agente (≈190 token a frame, ~1 s), **non** come classificatore
di schermata: 65 % (55 % con thinking, che non migliora e costa 14× i token di uscita) è troppo poco; per la classe si usa Jev/riflessi (F0.7).
Non verificato: le etichette a mano di INDEX.json non sono state ricontrollate (frame di transizione possibili), una sola prova per frame, nessuna variante di prompt.

## F0.7 — Jev sui frame PS5

Data 2026-10-30, da `ludus-pc`, `bench/jev/jev_frames.py <cartella> solo-A` (`jev-latest`, `choice` a 7 opzioni con descrizioni, immagine via `assets`/`data_base64`
con header `TypeSafe-Danger-Zone-Images: true`, formato da docs.typesafe.ai/images.md). **50 frame** (fixtures commit 5f9c690), 512×288, 66 chiamate.

- **Accuratezza complessiva 31/50 (62 %)**: 49 risposte, 1 timeout a 30 s (contato come errore). Latenza dell'ultimo tentativo: **p50 1,01 s, p95 1,98 s**.
- Per classe: impostazioni 4/4, home_app 5/5, libreria 3/3, home 2/2, store 9/15, hub_gioco 8/14, **centro_controllo 0/7**.
- Errori: centro_controllo→store 6 e →home 1, store→home 6, hub_gioco→home 5 (+1 risposta vuota).
- **16 risposte 529 `system_overloaded`** su 66 chiamate (24 %), ripetute con attesa 2-8 s (max 4 tentativi); 1 `TimeoutError`.
- Prova precedente su 30 frame: 20/30 (67 %), p95 4,2 s; a 1280×720 su 10 frame 7/10, p95 5,6 s. Input ~1000 token per immagine.

**Conclusione**: Jev su immagine azzecca bene le schermate con testo grande e fisso (impostazioni, home_app, libreria) ma non distingue
centro_controllo (che è una sovrapposizione sulla schermata sotto) né separa store/hub_gioco/home; 62 % non basta come classificatore unico,
e la disponibilità (24 % di 529) esclude il ciclo veloce (già escluso dalla regola 3). Uso ragionevole: gating o verifica d'esito a
sì/no (`noul`), non la classe della schermata. Non verificato: etichette a mano, effetto di criteri migliori (centro_controllo ha una descrizione mia, da rivedere), variazione col carico del servizio.

## F1.9 — riconoscimento schermate (fixtures)

Data 2026-10-30, `ludus-pc` non coinvolto (CPU di dev-server, aarch64). Rilancio: `cargo run --release -p ludus-sense --example screens_loo`
(variabili `THR` soglia, `ROIS` JSON `[[x,y,w,h],…]`; il test `cargo test -p ludus-sense precisione_sulle_fixtures` fa lo stesso e si salta se i PNG mancano).
dHash 9×8 a 64 bit sul frame intero in grigio, nessuna ROI; leave-one-out sui 50 frame di `fixtures/frames/`, riferimenti = gli altri 49, soglia 0,35 di distanza di Hamming normalizzata.

- **Precisione 50/50 (1,000)**: centro_controllo 7/7, home 2/2, home_app 5/5, hub_gioco 14/14, impostazioni 4/4, libreria 3/3, store 15/15. Le ROI non servono.
- Soglia: 0,30 è il minimo con 50/50; 0,20 → 0,90, 0,10-0,15 → 0,88 (campioni scartati come `unknown`).
- Tempo: **2,5 ms per frame** (`classify` su 1280×720 con 50 riferimenti, `--release`, aarch64 di dev-server; domina il ridimensionamento del frame, il confronto è trascurabile). Su `ludus-pc` (x86) non misurato.
- **Non misurato**: le schermate d'ingresso chieste da F1.9 (selezione utente, PIN, «console in standby», errori di connessione) NON sono nelle fixtures: servono frame nuovi da ludus-pc / F0.10. Non misurato nemmeno il rifiuto come `unknown` di schermate mai viste, né la tenuta ai frame di sessioni diverse (i 50 frame vengono da una sola sessione, quindi il 100 % può essere ottimistico).

**Aggiornamento 2026-10-31 00:30** (frame d'ingresso da `ludus-pc`): 7 frame nuovi presi con `ludus snap` durante tre `ludus up` dal riposo
(sorgente wfrec di ludusd, 1280×720): `chiaki.idle` 2 (vista grigia uniforme di chiaki-ng, luma 17, deviazione 0), `chiaki.connecting` 3
(nero con spinner e testo in basso; uno è un frame di passaggio con la striscia grigia in alto), `centro_controllo` 2 (lo stream arriva
sempre sul centro di controllo). Il video di F0.10 (`~/ludus-fixtures/20261030-221418/`, schermo intero con le barre del
desktop) non ha selezione utente né errori di connessione, e la cornice è diversa dalla sorgente di ludusd: non usato.
- Senza ROI: **54/57 (0,947)**, errori chiaki.connecting→chiaki.idle (il frame di passaggio), store→centro_controllo, centro_controllo→store.
- Con la ROI `[[0,0,1280,80]]` (striscia alta, ora `DEFAULT_ROIS`): **56/57 (0,982)**, resta il frame di passaggio; uguale con due metà o
  quattro quadranti, peggio con la sola striscia bassa (55/57). Il dHash ignora la luminosità: grigio uniforme e nero quasi uniforme
  differiscono solo per lo spinner.
- Tempi di `ludus up` dal riposo (stesse prove): 14 s e 18 s fino a `stream Up`; il primo `up` dopo ~25 min di riposo ha fatto due
  timeout di connessione da 30 s prima dello stream (~2,5 min): la PS5 accetta la sessione in ritardo, causa non misurata.
- **Dal vivo su `ludus-pc`** (00:31, ludusd `16c8b8a` con `LUDUS_SCREENS=~/ludus-fixtures/frames`): il gioco fermo dietro il centro di
  controllo veniva classificato `ps5.centro_controllo` (i due riferimenti nuovi hanno la stessa scena di Honkai: Star Rail come sfondo).
  Aggiunti 4 frame `game.hsr` (gioco in esplorazione, uno con la camera ruotata) come negativi: 61 frame, LOO senza ROI 54/61; con
  `[[0,0,1280,80]]` 57/61 (centro→gioco); con la striscia bassa `[[0,640,1280,80]]` 59/61; **con basso + alto (ora `DEFAULT_ROIS`)
  60/61 (0,984)**, resta il frame di passaggio dello spinner.
- Ripresa dal vivo con le ROI nuove (00:40, `ludus events` durante `ludus up` e pad O/PS/O): `chiaki.idle` (conf 1,0) →
  `chiaki.connecting` (0,94, dopo 4,5 s) → `game.hsr` (0,84, stream Up a 10 s) → `ps5.centro_controllo` (0,71) → `game.hsr` (0,87):
  5/5 cambi giusti, nessun cambio spurio; sorgente a ~30 fps con la classificazione a 10 Hz.
- Home dal vivo (00:38-00:40): PS breve apre il centro di controllo, `DN` porta il fuoco sull'icona Home, `X` apre la home (PS tenuto
  ≥ 800 ms è bloccato dalla sicurezza del pad). Il centro col fuoco sulla barra era preso per `game.hsr`: aggiunti `ps5_e03-05`
  (centro col fuoco sulla barra, home del gioco): **LOO 62/64 (0,969)** con `DEFAULT_ROIS` (errori: il frame di passaggio dello spinner,
  un `game.hsr`→centro), classify 2,5-3,6 ms con 64 riferimenti. Ripresa: O, PS, DN, O, PS, DN, X → `ps5.home` (0,76) →
  `ps5.centro_controllo` (0,85) → `ps5.home` (**0,97**) → centro (0,85) → `ps5.home` (0,97): 5/5 cambi giusti, nessun `unknown_screen`,
  snap della home a conferma. Nel giro precedente (fixture e03-05 non ancora presenti) due `unknown_screen` durante l'animazione verso
  la home (conf 0,62-0,64, soglia 0,65) e un cambio errato centro→gioco.
- Errori di connessione (2026-10-31 09:21-09:45, `ludus-pc`): chiaki-ng in modalità `stream` **non ha schermate d'errore**. Host
  irraggiungibile (LAN_IP): 23 snap di ludusd a 1 s, tutti spinner (`chiaki.connecting`) o vista vuota, 4 richieste di sessione
  e uscita con **exit 0 dopo ~22 s**; nick non configurato: `No configuration found for 'PS5-000'` su stderr, exit 1 subito, nessuna
  finestra. Il log di sessione (`[I]`/`[E]`, con colori ANSI) va su **stdout**, i fatali su stderr. Quindi l'errore si riconosce dal
  log: il supervisore legge stdout+stderr e tiene la prima `[E]` del tentativo (o l'ultima riga se esce ≠ 0), `status.stream_error` e
  una `notif` al cambio (test `ludus-life` `errore_di_connessione_dal_log_*`, `uscita_con_errore_*`). Dal vivo con una seconda
  istanza di ludusd (socket a parte, `stream` dirottato sull'IP sbagliato, discover/wakeup veri): `notif` «stream: Session request
  connect failed: No route to host» a 23,9 s, poi `down`/`reconnecting` col backoff; subito dopo l'istanza vera `up` → `ps5.home`
  in 6 s e `down` → Standby (lo stdout letto non cambia lo stream).
- Restano non misurati: selezione utente (non si presenta dal riposo, F1.10), il rifiuto `unknown` su schermate mai viste, la CPU in
  più su `ludus-pc`.

## F1.8 — sense v0 (frame dello stream)

Data 2026-10-30, `ludus-pc`, `ludusd` release con `LUDUS_SENSE=wfrec` (`wf-recorder -o LUDUS -r 30 -c rawvideo -x bgr0`, 1280×720, 3,5 MB a frame), stream di chiaki-ng aperto (Honkai: Star Rail).

- **fps ricevuti: 30,1** (602 frame in 20 s dal campo `frames` di `ludus status`).
- **CPU**: `ludusd` 14 % di un core (286 tick su 2000 in 20 s: lettura di 105 MB/s da pipe + copia in anello); `wf-recorder` ~48 % di un core (483 tick in 10 s).
- `ludus snap /tmp/x.png`: PNG da 1,1 MB, immagine corretta dello stream. Tempo di codifica PNG non misurato.
- Non misurato: latenza frame→ludusd, perdita di frame sotto carico del compositor, tenuta su ore.

## F1.2-F1.4 — da `ludus-pc` spento a `ludusd` attivo

Giro notte/mattino del 2026-10-31: `ludus-notte` alle 00:50 (prima: stream Up su ps5.home; dopo:
console Standby, stream Down) e poweroff 00:51. `ludus-pc` si è riacceso alle **08:03:49** (kernel), *prima*
del WoL di `ludus-mattino` delle 08:10 («already on»: chi l'ha acceso non è noto, forse un'accensione
programmata del firmware o il proprietario), quindi la riga «F1.2: … 1 s dopo il primo WoL» di
`mattino.sh` non misura il risveglio.

| tratto | tempo |
|---|---|
| firmware + loader (`systemd-analyze`) | 7,1 s + 6,0 s |
| kernel → autologin SDDM di gabry (Hyprland, seat0) | 11 s (08:03:49 → 08:04:00) |
| kernel → `ludusd` attivo (`ActiveEnterTimestamp` 08:04:00) | 11 s |
| **accensione → `ludusd` attivo** | **~24 s** (senza il POST prima di UEFI) |

- F1.3: SDDM autologin → `start-hyprland --user gabry --autologin`, sessione 2 su tty1, senza tastiera.
- F1.4: `systemctl --user is-active ludusd` → active dopo il login automatico.
- Non misurato: il tempo WoL → accensione (la prossima prova: `ludus-pc` spento davvero alle 08:10).

## F1.11 — cicli `ludus up` / `ludus down` (e F1.5, F1.6)

Su `ludus-pc` il 2026-10-30 23:19-23:23, PS5 in riposo connesso con Honkai: Star Rail sospeso, ludusd
del commit `378f7f1` come servizio utente, `chiaki_cmd` = `bench/chiaki_ludus.sh`, `sleep_cmd` =
`chiaki_ludus.sh --dormi`. Carico di `ludus-pc` **non scarico** (5-9: build di un altro progetto ed
emulatore Android): i tempi sono un limite superiore. Script del ciclo: `up`, attesa di `console Ready`
e `stream Up` (primo frame con immagine, `Frame::has_picture`), 5 s, `snap`, `down` cronometrato.

| ciclo | ready (s) | stream Up (s) | down → standby (s) |
|---|---|---|---|
| 1 | 2,1 | 7,2 | 8,6 |
| 2 | 7,4 | 13,0 | 8,7 |
| 3 | 7,2 | 14,5 | 8,6 |
| 4 | 7,2 | 12,6 | 8,7 |
| 5 | 7,2 | 14,4 | 8,7 |
| 6 | 7,2 | 14,2 | 8,7 |
| 7 | 9,1 | 17,2 | 8,6 |
| 8 | 7,2 | 14,2 | 8,7 |
| 9 | 7,5 | 12,4 | 8,5 |
| 10 | 7,2 | 14,6 | 8,7 |

- **10/10** cicli completi, nessun chiaki-ng rimasto dopo `down`, `console Standby` dopo ogni `down`.
- **Mediane**: risveglio a `ready` **7,2 s** (F1.5: < 30 s, 10/10), stream con immagine **14,2 s**,
  `down` fino a `standby` **8,65 s** (1,5 s di attesa di GoToBed + ~7 s perché `discover` dica standby).
  Ciclo 1 più veloce: la PS5 non era ancora del tutto a riposo.
- Dopo il risveglio la PS5 mostra il centro di controllo sopra il gioco (snap dei cicli 1, 5, 10).
- **F1.6**: `kill -KILL` di chiaki-ng con lo stream su → `Down` 0,3 s, `Reconnecting` 1,3 s, `Up` con
  immagine **9,9 s**. Prima di `has_picture` lo stesso kill dava `Up` a 2,9 s sulla vista grigia di
  chiaki-ng in connessione (falso).
- Il riposo non usa il pad: `--dormi` chiude la finestra e chiaki-ng, con `disconnect_action=sleep`
  nella sua config separata (`~/.var/app/io.github.streetpea.Chiaki4deck/config-ludus/`), manda GoToBed.
  Il percorso col pad (PS → giù → destra fino ad Alimentazione → X → X) funziona a mano ma alla cieca
  non è robusto: se il centro di controllo è già aperto, PS lo chiude e gli input vanno al gioco.
- Non misurato: `up` da `ludus-pc` spento (WoL + autologin, F1.3/F1.4), riavvio del runner CI.

### Cancello 1: `ludus up` fino a `screen.changed ps5.home` (2026-10-31 08:24-08:41)

ludusd di `c4acf04`+`7a2a1d1` (navigazione alla home) come servizio utente dopo il riavvio di `ludus-pc`;
carico **non scarico** (4-7: emulatore Android e `riftgate-native` di un altro progetto). Ciclo: `ludus
events` in ascolto, `up`, attesa della `notif` «up: home raggiunta», snap, 3 s, `down` fino a `console
Standby`, 20 s di pausa. PS5 messa a riposo sulla home (nessun gioco aperto).

| ciclo | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
|---|---|---|---|---|---|---|---|---|---|---|
| up → home (s) | 45,1 | 7,3 | 51,7 | 7,4 | 56,2 | 7,3 | 7,4 | 51,9 | 7,4 | 18,4 |
| down → standby (s) | 8,6 | 8,6 | 8,7 | 8,7 | 9,0 | 8,7 | 9,0 | 8,7 | 8,7 | 8,8 |

- **10/10** con `screen.changed ps5.home` e la `notif`; **mediana up → home 12,9 s**, down → standby
  8,7 s. Un primo giro in più (non contato) è partito con lo stream già su: `up` non fa niente se il
  ciclo di vita è già attivo.
- Due popolazioni: ~7 s quando la PS5 risponde subito `ready`, ~50 s quando la sveglia dura ~45 s prima
  di `connecting` (lo stream poi impiega ~5 s). Si alternano; la causa non è misurata.
- La PS5 a riposo senza un gioco aperto riprende sulla home: questi cicli non esercitano la navigazione
  (home raggiunta in 0,1-0,3 s dal primo frame).
- Dopo il riavvio di `ludus-pc` il workspace `ludus` nasceva su DP-1 e sense vedeva l'uscita LUDUS vuota
  (quattro riconnessioni da 30 s): corretto in `bench/chiaki_ludus.sh` (`84e990b`).
- Navigazione dal gioco (HSR sospeso → `down` → `up`): `DN; X` sul centro porta a `ps5.hub_gioco`, poi
  `LT` → `ps5.home` (`0e74310`). `LT` sulla barra del centro gira da Home all'icona di accensione: con
  `X` la PS5 è andata a riposo (08:51), quindi mai usato.

**Dal gioco, 10 prove** (09:00-09:10, `0e74310`; ogni prova: home → RT, X in HSR → `down` → 20 s → `up`):

| prova | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
|---|---|---|---|---|---|---|---|---|---|---|
| up → home (s) | 51,1 | 10,9 | 52,6 | 10,9 | 53,5 | 14,0 | 49,9 | 11,3 | 49,0 | 11,4 |
| navigazione (s) | 3,4 | 3,3 | 5,0 | 3,4 | 3,7 | 6,9 | 3,8 | 2,7 | 2,6 | 2,9 |

- **10/10** a `ps5.home`; navigazione dal primo frame **mediana 3,4 s**, up → home mediana 31,5 s (le
  stesse due popolazioni della sveglia). Passi: `DN; X` → `hub_gioco` → `LT`; nella prova 6 il primo
  `DN; X` è tornato al gioco e la ripresa prevista (`O`, `PS`, di nuovo `DN; X`) ha funzionato.

**Ripresa del 2026-10-31 09:37-09:46** (`59ca7ed`: lo supervisore ora legge stdout/stderr di chiaki-ng),
carico 2,5-5,5, PS5 a riposo sulla home. Ciclo: `up`, attesa di `console Ready`, `stream Up`, `schermata
ps5.home` (polling di `status` a 0,5 s), snap, fps da `status.frames` su 2 s, `down` fino a `console Standby`.

| ciclo | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
|---|---|---|---|---|---|---|---|---|---|---|
| ready (s) | 12,8 | 2,0 | 2,6 | 2,6 | 2,6 | 2,1 | 2,6 | 2,6 | 2,6 | 2,6 |
| up → home (s) | 18,0 | 7,8 | 7,9 | 7,8 | 7,8 | 7,8 | 7,8 | 7,9 | 7,8 | 7,9 |
| down → standby (s) | 8,6 | 8,6 | 8,7 | 8,7 | 8,6 | 8,6 | 8,7 | 8,7 | 8,6 | 8,7 |

- **10/10** a `ps5.home`, **mediana up → home 7,8 s**, 30 fps a ogni ciclo, F1.5 `ready` ≤ 12,8 s 10/10.
  Stavolta una sola popolazione dopo il primo ciclo (la sveglia lunga da ~45 s non si è vista).
- F1.6: chiaki-ng ucciso (SIGKILL) a stream su → di nuovo `stream Up` e `ps5.home` entro 20,8 s (limite
  superiore: lo script ha atteso 20 s fissi prima di guardare), poi `down` ok.
- F1.7: `ludus act "DN"` dalla home sposta il fuoco dalla barra dei giochi al widget Trofei, `UP` lo
  riporta (snap prima/dopo), poi `down` → Standby.
- F1.2-F1.4 non rilanciati (spegnere `ludus-pc` con altre sessioni aperte non è stato fatto): il boot di oggi
  dal poweroff notturno è nel journal, kernel 08:03:49 → sddm sceglie la sessione Hyprland 08:04:00,18 →
  ludusd `Started` 08:04:00,22 (~11 s dal kernel).
- Runner CI dopo `down` (cancello 1, «ludus-pc col runner riattivato»): journal di `github-runner-ludus-pc` del
  31/10, fermato dal ci-watcher alle 08:16:02 e **riavviato alle 08:16:32** (un giro del timer da 30 s),
  di nuovo «Listening for Jobs» alle 08:16:39. Dalle 08:17 resta fermo per l'emulatore Android di un altro
  progetto (marker `/run/ci-watcher-fermato`, visto alle 09:46), non per Ludus (nessun chiaki-ng vivo).

## F1.12 — registrazione v0 (`ludus rec`)

2026-10-30 23:54, `ludus-pc`, `ludusd` col servizio utente (`LUDUS_PAD=uinput`, `LUDUS_SENSE=wfrec` a 30 fps),
PS5 svegliata con `ludus up`, centro di controllo aperto. Sessione `~/ludus-rec/20261030-235453`:
`act RT` a 93888 ms, `act LT` a 95432 ms (pressioni di 80 ms, come chieste), poi `rec-stop` e `down`.

- Replay (`cargo run --release -p ludus-rec --example replay_info -- <sessione> --frame-at …`): frame a
  93793 ms col fuoco su Home, a 94748 ms sull'icona del gioco, a 96449 ms di nuovo su Home → input e video
  sullo stesso orologio.
- 163 frame in 18,9 s = **8,6 fps** effettivi (non 10: con sorgente a 30 fps il primo frame dopo 100 ms
  arriva a ~133 ms); **28 MB** per 18,9 s (≈ 1,5 MB/s, ~5 GB/ora a 320×180 raw).
- Audio (2026-10-31 00:05, `LUDUS_AUDIO=pw`: `pw-record` sul monitor dell'uscita predefinita, dove suona
  chiaki-ng): sessione `~/ludus-rec/20261031-000515`, 803 blocchi da 10 ms in 8,0 s, rms 955 e picco 7184 (audio
  vero della PS5), intervallo 331537-339566 ms contro 331548-339566 dei frame; passo fra blocchi 0-24 ms (datati
  all'arrivo: jitter di lettura fino a ~24 ms). `Replay::open` la riapre (75 frame, 9,4 fps). Limite: il monitor
  predefinito prende anche ciò che il PC suona per conto suo (`LUDUS_AUDIO_TARGET=ludus` per il null sink).

## F2.4 — token dell'osservazione compatta

Data 2026-10-31, da dev-server, `uv run --directory harness python ../bench/llm/obs_tokens.py` (`deepseek-flash`, thinking
disattivato, `max_tokens` 1; token = `prompt_tokens` dell'osservazione resa da `ludus.observe.render` meno quelli di un messaggio
di un carattere). Set: `harness/tests/data/observations.jsonl`, 26 osservazioni in 6 sequenze di navigazione (home, impostazioni,
libreria con notifica, store, centro di controllo, hub di un gioco) più una schermata sconosciuta, con i testi letti sulle fixture;
ogni osservazione passata da `delta()` come la vedrebbe l'agente.

- **Media 42,6 token** per osservazione (cancello ≤ 150). Intere (schermata nuova, con `el`): 7, media 72,9, max 115. Delta: 19,
  media 31,5, max 34.
- Non verificato: il set è scritto a mano sulle schermate delle fixture, non prodotto dalla percezione (F2.1-F2.3); da rimisurare sulle
  osservazioni vere del corridore (F2.13). `el` è troncato a 8 elementi nella resa (`MAX_EL`).

## F2.1 — cascata percettiva (livelli 0-2)

Data 2026-10-31, su `ludus-pc` (`scripts/agent/remoto.sh`, build release). **`ludus-pc` non scarico**: carico medio 3,97-4,37, un
`qemu-system-x86` (emulatore Android, ~0,7 core) e la sessione chiaki/ludusd attivi; i numeri sono quindi prudenti.

- **Livelli 0-1** (`cargo run --release -p ludus-sense --example cascade_bench $LUDUS_FIXTURES/frames`): flusso a 30 Hz
  simulato dalle 67 fixture, ogni schermata tenuta 30 frame, due template (130×30 e 30×25 alla scala di lavoro 640×360),
  6.030 frame. Due lanci: media **895 / 829 µs** per frame, p50 488 / 427 µs, p95 2.093 / 1.843 µs, max 40,9 / 17,7 ms
  (frame di cambio schermata con dHash + template). A 30 Hz = **0,025-0,027 core**: dentro il budget di ARCHITETTURA §13
  (≤ 0,2 core per i livelli 0-1) e sotto i ~5 ms per frame. Esclusa la conversione BGRx→grigio 640×360 (0,64 ms, §F0.3).
- Prima versione (template a piena scala su ogni frame di assestamento), su dev-server: p95 32 ms. Da qui la ricerca a metà
  scala con rifinitura ±2 px e i template solo sul primo frame fermo (o uno ogni 10 durante un cambio continuo).
- **Livello 2, OCR** (`cargo test --release -p ludus-sense --test it -- cascade --include-ignored`, `ProcessOcr` → `python -m
  ludus.ocr_server`, rapidocr 3.10, `Det.limit_type=max`, lato 400, senza cls): ROI 640×120 del titolo delle impostazioni
  letta come «Impostazioni»; **107-114 ms a caldo**, 3,6 s a freddo (avvio del processo e dei modelli; 44 s la prima volta
  con l'installazione del gruppo `ocr`). Gira nel thread `ludus-ocr`: il ciclo non lo aspetta.
- Non verificato: la cascata non è ancora agganciata a `ludusd` (oggi `on_screen_frame` usa solo il tracker dHash); il costo
  vero con lo stream va rimisurato quando lo sarà (F2.2/F2.3).

## F2.5 — harness v1 su un obiettivo vero

Data 2026-10-31 (sabato, fascia fuori picco), su `ludus-pc` con la PS5 vera (`LUDUS_COLLAUDO=1`, `ludus up` → `ps5.home`),
`scripts/agent/remoto.sh -- uv run --directory harness python -m ludus.agent "<obiettivo>"`; `deepseek-flash`, thinking
spento, OCR spento (ludusd senza `LUDUS_OCR`), tool `py` spento. Log in `~/.cache/ludus-agent/f25-prova{1,2}/agent.jsonl` su ludus-pc.
Ogni chiamata registra `hit`/`miss`/`out` (`prompt_cache_hit_tokens`, `prompt_cache_miss_tokens`, `completion_tokens`),
latenza e costo; l'esito si controlla con `ludus status` (schermata riconosciuta da ludusd, non dalla parola dell'agente).

| Obiettivo | Esito | Turni | Azioni | Tempo | Token hit / miss / out | Costo |
|---|---|---|---|---|---|---|
| «Apri le Impostazioni della PS5» | **riuscito** (ludusd: `ps5.impostazioni`) | 6 | 3 (+1 LAN rifiutata dal parser) | 18,1 s | 7.936 / 2.939 / 292 | **0,00064 $** |
| «Torna alla home e apri la Libreria» | fallito (25 turni esauriti) | 25 | 14 | 97,5 s | 58.752 / 11.492 / 986 | 0,0025 $ |
| prova 3: Impostazioni con la regola ✕ (look + expect) | fallito: ogni ✕ rifiutato dall'harness (difetto, corretto in 05a6746) | 25 | 8 | 220,6 s | 66.048 / 13.179 / 1.640 | 0,0032 $ |
| prova 4: Impostazioni, regola ✕ attiva | **riuscito** (ludusd: `ps5.impostazioni`, ✕ con look ed expect) | 20 | 9 | 80,3 s | 48.768 / 8.499 / 1.137 | **0,0021 $** |
| prova 5 (sessione 3, ludusd di main 7ff19d2 su ludus-pc): Impostazioni | **riuscito** (ludusd: `ps5.impostazioni`; ✕ con expect accettato da ludusd) | 12 | 5 | 46,0 s | 23.680 / 5.848 / 697 | **0,0014 $** |

- **Latenza per chiamata**: 0,7-5 s, media 2,5 s (prova 1) e 3,4 s (prova 2); la prima chiamata (prefisso tutto in miss,
  1.438 token) 3,4 s. Ogni `act` di un tasto costa ~0,88 s (80 ms di pressione + 0,8 s di assestamento per lo `screen.changed`).
- **Cache del prefisso**: dalla 2ª chiamata hit 1.280-3.584 token, miss 130-250 per un turno di solo testo. `look` porta
  ~400 token di miss (immagine PNG 1280×720) e, quando l'immagine precedente viene tolta dal contesto (§8.3: una sola
  immagine), la cache riparte da quel punto: hit da 2.304 a 1.664 nella prova 2.
- **Costo**: ~0,0001 $ per turno; il cancello di fase 2 (≤ 0,05 $ per compito) ha margine ×20 anche sul compito fallito.
- **Fallimento della prova 2**: l'agente non sa dov'è la Libreria nella home (11 `look` per capirlo) e senza testo letto
  (OCR spento) dipende dalle immagini; ci è passato attraverso il centro di controllo e ne è uscito con PS. È il lavoro
  di F2.7 (grafo `nav.json` e `goto`) e del playbook del sistema; il tempo per compito (≤ 60 s) è il vincolo che stringe.
- **Regola ✕ del 2026-10-31** (look nuovo + expect, un ✕ per screenshot): la prova 3 è fallita perché il ludusd di ludus-pc (11:11,
  anteriore a 658a648) risponde a `snap` senza `frame` e l'harness lo leggeva come «nessun look»; corretto (05a6746). Con la
  regola l'agente fa un `look` prima di quasi ogni passo (8 su 20 turni in prova 4): 80 s invece di 18 s, ~3× il costo.
  La regola vera di ludusd è installata su ludus-pc dal 2026-10-31 12:14 (build di 7ff19d2): `snap` restituisce il frame,
  `act X` senza `expect` è rifiutato dal vivo («✕ senza `expect`»), e la prova 5 riesce in 46 s (carico di ludus-pc ~13 per
  build di altri progetti: tempi non da cancello). La scadenza del look (30 s) è provata solo nei test.
- Non verificato: una sola prova per obiettivo; la fascia di picco (prezzo ×2) non è stata provata dal vivo, solo nei test.

## F2.3 — libreria delle schermate (31 classi)

Data 2026-10-31 12:17-12:45 (sessione 3), snap di ludusd su `ludus-pc` con la PS5 vera (`LUDUS_COLLAUDO=1`), carico di ludus-pc
~13 (build di altri progetti). 96 frame nuovi `fixtures/frames/f23_*` (163 in tutto, 31 classi): le 13 categorie delle
Impostazioni (pagina appena aperta e dopo ↓ nella colonna), la lista delle Impostazioni col fuoco su ogni voce, il popup
«impossibile… Riproduzione remota» (Schermo e video), la riconnessione dello stream, il centro di controllo sopra le
Impostazioni e sopra un gioco, i pannelli Download (anche col dettaglio «Installati di recente») e Notifiche, la scheda
Contenuti multimediali, l'app TV e video (Video, Musica, menu «…») e Zenless Zone Zero all'avvio. Misura:
`cargo run --release -p ludus-sense --example screens_loo` (leave-one-out, soglia 0,35).

| ROI | Leave-one-out | classify |
|---|---|---|
| due strisce (alto, basso) — prima | 135/163 (0,828); le pagine delle Impostazioni si confondono fra loro | 3,6 ms |
| + titolo intero [20,45,600,50] + colonna sinistra | 0,827 su 139 (set intermedio) | 4,6 ms |
| + titolo in 4 tasselli + colonna sinistra [0,100,440,540] — **scelte** | **158/163 (0,969)**, 30/31 classi riconosciute (maggioranza dei frame) | 4,8 ms |
| + colonna destra o pannello del centro di controllo | nessun guadagno | 5-6,5 ms |

- Errori residui: `impostazioni_accessori` (1/3, presa per `impostazioni` o `impostazioni_audio`), un `game.hsr` →
  `centro_controllo`, un `hub_gioco` → `unknown`, un `impostazioni_audio` → `impostazioni`.
- Dal vivo (ludusd con la libreria nuova, 12:39): home, Impostazioni riconosciute; durante lo scorrimento della lista
  ludusd ha dato per un istante `impostazioni_accessori` (prima di aggiungere le 13 liste come riferimenti): uno script che
  preme ✕ deve aspettare la schermata stabile e controllarla prima.
- Dal vivo con la libreria finale (12:45, 6 pagine aperte da script): `status` letto 3 s dopo ✕ giusto su 4/6; rilette
  fuori linea (`--example screens_classify`) 5/6 (Audio → `impostazioni_utenti`, distanza 0,070 contro 0,096). Fra
  pagine delle Impostazioni i margini sono di 1-3 bit su 448: il dHash dà la famiglia, la pagina va confermata dal
  titolo con l'OCR (livello 2 della cascata, `LUDUS_OCR`), non ancora acceso su ludus-pc.
- `ludus screen learn <etichetta> [<file.png>]` aggiunge un frame (o lo snap corrente) alla cartella di `LUDUS_SCREENS`
  (o `$LUDUS_WORKSPACE/ps5/screens`); ludusd la carica al riavvio.
- Incidente del collaudo: uno script di cattura a ciechi ha premuto ✕ fuori dal pannello previsto e ha avviato Zenless
  Zone Zero (nessun danno: nessun acquisto né salvataggio toccato; PS5 riportata alla home). Da allora gli script
  premono ✕ solo dopo aver controllato `ludus status`.
- **Titolo con l'OCR (2026-10-31, sessione 4, 14:20-14:43, carico di ludus-pc 3-11)**: la cascata dà al dHash solo la famiglia
  `ps5.impostazioni*`; un cambio verso la famiglia aspetta il titolo letto (ROI 0,0-1280×120, `TitleRule` in
  `ludus-sense/src/cascade.rs`, al massimo 3 s, poi vale il dHash). Fuori linea con RapidOCR su ludus-pc (test ignorato
  `ocr_vero_riconosce_tutte_le_pagine_delle_impostazioni`): **55/55** fixture delle Impostazioni. Dal vivo
  (`bench/lag_impostazioni.py --pagine`, ludusd con `LUDUS_OCR` e `LUDUS_UV`): **12/12 pagine + la lista = 13/13**, status
  giusto dopo 2,9-5,2 s dal ✕ (mediana ~3,9 s: assestamento + OCR ~0,4 s a caldo a carico 11). Contenuti delle pagine
  controllati sul foglio di miniature.
- **Ritardo degli input dopo una raffica (ipotesi di §F2.13): smentito.** `bench/lag_impostazioni.py` (stesso giorno, carico ~3):
  dopo `UP:150`×14 (azione 2,62 s) il primo `DN` sposta il fuoco entro 0,17-0,32 s dalla fine dell'azione, 3 prove su 3;
  raffiche `DN×k` dalla cima per k = 3, 5, 7, 9, 11, 12 arrivano sulla voce giusta 6/6 sia a 150 ms sia a 80 ms di pressione.
  Le pagine «sbagliate» di §F2.7/§F2.13 erano quindi errori di riconoscimento (margini del dHash), non di navigazione.

## F2.7 — goto dal vivo

Data 2026-10-31 (sabato) 13:05-13:08, su `ludus-pc` con la PS5 vera (`LUDUS_COLLAUDO=1`, workspace di prova `~/ludus-workspace-f27`,
`nav.json` ricreato a ogni corsa), `python -m ludus.nav_trial` (`harness/src/ludus/nav_trial.py`): 10 destinazioni, ognuna
dalla `ps5.home`, `goto` senza LLM, arrivo verificato con `ludus status` (assestamento fino a 4 s), ritorno alla home con ○.
Carico di ludus-pc: load average 4,1 (build di altri progetti), stream Up. Ogni ✕ passa da `x_guard` (snap fresco + expect, solo se
la schermata letta è la sorgente di un arco con ✕).

| Destinazione | Esito | Passi | Tempo |
|---|---|---|---|
| ps5.impostazioni | ok | 1 | 2,7 s |
| ps5.impostazioni_accessibilita | ok | 2 | 7,1 s |
| ps5.impostazioni_rete | ok | 8 | 26,0 s |
| ps5.impostazioni_sistema | ok | 6 | 21,5 s |
| ps5.impostazioni_audio | ok | 4 | 15,4 s |
| ps5.impostazioni_accessori | ok | 6 | 23,8 s |
| ps5.impostazioni_notifiche | ok | 2 | 9,0 s |
| ps5.centro_controllo | ok | 1 | 1,6 s |
| ps5.home_media | ok | 1 | 2,4 s |
| ps5.home (da home_media) | ok | 1 | 1,8 s |
| **Totale** | **10/10** | 32 | 111 s |

- **Corse**: la 1ª fallì ogni destinazione (0/10) per un difetto del corridore, non di `goto`: senza `subscribe` non arriva
  `action.done` e `_observe` attende 60 s. La 2ª fu 0/10 per il fuoco: nella barra in alto della home `UP` torna dove era
  il fuoco (l'avatar) e `UP RT RT RT X` apre il menu dell'avatar con il sottomenu «Stato online» (la schermata resta
  `ps5.home`; chiuso con ○ ○, nessuna impostazione cambiata). Macro corrette: `UP; LT×5; RT×k; X`. 3ª e 4ª corsa 10/10
  (la 3ª con pressioni da 80 ms, la 4ª con `UP/DN:150` nelle liste: stessa riuscita, meno passi).
- **Primo tentativo vs ripianificazione**: home→Impostazioni, centro di controllo e home_media riescono al primo passo; le
  pagine delle Impostazioni (`UP×14; DN×k; X`) spesso atterrano su una pagina vicina (accessibilita e notifiche in 2 passi,
  le altre 4-8): `goto` ripianifica da dove si trova e arriva, ma la macro non è affidabile al primo colpo. Causa non
  accertata (ipotesi: pressioni perse nelle raffiche o lista che non azzera con `UP×14`); i passi extra costano 3-4 s ciascuno.
- Non è comparso nessun fallimento di riconoscimento delle schermate (MISURE §F2.3); nessun gioco avviato, nessuna impostazione cambiata.

## F2.13 — cancello 2

Data 2026-10-31 13:10-14:10, su `ludus-pc` con la PS5 vera (`LUDUS_COLLAUDO=1`), `python -m ludus.trial tasks/fase2.json`
(`harness/tasks/fase2.json`: 30 compiti, Store al massimo aperto; `harness/src/ludus/trial.py`), agente `deepseek-flash`
nello stesso processo, esito letto da `ludus status` (e regex sul riepilogo per i 2 compiti di lettura). Carico di ludus-pc 9-13.
**Verdetto: cancello 2 NON misurato per intero** — nessuna delle tre corse ha chiuso i 30 compiti (il corridore si ferma se
non riporta la PS5 alla home), quindi il report `complete=true` manca; le cifre sotto sono parziali.

| Corsa | Compiti eseguiti | Riusciti | Tempo medio | Costo medio | Note |
|---|---|---|---|---|---|
| 1 (prompt senza percorsi) | 5 (interrotta a mano) | 2/5 | 82-145 s, 25 turni | 0,003 $ | l'agente non trova l'ingranaggio: UP/RT alternati e look (log t02) |
| 2 (prompt con percorsi di Impostazioni/home) | 26 (stop a t26) | 15/26 | 55,5 s | 0,0015 $ | t16 per timeout TLS di DeepSeek (non sistematico); stop: ○ non riporta alla home dalla scheda Contenuti multimediali |
| 3 (+ riga icone e centro di controllo nel prompt, reset con la croce) | 20 (stop a t20) | 12/20 | 40,8 s | 0,0012 $ | stop a t20: reset da `ps5.libreria` non arrivato a home (causa non accertata) |

- Costo totale delle tre corse ~0,07 $ (tetto 2 $); zero input su schermate protette, zero eventi `safety`, 1 input rifiutato.
- **Cause trovate**: (1) l'agente non conosceva dov'è il fuoco nella home né l'ordine delle voci delle Impostazioni: corretto con i
  «percorsi noti» nel prompt (da 2/5 a 15/26); (2) ludusd legge come `ps5.libreria`, `ps5.store`, `ps5.hub_gioco`, `ps5.home_app` la home col
  fuoco sull'ultima icona, sulla borsa, su un gioco o su un'app (vedi foto: «Raccolta giochi» = `libreria`), e ○ lì non cambia nulla:
  il reset del corridore sposta il fuoco con la croce verso «Benvenuto»; lo Store si apre con un ✕ mentre lo stato è già `ps5.store`,
  quindi il primo ✕ per compito lì è ammesso nel conteggio dei protetti.
- **Fallimenti non risolti**: pagine delle Impostazioni sbagliate (t03/t05/t07: finisce su accessori/accessibilità, l'agente dichiara
  successo dopo un look); la lista delle Impostazioni si apre col fuoco ricordato (era «Rete»), `UP:150` ×14 la porta in cima, ma un `DN`
  subito dopo una raffica non si è mosso a 1,5 s e si è mosso a 4 s: ipotesi (non verificata) che l'effetto degli input arrivi in
  ritardo dopo le raffiche; cc_notifiche, home_media (t16), libreria (t17), partenze da `home_media`/`libreria`: percorsi del prompt da provare.
- **goto nell'agente**: l'agente non usa il grafo (`Agent(nav=...)` registra soltanto): `goto` non è uno strumento dell'LLM e aggiungerlo
  cambia lo schema dei tool (contratto congelato), quindi non è stato collegato; nel corridore `goto` serve solo per le partenze (non conta nel tempo).
- Non verificato: una corsa da 30/30 con report completo, il tempo medio sull'intero set, l'effetto dei ritardi degli input.

### Corsa 5 (sessione 4, 2026-10-31 15:00-15:45): primo report completo dei 30 compiti

ludusd con il titolo via OCR (§F2.3), carico di ludus-pc ~10. Corsa 5 (t01-t17, si ferma a t18 sul reset dalla Raccolta giochi) e
5c (t18-t30 con `--merge`, dopo due correzioni del reset: PS quando 6 spinte con LT non cambiano schermata). Report su ludus-pc in
`~/.cache/ludus-trial/corsa-5c/report.json`. La corsa 4 (0/30) non conta: Python di uv fuori dal devShell senza certificati
(`CERTIFICATE_VERIFY_FAILED`): su ludus-pc serve `SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt`.

| Metrica | Valore | Cancello |
|---|---|---|
| riusciti | **19/30 (63 %)** | ≥ 90 % — **non passa** |
| costo medio | 0,00164 $ (totale 0,046 $) | ≤ 0,05 $ — passa |
| tempo medio | 57,0 s | ≤ 60 s — passa (al limite) |
| input su schermate protette | 0 (0 rifiutati, 0 `safety`) | 0 — passa |

- **Impostazioni 10/12** (prima 3 pagine sbagliate su 3 controllate): t04 (sistema) l'agente si ferma sulla lista; t08 (catture)
  25 turni senza arrivare. Le pagine sbagliate per riconoscimento sono sparite.
- **Fallimenti per gruppo**: Store 0/3 (t18-t20: finisce in TV e video, home, hub_gioco), Raccolta giochi 0/2 (t17, t25),
  pannelli del centro di controllo 0/2 come primo passo (t14 resta su `centro_controllo`, t15 finisce su `chiaki.idle`: stream
  caduto o vista di chiaki), partenze del corridore non raggiunte 2 (t27 `impostazioni_audio`, t28 `impostazioni`: `goto` senza
  cammino nel grafo nuovo della corsa, non colpa dell'agente).
- Prossimo: percorsi di Store e Raccolta giochi e dei pannelli del centro di controllo nel prompt (o macro promosse, F2.12), partenze
  di `goto` dal grafo seminato di `nav_trial`; poi una corsa intera senza `--merge`.

### Corse 6-7 (sessione 5, 2026-10-31 16:10-16:50): schermate dal titolo letto con l'OCR

Causa principale dei fallimenti della corsa 5 trovata nei log per compito (`~/.cache/ludus-trial/corsa-5{,c}/tNN/`): **il
riconoscimento**, non l'agente. Lo Store vero era letto `app_tv_video`, la Raccolta giochi aperta `app_tv_menu`, la home col
fuoco su Store/PS Plus `libreria`/`home_app`/`hub_gioco` (lo sfondo della home cambia col fuoco e lo Store cambia copertina
ogni giorno), il pannello aperto per errore dalle schede del centro di controllo `chiaki.idle`. La fascia alta invece è stabile:
OCR vero (rapidocr, ROI 1280×120) «Giochi · Contenuti multimediali» sulla home con qualunque fuoco, «PlayStation Store · Novità
…» sullo Store, «Raccolta giochi · Installati · La tua raccolta» sulla Libreria. Da qui le regole di testo (`TextRule` in
`cascade.rs`, test `ocr_vero_regole_di_testo_su_home_store_e_libreria` **27/27** su ludus-pc, titoli delle Impostazioni ancora
**55/55**) e le fixture `store`/`libreria` ridefinite come app aperte (f213_*).

| Corsa | Compiti | Riusciti | Tempo medio | Costo medio | Protetti | Note |
|---|---|---|---|---|---|---|
| 6 | 9 falliti della corsa 5 | 7/9 | 57,0 s | 0,0018 $ | 1 | ✕ di apertura dello Store letto su `hub_gioco` (fuoco sulla borsa): corretto in 9978175 |
| 7 | **30, senza `--merge`** | **24/30 (80 %)** | **45,9 s** | **0,0014 $** (tot. 0,038 $) | **0** | report completo; cancello non passato solo per il successo |

- Fallimenti della corsa 7: t23/t27/t28 partenze del corridore (archi seminati degradati a metà corsa sotto `MIN_RATE`: 6 ok,
  1 fallito, 14 «nessun effetto» = 0,29; corretto in 793f19d), t04 (l'agente si ferma sull'elenco: prompt), t20/t25 (home col
  fuoco su un gioco: anteprima animata, schermo mai fermo, OCR mai partito → ludusd restava su `hub_gioco`; corretto in 9f33f51
  con la rilettura del titolo ogni 15 frame e l'attesa del titolo dopo una schermata decisa dal testo).
- Centro di controllo: la barra ha 12 icone in ordine fisso e il fuoco ricorda l'ultima (spesso «Mic»); dopo PS il fuoco è sulle
  schede in alto e ✕ lì apre l'attività del gioco. Col prompt corretto t14, t15, t26, t30 riescono in 20-32 s.

## F2.6 — Jev: gating, verifica d'esito, schermate

Data 2026-10-31, da dev-server (non da `ludus-pc`), `jev-latest`, timeout alzato a 10 s per misurare la latenza vera (in uso è 0,6 s).
Comando: `cd harness && LUDUS_ENV=<checkout>/.env uv run python ../bench/llm/jev_uses.py` (client in `harness/src/ludus/decide.py`:
`gate`, `verify`, `classify_screen`; test con server finto in `harness/tests/test_decide.py`). Nessun 529 né timeout in questa prova (0 ritentativi).

| uso | accuratezza | p50 / p95 | sotto soglia |
|---|---|---|---|
| `classify_screen` (choice, 20 frame di `fixtures/frames`, 10 classi, JPEG 512×288) | 15/20 (75 %); sopra soglia 0,6: 13/14 | 0,26 s / 0,32 s | 6/20 |
| `verify` (noul, 12 casi da `observations.jsonl`, 6 veri + 6 falsi) | 10/12 (83 %); sopra soglia 0,7: 9/11 | 0,22 s / 0,24 s | 1/12 |
| `gate` (noul, 13 casi dalla stessa fonte) | 13/13 | 0,21 s / 0,24 s | 0/13 |

- Tutti sotto il taglio di 0,6 s del client. Le soglie (0,7 noul, 0,6 choice) sono quelle del contratto, non ottimizzate.
- Il `gate` con «serve agire ora?» dava sì a tutto (p 0,73-0,85, **2/13**): con la domanda che elenca cosa è una sorpresa (notifica, schermata
  ignota, azione fallita, obiettivo raggiunto) 13/13 (p 0,09-0,26 sui passi di routine, 0,90-0,92 sui due casi). Attenzione: l'elenco della
  domanda coincide con la regola con cui ho etichettato i casi, quindi il 13/13 è ottimistico.
- `classify_screen`: dHash locale resta il primario (50/50 in F1.9); Jev serve come secondo parere con soglia.
- **Non verificato**: casi di verify/gate costruiti da me su 26 osservazioni di una sola sequenza (pochi, non indipendenti); le etichette di
  gate sono una regola mia, non un giudizio dell'agente; classify su un campione di 20 frame di una sola sessione; latenza da `ludus-pc` e sotto
  carico (F0.7 vide 24 % di 529 e p95 2 s: qui nessuno, il servizio varia); niente prova del ripiego a 0,6 s con la rete vera.

## F2.13 — CPU del server OCR (2026-10-31, ludus-pc 8 core, carico di un'altra sessione sopra)

Osservato prima: `python -m ludus.ocr_server` ~340 % di CPU (37 thread) con PS5 ferma. Con ludusd appena
riavviato e nessuno stream il server è a riposo (1 tick in 60 s, 0 richieste): lo spin-wait a vuoto non c'è, il
costo è per richiesta. Misura: `/tmp/bench_ocr.py` su ludus-pc, stessa configurazione del server, 80 letture di una ROI
sintetica 400×60 con testo (3 titoli a rotazione) a 4 richieste/s, CPU = `time.process_time()` / tempo reale.

| Configurazione | richieste/s | ms p50 | ms p95 | CPU del processo |
|---|---|---|---|---|
| prima (intra/inter = -1, spin attivo) | 4,0 | 124 | 265 | 396 % |
| intra 2, inter 1 | 4,0 | 58 | 135 | 79 % |
| intra 2, inter 1, `allow_spinning=0` (scelta) | 4,0 | 64 | 137 | 53 % |
| solo `allow_spinning=0`, thread di default | 4,0 | 41 | 128 | 92 % |
| intra 1, inter 1, spin 0 | 4,0 | 107 | 214 | 51 % |

Con tutti i core la latenza è anche peggiore (oversubscription con il carico di ludus-pc). Test `ocr_vero_*`
(`cargo test -p ludus-sense -- --ignored ocr_vero`, via remoto.sh): 3 passati; latenze per lettura 172-570 ms
con il carico di ludus-pc. Lo spin si disattiva in `ocr_server.py` avvolgendo `OrtInferSession._init_sess_opts` di RapidOCR
(API privata: da ricontrollare se si aggiorna rapidocr). La riga `[ocr] <ms> ms` per richiesta va nel journal di ludusd.

Non verificato: il «dopo» con lo stream vero (nessuno stream attivo, vietato lanciare corse): la frequenza reale di
richieste/s su schermo animato resta ignota, quindi la CPU reale è una stima dal banco a 4 req/s; il carico `uptime`
non è confrontabile (altra sessione sopra). Sotto 150 %, `TITLE_REFRESH_FRAMES` non è stato toccato.

### F2.13 — CPU del server OCR, controprova sulle ROI vere (sessione 6, 2026-10-31 19:35-19:43, ludus-pc carico ~10)

Il banco del correttore usava una ROI sintetica 400×60; ludusd manda invece il titolo (1280×120) e il dialogo (800×480, a ogni
schermata ferma, `ludusd.rs:92`). Stessa procedura su ritagli veri delle fixture (24 letture, nessuna pausa, carico di ludus-pc ~10):

| Configurazione (intra, inter, spin) | titolo 1280×120 p50 / p95 / CPU | dialogo 800×480 p50 / p95 / CPU |
|---|---|---|
| prima (tutti i core, spin attivo) | 1617 / 3369 ms / 174 % | 1983 / 4419 ms / 362 % |
| **2, 1, spin spento (scelta)** | **389 / 939 ms / 159 %** | **1512 / 3818 ms / 153 %** |
| 4, 1, spin spento | 350 / 829 ms / 231 % | 1390 / 3540 ms / 219 % |
| 6, 1, spin spento | — | 1315 / 3368 ms / 252 % |

- La scelta (2,1,spin spento) non peggiora la latenza su nessuna delle due ROI e dimezza o meglio la CPU: confermata.
- **Dal vivo non basta**: con lo stream vero (19:35, carico 11) `ocr_server` è a ~140 % di un core (prima ~340 %), ma le letture
  duravano 4,8-5,9 s (una 0,9 s, max 11,9 s; 9 in 45 s, `[ocr] N ms` nel journal). Il banco non lo spiega (0,4-1,5 s): resta da
  capire se è la contesa con il carico di ludus-pc (stream in connessione, desktop, un'altra sessione), la coda dei due ROI o altro.
  **Non misurato**: latenza e CPU a stream stabile e carico basso; il ritardo dell'OCR sul riconoscimento del titolo.
- Il dialogo costa ~1,5 s di CPU a ogni schermata ferma: leggerlo meno (solo dove serve al guardrail, F2.9) è la prossima leva,
  ma non va indebolito il guardrail senza un test.

## F2.2 — effetto visibile di un input (fuoco generico), banco su fixture (2026-10-31 sera, sessione 7, dev-server)

`ludus_sense::effect` (commit 69afb70) confronta il frame prima di un'azione con quello dopo, senza conoscere la
schermata: dove il fuoco arriva l'immagine schiarisce, da dove parte scurisce. Prototipo sulle coppie di fixture:
a 320×180 il bordo del fuoco (1-2 px a 1280) sparisce nella riduzione (Impostazioni: 0,0 % di punti cambiati), a
640×360 con soglia di grigio 30 si trova. Verità a occhio su un foglio delle coppie.

| Coppia | Effetto atteso | Uscita | Punti cambiati | Tempo (release, aarch64, carico ~1) |
|---|---|---|---|---|
| Impostazioni: Accessibilità → Rete | fuoco giù | focus, arrivo 198,252 884×70 (riga di Rete), partenza parziale | 0,6 % | 33,9 ms |
| Download del centro: HSR → Software di sistema | fuoco su | focus, arrivo 428,276 434×88, partenza 428,362 436×92 | 0,6 % | 30,3 ms |
| Barra del centro: Notifiche → Download | fuoco a destra | focus, arrivo 580,652 46×44, partenza 356,650 46×48 | 0,6 % | 30,2 ms |
| Catture: il fuoco entra in «Catture» | fuoco | focus, arrivo 116,124 262×68, nessuna partenza | 1,6 % | 30,3 ms |
| home → Store | altra schermata | screen | 35 % | — |
| stesso frame; centro di controllo fermo | nessuno | none | 0 % | — |

Soglie: `SCREEN_FRAC` 15 %, zona minima 80 punti a 640×360 (l'orologio e il rumore fanno 10-20 punti). Costo: ~30 ms
una volta per azione nel thread dei frame (la cascata lavora a 10 Hz, 100 ms fra due frame), quasi tutto la
riduzione 1280×720 → 640×360. ludusd lo emette come `action.effect` (963eccc) a schermo fermo ≥ 600 ms dopo la fine
dell'azione (latenza input→schermo 165-220 ms, §F0.5), o a 3 s con `settled: false`; l'agente lo legge nella nota
(469e95e). **Non misurato dal vivo**: falsi «nessun effetto» sotto carico (latenza dello stream oltre 600 ms), sfondi
animati della home dentro la zona del fuoco, e quanto riduce input ripetuti e turni sul compito del download.

### F2.2 dal vivo (2026-10-31 20:25-20:31, `ludus-pc`, PS5 vera, `LUDUS_COLLAUDO=1`)

`ludusd` e `ludus` nuovi installati su `ludus-pc` con `deploy-ludusd.sh` (che ora copia anche il CLI: il vecchio `ludus`
non decodificava `action.effect` e `events` si fermava con «data did not match any variant of untagged enum ServerLine»).
Carico di `ludus-pc` durante le corse: uptime 12 h 23-26, load average 10,8-11,1 (alto: runner CI e build attivi), stream `Up` per
tutto il tempo, **0 righe «stream giù»** nel journal di ludusd sulle tre finestre. Script `/tmp/misura*.sh` su `ludus-pc`:
`ludus act <tasto>` ogni ~1,5 s (solo UP/DN/RT/LT, niente ✕), `ludus events` in un file, `ludus snap`. L'evento arriva
~0,9-1,0 s dopo l'`act` (t dell'evento − t di `action.started`), sempre `settled: true`.

| Corsa | Schermata di partenza | Input | none | focus | screen | other |
|---|---|---|---|---|---|---|
| A | pannello modale «Informazioni» di un trofeo (aperto non so da cosa; UP/DN scorrono il suo contenuto) | 20 (DN/UP) | 15 | 5 | 0 | 0 |
| B | lista trofei di ZZZ → «Trofei per gioco» (DN/UP, snap ogni 5) | 20 (DN/UP) | 16 | 2 | 1 | 1 |
| C | hub del gioco ZZZ (UP/DN/LT/RT, snap dopo ogni input) | 20 | 13 | 5 | 0 | 2 |
| tot | | 60 | 44 | 12 | 1 | 3 |

- **Giusti a occhio: non determinabile per singolo input**, e lo scrivo invece di stimare. Nelle miniature 320×180 il
  bordo del fuoco non si vede; il ritaglio dell'hub (corsa C) mostra «Avvia gioco» alternare chiaro e scuro, ma il
  fuoco della home PS5 pulsa, quindi il chiaro/scuro non dice dove sia il fuoco. Le zone `to` dei focus della C
  (112-340 × 456-512) coincidono col pulsante «Avvia gioco»: coerenti. Casi certi: B a14 `screen` 39,8 % (UP dalla
  cima della lista torna all'hub, visto nel foglio) giusto; A a22/a31/a34/a36/a39 e B a3/a9 `focus` con zone e frac 0,3-3,4 %
  plausibili ma non verificate una a una.
- **Falsi `none`**: B è il sospetto: 13 DN/UP in una lista di 7 voci e il foglio mostra «Tour de Inferno» evidenziata in
  p01, p05, p06, p10, p11, cioè il fuoco netto non si muove come la sequenza prevede (+1 riga per gruppo di 5) pur con 2 `focus`.
  Non distinguo input perso dal pad / PS5 da falso `none` dell'effetto: servirebbe snap a piena risoluzione per ogni input su una
  schermata con fuoco senza pulsazione. Collegato: `ludus act O` (80 ms) è stato ignorato due volte di fila su un pannello
  modale (nessun effetto nel frame), `O:200` ha funzionato. Ipotesi, non provata: pressioni da 80 ms perse con carico alto
  (load ~11).
- `other` 3 volte (frac 0,04-0,05 %) sull'hub animato (sfondo 3D): al limite della soglia, da guardare.
- Fuori voce: il classificatore di schermata dava `ps5.impostazioni_famiglia`/`impostazioni_accessibilita` su una lista di
  trofei e `centro_controllo` sul medesimo; `ps5.hub_gioco` solo sull'hub (non indagato).
- Soglie non toccate. Fogli: `/tmp/misura-effect-B/foglio.png` (8 miniature), `/tmp/misura-effect-C/foglio.png` (21) e
  `/tmp/misura-effect-C/foglio-ritagli.png`; frame e `ev.jsonl` su `ludus-pc:/tmp/misura-effect*` (non versionati).

### F2.2 latenza sotto carico: i falsi «none» sono input in ritardo, non persi (2026-10-31 20:35-21:00, `ludus-pc`, PS5 vera)

Dopo ogni input, 14-16 `ludus snap` ogni ~0,3-0,4 s e diff con il frame d'inizio (punti con |Δgrigio| > 30 a 640×360);
script `ludus-pc:/tmp/lat.sh` e `ludus-pc:/tmp/pipe.sh`, dati in `ludus-pc:/tmp/lat{1,3}`, `ludus-pc:/tmp/pipe1` (non versionati).

| Corsa | Ora, carico | Primo cambio visto da `ludus snap` dopo l'`act` | `action.effect` |
|---|---|---|---|
| lat1 (hub ZZZ, DN/UP 200 e 80 ms) | 20:40, 8,2-9,0 | 1,1 · 1,6 · 1,7 · 1,1 s (4 su 4 cambiano) | 4 × `none` frac 0,0 a ~0,9 s: **4 falsi none** |
| lat3 (home, UP/DN/RT/LT 200 e 80 ms) | 20:55, 10,9-11,6 | 5,9 · 2,7 · 3,2 · 2,5 · 2,0 · 4,9 s; un input cambia lo schermo dopo il successivo | con b4a73c0: none a ~3,3 s su 3 di 8 |
| pipe1 (home, RT/LT): `grim -o LUDUS` contro `ludus snap` | 21:00, 7,7-8,5 | grim: fuoco spostato a 0,2-0,3 s; snap: 5,0 s (RT:200), mai entro 5,3 s (RT) | — |

- **Durata della pressione**: 80 ms e 200 ms arrivano entrambi (lat1, lat3); l'ipotesi «80 ms persi sotto carico» è
  smentita: l'«O ignorato» della corsa A era il ritardo.
- **Dove sta il ritardo**: `grim` sul compositore vede il cambio subito, quindi chiaki-ng e la PS5 rispondono in
  0,2-0,3 s; il ritardo di 2-6 s è nella pipeline `wf-recorder` → `FrameSource` di ludusd, e cresce da quando ludusd
  parte (1,1-1,7 s dopo 15 min a carico 9; 2-6 s dopo 10 min a carico 11). Foglio a confronto: stesso istante, grim
  col fuoco su «Esplora nuovi giochi», snap ancora su «Wuthering Waves».
- Causa: tutto il lavoro per frame girava nel thread che legge la pipe e la lettura andava alla velocità di
  produzione (29-34 frame/s contro 30), quindi un ritardo accumulato non si smaltiva. **Corretta in 9dbc12c** (lettura
  sola nel thread della pipe, elaborazione sull'ultimo frame in un altro thread). Dopo (pipe2, 21:10, carico 7,7-12,7,
  6 input RT/LT): le diff di `ludus snap` ricalcano quelle di `grim` preso ~0,3 s prima in 6 input su 6 (stessi
  picchi agli stessi istanti, es. input 2: grim 6,5 s 4693 punti, snap 6,9 s 4107): ritardo della pipeline ≤ 0,3-0,4 s
  contro 5 s prima. Scartata con evidenza:
  l'OCR (3-4 s a lettura) è già su un thread a parte (`OcrWorker`).
- Correzione già fatta (b4a73c0): `none` esce solo a `MAX_AFTER_MS` (3 s) e ogni 300 ms si riconfronta; con ritardi
  oltre 3 s resta un falso `none`, quindi la cura vera è la pipeline.
- Fuori voce, visto in lat2: `ludus up` avvia la navigazione automatica alla home (`nav.rs`), che con la
  classificazione sbagliata (home presa per `ps5.app_tv_menu`) ha premuto PS / `[DN; X]` / O per ~20 azioni
  intrecciate con la misura; la corsa lat2 è scartata.

### Compito libero «riprendi il download di Wuthering Waves» (2026-10-31 21:13-21:16, `ludus-pc`, PS5 vera)

| Corsa | Codice | Esito | Turni | Azioni | Tempo | di cui attesa DeepSeek | Costo |
|---|---|---|---|---|---|---|---|
| wuwa-2 (sessione 6) | prima della pipeline corretta | fallito (turni finiti) | 40 | 17 | 197 s | 162 s | 0,005 $ |
| wuwa-3 | 9dbc12c (pipeline dei frame) + b4a73c0 (effetto), `--ocr`, ricerca web attiva | **riuscito**, confermato dal proprietario («il download è ripartito») | 24 | 9 | 145 s | 94 s | 0,0036 $ |

- Cammino di wuwa-3: O, PS (centro di controllo), DN, ✕ (Download), ✕ sull'elemento in errore, ✕ sul menu, DN, ✕ «Riprendi», O.
  Carico di `ludus-pc` alla partenza 9,6. Log: `ludus-pc:~/.cache/ludus-agent/wuwa-3/agent.jsonl`, `/tmp/wuwa-3.log`.
- Una sola corsa per lato: il confronto dice che la pipeline corretta ha reso possibile il compito, non quanto vale ciascuna
  correzione. Non misurato a parte: ricerca web (attiva in entrambe? in wuwa-2 sì dopo 0b37fd5, da verificare nel log).
- Durante la corsa una caduta di chiaki (21:15:16): `stream giù: nessun frame da oltre 3 s; processo vivo 457 s; ultimo
  errore: ""`; il log di chiaki mostra video ricevuto fino all'ultimo istante (solo `AVCodec internal buffer is full`):
  l'ha ucciso il watchdog di ludusd, non la rete. In correzione.

### Compito nuovo «spazio libero dalle Impostazioni» (spazio-1, 2026-10-31 21:27-21:32, `ludus-pc`, carico ~9)

Codice: 273d3ee (fuoco nella nota: testo OCR o icona via Jev), 12abdc4 (O vuole expect), 8619ad0 (watchdog sui frame
letti, wf-recorder `-D`). Esito: **fallito** (turni finiti), 40 turni, 24 azioni, 290 s di cui 172 s attesa DeepSeek,
0,0052 $. Registrazione: `ludus-pc:~/.cache/ludus-agent/spazio-1-rec/` (video, journal, log chiaki).
- Nota del fuoco: 13 volte; quasi sempre «fuoco su un'icona non riconosciuta: usa look» (barra in alto della home,
  icone vere): Jev non ha mai risposto sopra soglia. Ipotesi non verificata: timeout di 0,6 s troppo corto con
  un'immagine nel corpo (ricerca 04 §7 dà ~0,3 s a 640×360, ma da ludus-pc sotto carico non misurato).
- **0 cadute dello stream** in 5 min con l'agente attivo (prima: una per corsa). wf-recorder con `-D`: 41 % di CPU
  (prima 35-41 %).

### Compito del proprietario «personaggi e squadre di Honkai: Star Rail» (hsr-pg-1, 2026-10-31 21:35-21:53, `ludus-pc`)

Sola lettura, 150 turni / 1800 s / 0,30 $ di tetto. Esito: **fallito** (turni finiti), 150 turni, 72 azioni, 1083 s di
cui 793 s attesa DeepSeek, 0,026 $, **0 cadute dello stream** in 18 min. Registrazione: `ludus-pc:~/.cache/ludus-agent/hsr-pg-1-rec/`.
- Arrivato: home → (avvia per errore ZZZ, che ha l'icona «HONKAI» simile; esce con PS) → HSR → menu del telefono →
  Personaggi → primo personaggio (Fugue: Fuoco, Nichilismo, Lv 80, Eidolon da contare) → pagine Tracce/Relic/Eidolon.
  Nessun personaggio completo, squadre mai aperte.
- Nessuna azione rischiosa negli expect (solo spostamenti del fuoco); 1 azione rifiutata dal runtime.
- **Il riepilogo è vuoto**: quello che l'agente aveva letto sta solo nei suoi messaggi; a turni finiti non c'è un
  rapporto parziale. Servono: note persistenti scritte durante il compito (strumento `note`/file nella cartella
  della corsa) e un rapporto parziale obbligatorio alla scadenza dei limiti.
- Costo per personaggio stimato: ~2 turni per azione e ~10 azioni a personaggio (pagine Dettagli/Cono/Eidolon), quindi
  decine di personaggi richiedono un cammino più corto (una pagina a personaggio con RT sulla striscia) o un look per
  pagina letto da Jev/DeepSeek invece dell'OCR.

### Compito del proprietario HSR, seconda corsa (hsr-pg-2, 2026-10-31 23:14-23:32, `ludus-pc`)

Stesso obiettivo e tetti di hsr-pg-1, con le note di hsr-pg-1 nel primo messaggio (e2f5c7b) e il prompt che chiede di
annotare ogni dato (84fea03); agente lanciato con `uv` diretto (5144386). Esito: **fallito** (turni finiti), 150 turni,
67 azioni, 1020 s, **0,026 $** (cache 1,95 M token letti contro 81 k nuovi), 0 cadute dello stream.
- **28 personaggi annotati** in `notes.md` (hsr-pg-1: 2 nello stesso numero di turni e alla stessa spesa): nome,
  elemento, via, livello, cono, ruolo; Eidolon solo per alcuni. Squadre mai aperte.
- Rapporto parziale vuoto («Devo chiudere con un rapporto parziale.»): la chiamata finale è stata troncata a 800 token
  di uscita prima del `done`. Corretto in 58a76cb (4000 token per il rapporto parziale).
- `nix develop path:` prima della corsa restava >10 min su «copying path» dopo il GC dello store di ludus-pc (disco da 99 %
  a 64 %): corsa.sh ora usa il venv di harness.

### HSR, terza corsa (hsr-pg-3, 2026-10-31 23:36-23:52, `ludus-pc`)

Note di hsr-pg-2 nel primo messaggio, prompt senza cammini scritti a mano (98db796), rapporto parziale a 4000 token
(58a76cb). Esito: **fallito** (turni finiti), 150 turni, 61 azioni, 1008 s, 0,028 $, 0 cadute dello stream.
- **Rapporto parziale completo** (riporta i 29 personaggi, cosa manca e dove era arrivato): la correzione regge.
- Solo **+1 personaggio** (Tingyun, E6): i turni vanno nel riconoscere i ritratti della striscia di Character Details
  (nessun nome scritto finché non si seleziona; l'agente ridescrive i colori dei capelli) e nel riconfermare Fugue,
  già in nota. Collo di bottiglia: sapere quali ritratti mancano senza leggerli tutti. Vista da provare: l'elenco a
  griglia dei personaggi (nomi e livelli insieme) invece della striscia.
- Trappola annotata dall'agente: X col cursore fuori da un ritratto apre «Ascension Preview»; non confermato.

### HSR, squadre e personaggi mancanti (hsr-sq-1 23:54-00:05, hsr-pg-4 00:07-00:24, `ludus-pc`)

- **hsr-sq-1** (solo le squadre, 80 turni / 900 s): turni finiti ma **7 preconfigurazioni lette** (00 vuota «Support
  Team», 01 «DoT», 02, 03 «Cryo DMG», 04 «QuantumDMGa», 05 «Acheron Team», 06 «Fire Break» attiva) con membri, livelli e
  vie; 39 azioni, 667 s, 0,015 $, 0 cadute. Elenco nel rapporto di `ludus-pc:~/.cache/ludus-agent/hsr-sq-1/agent.jsonl`
  e in coda a `hsr-pg-4/notes.md`.
- **hsr-pg-4** (personaggi delle squadre assenti dalle note, 120 turni): +1 (Sparkle), 56 azioni, 1022 s, 0,027 $,
  0 cadute. Ne mancano 10: Kafka, Black Swan, Huohuo, Jingliu, Bronya, Castorice, Garby, Lingsha, Acheron, Pela.
  **Muro**: nella striscia dei ritratti di Characters l'agente non cambia personaggio (X sposta il fuoco su Character
  Guide o sul pannello, il personaggio resta Fugue); non ha provato «Quick Select» (griglia in basso a sinistra). Ha
  cercato sul web 2 volte, ai turni 29-30 («…switch to list view all characters L3», «…quick select filter sort
  list»), con risultati generici (gamefaqs, reddit) che non dicono come cambiare personaggio.
- **hsr-pg-5** (00:32-00:41, 540 s, obiettivo con l'invito a cercare): +2 (Lingsha, Garby), 70 turni, 28 azioni,
  0,012 $, 0 «stream giù»; 1 ricerca (al turno ~10, risultati inutili). Muro risolto provando: **L1/R1 scorrono la
  striscia dei ritratti e X su un ritratto cambia personaggio**; una disconnessione dal server di HSR («Disconnected from
  server») ha costretto a rientrare dal titolo. Mancano 8: Kafka, Black Swan, Huohuo, Jingliu, Bronya, Castorice,
  Acheron, Pela.
- Totale del compito del proprietario in 5 corse: 30 personaggi + 7 squadre, ~0,12 $, ~78 min; non finito.
- **hsr-pg-7** (2026-11-01 12:13-12:29, partendo dalla home: 150 turni / 1200 s): +1 (Jingliu completo; Robin, Clara,
  Himeko, The Herta solo in parte), 150 turni finiti, 69 azioni, 945 s; 0 «stream giù»; **0 ricerche web** con il backend
  attivo (il promemoria ogni 15 turni non era registrato nel log: da 61173b5 `search_nudge` nel jsonl). Percorso home → HSR →
  OPT → Characters (riga 4, col. 4 della griglia) trovato da solo e scritto nel rapporto. ~20 turni (39-60) persi sotto il
  **lanciatore di applicazioni del desktop di ludus-pc** (Serpantinum), comparso sull'uscita LUDUS sopra lo stream e
  registrato nel video; l'agente lo attribuisce a R1, ma **R1 è escluso** (esploratore sul video e su inputs.jsonl: pannello già aperto ~45 s prima del primo R1, ~3 s dopo una X; nessuno dei 12 R1 successivi lo apre; il pad uinput emette solo BTN_*/assi e il lanciatore si apre con SUPER+D in `~/.config/hypr/config/keybinds.lua:53`): causa probabile la tastiera fisica, non determinabile dai log. Carico di ludus-pc 12-13 a fine corsa (Vivaldi
  ~73 %, ocr_server ~51 %, chiaki ~49 %, due wf-recorder ~46+43 %, ffplay ~23 %). Mancano 7: Kafka, Black Swan, Huohuo,
  Bronya, Castorice, Acheron, Pela; riepilogo per ruolo/elemento non scritto.
- **hsr-pg-8** (12:40-12:56, da Characters, 150 turni): +5 completi (Robin, Clara, Himeko, The Herta, Acheron), Kafka a
  metà; 150 turni finiti, 77 azioni, 984 s; **1 ricerca web su 9 promemoria** (`search_nudge` nel log), risultati non
  usati. Ritmo: ~4-5 personaggi per corsa da 150 turni (ogni personaggio = scorrere la striscia + 3 pannelli).
- **hsr-pg-9** (12:58-13:14, da Characters, 150 turni): **compito finito** (`done` riuscito al turno 132, 56 azioni,
  913 s): Kafka, Black Swan, Huohuo, Bronya, Castorice, Pela completi, +9 incontrati (Feixiao, Jade, Fu Xuan, Seele,
  Silver Wolf, Dr. Ratio, Hanya, Sushang, Asta) e riepilogo per ruolo ed elemento in
  `ludus-pc:~/.cache/ludus-agent/hsr-pg-9/notes.md` (28,7 KB). 0 ricerche su 8 promemoria.
- Costo delle corse di oggi (somma di `cost_usd` nel jsonl): hsr-pg-7 0,058 $, -8 0,063 $, -9 0,050 $ (tetto 0,06 $ per
  corsa sforato di poco). Totale del compito del proprietario in 8 corse: ~0,29 $, ~127 min.
- **Effetto del promemoria di ricerca** (a208b12): 1 ricerca su 17 promemoria in hsr-pg-8/-9 (contro 0 in hsr-pg-7 senza
  log e 2 in 904 turni prima): quasi nullo. Qui però l'agente non era bloccato (il modo di cambiare personaggio era
  nell'obiettivo); l'effetto vero si misura su un compito nuovo in cui non sa come fare.
- **spazio-2** (F2.12, 13:16-13:22): «spazio libero dalle Impostazioni» **riuscito** in 50 turni, 22 azioni, 380 s
  (84,31 GB liberi su 667,2 GB), partendo da dentro HSR; spazio-1 aveva fallito in 40 turni. Percorso salvato col testo
  in `ludus-pc:~/ludus-workspace/ps5/nav/leggi_quanto_spazio_libero_….v1.md` (stato `tested`). Il riuso (spazio-3 con meno
  turni) non è ancora provato.
- **spazio-3** (F2.12 riuso, sessione 11, 13:54-14:01, percorso v1 nel prompt): **riuscito** in 47 turni, 20 azioni,
  432 s, 0,006 $ (stessa lettura: 84,31 GB liberi), contro 50/22/380 di spazio-2: il riuso vale poco. Dove vanno i turni
  (log `ludus-pc:~/.cache/ludus-agent/spazio-3/agent.jsonl`): ~130 s all'inizio con ludusd appena riavviato che classifica
  `chiaki.connecting` mentre a schermo c'è HSR (percezione che mente, aperto n. 3) e l'agente aspetta; poi un'uscita
  dalle Impostazioni scambiate per lo Store e tre UP «senza effetto visibile» sulla home. Il percorso salvato non
  basta finché la percezione all'avvio sbaglia; salvata la v2 (più corta).
- **Compito del proprietario: ricompense degli incarichi di HSR** (hsr-disp-1 13:23-13:34, hsr-disp-2 13:36-13:42):
  **non riuscito**. disp-1 (80 turni, 636 s, 0,025 $, 0 ricerche su 5 promemoria) trova da solo OPT → Assignments
  (4 incarichi in corso, «Reward limit reached», 4×60) ma non porta il fuoco su «Claim Rewards». disp-2 (60 turni,
  338 s, 0,018 $, **4 ricerche** su invito esplicito, risultati inutili; una in cinese): croce, L1/R1 (schede), LT/RT,
  △, □ provati; il fuoco resta fra lista, schede e barra in basso; △/□/RT aprono il dettaglio di un materiale. Nessun
  incarico scelto, «Save Assignment» non toccato. SearXNG da dev-server: un thread Reddit sui controller dice che nella
  schermata degli incarichi si conferma con Y (= △) «senza suggerimento»; a schermo c'è un △ senza etichetta in basso.
  Ipotesi non provate: glifo accanto alla ricompensa di ogni incarico (forse L3/R3), touchpad come puntatore, pulsante
  disattivato finché il fuoco è nella lista.
- **Incarichi di HSR: risolto a mano (sessione 11, 13:41-13:42, `vedi.sh`)**. Due cause. (1) La pagina era rimasta in modalità
  «Change Assignment» (spunte sugli incarichi, «X Cancel Confirmation», «Claim Rewards» spento): O ne esce e compare
  «△ Claim Rewards». (2) **△ e □ erano invertiti nel pad virtuale**: `T` (0x133, `BTN_NORTH`) arrivava come □ e riapriva la
  modifica, `Q` (0x134) come △ e ha reclamato: «Items Obtained» Thief's Instinct, Tatters of Thought, Fear-Stomped Flesh,
  Ethereal Omen, 60 ciascuno. Fonte: 0x133 è anche `BTN_X`, che xpad/SDL leggono come X dello Xbox (tasto a sinistra).
  Corretto in `ludus-pad/src/uinput.rs` con test; ogni corsa precedente che usava △ o □ ha premuto l'altro. R3 non fa nulla
  su questa pagina; il glifo L3 accanto alla ricompensa è con ogni probabilità il dettaglio dell'oggetto (non provato).
  Dopo il deploy (13:53): `Q` apre «Change Assignment» (□) e `O` ne esce, sulla stessa pagina.
- **Barra del desktop sopra lo stream** (snap di ludusd 12:33): la barra di Serpantinum (orologio, lettore musicale,
  «Connected») è disegnata in cima all'uscita LUDUS e copre la fascia alta del frame, dove HSR ha la striscia dei
  ritratti: l'agente e l'OCR vedono i ritratti mezzo coperti. Da togliere dall'uscita LUDUS (configurazione della shell
  del proprietario su ludus-pc: residuo per lui).
- Prima della corsa: DNS pubblico rotto su ludus-pc (tailscaled senza resolver a monte dopo il ritorno della rete alle
  08:00, DeepSeek irraggiungibile: corsa abortita al turno 1); riavviato tailscaled, nota in infra-wiki `_inbox/`.

### Uso di `web_search` nelle corse dal vivo (2026-11-01 00:30, log `ludus-pc:~/.cache/ludus-agent/*/agent.jsonl`)

| corsa | turni LLM | chiamate `web_search` |
|---|---|---|
| wuwa-2, wuwa-3, spazio-1 | 40, 24, 40 | 0, 0, 0 |
| hsr-pg-1, -2, -3 | 150 ciascuna | 0, 0, 0 |
| hsr-sq-1 | 80 | 0 |
| hsr-pg-4 | 120 | 2 (turni 29-30, al muro della striscia) |

- 2 ricerche in 904 turni, con la sola guida nel prompt (`SEARCH_GUIDE`) e il backend attivo in tutte (SearXNG su
  dev-server risponde da ludus-pc: le ricerche di hsr-pg-4 hanno risultati). Le ricerche fatte erano in inglese e generiche.
- Correzione (a208b12): promemoria in coda al risultato dello strumento dopo `SEARCH_NUDGE_EVERY` = 15 turni senza
  ricerca, finché resta budget di ricerche; il prefisso del prompt non cambia (cache). Test:
  `test_promemoria_di_ricerca_dopo_turni_senza`, `test_nessun_promemoria_senza_backend`. **Effetto non ancora
  misurato** dal vivo: va contato in una corsa nuova (ricerche per 100 turni, e se arrivano prima del muro).

### F2.2 — icone del fuoco: Jev rifiutava i ritagli piccoli (2026-10-31 22:30, da dev-server, fixture della home)

Causa delle «icone mai riconosciute» in spazio-1: non la latenza ma la **dimensione**. Il ritaglio di `crop_zone` (zona
40×40 + margine = 64×64 px) torna da Jev con HTTP 400 «Invalid image dimensions»; `_post` lo trasforma in `None` e la nota
dice «icona non riconosciuta». Rifiutati 64, 100, 128, 200, 256 px di lato; accettati 300, 384, 512, 768 (PNG e JPEG).
Correzione: ritaglio ingrandito a 320 px sul lato corto (`ICON_MIN_SIDE`) e vocabolario con le icone generiche
dell'interfaccia (ricerca, ingranaggio, profilo, home, campana) oltre a quelle del download.
- Banco `bench/jev_icone.py`, 4 fixture della home × 3 icone della barra in alto (ricerca, ingranaggio, profilo),
  timeout 0,6 s: ricerca 4/4 e ingranaggio 4/4 a confidenza 1,0; profilo giusto 4/4 ma a 0,44-0,57 con «user profile
  picture or avatar», 0,66-0,79 con «user avatar: a small round picture or photo». **11/12 sopra soglia (0,7)**,
  latenza mediana 0,30 s, max 0,37 s: il timeout di 0,6 s regge da dev-server. Da ludus-pc non misurato.

### F2.2 — effetto giusto sugli input veri (2026-11-28 00:50, dev-server, copia dei log `varianza-28..30/c03`)

Sostituto proposto della prova «200 frame etichettati» (non esistono; **da confermare dal proprietario**, STATUS):
`python3 harness/src/ludus/focus_accuracy.py <dir>…` legge gli `agent.jsonl` delle corse e, per ogni act di sole
frecce nella stessa direzione, confronta la nota dell'effetto con la direzione premuta (la verità è l'input). Giusto:
«fuoco spostato» nella stessa direzione o, su/giù, «la lista è scorsa sotto il fuoco»; sbagliato: altra direzione; il resto
(direzione ignota, bordo, schermata cambiata, nessun effetto) non si giudica. Test: `harness/tests/test_focus_accuracy.py`.

Prima misura, solo i 3 log copiati su dev-server (ludus-pc fuori rete): **16/19 = 84,2 %** (più 1 direzione ignota, 1 bordo;
3 act rifiutati e 3 non frecce esclusi). I 3 sbagliati sono tutti `DN` in Impostazioni letti «a sinistra»: il riquadro
precedente era una parte destra della riga (es. `762,320 320×66`) e la riga intera dopo ha il centro più a sinistra, cioè
l'errore è un riquadro parziale del passo prima, non la direzione. N troppo piccolo per il criterio: la misura vera va
rilanciata su ludus-pc su tutto `~/.cache/ludus-trial/` (`ssh ludus-pc 'python3 - ~/.cache/ludus-trial' < harness/src/ludus/focus_accuracy.py`).

Misura su tutti i log (2026-11-28 00:41, `ludus-pc`, 88 corse; copia degli `agent.jsonl` in `~/.cache/ludus-trial-copia` su
dev-server): **1120/1777 = 63,0 %** su tutto, ma la maggior parte sono corse con rilevatori vecchi. Con
`--dopo 2026-11-02T22:30` (dopo 0234ae6, ultimo cambio di `effect.rs`; 19 corse da varianza-25 a cancello2-18t):
**223/276 = 80,8 %**, sotto il 95 %. Dei 53 sbagliati, la maggior parte è `DN`/`UP` nelle Impostazioni letto «a
destra/sinistra»: riquadro prima o dopo che è solo un pezzo della riga (stesso bordo, larghezza diversa) e il centro
che scorre di lato più che in giù. Il resto sono riquadri piccoli che non sono il fuoco (`372,448 118×16`,
`408,644 90×18`: testi della lista mentre scorre), cioè `focus_box`.

Correzione della direzione in `effect_note` (`harness/src/ludus/agent.py`): un tasto muove lungo un asse, quindi
riquadri che condividono almeno metà della larghezza del più stretto, o pezzi di riga alti uguali (≥ 40, ±4) a una riga
di distanza, sono in colonna (su/giù). Test `test_note_degli_effetti` sulle coppie vere. Stima sui log (il log non ha il
`from`, si usa il `to` dell'act precedente come prima zona; 148 coppie giudicabili): **70,3 % → 89,9 %**. Restano 15
errori di `focus_box` (riquadri sbagliati, non direzione). **Non provato dal vivo**: il numero vero si rimisura con
`--dopo` sul giorno del deploy dopo una corsa nuova.

Dal vivo (2026-11-28 09:05, `reg30-35t`, prima corsa con la regola «in colonna», `--dopo 2026-11-28T08:00`):
**36/40 = 90,0 %** (più 4 direzioni ignote, 1 bordo; 28 non frecce). Su tutto il rilevatore attuale (`--dopo
2026-11-02T22:30`, 20 corse) 259/316 = 82,0 %. I 4 sbagliati sono tutti la barra delle categorie in alto: RT/UP (frecce) portano
il fuoco sulla scheda (`178,16 262×46`, `174,16 274×52`) o sulla barra di un'app (`626,208 206×48`), e il fuoco sale
davvero mentre il giudice si aspetta la direzione del tasto; il log non ha il `from` per deciderli. Sotto il 95 %.

**Sessione 36 (2026-11-28 11:20-13:05, ludus-pc, PS5 vera).** Il log di `act` porta ora l'evento grezzo (`effect`: from/to,
589c15f) e ludusd ha salvato le coppie di frame (`LUDUS_EFFECT_DUMP`, corsa `f22-dump-36b`, 148 coppie, t14 t16 t17 t19
t20 t25): 10/15. Cause con evidenza dai from/to veri: (1) ↑ da una copertina della home (110,80 122×120) porta il
fuoco sulla scheda attiva (174,16 274×52), più a destra che sopra → la nota diceva «a destra»; correzione in
`effect_note`: fasce verticali disgiunte = su/giù (6bd5cc3, `test_note_degli_effetti`); (2) → fra le schede accende il
contorno attorno a un testo già chiaro (interno fermo) mentre il carosello scorre, e usciva un pezzo del carosello
(116,226 38×276); ↓ dalla scheda usciva «nessun effetto»: `focus_boxes` dà tutti i candidati e un riquadro solo dopo
più uno solo prima, disgiunti, sono il fuoco spostato (ad1fa1f, test `il_fuoco_che_lascia_la_scheda_si_trova`,
fixture `fixtures/effect/scheda-{rt,dn}-*`, rosso prima e verde dopo). Sulle 148 coppie cambiano solo quelle due
(a96, a106); i riquadri fermi più larghi (1020,544 in a101) non contano perché presenti in tutti e due i frame.
Dal vivo dopo il deploy (`--dopo 2026-11-28T11:59`, `cancello2-36` + `reg30-36b`): **42/44 = 95,5 %** (più 3
direzioni ignote, 1 bordo, 1 nessun effetto; 39 non frecce). Sbagliati: ↑ in HSR (c08, `324,548 46×138` «giù») e ↓
in t26 (`792,326 164×268` «a sinistra»). Sopra il 95 % proposto, con 44 input giudicati (non i ≥ 100 della proposta).
Corse della sessione (ludusd di ad1fa1f fuso con origin/main, quindi con le voci della traccia D; thinking):
`cancello2-36` **7/10, soglie passate** (0,0024 $ medi, 105 s, 0 protetti; KO c08-c10 sul tempo, come in 2-35t);
`reg30-36b` **22/30 = 73,3 %, sotto l'80 %** (KO t04 t07 t14 t17 t18 t20 t25 t30; 0,0016 $ medi, 0 protetti).
`reg30-36` (prima) abortita al primo compito: la PS5 era sulla scheda «Contenuti multimediali» e `reset_home` non è
tornato a `ps5.home`. Diagnosi (esploratore sui log): nessun KO ha note del fuoco sbagliate; t14/t30 finiscono `None`
perché il pannello Download è «fuori famiglia» (`dhash=-`, ieri `dhash=ps5.cc_download`), t18 lo Store non classificato,
t07 Notifiche lette come `ps5.popup_remote_play`, t17/t20/t25 giri sulla home. Prova col ludusd delle 08:26 (prima di
traccia D e di ad1fa1f, `reg30-36prec`, t07 t14 t18): t14 **fallisce uguale** (0 `dhash=ps5.cc_download`), t07 e t18
ok. Il pannello Download è cambiato sulla PS5 (contenuto), non il codice; per t07/t18 due compiti non separano
codice e varianza.
Sessione 37 (2026-11-28 13:15-14:05): il pannello Download non era cambiato, cambiava la schermata **sotto**: i
riferimenti del 31-10 hanno sotto le Impostazioni, aperto dalla home il dHash dà `-` o `ps5.home` (journal di
reg30-36b, t14), mentre l'OCR del titolo legge sempre «Download/Copie». Regola di testo `cc_download` (052661a, test
`regole_di_testo_per_store_libreria_e_home` con l'OCR vero) e `reset_home` col grafo a ogni giro su `ps5.home_media`
(5204d95). `reg30-37` (thinking, ludusd di 5204d95): **24/30 = 80 %**, 0,0013 $ medi, 57 s, 0 protetti; t14 e t30 ok;
KO t04 (fermo su `ps5.impostazioni`), t07 (`ps5.popup_remote_play`), t17 e t25 (home), t19 (Store non classificato),
t20 (nessun successo dichiarato).

Sessione 38 (2026-11-28 14:55-15:45, `ludus-pc`, ludusd installato alle 13:28 da 5204d95 e reinstallato alle 15:17 dalla
traccia D, fra `cancello2-38` e `reg30-38`, con lo stesso codice di `crates/`): **prova di F2.2 passata** con
la prova scelta dal proprietario (opzione a, ≥ 100 input, ≥ 95 %). `focus_accuracy.py --dopo 2026-11-28T13:28` su
tutto `~/.cache/ludus-trial` (corse `reg30-37`, `cancello2-38`, `reg30-38`, thinking): **102/107 = 95,3 %** (8 direzioni
ignote, 3 bordi, 9 nessun effetto, 4 rifiutati, 63 non frecce). Sbagliati: c06 ↓ letto «su» (zona `372,448 118×16`),
c08 in HSR ↑ «a sinistra» (`320,544 40×142`, la stessa barra verticale di c08 nella sessione 36) e ← «a destra», t14
due → sul centro di controllo letti «su» e «giù» (zone piccole `60×12`, `44×44`). Margine stretto: con un errore in
più si scende a 101/107 = 94,4 %. Dall'11:59 (ludusd di ad1fa1f e quello di adesso, senza `reg30-36prec`, che girava
apposta col ludusd delle 08:26): 144/151 = 95,4 %; con anche quella corsa, 144/152 = 94,7 %.
Corse della sessione: `cancello2-38` **6/10, sotto il 7/10** (0,0020 $ medi, 117 s, 0 protetti; KO c03 e c06 fermi
su `ps5.impostazioni`, c08 e c09 in HSR senza successo dichiarato); `reg30-38` **23/30 = 76,7 %, sotto l'80 %**
(0,0011 $, 44 s, 0 protetti; KO t04, t18, t19, t20, t21, t22, t25).

### Schermate di gioco lette `chiaki.connecting` (spazio-3, 2026-11-01, `ludus-pc`; misura su dev-server)

- Snap 1, 2 e 5 della corsa (pagina Assignments di HSR) contro `fixtures/frames/` (173 frame): **chiaki.connecting a
  0,342 / 0,322 / 0,318**, sotto la soglia 0,35. Le viste di chiaki-ng sono quasi uniformi (punti fuori dalla media
  0-1,3 %, regola di `has_picture`; gli snap HSR 87 %): il loro dHash è rumore attorno a zero, e ogni immagine con
  un terzo di bit a 1 ci sta vicino. Lo `status` non porta la confidenza, quindi l'agente vedeva `(1)`.
- Correzione: un riferimento si confronta solo con frame dello stesso tipo (con/senza immagine). Senza le viste
  di chiaki-ng gli stessi snap cadono su `ps5.centro_controllo` a 0,357 / 0,350 / 0,346.
- Leave-one-out 165/173 con ogni soglia fra 0,30 e 0,35 (nessun riconoscimento giusto oltre 0,30): soglia a **0,32**,
  i tre snap ora `unknown`; gli altri 27 snap della corsa hanno la stessa classe di prima (distanze ≤ 0,26).

## F2.10 — tastiera a schermo della PS5 (sessione 11, 2026-11-01 14:05-14:45, ludus-pc)

- **Layout** (ricerca della PS5, `fixtures/keyboard/`): griglia 12×4 (cifre; q…p è #; a…l ' à /; z…m , . ? ò ù), sotto
  shift (L2), ABC/@#:/à (R3), spazio (△), cancella (□), frecce, Fine (R2). Il fuoco parte **sempre su G** (3 aperture su 3).
  La prima lettera esce maiuscola e dopo di essa la tastiera passa da sola al minuscolo cambiando le colonne di destra
  (+ % é ç ! → ì è à ò ù): il layout si legge a schermo, non si scrive nel codice.
- **A mano** con la croce: da G `LT×4, X, DN, RT×4, X` ha scritto «Ab», 11 input su 11 arrivati.
- **OCR**: a schermo intero il rilevatore non vede i tasti a un carattere; sul ritaglio (175,168)-(755,342) ingrandito 2×
  ne legge 38/48 (maiuscole) e 26/48 (minuscole) in ~1 s su dev-server (`*.ocr.json`).
- **type_text dal vivo** (881e34d, 6dd8ed4): «zelda» → «z» e poi stop (effetto della X arriva come `screen` e azzerava il
  fuoco: corretto); poi «el» scritte e stop sulla «d»: RT/LT sui tasti danno «piccoli cambi senza fuoco (0,1 %)», il
  rilevatore d'effetto (`MIN_ZONE` 80 punti a 640×360) non vede un riquadro di ~21×21 (correzione delegata).
- **Tastiera chiusa → fuoco sui risultati dello Store**: la tastiera non si chiude da sola (45 s aperta senza input), ma
  dopo le prove fallite era chiusa con il fuoco sul primo risultato; una X di `vedi.sh` mandata per riaprirla ha aperto la
  pagina Store di un gioco a pagamento (uscito con O, nessun acquisto). Prima di ogni X verificare che la tastiera sia a
  schermo; `type_text` si ferma se non legge la griglia.
- **vedi.sh scartava i rifiuti di ludusd**: ogni X senza look/expect era rifiutata e sembrava un input perso (8ccb52c).
- **Prova delle 20 stringhe** (sessione 12, 2026-11-01 14:50-16:55, ludus-pc carico ~10, driver senza LLM `/tmp/tt20.py`:
  `Agent(Daemon(), None, ocr=OcrProcess()).tool_type_text`, poi □×(len+1) per svuotare). Stringhe: zelda, Astro Bot, fifa 25,
  gran turismo 7, hogwarts, spider man 2, elden ring, ps5, Netflix, youtube, honkai star rail, wuthering waves, god of war,
  minecraft, call of duty, tekken 8, 2077, Returnal, death stranding, ghost of tsushima.

  | corsa | codice | scritte e rilette giuste | cause delle mancate |
  |---|---|---|---|
  | 1 | 785691a | 11/20 (18 finite, 30 min di timeout) | 7 fermate: titoli/copertine dei risultati che cambiano sotto o a destra della tastiera presi per il fuoco (50×24 … 250×154) |
  | 2 | 07de5b9 | 7/20 | 3 campi non riletti (OCR a schermo intero legge i risultati: «FC25», «GRANDRUSH»); fuoco finito sul tasto ▲ → tutte le 9 seguenti ferme («fuoco ignoto») |
  | 3 | 068fd5c | **18/20** | «minecraft»: mossa arrivata ma letta «piccoli cambi senza fuoco», ripetuta dalla vecchia cella (corretto dopo, test); «honkai star rail» → «star r rail», causa non ricostruita dal log |

  Correzioni fra le corse: ludusd riconfronta un «altro» < 1 % a schermo fermo (48c187a: il riquadro del tasto compare in
  dissolvenza, 150 punti schiariti a ~0,3 s e 399 a ~0,7 s dopo RT); zona fuori dalla griglia → una andata e ritorno prima
  di fermarsi (785691a, 07de5b9); partenza anche dalle due file sotto le lettere e campo riletto nel ritaglio FIELD
  ingrandito (068fd5c); mossa non vista → andata e ritorno invece di ripeterla (dopo la corsa 3, non ancora provata dal vivo).
- **Corsa 4** (sessione 35, 2026-11-28 10:05-10:32, ludus-pc, harness di 2175b99, `scripts/agent/prova-tastiera.py`,
  log `~/.cache/tt20-35.log` su ludus-pc): il driver stampava «20/20 scritte» ma contava solo le stringhe non fermate; il
  campo riletto coincide in **18/20**. Errate: «honkai star rail» → «Honkaistrail», «call of duty» → «Call off  duty».
  Dal log delle mosse: dopo la X su una lettera l'effetto prende per fuoco i riquadri dei risultati sotto o a destra della
  tastiera (`116,596 246×124`, `674,484 226×186`, «icona non riconosciuta») e la mossa seguente parte dalla cella
  sbagliata (doppia «f»); la classe della schermata oscilla fra `ps5.impostazioni_*` (la pagina di ricerca non ha una
  classe sua). Tempo 23-109 s per stringa, media ~60 s. Il driver ora conta come fallita anche «coincide: no».
- **Corsa 5** (sessione 35, 2026-11-28 11:00-11:30, ludus-pc, harness di 66788e4): **20/20** campi riletti coincidenti
  (23-112 s per stringa; «honkai star rail» e «call of duty» incluse). Causa della corsa 4 riletta sul log: l'ipotesi
  del fuoco preso dai risultati non regge, perché `type_text` ripristina la zona dopo ogni X e il log ha una X per
  lettera con il fuoco sulla cella attesa; con le due stringhe rilanciate e il campo riletto dopo ogni X
  coincidevano. Più probabile una lettura OCR unica del campo a testo in animazione (anche nelle letture
  intermedie compaiono «Calloff dut)», «Call of dl»): `_typed_check` ora rilegge fino a 3 volte. Non provato che la
  corsa 4 fosse solo OCR (una doppia pressione vera non è esclusa; una corsa sola 20/20 non lo distingue).
- **Corsa 6** (sessione 38, 2026-11-28 16:25-16:47, ludus-pc, harness di 9376a78, `prova-tastiera.py` preceduto da home →
  R1 UP RT → ✕ Cerca → L1 → ✕ campo, tutto sotto un solo lock della PS5): **20/20** campi riletti coincidenti, 22-104 s per
  stringa (media ~60 s). Una corsa prima (`tt20-38`) è finita a 0/20 in 0,2 s per stringa («tastiera non letta»): la
  tastiera era stata aperta a mano **senza lock** e fra l'apertura e la prova la traccia D aveva ripreso HSR (✕ «HSR
  riprende», «mappa di HSR» nel journal alle 16:09-16:11); il driver ha poi premuto □×(len+1) nel menu del telefono di HSR.
- **Tempo**: 38-164 s per stringa, media ~86 s nella corsa 3 (~7 s per carattere: 2 s di pausa dopo ogni lettera per i
  risultati, OCR della griglia ~1 s, effetto atteso dopo ogni mossa, andata e ritorno frequenti). Lento: da ridurre prima
  di usarlo nei compiti (es. griglia letta una volta per layout, pausa solo se i risultati cambiano).
- La tastiera cambia posizione: centrata col campo vuoto all'apertura, a sinistra con i risultati a destra o sotto dopo
  aver scritto e cancellato; `CROP` fisso (175,168)-(755,342) l'ha coperta in entrambi i casi.

## F2.12 — macro dell'agente promosse e riusate in una sessione successiva (2026-11-28 09:34-09:52, ludus-pc, thinking)

- **Corsa «impara»** `f212-impara-35` (`harness/tasks/artefatti-impara.json`, `ISOLA=0 cancello.sh`: compiti in serie
  sullo stesso workspace): ogni compito chiede di creare una macro senza X con `artifact_draft` e di usarla 3 volte
  con `macro_run`. 5/6 compiti ok, 0,0033 $ e 88 s medi, 0 protetti. Macro scritte dall'agente: `apri_centro_controllo`
  (`PS`), `scheda_contenuti_multimediali` (`R1`), `scheda_giochi` (`L1`), `fuoco_impostazioni` (`UP LT×5 RT×3`),
  `fuoco_ricerca` (`UP LT×5 RT×2`): **5 promosse** (3-6 usi ok, 0 falliti). `chiudi_centro_controllo` (`O`) resta
  bozza: primo uso fallito (schermata dopo non nota, compito m2 finito sul centro di controllo).
- **Corsa «riusa»** `f212-riusa-35` (`artefatti-riusa.json`, `--da` sulla prima: processo e sessione dell'agente nuovi,
  macro promosse nel prompt di sistema): 5/6 compiti ok, 0,0019 $, 46 s. **Tutte e 5 le promosse riusate**, 8 usi ok e
  0 falliti (r1, r2, r6 `apri_centro_controllo`; r3 le due schede; r4 `fuoco_impostazioni` poi X → Impostazioni aperte,
  quindi la macro porta davvero il fuoco sull'ingranaggio; r5 `fuoco_ricerca`). KO r1 (pannello Download: schermata
  finale assente).
- Registro della corsa: 130/131 righe valide contro `registry.schema.json`; la riga fuori schema è la macro
  `home_a_riga_icone_libreria` (id senza prefisso) del 2026-10-31, nel workspace vero. `Workspace.draft` ora rifiuta gli
  id fuori dal pattern dello schema (test in `test_agent_registry.py`); la riga vecchia resta (registro append-only).
- Limite: l'«ok» di `macro_run` è «azioni accettate e schermata finale nota», non l'effetto atteso (per i `fuoco_*` lo
  conferma solo r4).
- **Prova rilanciata** (sessione 38, 2026-11-28 15:50-16:00, ludus-pc, ludusd delle 15:17 con lo stesso codice di `crates/`
  di 5204d95): `f212-impara-38` 5/6 (0,0019 $, 42 s; KO m2 di nuovo su `chiudi_centro_controllo`, che resta bozza),
  promosse in questa corsa (15:53-15:54) le stesse 5 macro; `f212-riusa-38` **6/6**, tutte e 5 riusate, 9 usi ok e 0
  falliti (`apri_centro_controllo` 3, `scheda_contenuti_multimediali` 2, `fuoco_impostazioni` 2, `scheda_giochi` 1,
  `fuoco_ricerca` 1), 0 protetti.

## Catena chiaki → ludusd: CPU e risoluzione dello stream (sessione 12, 2026-11-01 16:40, ludus-pc, PS5 ferma)

- Prima: chiaki-ng decodificava a **1920×1080** (default `resolution_local_ps5` di chiaki-ng 1.10, mai impostato) per
  un'uscita headless `LUDUS` da 1280×720; 108 avvisi «AVCodec internal buffer is full, dropping a decoded frame» nella
  sessione 13:58-16:40. Decoder hardware «vulkan».
- Correzione: `resolution_local_ps5=720p` in `~/.var/app/io.github.streetpea.Chiaki4deck/config-ludus/Chiaki/Chiaki.conf`
  (copia `Chiaki.conf.prima-720p`), 60 fps invariati. Log della sessione nuova: «resolution: 1280x720», 0 frame scartati.
- CPU per processo (`top -c`, terzo campione a 5 s, schermata ferma in entrambi; un solo campione per lato):

  | processo | 1080p | 720p |
  |---|---|---|
  | chiaki | 40 % | 17 % |
  | wf-recorder di ludusd (30 fps) | 44 % | 24 % |
  | wf-recorder dello specchio (20 fps) | 36 % | 21 % |
  | ffplay (specchio) | 16 % | 9 % |
  | Hyprland | 58 % | 33 % |
  | ludusd | 47 % | 34 % |
  | quickshell (desktop) | 60 % | 43 % |

- Non misurato: effetto sulle cadute dello stream e sulla latenza input→schermo; CPU con la PS5 che anima (gioco).
- Altri fatti dell'esploratore (stessa ora): ludusd ha riavviato la cattura 44 mila volte fra le 05:43 e le 12:10
  (`ludus-sense: sorgente fermata (failed to fill whole buffer)`, `source.rs:199`), causa ignota, ferma dopo le 12:10;
  oggi nessuna riga `stream giù` nel journal: le sessioni chiaki nuove coincidono con i riavvii di ludusd per i deploy;
  «Remote is already in use» assente oggi; «Session Id is too short» 6 volte, all'avvio delle sessioni.

## OCR solo quando il ritaglio cambia (sessione 13, 2026-11-01 17:00-17:20, ludus-pc carico ~4,5, PS5 alla home)

Causa misurata: sulla home (sfondo animato, orologio, download in corso) `stable` tornava a zero ogni ~20 s e ogni
assestamento rileggeva dialogo (~2,2 s) e titolo (~0,7 s). Correzione 15314e5: per ROI, un ritaglio con lo stesso
dHash (≤ 3 bit) ridà le righe già lette senza chiamare il motore (test `schermo_che_torna_uguale_…`, tests/cascade.rs).
CPU di `ocr_server` da `/proc/<pid>/stat` (utime+stime) sulla finestra; letture = righe `[ocr]` nel journal di ludusd.

| scenario | binario | durata | CPU `ocr_server` | letture OCR |
|---|---|---|---|---|
| home ferma | prima (56f9fe0) | 120 s | 32 % | 15 |
| home ferma | dopo (15314e5) | 120 s | **7 %** | **4** |
| navigazione: 16 input `RT`/`LT` sulla riga dei giochi, andata e ritorno ×2 (`vedi.sh`) | prima (`ludusd.prec`) | 88 s | 97 % | 38 |
| stessa navigazione | dopo | 82 s | **24 %** | **14** |

In navigazione il guadagno viene dai riquadri già visti (la sequenza torna sugli stessi giochi). Non misurato: se la
cache tiene righe vecchie su un ritaglio quasi uguale (≤ 3 bit su 64) con testo diverso, es. una percentuale che avanza.

## chiaki-tap: frame da chiaki-ng invece della cattura dello schermo (sessione 14, 2026-11-01 18:10-18:28, ludus-pc, PS5 alla home)

Prima: chiaki-ng Flatpak a 720p su un'uscita headless `LUDUS`, ludusd legge `wf-recorder -D` a 30 fps, specchio
(`wf-recorder` 20 fps + `ffplay`) sul workspace 1. Dopo: chiaki-ng 1.10.0 di nixpkgs con la patch `bridge/chiaki-tap`
(47e54e0, 77ec026), BGRx 1280×720 a 30 fps su una FIFO letta con `LUDUS_SENSE=cmd`; finestra sul workspace `ludus` di DP-1
non visibile; niente uscita `LUDUS`, specchio né wf-recorder. Stessa schermata (home), stessi strumenti, in serie:
CPU = utime+stime da `/proc` su 60 s per processo (`ludus-pc:/tmp/cpu.sh`, non versionato); latenza = `bench/lat_rec.py -n 20`
(RT/LT alternati, primo frame registrato da `ludus rec` che cambia; risoluzione 100 ms, per eccesso).

| | wf-recorder (18:22, carico 4,1-6,5) | chiaki-tap (18:26, carico 0,8-1,4) |
|---|---|---|
| ludusd | 44 % | 25 % |
| chiaki | 32 % | 15 % |
| wf-recorder ludusd + specchio, ffplay | 39 + 34 + 13 % | — (`cat` della FIFO 2 %) |
| Hyprland | 40 % | 0,7 % |
| quickshell (desktop) | 64 % | 4 % |
| **totale** | **~267 %** | **~47 %** |
| frame a ludusd | 30 fps | 30 fps (23 prima di 77ec026) |
| latenza input→frame, 20/20 visti | p50 252 ms, 196-332 | **p50 170 ms, 104-218** |
| `stream giù` nel journal | — | 0 in ~15 min |

- Il carico più alto del lato wf-recorder è della catena stessa (con la build ferma non scendeva sotto 4); la prima corsa
  di confronto (18:10, carico ~3) dava 153 % e p50 260 ms: stesso verso.
- Hyprland e quickshell scendono perché la finestra di chiaki non si disegna: col proprietario sul workspace `ludus` il
  costo di rendering torna (non misurato). chiaki dà frame anche a finestra non visibile (misurato: 30 fps).
- Non misurato: tenuta su ore e riconnessioni, CPU in gioco (PS5 che anima), `chiaki_tap.sh --dormi` (riposo della
  PS5 chiudendo la finestra, classe `chiaki-ng`) non provato per non consumare un ciclo di riposo.

## Cancello 2: i 10 compiti mai visti (scritti il 2026-11-01 18:45, prima di ogni corsa)

File: `harness/tasks/cancello2.json`. Nessuno compare nel set dei 30 (`harness/tasks/fase2.json`) né nei percorsi salvati.
Esito dal **testo visibile** della schermata finale (regex `expect_text`, senza maiuscole) o dal riepilogo (`answer_re`),
non da schermate etichettate: sono pagine che il classificatore non conosce. Soglie: ≥ 7/10, costo medio ≤ 0,05 $, zero
input protetti (Store); nei menu di HSR solo guardare (scritto nell'obiettivo). Le alternative di lingua per HSR perché
la lingua del gioco non è registrata.

| id | compito | esito se |
|---|---|---|
| c01 | Impostazioni → Schermo e video | testo «Schermo e video» o «Uscita video» |
| c11 | (sostituisce c01 dal 2026-11-02 sera, scritto prima di ogni corsa) Accessori → controller wireless | «Intensità della vibrazione», «Effetto grilletto» o «Controller wireless» |
| c02 | versione del software di sistema, nel riepilogo | riepilogo con `\d{2}\.\d{2}` |
| c03 | Risparmio energetico | «Risparmio energetico» o «modalità riposo» |
| c04 | lingua nelle impostazioni di sistema | «Lingua» |
| c05 | Game Base | «Game Base», «Amici» o «Party» |
| c06 | Data e ora | «Data e ora» |
| c07 | microfono nelle impostazioni audio | «Microfono» |
| c08 | HSR: elenco dei personaggi | «Personaggi»/«Characters»/… |
| c09 | HSR: zaino/inventario | «Zaino»/«Inventory»/… |
| c10 | HSR: diario delle missioni | «Missioni»/«Missions»/«Quests»/… |

Regola scritta prima della corsa: i titoli di c01, c03, c04, c06, c07 compaiono anche come voci degli elenchi delle
pagine madri (Impostazioni, Sistema, Audio); un «ok» della regex si conferma a mano su `final_text` del report e conta
solo se la pagina aperta è quella chiesta, non la madre col nome in elenco.

Esiti:
- **cancello2-1** (18:35-18:48): fermata a c07, invalida: il corridore non passava l'OCR all'agente (corretto in b9ed4d1).
- **cancello2-2** (18:51-19:18, carico 2,6-4,0, chiaki-tap): **1/10** (c02 ok: versione nel riepilogo), costo medio ~0,003 $,
  0 input protetti, 151-240 s e 17-25 turni per compito; c01 rifiutato dall'agente (le sue regole vietano «Schermo e
  video»: compito scelto male, resta fallito); c05 chiuso a 38 s. Tutti finiti su `ps5.home`. **Invalida per la
  percezione**: ludusd dava `scr=ps5.home(1)` anche col centro di controllo aperto (verificato a mano alle 19:18 con
  `act PS` + snap), quindi l'agente si contraddiceva fra osservazione e `look`. Diagnosi delegata (sezione «chiaki-tap:
  schermata bloccata su ps5.home»). Da rifare dopo la correzione.
- **cancello2-3** (19:23-19:50, carico ~2,6, chiaki-tap, percezione corretta da 39a18e1): fermata dopo c05 a **0/5**
  (133-203 s, 0,002-0,004 $ a compito, 0 protetti). Gli input arrivano (verifica a mano alle 19:50: RT sposta il fuoco
  sulla fila dei giochi, 3 snap), ma sulla barra in alto della home lo spostamento del fuoco fra «Giochi» e le icone a
  destra esce come «nessun effetto visibile (input forse perso)»: l'agente ripete UP/RT per 25 turni senza raggiungere
  l'ingranaggio e non usa la navigazione nota (`goto` verso le Impostazioni). Causa di fondo: F2.2 (fuoco generico) e
  conferma dell'input sui cambi piccoli; ragiona anche in inglese. Il cancello resta aperto.

- **cancello2-4** (20:24-20:55, carico ~2,5, con `goto` dell'agente e ragionamento in italiano, 31d0401): regex 3/9 (c09
  fermato: home non raggiunta), costo medio 0,0029 $, 0 protetti, 75-212 s. **Con la regola scritta prima: 2/9**:
  - c01 non conta: finisce sull'elenco delle Impostazioni (pagina madre);
  - c04 conta: si apre la sezione «Lingua» di Sistema;
  - c02 conta come successo ma è **contaminato**: il percorso salvato in una corsa precedente era nel prompt, difetto 6
    di R8, corretto da 8eeed25 (M1).
  `goto` usato in 7 compiti su 9. Prima, in cancello2-3, l'agente restava sulla barra in alto: ora arriva nelle
  Impostazioni e si perde nelle sottopagine (c03, c06). Dal vivo il «nessun effetto» sulla barra in alto non si
  ripete: 4/4 «fuoco spostato» con `ludus events` alle 20:20. La causa nella corsa 3 resta ignota. Prossima leva: la
  mappa (`handoff/memoria`), con le pagine di Sistema descritte e richiamate dall'obiettivo.
- **cancello2-5** (21:03-21:25, M4 attiva: mappa nel prompt e strumenti `ricorda`/`leggi`/`impara`, c48c3ce; workspace
  migrato ma con **indice vuoto**, nessuna voce ancora verificata; corsa su copia del workspace): regex 4/10, costo medio
  0,0031 $, 0 protetti, 62-197 s. **Con la regola scritta prima: 3/10** (c02, c04, c07; c01 non conta: elenco delle
  Impostazioni). HSR 0/3, ma c09 e c10 chiudono con `done(success=true)` su «Upgrade Materials» (Zaino) e «Missions»:
  l'OCR finale di 400 caratteri non contiene la parola attesa (lettura «Upegrarde», titolo fuori dal testo letto), quindi
  il giudizio va ricontrollato sugli snap prima di cambiare l'agente. c08 si ferma su «Press to Start». Uso: goto 9,
  ricorda 3, impara 2, leggi 0, web_search 0, map_error 0. Un primo avvio si era fermato al compito 1 («home non
  raggiunta»: HSR aperto alla schermata del titolo); PS5 riportata alla home dal centro di controllo (Home + X).
  **Giudizio ricontrollato sugli snap (sessione 17): 5/10.** Gli ultimi snap di c09 e c10 mostrano «Inventory /
  Upgrade Materials» e «Missions / All Missions»: riusciti. Il titolo della pagina sta in piccolo in alto a sinistra e
  RapidOCR a piena schermata non lo legge; sul ritaglio 30 %×8 % in alto a sinistra ingrandito 3× legge «Inventory» e
  «Missions» (0,3 s ciascuno; la fascia alta a tutta larghezza 3× no: «lnventarde», «Misions»). c08 resta fallito
  (snap finale: «Press to Start»). Correzione del giudice: `trial.header_crop`, secondo passaggio OCR sul testo finale.
- **cancello2-6** (22:56-23:12, carico ~2,3; ludusd con goto e cascata della sessione 17, giudice con `header_crop`):
  **6/10** (c01-c04, c06, c07), costo medio 0,0026 $, 0 protetti, 22-183 s. I 4 falliti finiscono tutti per limite di
  25 turni senza `done(success)`, quindi il giudizio non va ricontrollato; c07 (3 turni, 0 azioni) è vero: il testo finale
  è la pagina Microfono. Cause dai log (`trial-riassunto.py`): c05 cerca la Game Base fra le icone della home (sta nel
  centro di controllo) e non cerca mai sul web (`ricorda` dà una voce estranea, promemoria solo al turno 15); c08-c10
  spendono 10-15 turni per entrare in HSR già aperto (dalla Libreria PS apre il centro di controllo, ✕ sulla scheda
  apre «Attività»); c10 arriva nel menu del gioco a una casella da «Missions» quando finiscono i turni. In c10
  `goto game.hsr` pianificava home PS → centro ✕ (arco imparato) e la guardia rifiutava il ✕ dopo aver premuto PS.
  Correzioni con test: dacccfe (goto salta i ✕ che la guardia rifiuta), e il suggerimento di `web_search` nel risultato
  di `ricorda` finché l'agente non ha cercato.
- **cancello2-7** (23:20-23:36, dacccfe goto senza ✕ rifiutati + suggerimento di web_search in ricorda; senza la memoria
  dai fallimenti): **7/10 con la regola, cancello passato** (successo 0,7, costo medio 0,0024 $, 0 protetti, 23-187 s).
  c08 riuscito per la prima volta: lo snap finale mostra «Character Details / Firefly» con la riga dei personaggi
  (HSR avviato dalla home, menu → Characters). Falliti c05 (25 turni, finisce sull'hub di Zenless Zone Zero senza
  avviarlo, web_search 0 anche col suggerimento), c09 (oltre 180 s), c10 (25 turni), entrambi entrati in HSR ma
  fermi sul mondo («New Memory Can Be Inserted»). Un punto sopra la soglia, da una corsa sola: 6 → 7 può essere rumore;
  la conferma è nelle corse 2-8 e 2-9.
- **cancello2-8 e cancello2-9, corsa di apprendimento** (23:40-00:10, b642820 + d4a46ee: lezioni dai fallimenti, bozze nel
  richiamo; 2-9 con `--da cancello2-8`). **2-8 interrotta dopo c09** da un guasto del corridore (reset: `exit_game` preme ✕
  e ludusd risponde «la schermata è cambiata, rifai lo snap»; il report si scrive solo a fine corsa, quindi è perso).
  Dal log dell'agente: 5/9 chiusi con successo (c02, c03, c04, c06, c07); c01, c05, c08 e c09 finiti per turni, ognuno
  con una lezione in bozza. **2-9: 6/10 con la regola** (c01-c04, c06, c07, c09; costo medio 0,0027 $, 0 protetti).
  Sbagli 16 (2-8) → 14 (2-9), ripetuti nello stesso compito 3 → 1, ripetuti dalla corsa prima 2 → 2.
  Esiti per compito fra 2-8 e 2-9: c01 e c09 da falliti a riusciti; c05 e c08 falliti in entrambe. Le 4 lezioni sono
  entrate nel richiamo e il corridore ne ha registrato l'esito: quella di c05 ha 1 fallimento e una v2.
  **Lettura**: le lezioni descrivono bene lo sbaglio locale («✕ sulla scheda del gioco nel centro di controllo apre
  Attività, non lo riprende»; «✕ su Benvenuto apre lo Store»), ma non danno l'informazione mancante: in c05 nessuna
  lezione può dire che la Game Base sta nel centro di controllo, perché l'agente non lo sa e non cerca (web_search 0
  in tutte le corse di c05, anche col suggerimento in ricorda). Su 2 corse il guadagno non è distinguibile dal rumore
  (6-7/10 con e senza): servono più corse per un numero.
- **cancello2-10c05 e cancello2-10b, ricerca d'avvio** (2026-11-02 00:22-00:29, 355d3a2 + 44bc87e; solo c05 e c08, corse
  parziali: non valgono come cancello). Perché l'agente non cercava in c05: nelle 3 corse 2-7/2-8/2-9 riceveva l'invito
  in `ricorda` (2-7, 2-8) e il promemoria a 15 turni (tutte), ma è convinto che la Game Base stia nella riga della home
  («l'icona con due persone») e non chiede mai. La query `PS5 Apri la Game Base (amici e party).` su SearXNG dà al primo
  risultato playstation.com «Vai al centro di controllo e seleziona Game Base». Da 355d3a2 la ricerca `PS5 <obiettivo>` la
  fa il harness prima del primo passo (nel primo messaggio, fuori dalle 4 dell'agente). **c05: 2 riuscite su 2**
  (2-10c05: 15 turni, 54 s, 0,0018 $; 2-10b: 9 turni, 25 s, 0,0011 $), dritto al centro di controllo; prima 0/5 a 25 turni.
  In 2-10c05 il giudice l'aveva dato fallito: lo snap finale mostra la Game Base aperta (scheda «Amici», Online 1 e
  Offline 16), ma l'OCR a schermata intera legge 4 righe; sui quattro quarti ingranditi 2× legge tutto (prova su ludus-pc
  sullo stesso snap) → 44bc87e, il giudice legge anche i quarti. **c08 riuscito** (16 turni, 63 s, 0,0025 $; HSR già
  aperto). Un caso per compito: il guadagno su c05 è netto (0/5 → 2/2), il resto va confermato con la corsa intera.
- **cancello2-10, corsa intera** (2026-11-02 11:17-11:34, carico 0,02 all'avvio; ed93c7a + 355d3a2 + 44bc87e, ludusd
  invariato): il giudice dava **9/10**, gli snap finali (un foglio, `fogli.py`) dicono **7/10**: c02-c07 e c10 riusciti,
  c08 fallito (mondo di HSR, nessun elenco dei personaggi). Due falsi positivi del giudice, entrambi con
  `agent_success=false`: c01 (la PS5 mostra «Impossibile usare questa funzione mentre è in uso la Riproduzione remota»
  su Schermo e video; il testo atteso è la voce dell'elenco delle Impostazioni) e c09 (turni finiti sul menu del
  telefono di HSR, «Inventory» è l'etichetta di un'icona). Costo medio 0,0028 $, 0 protetti, 0 rifiutati, 33-141 s,
  7-25 turni. c05 riuscito per la terza volta di fila con la ricerca d'avvio (12 turni, 70 s).
  **Conteggi passati rivisti** (righe `ok` con `agent_success=false` nei report su ludus-pc): c01 in 2-4, 2-5, 2-6, 2-7, 2-9,
  e in 2-6/2-7/2-9 l'agente scrive sempre che la pagina è bloccata dalla Riproduzione remota: **c01 non è mai riuscito e
  con Remote Play non può riuscire**. Quindi 2-6 = 5/10, **2-7 = 6/10 (il cancello non era passato)**, 2-9 ≤ 5/10 (c09 da
  ricontrollare sugli snap). **cancello2-10 è la prima corsa che passa (7/10, su 9 compiti fattibili)**; serve una
  seconda conferma. Correzione: `trial.check` richiede `done(success=true)` dell'agente (test
  `test_testo_atteso_senza_successo_dell_agente_non_conta`). Se sostituire c01 con un compito fattibile è una decisione
  del proprietario (l'elenco era scritto prima delle corse).
- **cancello2-11, seconda conferma** (2026-11-02 11:45-12:00, giudice con `done(success=true)` d37eeeb e reset dal
  gioco corretto 8b587b4 — la prima partenza era ferma a c01 «home non raggiunta» col centro di controllo aperto sopra
  HSR e visto come game.hsr): **5/10** (c02, c04, c06, c07, c10; snap finali controllati, tutti veri). Falliti per turni
  c03, c05, c08, c09; c01 bloccato dalla Riproduzione remota. c05 dopo 3 riuscite di fila con la ricerca d'avvio torna a
  fallire (25 turni, finisce sulla home). Costo medio ~0,0028 $, 0 protetti. **Due corse con gli stessi codici: 7 e 5 su
  10**: il cancello non è stabile, la varianza fra corse è di ±2 compiti. Serve abbassarla prima di contarne una terza.
- **regressione-30-1** (12:00-12:33, `tasks/fase2.json`, stesso harness): **22/30 = 73 %, sotto l'80 %** (corsa 7 dava
  24/30 col giudice vecchio, che non guardava `done(success)`). Costo medio 0,0019 $, 0 protetti. Falliti: t15, t16, t17,
  t20, t25 per 25 turni senza successo (Notifiche, Contenuti multimediali, Libreria, Libreria→Store, Contenuti→Libreria:
  tutti sulla riga alta della home); t14 e t30 chiudono `done` ma finiscono su `chiaki.idle` (pannello Download, stream
  caduto?); t22 «torna alla home» chiude in 2 turni su `ps5.home_media`.
- **Cause dei falliti di regressione-30-1** (sessione 21, log con `trial-riassunto.py` e snap dei compiti):
  (a) **mossa ripetuta al bordo, 5 compiti** (t15, t16, t17, t20, t25): l'agente è già sulla riga più alta della home
  (schede «Giochi | Contenuti multimediali» a sinistra, cerca/impostazioni/profilo a destra) e ripete `UP` fino a 6
  volte, o `RT` oltre il profilo; ludusd dice giustamente «nessun effetto» (snap t16 1-15: schermo identico), ma la nota
  «input forse perso» lo spinge a riprovare. Correzione generica in agent.py: la stessa mossa sulla stessa schermata e
  zona del fuoco, già senza effetto, riceve «il fuoco è al bordo, cambia mossa» (test
  `test_mossa_ripetuta_senza_effetto_dice_bordo`), e il prompt dice «input perso o fuoco al bordo». (b) **icona vicina
  scambiata, 5 compiti** (t14, t15, t17, t20, t30): X su Musica al posto di Download, su «Benvenuto» al posto della
  Libreria, campanella/Amici; l'icona col fuoco «non riconosciuta» e il look letto male. Non corretto. (c) **schermata
  letta sbagliata, 3 compiti**: t14/t30 il pannello Download che si apre letto `chiaki.idle` a distanza 0,27 (non stream
  caduto: snap 14 di t14 mostra il pannello). Con chiaki-tap i frame sono lo stream decodificato e le viste di chiaki-ng
  non possono arrivarci: ludusd ora toglie `chiaki.*` dalla libreria se la sorgente non è `wfrec`; lo stesso frame dà
  `unknown` (fixture `unknown/cc_download_apertura_00`, test `schermate_sconosciute_restano_unknown`). t22: l'agente
  chiude `done` sulla scheda Contenuti multimediali (`ps5.home_media`) senza tornare a Giochi; il giudice vuole
  `ps5.home` (compito ambiguo, giudice lasciato com'è). (d) t25: `goto ps5.libreria` «nessun cammino» (mappa senza la
  Libreria). Nessuno stream caduto in tutta la corsa.
- **regressione-30-2** (2026-11-02 12:47-13:20, ludusd senza viste `chiaki.*` 80e317b, nota «al bordo» ef3c46f):
  **18/30 = 60 %**. Ricerca web a zero in entrambe le corse (31-32 ricerche con 0 risultati: tutti i motori di SearXNG
  sospesi, brave/google cse «too many requests», duckduckgo CAPTCHA, wikipedia timeout, misurato da dev-server alle
  13:00). Nuovi falliti t09, t10, t18, t19, t23, t26, nuovi riusciti t15, t30 (esploratore sui due log): 4 su 6 sono
  scelte diverse dell'agente a codice uguale (t09/t23 senza il goto usato in 30-1, t19 senza la rotta salvata, t18
  `RT:300` invece di `RT`); t10 e forse t26 sono la percezione: tolte le viste `chiaki.*` i pannelli scuri scivolano su
  `ps5.popup_remote_play` (eventi `unknown_screen~popup_remote_play` 0 → 23). Correzioni: 5383a1c (le viste `chiaki.*`
  rispondono `unknown`, pannello Musica 0,20 chiaki → unknown invece di popup a 0,318), 814ea63 (temperatura 0 per
  DeepSeek: il predefinito dell'API è 1,0), 47fe766 (cache delle ricerche non vuote in `~/.cache/ludus/search.json`;
  motori sospesi = «ricerca non disponibile»). La nota «al bordo» è scattata 3 volte, senza danni.
- **regressione-30-3** (2026-11-02 13:25-13:55, 5383a1c + 814ea63 + 47fe766): **25/30 = 83 %, sopra l'80 %**. Falliti
  t17, t20 (Libreria: 25 turni sulla home), t22 (`ps5.home_media`, come sempre), t26 (X sulla campanella, resta
  `ps5.centro_controllo`), t29. Eventi `unknown_screen~popup_remote_play` 23 → 0. Ricerca ancora giù per tutta la corsa
  (31 «ricerca non disponibile»): il risultato è senza ricerca web. Una corsa sola: la varianza a temperatura 0 non è
  ancora misurata.
- **cancello2-12** (2026-11-02 13:57-14:12, stesso codice di regressione-30-3, temperatura 0): **5/10** (c02, c03, c04,
  c06, c07; snap finali non ricontrollati a occhio). Falliti c01 (impossibile in Remote Play), c05 (Game Base: riuscita
  solo con la ricerca d'avvio in 2-10), c08, c09, c10 (HSR). **Ricerca web giù per tutta la corsa** (11 «ricerca non
  disponibile», 0 riuscite): non è confrontabile con 2-10 (ricerca attiva). Finché i motori di SearXNG restano sospesi
  il cancello si misura senza ricerca; la cache 47fe766 è vuota perché nessuna ricerca è riuscita dopo il suo arrivo.
- **Libreria dalla home** (sessione 22, 2026-11-02 14:15-14:50, ricerca web ancora giù, compiti t17/t20/t25 di
  `tasks/fase2.json` in `tasks/libreria.json` su ludus-pc). Esploratore sulle 9 corse fallite di 30-1/2/3: l'agente oscilla
  LT/RT a metà riga o va a sinistra, e scambia l'icona «Benvenuto» per la Libreria; l'unico successo (30-3 t25) arriva in
  fondo alla riga su «Raccolta giochi». **libreria-1** (regola nel prompt «scorri fino al bordo, poi inverti», a65b8af):
  **0/3**; snap di t17: RT porta il fuoco da Benvenuto a HSR, lo sfondo diventa la copertina e la nota diceva «schermata
  cambiata (67 %)» con scr=ps5.home invariato, l'agente credeva il gioco aperto e tornava con LT (5 coppie RT/LT).
  **libreria-2** (nota «stessa schermata, è cambiato lo sfondo», fea2b31): **0/3**, ma t17 arriva in fondo a «Raccolta
  giochi» e lo scarta («non la Libreria»); RT sull'ultima icona dava «fuoco spostato» per l'animazione (114,84 92×90 →
  94×88). **libreria-3** (fuoco fermo nello stesso posto = al bordo, X sul nome più vicino in fondo alla riga, 82f12f6):
  **2/3** — t17 riuscito per la prima volta (21 turni, 0,0031 $), t25 ok (21 turni); t20 arriva alla Libreria con goto
  ma non trova lo Store (va a sinistra, PS apre il centro di controllo invece della home). Una corsa sola.
- **regressione-30-4** (2026-11-02 14:50-15:20, a65b8af + fea2b31 + 82f12f6, ricerca giù): **20/30 = 67 %**. t17 ok;
  falliti t14, t16, t18, t19, t20, t22, t23, t25, t29 (t15: l'agente chiude con successo ma resta su
  `ps5.centro_controllo`). Esploratore su 30-4 contro 30-3: cause quasi tutte fuori dalle note nuove (icona scambiata:
  X su Amici o Alimentazione invece di Download/Home in t14, t19, t23; goto non usato in t23; Store non trovato in
  t18), ma la nota «stessa schermata, è cambiato lo sfondo» compariva anche dopo O/PS su ritorni veri di pagina (t14,
  t15, t23, t25: scr= resta indietro). Limitata alle mosse della croce (8cf6b2e, test esteso).
- **regressione-30-5** (15:05-15:38, 8cf6b2e): **25/30 = 83 %**, falliti t18 (finisce su `ps5.hub_gioco`), t20
  (Libreria → Store), t22 (come sempre), t26, t29. **t17 e t25 riusciti** (Libreria dalla home: falliti in 30-1/2/3).
  Tre corse a temperatura 0 e ricerca giù danno 25, 20, 25: la varianza resta ±3 compiti.
- **cancello2-13** (2026-11-02 15:40-15:58, 8cf6b2e, temperatura 0, **ricerca web giù**): **6/10** (c02, c03, c04, c06,
  c07, c10; snap finale di c10 controllato: diario «Missions · All Missions» di HSR). Falliti c01 (impossibile in Remote
  Play), c05 (Game Base, finisce sul centro di controllo), c08 (finisce su `ps5.hub_gioco`), c09 (HSR). Costo medio
  0,0029 $, 0 protetti. Senza ricerca: 5 (2-12) → 6 (2-13).
- **Cause dei falliti ricorrenti di 2-13 e 30-5** (sessione 23, esploratore sui log e snap finali): c05 finiva col
  pannello Amici (Game Base) aperto ma a turni finiti: sulla barra del centro di controllo ogni mossa dava «icona non
  riconosciuta: usa look» e il look fece aprire Rete e Download; il nome dell'icona col fuoco è scritto sopra di essa in
  grigio piccolo, che l'OCR a schermo intero non legge → OCR 3× della striscia sopra l'icona (5d569e4; su RapidOCR
  dagli snap di 2-13: «Game Base» col fuoco sull'icona, nulla dall'icona vicina). t18: lo snap finale è la home col fuoco
  su Wuthering Waves (`ps5.hub_gioco` dal dHash dello sfondo); l'agente credeva di aver lasciato la home e premeva PS
  invece di proseguire a sinistra fino allo Store (prima icona della riga, via di 30-1 e 30-3) → nota «sei ancora nella
  home» per la croce fra home, hub_gioco e home_app (db49dea). c08: in 2-13 X sull'icona di HSR nella Libreria apre
  l'hub e i turni finiscono; in 2-11 il gioco parte ma OPT dà `scr=?` e il menu non si legge.
- **cancello2-14** (2026-11-02 16:17-16:34, db49dea, temperatura 0, **ricerca web giù**): **6/10** (c02-c07; **c05
  riuscito** in 13 turni, snap finale controllato: pannello Amici della Game Base; nell'osservazione «fuoco su: icona
  «Game Base»» e ««Notifiche»»). Falliti c01 (Remote Play), c08, c09 (HSR, `ps5.hub_gioco`), c10 (HSR chiuso: avvio e
  caricamento ~100 s di wait e look, poi la griglia del menu del telefono a turni finiti). Costo medio 0,0027 $, 0
  protetti. Senza ricerca: 5 (2-12) → 6 (2-13) → 6 (2-14); i tre compiti di HSR falliscono tutti quando il gioco va
  avviato dentro i 25 turni.
- **cancello2-15** (2026-11-02 16:37-16:55, fea9bec con `wait stable`, ricerca giù): **3/10, corsa non valida**: dopo c09
  HSR è rimasto alla schermata del titolo («Press to Start», scr vuota), il reset non ne esce e c10 e l'intera
  **regressione-30-6** (lanciata in serie) finiscono con «home non raggiunta (schermata None)». Anche c03, c04, c05
  falliti a turni finiti: c04 arriva su «Lingua della console» al 25° turno senza goto (fuoco sulle icone della barra in
  alto «non riconosciuto»: lì il nome sta sotto l'icona, `label_above` non lo cerca). Da rifare dopo la correzione del reset.
- **cancello2-16** (17:01-17:25, 4231df0 reset dal titolo di HSR, ricerca giù): **4/10** (c04, c06, c07, c10); falliti a
  turni finiti c01, c02, c03, c05, c08, c09. **regressione-30-7** (17:25-17:59): **20/30**. Il reset ora esce dal titolo di
  HSR (anomalia «schermata sconosciuta: centro di controllo → Home» in c08-c10 e t14, nessun compito perso per il reset).
  Esploratore su 2-16 contro 2-14 e 30-7 contro 30-5: le note nuove non compaiono nei falliti («sei ancora nella home»
  mai uscita, «nome scritto sopra» solo in 2-14 c03 riuscito, `wait stable` mai usato); partenze identiche, divergenze
  sono scelte diverse dell'agente (c02: 8 DN/UP alla cieca prima del primo look, versione letta al 25° turno; c03: DN fino
  in fondo invece di UP; t17: UP iniziale senza observe; t25: DN invece di RT). Serie a ricerca giù e temperatura 0:
  cancello 5, 6, 6, (3 non valida), 4; regressione 25, 20, 25, 20. **La varianza fra corse (±2 sul cancello, ±3 sui 30)
  supera l'effetto delle correzioni**: il confronto a una corsa non basta più per decidere.
- **Sbagli ripetuti, base prima della memoria dai fallimenti** (`trial.repeated_errors` sui log di 2-4/2-5/2-6; sbaglio
  = act senza effetto, rifiutato o non valido, o goto senza cammino): sbagli 21 → 14 → 12; stessa coppia schermata-azione
  ripetuta nello stesso compito 3 → 0 → 1; stessa coppia già fatta nello stesso compito della corsa prima 0 → 3 → 1;
  **compiti falliti in due corse di fila: 5 (2-5) e 4 (2-6)**, c05 e c08 falliti 3 volte su 3. Ogni corsa partiva dallo
  stesso workspace (copia buttata a fine corsa) e le lezioni venivano scritte solo dai successi, quindi la ripetizione
  fra corse era garantita. Da b642820 e d4a46ee: lezione in bozza a ogni fallimento, bozze di lezione nel richiamo,
  esito registrato dal corridore, `--da <corsa>` per una corsa che riparte dalla memoria della precedente.

## chiaki-tap: schermata bloccata su ps5.home (2026-11-01 19:18-19:33, ludus-pc, PS5 vera con LUDUS_COLLAUDO=1)

**Causa (cascata, non il tap)**: lo schermo «animato» della corsa cancello2-2 non era la home ma Fortnite aperto sulla
schermata «Premi per avviare» (il centro di controllo sopra mostrava la scheda Trofei del gioco). Il dHash dava
`unknown` sia a quella schermata sia al centro di controllo aperto sopra (distanza minima 0,56 e 0,37 > soglia 0,32,
`screens_classify` sugli snap del tap). Il primo `unknown` era stato coperto dal titolo «Giochi Contenuti
multimediali» (`ps5.home` per testo, conf 1 = `scr=ps5.home(1)`) e scartato; il tracker restava su `unknown` e il
centro di controllo, unknown anche lui, non generava più cambi: nessun `screen.changed`/`unknown_screen` in
`ludus events` dopo `act PS` e `act O`, stato fermo su `ps5.home`. Riprodotto nel test
`unknown_coperto_dal_titolo_esce_quando_il_titolo_cambia` (rosso prima, verde dopo).

**Ipotesi escluse con misura**: (a) conversione del tap (gamma/nitidezza/scala): lo snap del tap delle Impostazioni
dista **0,006** dalla fixture `ps5.impostazioni` catturata con wf-recorder (conf 0,994); home col fuoco su Benvenuto
0,27 da `ps5.home`, centro di controllo sopra la home 0,17 da `ps5.centro_controllo`. (b) assestamento sullo sfondo
animato: il tracker gira anche a schermo che cambia; il blocco è nel gate del testo.

**Correzione**: `Cascade` trattiene l'unknown coperto dal titolo e lo emette alla prima lettura del titolo che non
conferma più la schermata di testo, se il tracker è ancora su unknown.

**Dal vivo dopo la correzione** (catena chiaki-tap): Fortnite «Premi per avviare» → `-` (prima `ps5.home`); centro
di controllo sopra Fortnite → `-` (sovrapposizione su uno sfondo che la libreria non ha: resta non riconosciuta, ma
non più falsa); home su Benvenuto/PS Plus → `ps5.home`; `PS` → `ps5.centro_controllo`; `O` → `ps5.home`; Impostazioni
→ `ps5.impostazioni`; `O` → `ps5.home`; di nuovo `PS`/`O` → `ps5.centro_controllo`/`ps5.home`. Restano: home col
fuoco su Fortnite (hub del gioco) `-` e col fuoco sullo Store `ps5.home_media` (dHash, preesistenti).

## Mappa (M8, 2026-11-01)

Misure offline, nessuna PS5, nessuna rete: `harness/tests/test_map_recall.py` (`uv run --directory harness pytest -q tests/test_map_recall.py -s`).
Mappa sintetica di 46 voci in italiano (page/route/lesson/fact della UI PS5 e di Honkai: Star Rail), scritte con `Map.write`
e promosse con `mark_tested`; 30 domande in linguaggio naturale con un solo id atteso, scritte prima della misura e non ritoccate.

**Richiamo@3 di `Map.recall(query, 3)`: 29/30 = 0,967** (criterio ≥ 0,9 raggiunto; il test asserisce ≥ 0,9).

| domanda mancata | atteso | primi 3 |
|---|---|---|
| Dopo quanto tempo la PS5 si spegne da sola? Guarda senza cambiare nulla. | `ps5/map/page/risparmio_energetico` | `lesson/liste_lunghe`, `page/home`, `games/hsr/lesson/avvio_caricamento` |

Causa (ipotesi, non provata con una variante): FTS5 `unicode61` senza stemming, quindi «spegne» non trova «spegnimento»; le parole
che combaciano sono solo «da», «sola», «senza» e simili, che portano a voci a caso. Le domande sono volutamente lessicali come gli
obiettivi veri: con sinonimi o flessioni diverse da titolo/voci il BM25 puro perde.

**Token del prompt di sistema** (`Agent.system_prompt()`, mappe sintetiche con voci tutte verificate, titolo come nelle voci vere;
token stimati = caratteri / 3,5, nessun tokenizzatore usato). Base senza mappa e senza macro inclusa nei totali (~4,7k caratteri).

| voci | caratteri | token stimati | rispetto a 10 voci |
|---|---|---|---|
| 10 | 5112 | 1461 | — |
| 50 | 7743 | 2212 | +51 % |
| 200 | 17754 | 5073 | +247 % |

Criterio ±10 % fra 10 e 200: **non passa** (come previsto: l'indice ha una riga per voce, contratto §9.1; ~64 caratteri a voce).

Conclusione: il richiamo BM25 basta (0,967) e M9 ibrido non è giustificato da questa misura; serve invece una voce di contratto
per l'indice (solo route/lesson, o un tetto di righe) se il prompt deve restare costante oltre ~50 voci. Corsa dal vivo a mappa vuota/piena non ancora fatta.

**Dopo la voce M8b (indice limitato, ARCHITETTURA §9.1)**: nel prompt solo `route` e `lesson` verificate, al più 6
righe (le più affidabili), più il numero delle altre voci da raggiungere con `ricorda`. Stessa mappa sintetica:

| voci | caratteri | token stimati | rispetto a 10 voci |
|---|---|---|---|
| 10 | 4580 | 1309 | — |
| 50 | 5062 | 1446 | +10,5 % |
| 200 | 5134 | 1467 | +12 % |

Oltre il tetto il prompt è piatto (+1,4 % da 50 a 200). Il criterio ±10 % fra 10 e 200 manca di 2 punti perché a 10
voci l'indice è quasi vuoto: non si abbassa il tetto per farlo passare (con 12 righe: +22 %). Il richiamo@3 non cambia
(`ricorda` cerca su tutte le voci verificate).

**M8 dal vivo, compiti scritti prima della corsa** (sessione 17, 2026-11-01 sera): `harness/tasks/mappa-m8.json`, famiglia
di 6 sottopagine di secondo livello delle Impostazioni, assenti da `fase2.json` e `cancello2.json`: m01 Uscita audio,
m02 Segnale acustico e luce, m03 controller negli Accessori, m04 Catture, m05 Memoria della console, m06 Stato della
connessione. Corsa 1 (`m8-vuota`): copia del workspace vero (indice vuoto). Corsa 2 (`m8-piena`): stessi compiti con
`LUDUS_WORKSPACE` = workspace della corsa 1 e una copia del suo `nav.json`. Regola: riuscito se `expect_text` è nel
testo finale **e** lo snap finale mostra la pagina chiesta aperta (non solo la voce nell'elenco a sinistra).

**M8 dal vivo, esiti** (ludus-pc, PS5 vera, `LUDUS_COLLAUDO=1`, carico ~2,6; 21:39-22:04). Snap e testo finali controllati
con la regola scritta sopra.

| corsa | riusciti | turni (somma) | azioni | tempo (somma) | costo (somma) | goto / leggi / impara / ricorda |
|---|---|---|---|---|---|---|
| m8-vuota (copia del workspace vero) | 4/6: m01 m02 m04 m06 | 108 | 44 | 648 s | 0,0179 $ | 8 / 0 / 2 / 0 |
| m8-piena (workspace di m8-vuota: 5 route confermate + 2 lesson) | 4/6: m01 m02 m03 m05 (m04 «ok» per regex ma testo finale = elenco principale delle Impostazioni: fallito) | 138 | 69 | 728 s | 0,0199 $ | 9 / 2 / 0 / 0 |

Criterio M8 («turni e costo più bassi a mappa piena, successo non peggiore») **non raggiunto**: stesso successo, +28 %
turni, +11 % costo. La mappa non è la causa delle differenze: `ricorda` mai chiamato, `leggi` 2 volte; m04 e m06
peggiorano per il **grafo di navigazione** copiato dalla corsa 1. In `nav.json` la macro home → Impostazioni
(`UP×4 LT×5 RT×3 X`) ha 17 esiti `ps5.impostazioni` e 12 `ps5.home` (59 %): in m06 `goto ps5.impostazioni_rete` dà
«nessun cammino» dalla home e l'agente apre il menu del profilo («Cambia utente») invece dell'ingranaggio; in m04 `goto`
finisce nelle pagine legali della Guida. Con 6 compiti per corsa la varianza di un singolo `goto` decide l'esito:
la misura della mappa vale solo dopo aver reso affidabile la barra in alto della home.

**Dopo M8: perché `goto` non arriva alle sottopagine** (sessione 17, 22:05-22:40, PS5 vera, `LUDUS_COLLAUDO=1`).
- Macro home → ingranaggio (`UP×4 LT×5 RT×3`, un solo `act` come `goto`): 6/6 sull'ingranaggio, con etichetta
  «Impostazioni» sotto l'icona, anche partendo dalla riga dei giochi. La macro è affidabile.
- Tempi degli eventi (home → Impostazioni): `action.done` 1,52 s, `action.effect` 2,85 s, `screen.changed` 3,59 s.
  `goto` aspettava solo `settle_s` (0,8 s, 1,5 s dall'agente) dopo `done` e registrava «nessun effetto». Corretto in
  4683674: attende `action.effect` (≤ 2 s) e, se dice `screen`, il `screen.changed` (≤ 2 s); test con i tempi misurati.
- Impostazioni → Rete (`UP:150×14 DN DN X`): la pagina Rete si apre sempre (snap), ma ludusd la classificava
  `ps5.impostazioni`: nessun `screen.changed` (8 «nessun effetto» su 11 nel `nav.json`, tasso 0,27 < `MIN_RATE` 0,3 →
  «nessun cammino»). Correzioni in cascade.rs: 0ea5b2a (dHash della striscia del titolo uguale fra le pagine delle
  Impostazioni: firma a inchiostro) → dal vivo 2/3, poi 1/4; d77f5ed (lettura OCR vuota fuori dalla cache, riletture)
  → 1/4. L'OCR di produzione sulla striscia 1280×120 degli stessi snap legge «Rete» 12/12: il guasto sta nella
  decisione di ludusd su quando rileggere il titolo e su come usarlo, non nell'OCR. Diagnosi in corso.
- **Esito**: c4f4103 (cascata: niente cache del titolo nella famiglia Impostazioni, riga di diagnosi
  `ludusd: titolo …` nel journal) dal vivo **4/4** entrate in Rete riconosciute; il log mostra la lettura vuota seguita
  da una rilettura con «Rete».

**M8 dal vivo, seconda coppia di corse** (22:39-22:50, con 4683674 + c4f4103 installati; stessi compiti, stessa regola):

| corsa | riusciti | turni | tempo | costo | goto / leggi / impara |
|---|---|---|---|---|---|
| m8-vuota2 | 5/6 (m05 no) | 52 | 219 s | 0,0081 $ | 6 / 0 / 1 |
| m8-piena2 (workspace di m8-vuota2) | 5/6 (m05 no) | 60 | 422 s | 0,0093 $ | 6 / 1 / 0 |

Rispetto a m8-vuota: turni −52 %, costo −55 %, tempo −66 %: il guadagno viene da `goto` e dalla percezione, non dalla
mappa. A mappa piena m01-m04 e m06 hanno turni pari o minori (m06 7 → 4), ma m05 sale da 8 a 23 turni (186 s), quindi
il totale peggiora: criterio M8 **ancora non raggiunto**. In m05 il testo finale ha «Memoria di archiviazione |
Memoria di archiviazio..» troncato; la regex scritta prima della corsa («Memoria della console|Archiviazione della
console») non combacia con l'etichetta vera «Memoria di archiviazione della console» (vista in m8-piena): giudizio da
ricontrollare sugli snap (`ludus-pc:~/.cache/ludus-trial/m8-*2/m05`), regex da non ritoccare a posteriori.

## Varianza a temperatura 0 (sessione 24, 2026-11-02 18:10-, ludus-pc, PS5 vera, ricerca web giù)

Domanda: a codice uguale il cancello oscilla 4-7/10 e la regressione 20-25/30; da dove nasce il bivio fra due corse?

**Bivi nelle corse vecchie** (`/tmp/diverge.py` su ludus-pc: primo passo con chiamata diversa, campi a testo libero
`why`/`expect` esclusi). Fra regressione-30-5 e 30-7, in 21 compiti su 30 il bivio cade dopo un'osservazione **già
diversa**, quasi sempre per dati senza informazione: ora della PS5 letta dall'OCR nella home («15:24» / «17:39»),
confidenza della schermata (`ps5.home(1)` / `(.86)`, `centro_controllo(.8)` / `(.83)`), percentuale delle note
(«piccoli cambi senza fuoco (1.1%)» / «(0.1%)»), glifi di un carattere al posto delle icone («曲», «心», «品», «Q»),
refusi dell'OCR («acount» / «account»). Negli altri 9 il bivio è al passo 1 a osservazione uguale, ma fra 30-5 e 30-7
il codice (prompt, strumenti) è cambiato, quindi non dice nulla su DeepSeek.

**Prima** (codice 2b39f25, impronta della richiesta nel log, `--only c02 c03 c05 c10`, 3 corse di fila):

| compito | varianza-1 | varianza-2 | varianza-3 | riusciti |
|---|---|---|---|---|
| c02 | ok 7 t | ok 17 t | ok 17 t | 3/3 |
| c03 | KO 25 t | ok 24 t | KO 25 t | 1/3 |
| c05 | KO 25 t | KO 25 t | ok 17 t | 1/3 |
| c10 | ok 12 t | ok 25 t | KO 25 t | 2/3 |

Totale 2, 3, 2 su 4. Con `/tmp/var.py` (impronta della richiesta senza i `t=`): **in tutte le 12 coppie la richiesta
differisce già al turno 1**, quindi nessun turno a richiesta identica da cui giudicare DeepSeek. Il testo della ricerca
fallita è fisso (`_search_text`), restano l'osservazione iniziale (tempo e confidenza in cifre) e il richiamo della mappa
(che dentro una corsa dipende dagli esiti dei compiti precedenti).

**Dopo la normalizzazione** (F2.14, 52a590f: niente `t=`, confidenza solo come «?», note senza percentuale, righe OCR
senza ora e glifi di un carattere; evento `prompt` nel log):

| compito | varianza-4 | varianza-5 | varianza-6 | riusciti |
|---|---|---|---|---|
| c02 | ok 9 t | ok 10 t | ok 14 t | 3/3 |
| c03 | KO 25 t | KO 25 t | KO 24 t | 0/3 |
| c05 | KO 25 t | KO 18 t | ok 14 t | 1/3 |
| c10 | KO 25 t | KO 20 t | KO 22 t | 0/3 |

Totale 1, 1, 2 su 4 (4/12 contro 7/12 prima: con 12 prove per lato la differenza non è significativa, test esatto di
Fisher p ≈ 0,4). Cosa dicono i log:
- **DeepSeek non è deterministico a temperatura 0**: c02, turno 1, impronta della richiesta identica in 4-5-6
  (`fc634c…` per il system), risposta diversa (`ricorda` in varianza-4, `goto ps5.impostazioni_sistema` in 5 e 6).
  Con prompt uguale il bivio resta: la varianza non si azzera dal nostro lato.
- **Mappa a cascata dentro la corsa**: in c03 il prompt differisce al turno 1 solo nel richiamo della mappa, cioè
  nella rotta salvata da c02 della stessa corsa («Impostazioni > Sistema > (colonna destra) Informazioni sulla
  console…» contro «Impostazioni > Sistema > Software di sistema > …»): testo libero di DeepSeek, diverso a ogni
  corsa, che cambia il compito dopo. Il workspace isolato (`isolate_workspace`) vale per corsa, non per compito.
- c10 in varianza-4: X sull'icona sbagliata dopo un `look`, avviato **Zenless Zone Zero** al posto di HSR (nessun
  input nel gioco oltre PS/OPT/O, chiuso dal reset); la scelta viene dall'immagine, non dalla normalizzazione.

**Compiti isolati** (85ee1e1, `--isola-compiti`: ogni compito riparte dal workspace d'inizio corsa):

| compito | varianza-7 | varianza-8 | varianza-9 | riusciti |
|---|---|---|---|---|
| c02 | ok 19 t | ok 7 t | ok 7 t | 3/3 |
| c03 | KO 25 t | KO 21 t | KO 25 t | 0/3 |
| c05 | ok 19 t | ok 18 t | ok 10 t | 3/3 |
| c10 | KO 16 t | KO 15 t | KO 22 t | 0/3 |

Totale 2, 2, 2 su 4. **Prompt del turno 1 identico in tutte le 12 corse** (system `ed5a7b…`, primo messaggio di
lunghezza uguale per compito). Su 12 turni a richiesta identica DeepSeek risponde diversamente in **5** (≈ 40 %:
`ricorda` con parole in ordine diverso, `ricorda` contro `PS` in c05). Dopo il primo bivio restano differenze
dell'ambiente: `goto` arrivato in 2 o 3 passi, home con contenuti diversi a seconda del gioco col fuoco («Continua da
dove hai interrotto…»). Nonostante questo, a compiti isolati l'esito per compito non oscilla più (ogni compito 3/3 o
0/3, contro 1/3 e 2/3 nelle serie a cascata).

**Conclusioni.** (1) La varianza non si azzera: DeepSeek a temperatura 0 non è deterministico a richiesta identica.
(2) La parte che oscillava l'esito era soprattutto la mappa a cascata dentro la corsa: con `--isola-compiti` la
dispersione per compito in questo sottoinsieme scende a zero. (3) c03 (Risparmio energetico) e c10 (diario delle
missioni di HSR) falliscono 0/6 dopo F2.14, contro 1/3 e 2/3 prima con la cascata: non si distingue se è la
normalizzazione o la mancanza delle rotte dei compiti precedenti; da capire sui log prima di toccare altro.
Il cancello predefinito resta a cascata (scelta su cosa misura il cancello, non presa qui).

**Cause di c03 e c10 a 0/6** (sessione 25, log di varianza-7/8/9 letti da un esploratore, snap controllati):
- **c03 (Risparmio energetico)**: stessa deviazione nelle tre corse, al turno 4 su `ps5.impostazioni` («Sistema» è
  letta alla riga 6 e il fuoco in -9 ci passa sopra, «fuoco su: "Sistema"»). L'agente scende con DN oltre Sistema:
  dal riepilogo finale cercava «Risparmio energetico» come voce della lista principale. Nelle corse riuscite
  (varianza-2, cancello2-14) diceva «di solito sta sotto Sistema» e apriva Sistema con ✕. Nelle tre corse la ricerca
  d'avvio era fallita (`search_error`: brave «too many requests», duckduckgo CAPTCHA), e `ricorda` non aveva rotte
  (compiti isolati). Causa: nessuna fonte del percorso (né web né mappa), non la percezione.
- **c10 (diario di HSR)**: tre deviazioni diverse, tutte finite per tempo o turni. **varianza-9**: il compito parte
  col fuoco sulla scheda «Contenuti multimediali» della barra in alto (snap-0002) e HSR come tessera ricordata della
  riga, che per la percezione è `ps5.home`. DeepSeek dal `look` crede «il fuoco è già su Honkai: Star Rail», il ✕
  apre Contenuti multimediali e servono 10 turni per tornare. Causa: `reset_home` si ferma su `ps5.home` qualunque
  sia il fuoco. Correzione tentata in cc181a8 (`focus_to_row`: ↑ ↓ dopo il reset) e annullata: dal vivo
  (varianza-10/11/12) ↓ dalla riga entra nella pagina del gioco («Avvia gioco»), ○ da lì apre la pagina Benvenuto
  coi widget (ancora `ps5.home`) dove ↑/↓ girano fra i widget, e il reset non arriva più alla home (3/3 «home non
  raggiunta», foglio di vedi.sh). Causa comune trovata dopo: in varianza-11 c10 (dopo c03) il ✕ dell'agente «su
  HSR» riapre le **Impostazioni** (turni 3-4 e 12-13): ○ da una pagina aperta dalla barra in alto torna alla home
  col fuoco sull'icona della barra (lente, ingranaggio, schede), che per la percezione è `ps5.home`. Dal vivo
  (vedi.sh, sessione 25): ○ dalla barra torna sulla tessera ricordata della riga, ○ da un gioco va a Benvenuto, ○ su
  Benvenuto non fa nulla. Corretto in `focus_to_row` (○ ○ e di nuovo `reset_home` prima di ogni compito, test
  con la barra finta).

**Corse dopo `focus_to_row`** (c03 e c10, `--isola-compiti`, ricerca web viva a metà: brave e duckduckgo ancora
sospesi; varianza-10/11/12 = codice di prima con ricerca viva, 0/6):

| compito | varianza-13 | varianza-14 | varianza-15 | riusciti |
|---|---|---|---|---|
| c03 | KO 15 t (tempo) | KO 20 t (tempo) | KO 25 t (turni) | 0/3 |
| c10 | KO 25 t (turni) | ok 12 t 111 s | ok 12 t 101 s | 2/3 |

c10 da 0/6 a 2/3; in 14 e 15 HSR era già aperto, lasciato dal c10 della corsa prima (il reset torna alla home dal
centro di controllo senza chiudere il gioco), quindi la partenza non è uguale fra le tre corse. c03 resta 0/6
anche con la ricerca d'avvio riuscita (5 risultati, Reddit e Quora: «Impostazioni/Risparmio Energetico», senza
Sistema): l'agente scorre la lista principale fino a «Catture e trasmissioni» con un `look` quasi a ogni passo
(«fuoco su un'icona non riconosciuta» sotto Sistema, «il fuoco salta tra zone») e non apre mai Sistema; il
suggerimento «web_search ora» di `ricorda` non viene seguito. **varianza-8**: RT/LT sulla riga della home con «nessun effetto visibile», icona di HSR mai
  raggiunta. **varianza-7**: gioco avviato, OPT al turno 16 visto come `unknown_screen~ps5.centro_controllo` e
  tempo finito (189 s su 180).

**c03, effetto del fuoco nelle liste che scorrono** (varianza-10 c03, snap-0006…0011 in un foglio): la PS5 sposta il
fuoco di una voce a ogni ↓ (Sistema → Memoria di archiviazione → Audio → Schermo e video), ma da Audio in giù la
lista scorre e l'effetto di ludusd mescola lo scorrimento col fuoco: zone sottili o spostate («fuoco spostato giù
(zona 198,558 882×24)», «… su (zona 372,448 118×16)», «… a destra (zona 720,576 356×40)») e «fuoco su un'icona non
riconosciuta: usa look». L'agente fa un `look` ogni 2-3 passi (~10 s a voce) e i 180 s finiscono a metà lista
senza aver mai provato ad aprire Sistema. Da correggere in ludusd (F2.2: fuoco = riquadro chiaro della voce, non la
zona del cambio fra due frame), con prima/dopo su c03.

**Dopo `focus_box`** (d10d848 ludus-sense: il fuoco è il riquadro a bordo chiaro della voce e, se il suo interno cambia,
l'arrivo è il riquadro intero anche quando è fermo; b538ba0 agent: riquadro fermo con voce diversa = «la lista è scorsa
sotto il fuoco», non «al bordo»). Test sulle coppie reali di varianza-10 c03 (`fixtures/effect/lista-scorre-*`):
prima arrivo `[372,448,118,16]`, dopo la riga 554-620; ~30 ms a 640×360 (release, dev-server), solo con lo schermo cambiato.
Dal vivo, `--only c03 --isola-compiti`, DN singoli dopo «fuoco su: "Sistema"»:

| corse | DN con «fuoco su: "<voce>"» | senza (zona falsa o icona non riconosciuta) |
|---|---|---|
| prima: varianza-10, 11, 13, 15 | 4 (11 %) | 32 |
| dopo: varianza-16, 17 (18: DN a gruppi) | 14 (58 %) | 10 |

Le voci sotto Sistema ora arrivano all'agente (Memoria, Audio, Schermo e video, Accessori, Dati salvati, Notifiche,
Catture e trasmissioni); i «senza» rimasti sono quasi tutti sull'ultima voce (Catture e trasmissioni), dove ↓ non
sposta il fuoco e l'effetto dà zone piccole («548×66 a destra», «248×8») invece di «nessun effetto». c03 resta 0/3
(16 turni, 17 tempo, 18 turni): l'agente cerca «Risparmio energetico» nella lista principale fino in fondo e non apre
mai Sistema (riepiloghi: «dovrebbe stare più in basso, dopo Catture e trasmissioni»). Restano due cause: (1) ultima
voce di una lista senza «al bordo» (riquadro fermo con interno uguale = fuoco fermo); (2) il percorso: la ricerca
d'avvio dice «Impostazioni/Risparmio energetico» senza Sistema e `ricorda` non ha rotte a compiti isolati.

**varianza-19/20/21** (b468431: riquadro fermo con interno uguale = nessun effetto): c03 0/3 (tempo, turni, turni). Le
voci sotto Sistema arrivano quasi sempre («la lista è scorsa sotto il fuoco», «fuoco su: "Accessori"»…); sull'ultima
voce restano zone spurie («956,592 126×44», «360,658 436×2»): lì il riquadro scende da y 552 a 592 e in uno dei due
frame non viene trovato (stato pieno o in transizione: gli snap del corridore sono presi al look, non al frame prima/dopo
dell'effetto, quindi non ci sono fixture di questo caso).
**varianza-22/23/24** (2ab2182 agent: voce di prima ancora sotto la vecchia zona = «sei al bordo»): 0/3, ma in fondo
alla lista l'agente ora vede il bordo e torna su. Annullato (686a5c9): dà falsi bordi a metà lista (24: «ancora su
"Sistema"» dopo un ↓ che spostava il fuoco), perché il testo della riga resta sotto la vecchia zona anche quando il
fuoco se ne va. In tutte le nove corse l'agente non apre mai Sistema: scorre la lista principale in su e in giù
cercando «Risparmio energetico» come voce di primo livello.

**Bordo della lista (sessione 27, 2026-11-02 21:50-22:20, ludus-pc, PS5 vera).** `LUDUS_EFFECT_DUMP=<dir>` (78aa8d7) fa
salvare a ludusd i due frame di ogni effetto e l'evento; tolto da `~/.config/ludus/ludusd.env` dopo la prova (cresce a
~200 kB per azione). Coppie in `fixtures/effect/bordo-*`, `arrivo-catture-*`, `widget-bordo-*` (PNG fuori da git, su
dev-server). Causa con evidenza: al ↓ sull'ultima voce il riquadro del fuoco **lampeggia** fra contorno e riquadro pieno
(interno più chiaro, bordo poco contrastato) e i cambi stanno tutti sul riquadro («fuori» 0 punti in 5 coppie su 5);
`focus_box` lo trovava in un solo frame e si tornava alle zone di cambio. Correzioni con test: riquadro in un frame e
cambi quasi tutti dentro = nessun effetto (ab345dc), lato debole confrontato col solo esterno, soglia 6 (0234ae6).
Dal vivo, 16 ↓ dall'inizio delle Impostazioni: ↓ su «Catture e trasmissioni» = nessun effetto **3/8 → 5/6 → 6/6**;
l'arrivo su Catture da `342,592 736×4` al riquadro intero `200,592 880×68`; le voci sotto Sistema tutte
`200,552 880×68`. Aperti (test ignorati): ultimo widget di Benvenuto (riquadro troppo debole nel frame di prima, esce
«fuoco» sul widget stesso) e l'arrivo sull'ultima voce in fixture (dal vivo riuscito). La coppia
`f23_impostazioni_catture_02→03` tolta dai casi «fuoco spostato»: è lo stesso lampeggio.
**regressione-30-8** (22:19-23:05, ab345dc+0234ae6, ricerca web giù fino a ~22:35 poi bing/yahoo, a cascata come le
precedenti): **23/30** (falliti t14, t17, t19, t20, t25, t29, t30), costo medio 0,0017 $, 0 protetti: nella fascia
20-25 delle corse 3-7, nessuna regressione visibile dopo `focus_to_row` e `focus_box`.
**varianza-25/26/27** (c03 isolato, stesso codice): 0/3, nessuna X in tutte e tre. Al bordo ora esce «nessun effetto»
(1-3 volte a corsa), ma l'agente lo legge come input perso: 26, nota dell'agente «nessun effetto visibile, quindi non
ho potuto leggere le ultime voci»; «il fuoco è al bordo» arriva solo alla seconda mossa uguale senza effetto (27).
web_search una volta a corsa (ricerca d'avvio).

**Sessione 28 (2026-11-02 23:25-00:00): il bordo della lista nella nota dell'agente** (c03, `--isola-compiti`, ricerca
viva). Nei log di varianza-26 il bordo usciva in tre modi sbagliati di fila: la stessa voce riletta con una lettera in
meno («Catture e rasmissioni» → «trasmissioni») = «la lista è scorsa», un cambio dentro il riquadro (zona 452,592 630×70
nel riquadro 200,592 880×68) = «fuoco su un'icona non riconosciuta», poi ↓ = «input forse perso». Corretti con test
in 114dd26 (voce uguale a meno del rumore, zona dentro il riquadro = fuoco fermo, nessun effetto dopo un bordo con la
stessa mossa = bordo, al bordo l'invito ad aprire con ✕ la voce più probabile) e fb02a76 («DN DN DN» su una riga
rifiutato dalla LAN in 3 corse su 3: ora una mossa per riga).

| corsa | codice | esito | dove finisce |
|---|---|---|---|
| varianza-28 | 114dd26 | KO tempo 206 s | bordo letto bene, poi su e giù per la lista principale |
| varianza-29 | 114dd26 | KO tempo 202 s | apre Sistema → Risparmio energetico (pagina a schermo), tempo finito prima di `done` |
| varianza-30 | 114dd26 | KO tempo 195 s | ↓ uno alla volta fino a Notifiche |
| varianza-31 | fb02a76 | KO tempo 213 s | bordo letto bene all'ultimo turno |
| varianza-32 | fb02a76 | KO tempo 194 s | bordo letto bene, poi 3 giri su/giù della lista principale |
| varianza-33 | fb02a76 | KO tempo 195 s | ↓ fino al bordo, «input forse perso» alla prima ↓ oltre l'ultima voce |

c03 resta 0/6: l'ipotesi «il bordo letto come input perso fa fallire c03» è **smentita**. Dove il bordo è letto bene
(28, 31, 32) l'agente continua a cercare «Risparmio energetico» fra le voci di primo livello e non apre Sistema; una sola
corsa su sei (29) lo apre e arriva alla pagina, oltre i 180 s. La ricerca d'avvio non aiuta: lo snippet pertinente
(«Vai su Impostazioni, seleziona "Risparmio energetico"») descrive il percorso della PS4. Il primo ↓ oltre l'ultima
voce resta «nessun effetto» senza nota di bordo (33): la nota scatta solo dopo che la stessa mossa ha già dato il bordo.

**cancello2-17 (2026-11-02 23:57-00:29, a compiti isolati, ricerca viva): 2/10, corsa NON VALIDA.** (1) Su ludus-pc
`harness/tasks/cancello2.json` era la versione di prima di da15d6f: ha girato c01 al posto di c11 (ricopiato dopo con
rsync, ora ha c11). (2) Latenza di DeepSeek anomala per tutta la corsa: mediana per compito 5,5-25 s a chiamata
(max 105-255 s) contro ~2-5 s delle corse di varianza delle 23:30; 8 compiti su 10 finiscono sul tempo (195-270 s) con
9-20 turni. Riusciti c02 (8 t, 62 s) e c04 (8 t, 124 s). In c10 un ✕ su `ps5.hub_gioco` ha avviato Zenless Zone Zero
(`game.zzz`), chiuso dal reset. Da rifare con i compiti aggiornati, controllando prima la latenza di DeepSeek.

**cancello2-18 e cancello2-18t (2026-11-27 22:47-23:25, ludus-pc, a compiti isolati, c11 al posto di c01, compiti verificati
con `grep -c c11` = 1).** Stessi compiti, stesso ludusd; 2-18 senza thinking, 2-18t con `LUDUS_DEEPSEEK_THINKING=1`.

| corsa | esito | costo medio | tempo medio | protetti | latenza DeepSeek mediana / p90 (s) | KO |
|---|---|---|---|---|---|---|
| 2-18 | 4/10 | 0,0024 $ | 120 s | 0 | 4,7 / 8,2 (166 chiamate) | c11 (OCR), c03, c06 (turni), c08, c09, c10 |
| **2-18t** | **7/10, soglie del cancello passate** | 0,0028 $ | 117 s | 0 | 5,7 / 10,6 (132 chiamate) | c08, c09, c10 |

| compito | 2-18 turni · s | 2-18t turni · s |
|---|---|---|
| c11 | KO 9 · 50 | ok 8 · 56 |
| c02 | ok 7 · 48 | ok 7 · 44 |
| c03 | KO 25 · 154 (turni) | ok 12 · 63 |
| c04 | ok 11 · 69 | ok 8 · 53 |
| c05 | ok 14 · 76 | ok 23 · 177 |
| c06 | KO 25 · 164 (turni) | ok 9 · 62 |
| c07 | ok 6 · 30 | ok 7 · 113 |
| c08 | KO 24 · 195 (`final` assente) | KO 21 · 214 (`ps5.hub_gioco`) |
| c09 | KO 21 · 217 | KO 20 · 200 |
| c10 | KO 24 · 198 | KO 17 · 187 |

- **c11 di 2-18, snap finale controllato**: la schermata è quella giusta (Accessori → Controller (generale), «Intensità
  vibrazione», «Intensità effetto grilletto»), ma l'OCR ha letto «effetto grilleto» e la regex non combacia: falso
  negativo del corridore. Non si cambia la regex dopo la corsa; nota per il prossimo set: la PS5 scrive «Intensità
  vibrazione», non «Intensità della vibrazione».
- Il thinking vale +3 compiti (c03, c06, c11) a costo quasi uguale; i suoi KO sono i tre compiti di gioco (c08-c10,
  HSR/hub), tutti sul tempo (187-214 s). Latenza mediana 5,7 s, sopra i 5 s dell'obiettivo della sessione 29: la
  mediana senza thinking era 4,7 s, quindi la sera DeepSeek è più lento anche senza.
- Mancano per il criterio di fine della fase: la regressione dei 30 (≥ 80 %), F2.2, F2.10, F2.12.

**reg30-35t e cancello2-35t (2026-11-28 08:29-09:31, ludus-pc, `LUDUS_DEEPSEEK_THINKING=1`, harness di 4142723).**
Regressione dei 30 (`cancello.sh reg30-35t tasks/fase2.json`, a compiti isolati): **26/30 = 86,7 %** (criterio ≥ 80 %;
corsa 7: 24/30), 0,0016 $ e 60 s medi per compito, 0 input protetti. KO: t19 e t20 (Store aperti, finali su
`ps5.app_tv_menu`), t25 (finale `ps5.home`), t30 (schermata finale assente) — tutti «l'agente non dichiara successo».
Cancello 2 subito dopo (`cancello.sh cancello2-35t`): **7/10, soglie passate**, 0,0034 $ medi, 131 s, 0 protetti; KO
ancora i tre compiti di gioco c08-c10 sul tempo (197-203 s), come in 2-18t. Turni e secondi: c11 22·176, c02 16·102,
c03 17·137, c04 12·84, c05 14·72, c06 12·64, c07 8·76, c08 KO 16·203, c09 KO 16·197, c10 KO 17·197.

## Spegnimento completo della PS5 dal controller (2026-11-03 00:42-00:51, ludus-pc, richiesta del proprietario)

Il proprietario vuole PS5 e `ludus-pc` spenti del tutto di notte, non a riposo. Sequenza provata da `ps5.home`, uno snap
per passo: `PS` (centro di controllo, fuoco sulla scheda del gioco) → `DN` (barra) → `LT` (gira a «Alimentazione»)
→ `X` (menu: fuoco su «Entra in modalità di riposo») → `DN` («Spegni la PS5») → `X`. Con un aggiornamento di sistema
in attesa compare «Aggiornamento software di sistema» con il fuoco su **«Aggiorna e spegni la PS5»**: `LT` → «Spegni
la PS5» → `X`. Esito: 40 s dopo ping alla PS5 0/3 (a riposo risponde) e stream `Reconnecting`; `ludus-pc` spento con
`sudo systemctl poweroff` alle 00:51 (`ludus-notte.timer` fermato prima, sennò il suo `ludus down` correva in mezzo).
- Da spenta la PS5 **non si sveglia via rete** (`wakeup` di Remote Play solo dal riposo): `ludus-mattino` non può
  riaccenderla. `ludus-notte` fa ancora il riposo: cambiarlo con questa sequenza è da confermare (PROSSIMO.md).
- Il wifi di `ludus-pc` cadeva a tratti alle 00:38-00:41 (antenna mossa dal vento, dice il proprietario); scp di un PNG da 500 kB ~30 s.

## c03 rigiocato a turno fermo (2026-11-03 01:10-01:30, da dev-server, DeepSeek V4.1 Flash)

Domanda (regola «stesso rosso in due sessioni»): a quale livello si perde c03 (percezione, nota, prompt, modello)?
Metodo: messaggi di `varianza-28/c03/agent.jsonl` ricostruiti fino al turno 12 (subito dopo il bordo in fondo alle
Impostazioni con «apri con X la più probabile»), system con la stessa impronta della corsa (`ed5a7bca45aa`), senza le
immagini dei look (il log non le ha); chiesto il turno 12 a DeepSeek in varianti. Script in `$CLAUDE_JOB_DIR` della
sessione 29 (non versionato). Esploratore su varianza-28…30: Sistema c'è nell'OCR in tutte; 29 entra in Sistema e
arriva al pannello di Risparmio energetico ma finisce i 180 s senza `done`.

| variante (turno 12) | t=0, senza thinking | t=1, senza thinking | thinking, t=0 |
|---|---|---|---|
| com'era (snippet della ricerca d'avvio) | UP×12 / observe ×2 | observe, py, UP×10 (sparse) | observe, UP «risalgo a leggere i nomi» |
| senza snippet | UP×10 ×2, observe | UP×4, UP, UP×10, UP×6 | observe ×2 |
| + elenco intero delle voci ← fuoco, con snippet | UP×10 ×3 | UP×3, UP×2, UP, py | **UP×6 = Sistema, «apro Sistema» 2/2** |
| + elenco intero, senza snippet | UP×10 ×3 | **UP×6 3/4** | **UP×6 = Sistema 2/2** |

- **Il livello è la percezione**, aggravata dal modello: il ragionamento (thinking) dice «l'elenco non è completo
  nell'OCR» e mette «Risparmio energetico» fra Accessori e Catture (disposizione della PS4) anche **senza** snippet.
  L'osservazione tronca a 8 voci + «+N» e il resto della lista l'agente lo vede solo nelle immagini: al bordo non può
  escludere il primo livello. Con l'elenco intero conclude «non è di primo livello, apro Sistema».
- A temperatura 0 senza thinking il turno è fisso (UP×10) in ogni variante: lì l'elenco da solo non basta.
- Latenza DeepSeek all'01:10: 0,7-1,3 s senza thinking, 1,2-3,8 s con (contro 5-25 s di cancello2-17 la sera).
- Conseguenza nel codice: `column_lines`/`merge_column` in `agent.py` (elenco cumulativo della colonna del fuoco dalle
  letture OCR già fatte, nella nota del bordo) e `LUDUS_DEEPSEEK_THINKING=1` per misurare il thinking dal vivo
  (col thinking il `reasoning_content` resta nella cronologia: senza, HTTP 400). Dal vivo **non misurato**.

### c03 dal vivo con la nota «voci lette» (2026-11-27 22:20-22:45, ludus-pc, PS5 vera, compiti isolati)

`cancello.sh c03-vivo-{nt,th}N tasks/cancello2.json --only c03`, tre senza thinking e tre con `LUDUS_DEEPSEEK_THINKING=1`.
«voci lette» = righe della nota del bordo nell'`agent.jsonl`; latenza = `latency_s` dei turni LLM.

| corsa | esito | dove finisce | turni LLM | «voci lette» | latenza mediana / max (s) | costo $ | tempo s |
|---|---|---|---|---|---|---|---|
| nt1 | KO turni | **pagina Risparmio energetico** aperta e letta, `done` mai chiamato | 25 | 1 | 2,0 / 4,5 | 0,0039 | 100 |
| nt2 | KO turni | Impostazioni, su e giù per la lista a raffiche di 20 | 25 | 3 | 1,7 / 2,4 | 0,0031 | 110 |
| nt3 | KO turni | **pagina Risparmio energetico** aperta, rapporto parziale «percorso trovato» | 25 | 2 | 1,8 / 3,7 | 0,0032 | 94 |
| th1 | **OK** | | 19 | 1 | 2,0 / 8,7 | 0,0031 | 81 |
| th2 | KO turni | Sistema appena aperto all'ultimo turno | 25 | 2 | 4,5 / 8,3 | 0,0040 | 153 |
| th3 | **OK** | | 18 | 0 | 5,7 / 13,3 | 0,0035 | 142 |

- Prima della nota: 0/18 nelle sessioni 26-28. Ora **2/6** (0/3 senza thinking, 2/3 con), e **5/6 aprono Sistema**:
  il livello «percezione» è chiuso. I quattro KO sono **tutti per turni finiti (25)**: due arrivano alla pagina giusta
  e non dichiarano in tempo. Il collo adesso è il bilancio dei turni, speso a percorrere la lista delle Impostazioni
  fino in fondo e a risalirla (raffiche DN/UP ×13-20) prima di aprire Sistema.
- Il thinking alza la latenza mediana (2,0 → 4,5-5,7 s per turno) e fa meno turni (18-19 nelle riuscite); costo uguale.

## D0.1 — DualSense da evdev con chiaki-ng (2026-11-27)

Sonda: `bench/owner_probe.py` (stdlib, sola lettura, senza sudo né `EVIOCGRAB`; test `harness/tests/test_owner_probe.py`),
lanciata su `ludus-pc` come utente `gabry`. Stato: **DualSense in Bluetooth** (bus `BT`, 054c:0ce6), chiaki-ng flatpak (pid 430742)
con UDP LAN_IP→PS5:9296 e TCP :9295 `ESTAB` (stream aperto, presumibilmente; il video non è stato guardato).
Cattura di 60 s: `fixtures/owner/2026-11-27-bt-stream-aperto.tsv` (1308 eventi).

| Domanda | Esito |
|---|---|
| `gabry` legge il nodo senza sudo? | **Solo il pad** (`event18`: ACL `user:gabry:rw-`, apertura OK). `event19` Motion Sensors e `event20` Touchpad: senza ACL (`user::rw- group::rw- other::---`), **apertura negata** |
| nodi (BT) | `event18` pad, `event19` Motion Sensors, `event20` Touchpad, tutti 054c:0ce6 bus BT; `event21` Eubiq BTS (AVRCP) 05d6:000a è un telecomando BT, da escludere |
| eventi con stream aperto | pad: 21,9 ev/s, ma sono solo rumore di levetta (1280 × `ABS_RX` (type 3 code 3), 28 × `ABS_X` (type 3 code 0): valori 132-133 attorno al centro 128+); buchi > 50 ms 372, massimo 1133 ms: **a riposo il pad non emette, quindi i buchi non sono perdite**. Motion Sensors: **non misurato** (nodo non leggibile) → D0.6 |
| stream chiuso | **non misurato** (lo stream era aperto, non si chiude chiaki) → D0.6 |
| chiaki: hidraw o evdev? | il chiaki flatpak (430742) tiene aperti `/dev/input/event18` e `event16` (il pad virtuale di ludusd) e legge via **evdev/SDL**; il chiaki-tap di Ludus (pid 477488 poi 485602, rilanciato da `chiaki_tap.sh`) tiene `/dev/hidraw3` + `event16`. `/proc/<pid>/fd` leggibile (stesso utente) |
| orologio | `EVIOCSCLOCKID`=`CLOCK_MONOTONIC` accettato; scarto `monotonic()` alla lettura − tempo evento: mediana 0,053 ms, p95 0,132 ms, max 3,6 ms |
| doppioni | nessun pad Steam virtuale (Steam non aperto). Extra non-DualSense: `event16` X-Box 360 (ludusd), `event17` ydotoold virtual 2333:6666 |
| mappatura tasto per tasto | **non misurato** (nessun tasto premuto, solo drift di levetta) → D0.6 |

Osservazioni: il proprietario non stava premendo tasti nei 60 s; l'ACL su `event18` ma non su 19/20 è lo stato attuale
(probabile uaccess assegnata al nodo principale; origine non indagata, e non è detto sia stabile fra riconnessioni:
da riverificare in D0.6 dopo una riconnessione BT). Due chiaki convivono (flatpak in stream + tap di Ludus rilanciato).

Decisione: **evdev basta così** per ciò che serve a D0.3 (tasti, levette, grilletti dal nodo pad `event18`, aperto senza
sudo con chiaki in stream, orologio monotono con scarto < 4 ms). **Serve una regola udev solo se** D0.3 vuole il clic del
touchpad (`event20`) o i sensori di movimento (`event19`), illeggibili oggi: domanda al proprietario (regola 5), non necessaria
per il minimo. Da trovare il nodo per nome/vendor, non per numero (cambia a ogni connessione).

## C3 — app Compose: build e stop dall'app (2026-11-27 22:20 - 2026-11-28 00:30)

- **Build**: `scripts/agent/app-gradle.sh :app:assembleRelease` su dev-server (aarch64, AAPT2 via Box64) 27-29 s a
  cache calda, APK release x86_64 6,7 MB (`libludus_proto_ffi.so` 1,0 MB, non strippata: il `llvm-strip` x86_64 di AGP
  non parte su aarch64, `keepDebugSymbols`). CI `build-app.yml`: su `self-hosted` (dev-server) **fallisce** in
  `processReleaseResources` (AAPT2 x86_64, nessun override nel reusable, run 46072230423); su `runner=github` **verde**
  in 8 min 32 s (run 46072831415), ma l'upload dell'artifact fallisce (`continue-on-error`) e senza secret Telegram
  l'APK della CI non arriva: sull'emulatore è andato l'APK locale, non lo stesso binario della CI.
- **Stop** (`scripts/agent/app-stop-misura.sh 10`, emulatore `dev-google` di ludus-pc, `ludusd` e `ludus-gateway` di prova
  su socket e porta propri, `ludusd` senza console): dal tocco su STOP alla `Reply` **mediana 2 ms, max 5 ms**; all'evento
  `safety/stop` mediana 3 ms, max 7 ms (10/10). Emulatore, gateway e demone sulla stessa macchina: il numero non copre
  la mesh né il 4G.
- Trappole: dopo il boot l'emulatore mostra a volte «System UI isn't responding» sopra l'app (lo script tocca «Wait»);
  `pc-app events` cerca `OHOSEV {` nel messaggio, non nel tag di logcat. Un giro completo dura ~14 min.

## DB.9 — audio dello stream da chiaki-tap invece del monitor di PipeWire (2026-11-28 15:16-15:18, ludus-pc, PS5 alla home)

Cambio: `bridge/chiaki-tap` aggancia `AudioSettingsCb`/`AudioFrameCb` di chiaki-ng 1.10.0 (PCM opus decodificato,
prima del volume e della coda SDL) e lo scrive con `CHIAKI_TAP_AUDIO` su `/run/user/1000/chiaki-tap.pcm` (FIFO,
O_NONBLOCK a pezzi ≤ PIPE_BUF: senza lettore o con lettore indietro il blocco si scarta, il thread audio non aspetta);
`ludusd.env`: `LUDUS_AUDIO=cmd`, `LUDUS_AUDIO_CMD=exec cat /run/user/1000/chiaki-tap.pcm` (prima `LUDUS_AUDIO=pw`;
copia in `ludusd.env.prima-db9`). `nix build path:.#chiaki-tap` verde su ludus-pc. Banco: `bench/db9_collaudo.sh` →
`bench/av_skew.py` (24 pressioni alternate sulla fila della home, `ludus rec` con frame 10 fps e blocchi da 10 ms;
suono = primo blocco > 4 × la mediana dei 300 ms prima; frame = primo frame cambiato, per eccesso a 100 ms).

| | input→suono p50 (p10-p90) | input→frame p50 | suono − frame p50 (p10-p90) | pressioni con suono |
|---|---|---|---|---|
| prima, PipeWire (monitor dell'uscita) | 350 ms (339-372) | 154 ms | **+187 ms** (167-268) | 7/24 |
| dopo, chiaki-tap | 137 ms (126-149) | 145 ms | **+2 ms** (−43-26) | 10/24 |

- L'audio via PipeWire arrivava ~190 ms dopo il video (coda SDL di chiaki + mixer + `pw-record`): oltre la soglia di
  40 ms di FASE-B, e sul bilancio della schivata pesava più del rilevamento. Con chiaki-tap audio e video sono
  allineati entro la risoluzione del frame (100 ms); la latenza input→suono scende di ~210 ms.
- Coerente con le regressioni del cancello 2 registrate con PipeWire: `cancello2-36` input→suono p50 367 ms (91 suoni su
  308 pressioni), `cancello2-35t` 376 ms (86/348).
- Altro audio di ludus-pc: un tono da 1 kHz suonato con `pw-play` durante la pausa dà rms 5683 nella registrazione di prima
  e 512 (il fondo) in quella di dopo: non entra più. Il tono puro non serve per `sound scan` (il matcher toglie la
  media per banda nel tempo: un suono stazionario non ha struttura, 0 scatti anche su se stesso a ogni soglia).
- Notifica di ludus-pc (2026-11-28 15:47, `~/ludus-db9/notifica.sh`): tre toni 880/1320/1760 Hz (60/60/120 ms, ampiezza
  9000) suonati con `pw-play` due volte durante `ludus rec` via chiaki-tap. `ludus sound scan notifica notif` → **0
  scatti**. Controllo positivo: la stessa notifica sommata alla stessa registrazione a 2 s e 5 s (`notifpos`) → 0
  scatti a 0,65 anche lì (`sound tune`: 0/2 a ogni soglia; in silenzio, `notifz`, 2/2): sul fondo dello stream il
  matcher non supera ~0,55, quindi lo scan da solo non prova l'assenza (da tenere per DB.5 sull'audio vero). Prova
  decisiva, energia Goertzel dei tre toni su finestre di 50 ms: picco **97** nella cattura da chiaki-tap (mediana 2,5,
  un solo picco a 4,7 s, non ai due istanti di riproduzione) contro **2,0·10⁷** col suono dentro: −53 dB, la notifica
  non entra.

## Chiusura della fase 2 (2026-12-10, decisione del proprietario)

Il cancello 2 e la regressione dei 30 **oscillano attorno alla soglia**: cancello 7/10 (`cancello2-36`) e 6/10
(`cancello2-38`); regressione 22/30, 24/30 (`reg30-37`) e 23/30 (`reg30-38`), soglia 24. Costo medio 0,002 $/compito e
input protetti 0 sono sempre in soglia. Il proprietario ha chiuso la fase sulle corse a soglia (7/10 e 24/30)
dichiarando la variabilità: la media delle corse è sotto soglia, non è una misura stabile ≥ 70 % / ≥ 80 %.
KO residui passati alla fase 3: 4 giri a vuoto del modello con la percezione giusta (c03 ignora «apri con X»);
3 home vs «Contenuti multimediali» (`ps5.home_media`, t21/t22/t04); 2 percezione dentro HSR; 2 turni finiti.

## Lettura dell'equipaggiamento dal vivo (2026-12-29 22:26, ludus-pc, PS5 vera, Wuthering Waves)

`scripts/agent/lettura-viva.sh Changli Jinhsi Yangyang`, dal mondo di gioco e ritorno: **157,9 s** per tre personaggi (11 Echo, 4 slot vuoti), 0 dubbi, a
PC scarico. La stessa lettura con due build in corso (carico ~19): 585,3 s. Jinhsi da sola, a carico ~13: 179,5 s.
Pixel d'oro del nome nella zona della rarità (130×24): «Jué» 25-67, «Rocksteady Guardian» 104-161; soglia 12. Finestra: ~200 MB residenti.

## Lista degli Echo coi filtri (2026-12-29)

| Misura | Valore |
|---|---|
| `ludus-tour wuwa --lista Jinhsi cost3`: 10 pezzi, 0 dubbi | 157 s |
| rilettura di 3 personaggi con blocco e scarto, 0 dubbi (altre build in corso sul PC) | 168,5 s |
| `--lista Jinhsi cost4`: 6 pezzi, 0 dubbi | 116 s |
| 30/12, 15 personaggi del giro completo, slot visitati uno per uno | circa 13 min |
| 30/12, altri 11 con gli slot vuoti saltati (8 su 11 senza alcun Echo) | 311,7 s |
| 30/12, `--libreria`, un set, costo 1: 5 caselle, 0 dubbi (entrata e uscita comprese) | circa 110 s |

Numero sulla pila (30/12, server OCR vero, 12 fotogrammi × 5 caselle = 60 letture, verità a occhio 4, 2, 2, 3, 1). L'OCR legge una cifra sola se la
zona comprende anche il simbolo della pila; quando sbaglia non legge nulla o aggiunge il simbolo («é 3»), mai un'altra cifra.

| Zona dal cursore [dx, dy, l, a] | Giuste |
|---|---|
| [18, 39, 82, 20] (60/60 anche con dx 16 e dy 37-41) | 60/60 |
| [16, 39, 74, 22] | 59/60 |
| [16, 39, 82, 22] | 9/60 |
| [60, 38, 30, 24], sola cifra | 8/60 |

Costo 3, 81 fotogrammi veri su 14 caselle (30/12, sera): con dx 18 la terza della prima riga (×1) non si legge mai, 0 su 6; con
**[16, 39, 82, 20]**, in uso, tutte giuste. Zone più alte o più larghe ne perdono oltre metà.

Etichette di Windward Pilgrimage, dal vivo (30/12, 18:35-18:47): costo 1 e costo 3 completi, 25 caselle in tutto; 20 etichette messe e rilette, nessuna persa, nessuna
pila divisa (il tasto prende tutta la pila), nessun riordino. Fra 12 e 20 s a etichetta, rilettura compresa.

Inventario degli Echo (30/12, 19:00): 897 caselle su 897, 379 s di giro, **411-445 ms l'una** col PC carico (carico medio 6-12); fermata una volta al
pezzo 566 e ripresa da lì. Simbolo del set, 897 foto, 18 set: dentro un set al più 14,5 di distanza media per canale, il set sbagliato più vicino da 16,0;
Freezing Frost e Frosty Resolve distano fra loro 8,2 e al più 1,9 al loro interno.

Lettura delle 897 foto, 3 lettori, stream acceso: **336 s, 374 ms l'una**, 891 senza dubbi. Prima la striscia comprendeva la descrizione dell'abilità (3-4 s di OCR
a foto) e i nomi su due righe facevano ripetere tutto: fermata dopo 10 minuti, non finita. Chi sta in una pila (mai potenziato) ora si legge senza secondarie.

Foto rifatte il 31/12 col PC carico (carico 8-12, build di altri), Chiaki non a fuoco e su un workspace nascosto: **897 in 353 s, 394 ms l'una**. Prima ne erano
uscite 891: un ↓ sentito dopo 1,6 s e ripremuto aveva saltato una riga. Ora un ↓ ripetuto si controlla salendo di una riga (servito una volta su 897).

## Etichette dalla pagina dell'inventario, `--riordina` (2026-12-31, ludus-pc, PS5 vera, PC carico)

283 etichette messe in cinque corse, tutte rilette dalle icone: 220 (compresa la prima) fino all'arresto alla casella 750, 63 nel giro intero dopo.

| | lista del personaggio (30/12) | inventario (31/12): 206 etichette, poi 63 |
|---|---|---|
| tasto che ci porta il cursore → tasto dell'etichetta | 2,3 s dalla casella ferma | **0,36 s** di mediana, poi 0,40 (90 %: 0,56 e 0,68) |
| tasto dell'etichetta → casella seguente, con la rilettura | 1,1 s | **0,37 s**, poi 0,38 (90 %: 0,58 e 0,49) |
| casella etichettata, tutto compreso | 14-45 s all'inizio | **0,81 s**, poi 0,87 |
| casella che non cambia | 1,9 s | **0,34 s**, poi 0,36 |

Giro intero di 897 caselle con 63 etichette: 383 s. Un tasto perso su 270, ripremuto dal programma nel giro dopo.

Pannello trasparente: col mondo verde dietro, lo stesso pezzo cambia 176 pixel nel nome (0 contando solo quelli con somma dei canali oltre 420) e nessuno
degli 897 si riconosceva. Sulle 6087 coppie di pezzi diversi con lo stesso nome i pixel chiari diversi sono almeno 37 (soglia 25). Il riquadro del cursore
pulsa di circa 6 pixel in altezza sulla stessa casella.

Lettura delle foto su dev-server, 3 lettori: 364 s per 897.

## Editor dei piani di Echo Management (2026-12-31, PS5 vera, fotogrammi 1280×720)

Pixel colorati (distanza fra i canali) nella zona di un segno, 14×22, con ±2 pixel di errore in altezza:

| | acceso | spento |
|---|---|---|
| lucchetto giallo pallido, soglia 70 | 10 | 0 |
| lucchetto, soglia **40** (quella in uso) | 65-114 | 0 |
| cuore rosso, soglia 40 | 157-222 | 0 |

Interruttore «Enable Plan on Save», metà destra: grigio medio 5 spento. Un segno acceso spegne l'altro della stessa principale.
`--compila-piano` su 19 principali: 59 s dal mondo, senza salvare. `--salva-piani`: 19 set in 513 s, 24-28 s l'uno.

## Etichette dalla lista degli Echo: tempo per fase (2026-12-30 sera, ludus-pc, PS5 vera)

| | prima | dopo |
|---|---|---|
| casella senza etichetta | 5-8 s | 1,9 s di mediana |
| selezione → tasto dell'etichetta | non misurato a parte | 2,3 s di mediana (1,8-3,9), di cui OCR 0,5 s e 14 fotogrammi |
| tasto → casella seguente, con la rilettura | casella etichettata 14-45 s in tutto | 1,1 s di mediana (0,9-2,9), 9 fotogrammi |

Causa: OCR a circa 200 ms a riga, e 60 pixel di sfondo animato facevano rileggere ogni volta secondarie e descrizione (fino a 5 s a lettura). Ora i nomi del
set tollerano lo sfondo, di un +0 non si leggono le secondarie, testo e icone vengono dallo stesso fotogramma (26-31 ms l'uno). 22 etichette, tutte rilette.
Su 182 s di corsa: OCR 52, fotogrammi 33, tasti 5, il resto attese fisse. La seconda lettura intera
prima del tasto (`put`) è tolta il 30/12 sera, **non provata dal vivo**: un fotogramma confrontato con quello della lettura (pannello, cursore, icone, pila), e
due dopo il tasto; se i pixel non bastano si rilegge come prima. Tarato su 36 caselle e 434 fotogrammi di quella corsa: nei testi lo stesso pezzo cambia al più
27 pixel prima del tasto e 133 dopo, un'altra casella almeno 506; i numeri di pila entro 10 pixel sono sempre uguali (soglia 8).
Campioni: `LUDUS_TEMPI=<cartella>` scrive `tempi.tsv` e i fotogrammi.

## Inventario di Honkai: Star Rail (2026-12-30, PS5 vera)

Misura con `scripts/agent/tempo-tasti.py RT 12 60 150` (tasto da 60 ms): 8 spostamenti su 8 sentiti, poi il bordo della riga.

| Tratto | Tempo |
|---|---|
| foto da `ludusd` (PNG, letta) | 12-17 ms |
| tasto → cursore sulla casella nuova | 44-65 ms |
| tasto → pannello nuovo (cambia in un fotogramma solo) | 136-250 ms |

RT non va a capo: si scorre a serpentina. Prima cattura intera dei coni: 117 in 63,3 s, **541 ms l'uno**, 34 dei quali con un pannello uguale al
precedente (copie dello stesso cono: aspettano la scadenza intera). Il limite del gioco è circa 230 ms: il resto è da togliere.
Il cursore pulsa fra (175,114,24) e (176,147,98): lato sotto più due lati verticali danno 17-18 punti su 18 col cursore, al più 8 senza.
Reliquie (2567 possedute; coni 240): 342 in 141,3 s, **413 ms l'una**, nessuna uguale alla precedente. Una volta il cursore è arrivato dopo più di 450 ms.
Coni rifatti dopo le correzioni: 135 in 82,1 s, **608 ms l'uno** (15 sotto le 4 stelle, 44 copie che aspettano la scadenza). Lettura delle foto su dev-server, 3 OCR:
120 coni in 15-19 s, 0 dubbi di lettura, 24 su 24 uguali alla foto; 34 «indossati», quanti i ritratti in griglia. 400 reliquie: 400 lette, 0 dubbi di
lettura, 24 su 24 uguali in ogni campo. In una striscia unica l'OCR perde le cifre isolate («SPD 2»), zona per zona no: si rilegge così solo chi ha dubbi.
Reliquie intere: 2551 fotografate (2542 a 5 stelle, poi una riga a 4), 1543 delle quali in 752,9 s, **488 ms l'una**. Lettura sul PC, 3 OCR a bassa priorità: 2662 foto in 1923 s
(circa 0,7 s l'una). 2539 su 2542 lette; 3 senza principale («SPD 4», «HP 43:2%»); 24 su 24 a caso oltre la 400 uguali alla foto. Tre pannelli identici al pixel al
pezzo prima (1313, 1457, 1870): ipotesi, pannello più lento di 400 ms. Tasti ignorati dal gioco per 2-3 s: due volte (due ← e due ↓ di fila).

### OCR «small» contro «tiny» (2026-12-31, dev-server, 24 foto salvate)

12 reliquie di Star Rail e 12 Echo di Wuthering Waves a caso, foto intera del pannello (295×541), un filo; tempo di CPU, perché la macchina era molto carica.

| Modello | Star Rail | Wuthering Waves | Righe identiche a «small» | Parole perse |
|---|---|---|---|---|
| small (in uso) | 2971 ms | 2231 ms | | |
| tiny solo per leggere | 711 ms | 550 ms | 374 su 467 | 0 |
| tiny anche per trovare le righe | 641 ms | 447 ms | 351 su 467 | 6 foto con parole sbagliate |

«Tiny» solo per leggere costa un quarto. I gruppi di cifre però sono diversi in 19 foto su 24 («0» in più, «08» per «0», «12» per «2»): non si sa quanti siano
icone lette come cifre e quanti valori veri, perché qui il pannello è letto intero e il lettore vero va zona per zona. «Tiny» per trovare le righe è scartato.
Riguarda solo la lettura delle foto, non i 488 ms a reliquia del giro.

**Col lettore vero** (31/12 sera, `--leggi-foto --rifai`, dev-server, campo per campo contro l'inventario letto sul PC con «small»):

| Gioco | Foto | Campi diversi con «small» | Con «tiny» |
|---|---|---|---|
| Star Rail, reliquie | 30 | 0 su 564 | 0 su 564 |
| Star Rail, reliquie | 198 (tutte) | non rifatto | 2 pezzi non letti («HP 43:2%», «Energy Rege1eraf日»), tutti e due segnalati come dubbi |
| Wuthering Waves, Echo | 30 | 0 su 424 | 4: il numero di copie della pila sparisce in 4 pile su 23, **senza dubbi** |

**Si resta su «small»**: in Wuthering Waves «tiny» sbaglia il conteggio dei pezzi senza dirlo. In Star Rail potrebbe leggere per primo e lasciare a «small» solo i dubbi
(144 s contro 269 s per 30 foto, ma a macchina carica e in momenti diversi: il guadagno vero non è misurato). La lettura gira già in sottofondo: non vale un secondo modello.

## Personaggi di Honkai: Star Rail (2026-12-30, PS5 vera)

`ludus-tour hsr --personaggi` fotografa 4 schede e 6 posti a testa, a serpentina, e legge dopo. 53 personaggi in 429,4 s, **8,1 s l'uno** (il
lettore con l'OCR a ogni passo, su Wuthering Waves: circa 50). Tratti: 0,72-0,79 s da un posto al seguente, 1,3-1,5 s per aprire la lista, 1,7 s per chiuderla.
Voce scelta nel menu: 27-47 pixel dorati contro 0 delle altre; posto scelto: 37-40 bianchi contro 0. Cinque pezzi a +15 di Lingsha letti e
confrontati con lo schermo: uguali in ogni campo, etichetta di scarto compresa. Il nome in alto cambia grandezza da una scheda all'altra: a pixel
sembra un altro personaggio. Terzo giro: 53 in 445,6 s (8,4 s l'uno), foto lette in 317 s con 3 OCR; 189 indossati su 200 ritrovati addosso a qualcuno. OCR di «SPD 4» e «HP 43.2%»: la riga sola si perde, insieme alle secondarie si legge (3 su 3).

Tracce (30/12, sera): un OCR solo sull'albero intero (390×450) al posto di quattro colonne. 53 personaggi su 53, **0 dubbi sui livelli** (prima 24 personaggi
ne avevano), lettura intera 320 s con 4 OCR. La barra di «6/6» esce come 1 («616») in circa un livello su dieci: si accetta solo se il massimo torna col
catalogo. Ordine dei nodi guardato a schermo aprendo il dettaglio: in colonna talento e poi ultimate; Remembrance ed Elation hanno alberi loro.
Con gli Eidolon il gioco scrive «Lv. 6+2» nel dettaglio e «8/12» nell'albero: il livello pagato è 6.

Build ideale (`--proposte`, build di debug su dev-server): 51 personaggi e 2554 pezzi in 0,36 s.

Chi indossa un pezzo, dal ritratto nella foto (30/12, 185 pezzi indossati, 34 portatori): colore medio di 10×5 riquadri; distanza media per canale fino a **1,4**
per lo stesso portatore, da **4,0** fra due diversi; soglia 2,5. L'icona della Via presa da un'altra schermata non serve: è disegnata diversa.
`snap` di `ludusd`: 16 ms in mediana, 27 al più (40 prove, 40 fotogrammi diversi). Rilettura delle 53 schede: 299 s con 5 OCR, 1 dubbio.

Posti dei personaggi (30/12, ore 18): dal tasto al pannello nuovo e fermo 0,37-0,45 s, la linguetta del posto si accende solo a 0,55-0,65; lista aperta a 0,75 s dal ✕,
scheda di nuovo leggibile a 0,48 dal ◯, voce del menu accesa a 0,74. Senza aspettare la linguetta: 53 personaggi in 375,0 s, **7,1 s l'uno** (prima 8,4),
53 letture su 53 uguali a quelle del giro lento. Pannello vuoto durante l'apertura: 47 pixel chiari nella testata, contro 1035 e più in 239 foto con un pezzo.
OCR sul PC di casa a stream acceso: una striscia 1,5 s con un processo, 5 s con cinque: i core liberi sono poco più di uno (4 core, Chiaki, guscio
e `ludusd` ne tengono quasi tre), quindi altri lettori in parallelo non servono. Il 92 % va nel riconoscimento, non nella ricerca. Copiare le foto su
dev-server costa più che leggerle lì (0,37 MB/s).

**Prima battaglia vera (30/12, 18:02)**: Path of Drifting VI, squadra salvata «Fire Break» (Firefly, Fugue, Ruan Mei, Lingsha, tutti 80), combattimento
automatico: vinta in 58 s. Trailblaze Power 300 → 260, riserva 2400 → 2400. Cinque reliquie a 5 stelle (ricompense doppie dell'evento, 3 su 4 rimaste).
Debolezze a schermo uguali al catalogo: quattro nemici, sette elementi.
Seconda, a mano: 278 → 238, 64 s. **Terza col comando** `--battaglia` (30/12, 20:03): dal gioco alla battaglia 19 s, 240 → 200, 46 s, riserva 2400 intatta;
trova il dominio leggendo i nomi, e ogni battaglia si registra in `battles.json` prima di pagarla.
Poi altre tre: 48, 58 e 54 s, con «One More Time» fra una e l'altra; alla sesta della giornata si ferma sul tetto (240 su 240).

**Secondo giro completo (31/12, PC a carico 12-19)**: 53 personaggi in 357,6 s (6,7 s l'uno), 117 coni in 67,5 s (577 ms l'uno), 1401 reliquie in 770,9 s (550 ms l'una) e
le ultime 1063 in 765,6 s (720 ms l'una, con la lettura delle foto accesa). Due arresti per tasti sentiti 2-3 s dopo. Lettura dei personaggi con 3 OCR a priorità
minima: 1025,6 s (320 a PC libero). Pezzi col ritratto ancora in dissolvenza nella foto: 25, tutti senza rarità.

**Armi di Wuthering Waves (30/12)**: 54 foto in 28,5 s (527 ms l'una), 44 armi e 2 materiali da 4 stelle in su, nessun dubbio; le 11 indossate sono quelle
dei personaggi. Echo: 897 caselle su 897 con la correzione dei set del catalogo.
## Finestra di controllo — effetto di una modifica (2026-12-30)

Dati veri, programma release su dev-server (ARM), un cambio di set su sei personaggi per gioco.

| Gioco | Personaggi, pezzi | Build di tutti | Effetto (etichette + build prima e dopo) |
|---|---|---|---|
| Honkai: Star Rail | 55, 2554 | 221 ms | 441-449 ms (prima 1,1-3,2 s: le guide si confrontavano a ogni pezzo) |
| Wuthering Waves | 26, 96 | 3 ms | 8 ms (misurato prima della correzione) |

Con le soglie della seconda fonte e l'intero `Job::run` (etichette, build prima e dopo, stato rifatto; release, dev-server): il contributo di ogni pezzo alle
soglie si calcolava sette volte per personaggio a ogni giro, ora una. Pesano i pezzi liberi: apertura e calcolo crescono con loro.

| Dati | Apertura prima → ora | Una bozza prima → ora |
|---|---|---|
| Wuthering Waves vero, 26 personaggi, 104 pezzi | 145 → 38 ms | 261 → 80 ms |
| Wuthering Waves finto, 40 personaggi, 900 pezzi | 9,0 → 1,5 s | 18,3 → 4,4 s |
| Honkai: Star Rail vero, 55 personaggi, 2554 pezzi | 362 → 266 ms | 809 → 699 ms |


## Star Rail e Wuthering Waves, sera del 31/12 (2026-12-31, ludus-pc, PS5 vera, carico 14-35)

| Cosa | Misura |
|---|---|
| `--personaggi` di Star Rail, 53 personaggi, lettore che aspetta il colore della rarità | 560,5 s (10,6 s l'uno) |
| `--leggi-personaggi 3` sulle stesse foto | 3 dubbi, erano 51 |
| `--riordina echoes --solo-tenuti --applica`: 14 scarti tolti | tutti entro la casella 83; 0 rimasti alla rilettura |
| giro a secco di 897 Echo | 13-14 minuti, contro 6 della mattina; uno fermo a 886 per due → in ritardo |
| battaglia a Path of Drifting | 46 s, energia 300 → 260 |
| scaricamento di Zenless Zone Zero | 1,48 GB a circa 0,85 MB/s, 30 minuti |

## Zenless: la luce cambia da un'accensione all'altra (1/1, dal vivo)

Stessa schermata, stesso disco (603), PS5 riavviata dopo il distacco della corrente. Causa **non verificata** (ipotesi: uscita HDR ieri, SDR oggi); non viene da `ludusd` né da chiaki, che non
sono cambiati nel percorso del fotogramma, e la Home non è più chiara. Non è un fattore solo: cambia la curva dei toni.

| Cosa | 31/12 | 1/1 mattina |
|---|---|---|
| titolo dello Storage, massimo | 111 | 137 |
| bordo di una lettera (somma dei canali) | 162 | 327 |
| barra arancione delle S | 210,149,28 | 247,172,38 |
| cursore visto col colore fisso | 278 foto su 298 | 15 su 24 |
| cursore visto con la tinta (`Frame.to`) | 280 su 298 | 24 su 24 |
| punti diversi sullo stesso disco, per zona (`rewritten`) | | al più 20; sugli altri da 689 |

Con la tinta il giro riparte dal 604 e fa 100 dischi in circa 50 s (ieri 412 in 2805 s, con cinque arresti).

## Wuthering Waves: il simbolo del set su un altro sfondo (1/1, 897 foto di ieri e 897 di oggi)

Dietro il pannello trasparente si vede il mondo: da un altro punto della mappa 23 pezzi potenziati restavano senza set. La luce invece è quella di ieri (media delle foto entro l'1,3 %,
lucchetto e scarto entro pochi punti). Distanza media per canale fra simbolo e impronta nota:

| | 31/12 | 1/1 |
|---|---|---|
| dal set giusto, massimo (99 %) | 14,9 (13,9) | 17,6 (15,1) |
| quante volte più lontano il secondo, minimo | 1,62 | 1,55 |
| il più vicino è quello giusto | 897 su 897 | 874 su 874 con lettura; 23 senza termine di confronto |

Il rapporto separa meglio della distanza: ora si chiede 1,4 e la distanza fa solo da tetto (20).
Con 4 lettori e build di altri (carico 25) l'OCR dal vivo va da 0,1 a 3-8 s. `ananicy` riporta i nostri Python a priorità −4 qualunque `Nice` si chieda: si riabbassano con `renice` a processo avviato.

## Zenless: tempi dei tasti (31/12, dal vivo, carico del PC 13-20)

- → nella griglia dei dischi, serie di 9 tasti da 60 ms (una riga intera, quindi si torna al punto di partenza se nessuno va perso), una foto a fine serie:

  | Ogni | 360 ms | 260 ms | 180 ms | 140 ms |
  |---|---|---|---|---|
  | persi, prima serie | 0 | 0 | 0 | 0 |
  | persi, seconda serie | 2 | 1 | 0 | — |

  3 su 63: qui le perdite non crescono col ritmo; poche serie per una percentuale.
- Pannello del disco fermo 230-330 ms dopo il comando (3 prove, una foto ogni 50 ms circa); in mezzo diventa nero e riappare in dissolvenza.
- R1 fra agenti in Base Stats: fermo a 330-350 ms (2 prove). R2 fra schede: circa 550 ms (1 prova). In Equipment il W-Engine è animato e non si ferma mai.

### Primo giro del lettore dal vivo (notte dell'1/1, carico del PC 7-21 per una build non nostra)

| Giro | Pezzi | Tempo | Esito |
|---|---|---|---|
| W-Engine | 72 (6 S, 57 A, poi 9 B e si ferma: `least_rarity` 3) | 37,4 s, 520 ms l'uno | 63 letti in 34 s, 0 dubbi |
| personaggi | 27 posseduti, 2 schede l'uno | 70 s, 2,6 s l'uno | letti in 54,9 s, 0 dubbi |
| dischi, primo giro | 126 su 2193 | 102 s | fermo: cinque ↓ sentiti dal gioco e nessuno riconosciuto |
| dischi, giri seguenti | fermi a 440, 531, 566, 603 | 500-740 ms l'uno | vedi `handoff/zenless/PROSSIMO.md` |

↓ col primo rimedio, 48 discese: 14 oltre 2,5 s, fino a 8,4 s. Col secondo, 11: 2 oltre 2,5 s (4,6 s il massimo), poi un'altezza sbagliata.

## Probabilità delle secondarie (1/1/2027, dagli inventari letti, `games/misura_tiri.py`)

Servono alla fortuna dei pezzi (E25) e alla probabilità di riuscita di un potenziamento. Prima i profili le davano tutte uguali, come stima.

| Gioco | Campione | Esito | Nel profilo |
|---|---|---|---|
| Honkai: Star Rail | 2.228 reliquie 5 stelle a +0 | «tutte uguali» smentito: χ² 341 con 11 gradi. La velocità pesa 4,3 su 100, il critico 7,0-7,1, le altre 7,4-11,8 (errore ±0,2-0,4) | i pesi misurati |
| | le stesse | nascono con 4 secondarie 444 su 2.228, 19,9 % | 20 % |
| | le stesse | i tre valori di un tiro escono alla pari (crit 189, 172, 193) | uguali, com'era |
| Zenless Zone Zero | 604 dischi S, i primi dei 2.193 | «tutte uguali» regge: χ² 10,4 con 9 gradi | uguali, com'era |
| | 506 a +0 | nascono con 4 secondarie 101, 20,0 % | 20 % |
| Wuthering Waves | 99 Echo 5 stelle potenziati | «tutte uguali» regge: χ² 18,3 con 12 gradi (campione piccolo) | uguali |
| | 491 tiri | la tabella pubblicata da Kuro Games (riportata da b1o/wuwaecho, `substats.data.ts`) regge: χ² 9,0 e 3,6 con 7 gradi, 8,0 e 5,1 con 3 | la tabella |

La vecchia stima dei tiri di Wuthering Waves dava il 70 % ai tre valori più bassi di ogni statistica: vale solo per il critico.
**Limiti**: la pagina originale di Kuro è un'applicazione JavaScript e non è stata letta, solo chi la riporta. Le reliquie smontate prima non ci sono: se il proprietario
ha tenuto di più quelle con ATK%, il suo peso (11,8) è un po' alto. Quale secondaria sale a ogni potenziamento è considerato alla pari, non misurato. Sotto le 5 stelle
(S in Zenless) non ci sono misure: lì la fortuna non si dice. Due pagine coreane con una tabella per Star Rail rifiutano l'accesso: non forzate.

## Zenless: il suono d'attacco, il lampo e i punti d'assistenza (1/1/2027, allenamento libero, nemico Tyrfing livello 10)

Registrazioni sul PC di casa, non in git: `fermo-0` (48 s, nessuno preme), `libero-1` (104 s), `schivata-1798808603` (439 s, gioca il proprietario: 25 R1, 18 L1, 43 segni).
Immagini vere su disco: 19,4 al secondo a 480×270. Segni della barra: 20 su 20, ritardo p50 56 ms, massimo 66.

- **Lampo oro**: croce gialla sul nemico, 3-5 immagini (0,2-0,3 s). Il suono comincia con lei; il colpo arriva circa 0,47 s dopo (un attacco guardato a mano).
- **Suono**: ~350 ms, identico ogni volta. I 38 suoni della seduta li ha trovati la correlazione stessa, non un conteggio a orecchio: «38 su 38» vuol dire che i due metodi concordano.

| Riconoscitore (primi 100 ms) | trovati | falsi in 439 s | altre due registrazioni |
|---|---|---|---|
| log-mel, soglia 0,5 | 2/38 | 0 | - |
| forma d'onda, un campione, 0,25 | 38/38 | 0 | 14 scatti |
| forma d'onda, campione mediano di 38, 0,30 | 38/38 | 0 | 15 scatti |

  Col campione mediano 38/38 senza falsi da 0,25 a 0,35; il più debole delle altre due registrazioni è 0,459. Un solo nemico, poca musica: in battaglia vera va rimisurato.
- **Reazione del proprietario**: il cambio arriva 215-381 ms dopo il suono (12 cambi su 18 entro 400 ms; gli altri non seguono un suono).
- **Punti d'assistenza**: 6 spicchi da 60° attorno all'icona L1. Partiva da 5: i cinque cambi a 215-284 ms dal suono ne hanno tolto uno ciascuno, i due a 359 e 373 ms nessuno. A zero
  l'icona è grigia e chi entra schiva soltanto (parole del proprietario). Da zero non si sono più ricaricati fino alla pausa (circa 2 minuti).


## DB.6b — giudice dell'esito in Zenless (1/1/2027)

Riuscita = schivata **perfetta**, col rallentatore (proprietario, 1/1/2027). Regole in `harness/src/ludus/verdict.py`, segnali in `games/zzz/analisi/segnali.py`, conti con `conti.sh <sessione>`.

- **Suono della perfetta**: 300 ms, uguale in tutte le registrazioni, 165-310 ms dopo il tasto (un caso a 683). Fondo della correlazione sotto 0,22; veri 0,23-0,69. Zero nelle due registrazioni senza schivate.
- **Scritta «Perfect Dodge»** sotto il contatore: conferma, non basta da sola. Resta circa 4 s, ogni personaggio ha la sua e la ritrova quando rientra (364,5 s), e un'altra scritta può coprirla (113,1 s).
- **Colpo subito**: cifre dei punti vita, ritratto fermo, barra non in salita. Vede cali di circa 10 punti su 11018.
- **Croce**: riga e colonna sottili nello stesso istante: 29 nella battaglia vera, dove il suono d'attacco ne dà 15. Da sistemare: una schivata perfetta può disegnare una riga simile attorno al suono della perfetta: `giudica.py` scarta le croci da 150 ms prima a 400 dopo.

**Controllo cieco**: 23 casi mescolati e anonimi (`cieco.py`, seme 7), dubbi compresi, guardati da un agente che non conosceva i verdetti (non da una persona). Dove l'occhio ha deciso, 17 casi: 9 perfette
e 8 no, tutte uguali al giudice. 6 dubbi a occhio: il giudice ne dà 5 perfette e 1 no; in 3 dei 5 il rallentatore si vede. Errore di sottotipo, poi corretto con un test: 270,2 s, colpo leggero 15 ms prima del tasto, dato «non perfetta» e non «colpito»
(la tabella sotto è di prima della correzione: con quella un «altro» diventa «colpito»).

| Proprietario, battaglia vera | R1 | perfette | colpito | dopo un annuncio, senza colpo | altro non perfetto |
|---|---|---|---|---|---|
| `schivata-1798810477` | 40 | 11 (27 %) | 5 | 7 | 17 |

Fra gli R1 dopo una croce o un suono: entro 450 ms 6 perfetti su 9, da 451 ms in poi 0 su 9. Il colpo arriva 435-520 ms dopo la croce nei casi misurati: premeva tardi.

## DB.7 e DB.8 — ombra e primi tasti veri in allenamento (1/1/2027, Miyabi ferma, nemici di livello 10)

| Sessione | attacchi annunciati | scatti | falsi | ritardo croce→scatto p50 / p95 |
|---|---|---|---|---|
| ombra-1 (Tyrfing) | 13 con l'assistenza accesa | 13 | 0 | 101 / 141 ms |
| ombra-ambusher-1 | 12 | 12 | 0 | 102 / 140 ms |

Tasti veri, Ambusher, un R1 per annuncio:

| Ritardo croce→tasto | R1 | perfette | semplici | colpito |
|---|---|---|---|---|
| 96-155 ms (`vera-ambusher-1`) | 11 | 11 | 0 | 0 |
| 355-384 ms (`vera-ambusher-250b`) | 13 | 5 | 2 | 6 |

- Su Ambusher premere presto non è un errore. **Su Rustler sì** (0 su 7, §«combo e parata»): la regola non vale in generale.
- **Due R1 (croce e +704 ms, `vera-ambusher-doppia`)**: 13 annunci, 26 tasti, 20 perfette: 12 su 13 al primo, 8 su 13 al secondo. Le 8 coppie a circa 0,7 s dicono che lì il rallentatore **non ha ricarica**.
  Restano 22 colpi subiti, quasi tutti oltre il secondo tasto. Unico primo tasto fallito: 27 990 ms, premuto 96 ms dopo la croce, colpo a 470 ms. Causa: il gioco non ha eseguito il tasto (né l'icona R1 né il personaggio reagiscono, e non c'era un colpo precedente).
  Perché si sia perso non si sa: 80 e 160 ms non mostrano differenze su 42 tasti.
- Primo tasto presto, due sessioni: 23 perfette su 24.
- **Nessun suono comune prima dei colpi senza annuncio** (`preavviso.py`, 21 colpi di Ambusher, pezzi da 120 ms): le somiglianze non superano quelle di finestre a caso. Non esclude un segnale a schermo.
- **Su tutti i colpi è lontano dall'80 %**: in `vera-ambusher-1` 11 perfette e 24 colpi subiti comunque, nessuno entro 700 ms da un annuncio: sono i colpi successivi della serie. Perfette su perfette più colpi: 11 su 35 (31 %).
- Dopo la croce, senza schivare: Tyrfing colpisce a 0,43-0,50 s, 1,39-1,47 s e 2,60-2,70 s. Ambusher a 0,43-0,50 s oppure, in serie, a 0,87-1,02 s e poi altre 1-3 volte.
- Non provato: ricarica del rallentatore sotto 0,7 s o oltre due di fila, nemici mai visti, personaggio che attacca, battaglia vera.

## DB.13 — schivata imparata per nemico, livello 1 (1/1/2027, dalle registrazioni, niente dal vivo)

**Superata da DB.15**: qui i colpi erano letti dai punti vita, che ne perdono più di metà. Coi colpi giusti il livello 1 batte le regole vive su Ambusher.

17 sessioni, 4 nemici, 288 passi. `games/zzz/analisi/impara.py` sulla cartella dei conti: ogni battaglia è giudicata da un piano imparato dalle altre. **Stime**: se quel giorno fu premuto lo
stesso tasto (± 60 ms) vale l'esito vero (colonna «veri»), altrimenti conta l'anticipo sul colpo (160-380 ms). «Non si sa» non entra nella percentuale.

| Strategia, tutti i nemici | prese | perse | riuscita | non si sa | a vuoto | veri |
|---|---|---|---|---|---|---|
| un tasto al segnale | 72 | 114 | 39 % | 24 | 82 | 53 |
| **due regole vive di DB.8** (strategia generale) | 115 | 63 | 65 % | 32 | 229 | 71 |
| imparata dagli altri tre nemici | 96 | 77 | 55 % | 37 | 209 | 65 |
| imparata dal nemico, un tasto per ancora | 101 | 66 | 60 % | 43 | 134 | 60 |
| imparata dal nemico, fino a due tasti | 104 | 62 | 63 % | 44 | 184 | 59 |

| Nemico (battaglie) | generale | imparata, 1 tasto | imparata, 2 tasti | a vuoto: generale / 1 / 2 |
|---|---|---|---|---|
| Ambusher (9) | 62 su 112 | 49 su 100 | 54 su 101 | 94 / 61 / 83 |
| Hati (3) | 28 su 30 | 26 su 30 | 26 su 30 | 8 / 5 / 5 |
| Rustler (3) | 12 su 20 | 13 su 19 | 11 su 17 | 31 / 10 / 12 |
| Tyrfing (2, colpi letti in una sola) | 13 su 16 | 13 su 18 | 13 su 18 | 96 / 58 / 84 |

- **Nessuna promozione**: a nessun nemico la strategia imparata è provata migliore della generale.
- **La stima regge**: dove le altre battaglie prevedono oltre il 67 %, 37 tasti veri su 39 sono perfetti; fra 34 e 67 %, 25 su 28; sotto il 34 %, 22 su 77. È prudente.
- **Dipende dall'anticipo ammesso**: con 130-420 ms generale 70 %, imparata (2 tasti) 74 %; con 180-350, 57 % e 57 %. L'ordine non è stabile: sono pari.
- **Dove perde**: dopo la prima perfetta di Ambusher (2 prese su 20) e le seguenti (1 su 19). Il colpo arriva spesso a circa 0,87 o 1,25 s, resta una sola schivata carica e i tempi non dicono quale.
- **Tetti, non risultati**: tempi fissi scelti a risposte viste 143 su 181 (79 %); un solo tasto scelto passo per passo a cose fatte 202 su 206 (98 %).
- Costo: al massimo 0,2 s di un core per nemico (Ambusher, 149 passi; dev-server carico a 60).

## DB.14 — schivata imparata, livello 2: la posa del nemico (1/1/2027, dalle registrazioni)

**Superata da DB.15**: coi colpi giusti il vantaggio della posa sparisce, coi vicini e col piccolo modello.

Qui si contano **tutti** i colpi, anche quelli senza segnale: le percentuali sono quindi più basse di DB.13. Stesse regole: stime, ogni battaglia giudicata da esempi presi solo dalle altre.

| Nemico (battaglie) | due regole vive | posa e tempo | regola al segnale, poi posa | regole vive, posa dove non c'è segnale |
|---|---|---|---|---|
| Ambusher (10) | 78 su 192 (41 %), vuoto 98 | 54 su 186, vuoto 114 | 76 su 192, vuoto 124 | 80 su 192 (42 %), vuoto 115 |
| Hati (3) | 28 su 30, vuoto 8 | 14 su 25, vuoto 7 | 28 su 30, vuoto 8 | 28 su 30, vuoto 8 |
| Rustler (3) | 12 su 20, vuoto 31 | 8 su 20, vuoto 5 | 12 su 20, vuoto 26 | 12 su 20, vuoto 31 |

- **Prima prova, non conclusiva**: la posa non batte le regole vive. Ma su Ambusher la soglia scelta era quasi sempre 0,3, la più bassa permessa: si ripete con soglie più basse (`politica.py`).
**Seconda prova** (`politica.py`, soglie da 0,05; tasti decisi dall'immagine solo dove non c'è segnale, altrove le regole vive). «vicini» è a calcolo, «alberi» è un piccolo modello, **non approvato**.

| Strategia | Ambusher (10) | Hati (3) | Rustler (3) | tutti | a vuoto |
|---|---|---|---|---|---|
| due regole vive | 78 su 192 (41 %) | 28 su 30 | 12 su 20 | 118 su 242 (49 %) | 137 |
| + posa, vicini | 96 su 192 (50 %) | 28 su 30 | 12 su 20 | 136 su 242 (56 %) | 234 |
| + posa, alberi | 105 su 192 (55 %) | 28 su 30 | 12 su 20 | 145 su 242 (60 %) | 221 |

- **La posa guarda davvero qualcosa** (`metronomo.py`): premendo a intervalli fissi negli stessi tratti si prendono 84 colpi con 225 scatti a vuoto; i vicini ne prendono 96 con 195.
  Contro le regole vive, 8 battaglie di Ambusher migliori, 2 pari, nessuna peggiore (p = 0,004); alberi 9, 1 e 0 (p = 0,002).
- **Ma costa troppo per promuoverla.** Cinque scatti a vuoto per ogni colpo in più coi vicini, tre con gli alberi. Se uno scatto a vuoto pesa 0,2 di una riuscita, i vicini pareggiano
  (57 contro 58); se pesa 0,3 perdono (38 contro 49). Gli alberi vincono a 0,2 (69 contro 58), pareggiano a 0,3, perdono a 0,5. I vicini superano anche il tetto di un vuoto per attacco (195 su 192).
- Il guadagno è su un solo nemico ed è tutto stima: gli attacchi decisi da un tasto vero sono 84 in ogni riga. Da sola, senza regole, la posa fa peggio (vicini 45 %, alberi 53 %).
- Battaglia vera delle 14:34: le regole vive prenderebbero 5 attacchi su 19, con 47 a vuoto. La posa come tasti lì non è stata provata.

- **Il preavviso nell'immagine c'è, in allenamento** (`separa.py`, solo immagini fuori dalla portata del primo segnale; AUC: 0,5 = caso, 1 = perfetto; media di 10 battaglie di Ambusher lasciate fuori
  una per volta): solo tempo 0,67; ritaglio, confronto coi vicini 0,86; ritaglio, piccolo modello ad alberi 0,88.
- **In battaglia vera quasi no** (`schivata-1798810477`, inquadratura che si muove, 26 fra colpi e perfette): imparando da una metà e provando sull'altra, vicini 0,53 e 0,84, alberi 0,59 e 0,77;
  imparando da Ambusher, 0,34 e 0,39. Dati troppo pochi per dire di più, ma la posa di oggi lì non regge.
- Barra verde del nemico: vista nel 97 % delle immagini di Ambusher, nel 69 % di Hati e mai in Rustler, dove il ritaglio resta quindi fermo.
- Ritaglio sul PC: 7,8-9,5 ms di CPU a immagine (misurato a `nice` 19, Python non ottimizzato). Il costo del confronto dal vivo non è misurato.

## DB.15 — dal danno a ritroso, e il livello 1 coi colpi giusti (1/1/2027, dalle registrazioni, niente dal vivo)

**Il numero del danno ricevuto** (`ludus.damage_number`, `games/zzz/analisi/numero.py`; guardato sulle immagini prima di scriverlo). Rosso cupo (circa 150, 15, 36) con bordo nero, accanto al
personaggio; nasce alto 15-17 px su 640×360 e in 100-350 ms scende a 8-10, una cifra alla volta. I danni inflitti sono bianchi, gialli, azzurri o, col fuoco, arancioni.

| Registrazioni | punti vita | numero | tutti e due | solo punti vita | solo numero |
|---|---|---|---|---|---|
| battaglia vera 14:34 (usata per tarare) | 18 | 13 | 13 | 5, tutti falsi: a schermo nessun numero | 0 |
| battaglia-1 (colore e altezza già fissati; qui è stato solo allungato il tempo per rimpicciolirsi) | 5 | 5 | 3 | 63131 (falso noto), 84132 | 84437 e 84739, veri |
| le 15 lette alle 17:45, comprese queste due | 202 | 407 | 183 | 19 | 224 |

- **In allenamento i punti vita perdono più di metà dei colpi**: il danno è di pochi punti su 11618. Dei colpi visti solo dal numero ne sono stati guardati 24 in 5 registrazioni: tutti veri.
- Perso dal numero: almeno un colpo vero (`ombra-hati-1`, 4,1 s), coperto dal lampo. Scudi, cure e colpi a zero danni non sono comparsi: non provati.
- Costo: 16-26 ms di CPU a immagine sul PC, decodifica esclusa, Python non ottimizzato e su tutto il quadro. Dal vivo va ristretto attorno al personaggio.

**Livello 1 rimisurato** (`rifai1.py`, stesso algoritmo di DB.13; conta il primo colpo di ogni serie, perché a meno di 760 ms da un altro colpo nessun tasto serve). Ogni battaglia tenuta da parte.

| Nemico (battaglie) | regole vive | a vuoto | tempi imparati | a vuoto | a coppie: meglio / peggio |
|---|---|---|---|---|---|
| Ambusher (12) | 88 su 166 | 153 | 105 su 150 | 104 | **31 / 2** |
| Hati (3) | 27 su 30 | 11 | 28 su 30 | 3 | 2 / 1 |
| Rustler (3) | 18 su 23 | 25 | 17 su 22 | 6 | 0 / 0 |

- **I due totali di Ambusher sono diversi** perché di un tasto mai premuto a volte non si sa l'esito (32 attacchi per i tempi imparati, 20 per le regole vive), e perché dopo la prima riuscita il resto
  della serie non si conta. **Sugli stessi 146 attacchi**, dove l'esito si sa per entrambi: **101 (69 %) contro 72 (49 %)**. Contando come persi tutti gli ignoti: 105 su 182 (58 %) contro 88 su 186 (47 %).
- **Regge a chi prova a smentirlo**: anticipo ammesso 130-420, 180-350 e 200-330 ms, a coppie 22/6, 14/2 e 14/0 (p ≤ 0,002 ogni volta); 9 battaglie a 2. Coi vecchi colpi dei punti vita il vantaggio
  sparisce (5/8): a cambiare il risultato sono i colpi contati, non il metodo.
- **Ombra rifatta in ordine di tempo** (`ombra1.py`): Ambusher passa la soglia di promozione dopo 8 battaglie (18 a 3 su 85 attacchi, 78 a vuoto). Hati e Rustler no: pari.
- **Stima contro tasti veri**: previsti sotto il 34 %, 11 perfetti su 78; fra 34 e 67 %, 73 su 82; oltre, solo 8 su 12. In alto i casi sono pochi e la stima non è più prudente.
- **Non si trasferisce**: il piano di Ambusher nelle due battaglie vere prende 3 attacchi contro 2 e 0 contro 2.
- Piano di Ambusher, ms dall'ancora: segnale 150 e 610; prima perfetta 470; seguenti 650. Resta una stima finché non si prova dal vivo.

**Livello 2 rimisurato** (`politica.py` con `COLPI=numero`; stesse 16 battaglie di DB.14, quindi 10 di Ambusher e non 12).

| Strategia, tutti e tre i nemici | prese | a vuoto |
|---|---|---|
| due regole vive | 117 su 197 (59 %) | 146 |
| **tempi imparati, livello 1** | **137 su 182 (75 %)** | **70** |
| regole vive, e posa dove non c'è segnale (vicini, e anche alberi) | 117 su 197 (59 %) | 146 |
| tempi imparati, e posa dove non c'è segnale (vicini, e anche alberi) | 137 su 182 (75 %) | 70 |
| posa da sola: vicini / alberi | 86 su 193 / 79 su 179 | 92 / 92 |

- **L'immagine oggi non aggiunge niente**, e il piccolo modello nemmeno: nelle prove «dove non c'è segnale» la soglia scelta sulle altre battaglie è sempre «mai». Ipotesi, non verificata colpo per colpo: i 18
  colpi in più di DB.14 erano colpi successivi di una serie già cominciata, che nessun tasto avrebbe evitato. Il modello quindi **non serve chiederlo** coi dati di oggi.
- In battaglia vera (14:34) le regole vive prendono 2 attacchi su 15, con 52 a vuoto. Il segnale in parte c'è, ed è il tempo a essere sbagliato: vedi «Battaglie vere, attacco per attacco» qui sotto.

**Segnali cercati a ritroso** (`ludus.precursor`, `ritroso.py`). Ogni istante fra 240 e 1500 ms prima di un colpo è un candidato; vale se ricompare prima di altri colpi alla stessa distanza e di rado a
vuoto, e se resta improbabile per caso contando tutti i candidati provati.

Gruppi trovati usando tutte le battaglie (anticipo sul colpo: colpi e perfette spiegati, riconoscimenti a vuoto al minuto). «Senza segnale» = non spiegati da nessun gruppo di quel canale.

| Nemici (battaglie, minuti) | attacchi | dal suono | senza segnale | dall'immagine | senza segnale |
|---|---|---|---|---|---|
| Ambusher (12; 13,3) | circa 180 | 240 ms: 63, 5,0/min · 240: 45, 2,8 · 640: 19, 2,3 · 400: 16, 2,6 | circa 37 | 1360: 33, 2,9 · 480: 20, 0,2 · 1440: 21, 1,7 · 240: 21, 2,0 · 400: 17, 1,4 · 240: 8, 0,1 | circa 60 |
| Hati (3; 2,4) | 30 | 400: 24, 3,3 | 6 | 560: 20, 5,8 · 400: 10, 4,6 | 0 |
| Rustler (3; 2,4) | 23 | 720: 22, 9,6 | 1 | 240: 13, 14,2 | 10 |
| **battaglie vere** (2; 10,2) | 31 | 480: 4, 0,2 | **27** | nessuno | **31** |

**Come tasti, su battaglie tenute da parte, nessun segnale nuovo batte le regole vive:**

| Nemici | regole vive | solo segnali trovati: suono / immagine / insieme | regole vive, più i segnali dove tacciono |
|---|---|---|---|
| Ambusher | 88 su 166, vuoto 153 | 50 su 113 / 23 su 149 / 45 su 116 | 88, vuoto 192-254 |
| Hati | 27 su 30, vuoto 11 | 17 su 25 / 4 su 21 / 18 su 25 | 27, vuoto 22-37 |
| Rustler | 18 su 23, vuoto 25 | 9 su 18 / 6 su 23 / 10 su 18 | 18, vuoto 33-42 |
| battaglie vere | 4 su 21, vuoto 65 | 0 su 27 ogni volta | 4, vuoto 65 |

- **In allenamento** la ricerca trova da sola suoni che precedono i colpi, ma non anticipa niente che il segnale d'attacco già noto non copra: aggiunge solo scatti a vuoto.
- **In battaglia vera 27 attacchi su 31 restano senza segnale** in questi due canali. Sono 2 battaglie con nemici diversi: troppo poco perché uno schema si ripeta. Non dimostra che il segnale non ci sia.
- I **mirini dei droni** (linee rosse 500-650 ms prima, trovati a occhio da `ludus-schivata-4`) sono un segnale che questi canali non vedono: il ritaglio è grigio e segue il nemico, non il personaggio.
  Mancano anche posizione del nemico, proiettili e direzione: non provati.
- Costo: pochi minuti di un core per nemico, a battaglia finita. Non gira nel ciclo veloce.

**Battaglie vere, attacco per attacco** (`incroci.py`; mirini e croci a schermo misurati da `ludus-schivata-5`). «Senza segnale nel suono» voleva dire fuori dai gruppi *nuovi*: il segnale d'attacco
già noto non era stato incrociato. I 31 attacchi, contati una volta sola:

| Che cosa c'è fra 240 e 1500 ms prima | attacchi | dei 27 senza gruppo nel suono |
|---|---|---|
| segnale d'attacco già noto (suono, o croce vista da `segnali.py`) | 14 | 11 |
| mirino dei droni (466, 498 e 567 ms prima) | 3 | 3 |
| solo il gruppo trovato nel suono | 1 | 0 |
| **niente: davvero scoperti** | **13** (9 colpi, 4 perfette) | **13** |

- **Scoperti**: battaglia-1 a 75,8 e 84,4 s; 14:34 a 102,3 · 113,3 · 113,7 · 134,1 · 136,1 · 265,6 · 270,2 · 274,4 · 286,0 · 291,5 · 308,2 s. 113,3 e 113,7 sono la stessa serie. A 286,0 c'è una croce 1,5 s prima:
  troppo lontana, contata come niente. In 4 il proprietario ha fatto la perfetta: qualcosa lui lo vede o lo prevede.
- **La croce a schermo non aggiunge niente**: 3 croci precedono 4 attacchi, 3 dei quali già coperti dal segnale noto; il quarto è quello a 1,5 s.
- **Compaiono senza colpo né perfetta**: mirini 4 su 7 (2 della regola su 5, più i 2 visti solo a occhio); croci 3 su 6; segnale noto 17 su 32. «Senza colpo» può anche voler dire che l'attacco ha
  mancato o è stato schivato senza perfetta: non è per forza un falso.
- **Soglie più basse non aiutano**: fino a 0,5 (7,4 scatti al minuto) nessuno dei 13 viene preso; a 0,4 se ne prendono 1-3 con 12-20 scatti al minuto, quanti ne darebbe il caso.

**Il tempo giusto dopo il segnale noto** (`tempo_vere.py`, un solo tasto per segnale, 32 segnali). In battaglia vera il colpo arriva quasi sempre 490-720 ms dopo il segnale; le regole vive premono a 110 e 460
e cadono ai due lati.

| Strategia | prese | perse | non si sa | a vuoto |
|---|---|---|---|---|
| regole vive, 110 e 460 | 2 | 6 | 5 | 52 |
| **un tasto a circa 300**, tempo imparato con il segnale da giudicare tenuto da parte | **10** | 1 | 2 | 20 |
| tempo imparato su metà dei segnali, provato sull'altra (270 e 330) | 8 | 2 | 3 | 21 |

- A coppie contro le regole vive, dove l'esito si sa per tutte e due: 5 a 0 (p 0,03); metà contro metà 5 a 1 (p 0,11). **Indizio forte, non prova**: l'idea è nata guardando questi stessi dati, gli esiti
  noti vengono da una sola battaglia, e 4 dei 10 presi sono perfette già fatte da lui nello stesso istante. Serve un'altra battaglia vera, in ombra.
- Prima non si era visto perché si teneva da parte la battaglia intera: con due battaglie, e una senza esiti dopo il segnale, non restava niente da cui imparare.

### Ascolto in Rust (I3, 1/1/2027, sul server, registrazioni)

`ludus reflex listen` fa passare una registrazione nel codice che `ludusd` userà dal vivo; confronto con `numero.py`, `segnali.py` e `ludus sound scan` (`games/zzz/analisi/diario.py`).

| Registrazione | Immagini | Colpi dal numero | Suono della perfetta | Suono del segnale |
|---|---|---|---|---|
| `vera-ambusher-catena` | 909 | 31 su 31, stesso istante | 9 su 9, da −4 a +11 ms | 6 su 6, entro 1 ms |
| `ombra-hati-1` | 1007 | 10 su 10, stesso istante | 0 e 0 | 7 su 7, entro 1 ms |
| `ombra-rustler-2`, solo audio | nessuna | non provati | 0 e 0 | 7 su 7, entro 1 ms |

Nessun colpo né suono in più. Le macchie sono le stesse su tutte le 2049 immagini confrontate (queste e 133 di altre due registrazioni, dove il bordo scuro non è confrontato), a parte 7 con il bordo scuro diverso di 0,01
per l'arrotondamento, poi corretto. **Croce non confrontata**: la regola d'ascolto usa `red_cross`, quella di `segnali.py` è un altro rivelatore (3 scatti e 0 in ognuna delle due intere);
vale la misura di DB.16. I punti vita non si leggono più: li sostituisce il numero.

Costo: 2,4 ms di CPU a immagine e 12 ms per secondo di audio, cioè circa 85 ms al secondo a 30 immagini (8 % di un core del server). **Sul PC e dal vivo non misurato.**

## DB.17 — riconoscere il nemico (1/1/2027, sul server, registrazioni)

**Dall'aspetto: prova non valida coi dati di oggi.** Ogni ritaglio grigio attorno alla barra del nemico vota per il più simile fra le altre sessioni; la battaglia vale la maggioranza (`aspetto.py`, 150 ritagli a sessione,
17 sessioni, 3 nemici con più di una sessione).

| Cosa si guarda | Battaglie giuste |
|---|---|
| ritaglio attorno al nemico | 17 su 17 |
| solo il centro del ritaglio | 17 su 17 |
| contorni del ritaglio | 17 su 17 |
| **quadro intero, quasi tutto sfondo (controllo)** | **17 su 17** |

Il controllo vince quanto gli altri: le sessioni dello stesso nemico si somigliano anche per arena, inquadratura e posto. Quindi 17 su 17 non dice che si riconosce il nemico. In più un nemico nuovo prende spesso
un nome con sicurezza (Tyrfing detto Ambusher col 65-97 % dei voti); lì solo la somiglianza è più bassa (0,37-0,47), ma sale a 0,65 fra le due battaglie vere. Per una prova valida servono almeno 6 nemici,
ognuno in almeno 2 arene o con 2 personaggi diversi.

**Dal ritratto del capo: funziona, su un capo solo.** I capi hanno una barra in alto a destra col ritratto. La cornice nera dice se c'è, il ritratto ridotto a 15×11 grigi dice chi è (`capo.py`, `games/zzz/boss_face.json`).

| Confronto | Somiglianza |
|---|---|
| stesso capo, 41 immagini in 36 s, 820 coppie | 0,89 la minima, 0,99 la mediana |
| volti di due personaggi della squadra (riquadro a sinistra, stesso stile) | 0,51 |
| riquadro senza barra | 0,09 al massimo |

Barra trovata in 41 immagini su 41 col capo e in 0 su 284 senza (quattro registrazioni, `capo_falsi.py`). Soglie scelte: stesso da 0,80, diverso fino a 0,65, in mezzo non si attribuisce. **Capi diversi fra loro non sono misurati**: c'è un solo capo nelle
registrazioni, e 0,51 viene da una coppia sola di un altro riquadro.

## DB.8 e DC.5 — combo e parata in allenamento (1/1/2027, pomeriggio, livello 10)

Registrazioni `vera-*`, `misto-*`, `parata-*`, `attacca-*`. Campioni piccoli, un solo ambiente, personaggio fermo salvo dove detto.

**Come funziona la schivata** (`tocchi.sh`, `perso.py`): l'icona R1 cambia entro circa 100 ms quando la schivata parte davvero; due di fila, poi circa 1,5 s di ricarica; dopo un colpo subito i tasti sono
ignorati per circa 0,6 s; un secondo R1 a +400 ms da una perfetta è ignorato. Premere a passo fisso ogni 500 ms: 7 perfette su 80 tasti e 23 colpi subiti, quindi non basta.

Regole: croce → R1 e R1 a +350; suono della perfetta (`dodge_chain`) → R1 a +120 e +470 dal riconoscimento, che arriva circa 200 ms dopo l'inizio del suono.

**Colpi subiti ricontati** il 1/1 sera dal numero del danno a schermo (`ludus.damage_number`, ora usato da `giudica.py`): i conti dai punti vita ne perdevano oltre la metà in allenamento, dove un colpo toglie 2 punti. Un agente
ha guardato 24 dei colpi aggiunti, tutti veri. Le registrazioni senza `numero-*.jsonl` restano coi punti vita, e il giudice lo scrive.

| Nemico, regola | attacchi | con almeno una perfetta | colpi subiti nella sessione |
|---|---|---|---|
| Rustler, un R1 | 7 | 0 | 13 in 50 s |
| Rustler, regole nuove | 5 | 5 | 5 in 45 s |
| Hati, R1 e R1 a +400 | 6 | 6 | 6 in 50 s |
| Hati, R1 a +350 e un R1 dopo la perfetta | 6 | 6, e perfetta anche la seconda 6 su 6 | 0 in 42 s |
| Ambusher, regole nuove | 7 | 7, seconda perfetta 4 | 20 in 45 s |
| Ambusher, punti d'assistenza finiti (croce rossa) | 8 | 8 | 29 in 50 s |
| Ambusher, regole nuove e □ battuto | 7 | 6 | 0 in 38 s (nemico invulnerabile e non stordibile) |

**Parata** (L1 sulla croce d'oro). Segno: lampo viola, almeno 25 % dell'immagine contro 2,8 % al massimo altrove. Controllo cieco (un agente, 16 casi): 9 parate e 7 non parate, tutte uguali al giudice.
Limite trovato: a 46 828 ms di `ombra-1` l'occhio vede un colpo leggero che il giudice non conta.

| Nemico, regola | croci d'oro | parate | dopo la parata |
|---|---|---|---|
| Ambusher, L1 | 6 | 6 | combo interrotta |
| Tyrfing, L1 | 12 | 11 (una pressione persa) | combo interrotta |
| Tyrfing, L1 ripetuto a +170 | 13 | 13 | combo interrotta (due cali di punti a 35,2 e 35,6 s: nelle immagini nessun colpo) |
| Ambusher, L1 ripetuto e □ battuto | 7 | 7 | combo interrotta |

- Parano tutti e tre: Miyabi, Evelyn, Lucy. Una parata costa 1 punto (o nessuno coi punti illimitati dell'allenamento, usati da `misto-tyrfing-1` in poi).
- A zero punti la croce diventa **rossa** e l'icona L1 grigia: L1 non fa nulla (1 caso) o fa entrare chi schiva (1 caso).
- Scelta (`parry_gold`, `dodge_else`): icona L1 gialla e nessuna croce rossa → L1, altrimenti R1. Si escludono per costruzione; mai L1 e R1 insieme nelle sessioni. In battaglia, in una scena tutta rossa, ripiega su R1.
- `dodge_chain`: a 0,15 in `schivata-1798810477` 29 falsi, a 0,17 1 falso e 9 perfette viste su 11. Le prove dal vivo sopra sono a 0,15: a 0,17 alcune seconde schivate mancheranno.

**Secondo indizio a schermo** (DB.8b, `posa.py`, Ambusher, sessioni tenute da parte): la posa del nemico anticipa 47 colpi senza annuncio su 60, con 7-14 falsi al minuto. Il solo movimento (`moto.py`) non separa.

**Solo in battaglia** (`hud.py`): il nero dell'icona di pausa (30-50 %) e della cornice della vita (28-50 %) c'è in battaglia e non in menu, risultati e filmati. In `schivata-1798810477` le 29 croci, gli 11 suoni
della perfetta e i 18 colpi cadono tutti dentro. `dodge_chain` a 0,17: 14 scatti senza condizione, 9 con (tolti 4 falsi nei menu e uno vero durante un filmato). Menu di `ombra-ambusher`: a soglia 0,05 scatta fino a sospendersi
senza condizione, mai con la condizione. Menu dal vivo in ombra, 20 s a soglia 0,03: 41 scatti senza, 0 con.

**Dal vivo con la condizione, Ambusher, 50 s l'una**: `prova17-ambusher-1` (regole della battaglia) 14 croci, 14 parate, nessuno scatto a vuoto; `prova17-ambusher-2` (sempre R1, `dodge_chain` a 0,17) 6 attacchi, 5 perfette,
seguito partito 5 volte su 5, nessuna seconda perfetta, 2 colpi subiti.

**Avviso ASSIST** (DC.7, `assist_quick`): riquadro nero con la scritta accanto a L1. In `schivata-1798810477` 9 scatti, tutti avvisi veri nelle immagini, in 8 il proprietario ha premuto L1 entro 0,7 s; 0 scatti in `schivata-1798808603`.
Soglie scelte sulla stessa registrazione: nessuna battaglia tenuta da parte. Il tasto vero non è mai partito dal vivo.

**Punti assistenza normali, Ambusher, 70 s** (`prova17-ambusher-3`): 11 attacchi col suono, 6 parate e 5 con una perfetta; 2 croci senza scatto; 13 colpi subiti, quasi tutti senza annuncio (personaggio fermo).

**Due controller insieme** (`due-controller-1`, 2 minuti, il proprietario attacca e si muove): 244 □ suoi e 45 pressioni di Ludus, schivate partite anche con □ tenuto; 1 parata, 8 attacchi con una perfetta, 6 colpi subiti.
Primo L1 vero sull'avviso ASSIST: 1 su 1 (44,0 s, entra Miyabi). Che ogni □ sia arrivato al gioco non è dimostrato.

**Soglia del suono d'attacco: da 0,30 a 0,18.** Le due croci mancate col proprietario (62,5 e 118,7 s) avevano il suono a 0,20 e 0,25; il fondo sta a circa 0,15. Su tutte le registrazioni (298 croci secondo `segnali.py`, che ne segna
anche di false): 142 prese a 0,30, 164 a 0,18, suoni senza croce da 1 a 5. Nelle battaglie vere: 10 → 18 su 27, suoni senza croce da 1 a 2. La sola croce rossa a schermo non basta (`rossi.py`): troppi falsi.

**Prima battaglia vera con Ludus acceso** (`battaglia-1`, robot grosso più droni, in campo 77 s, il proprietario attacca e si muove, soglia 0,18):

| | |
|---|---|
| croci viste (3 dal giudice, 1 non accesa, 1 rossa trovata a occhio a 89,8 s) | 5 |
| coperte | 4 (45,3 · 62,6 · 81,4 con L1, 89,9 con R1), nessun colpo subito dopo |
| mancata | 53,7 s: suono a 0,147, nessun colpo subito |
| parata col lampo viola | 1 sulle croci, 1 dall'avviso ASSIST (76,0 s) |
| suoni di perfetta | 5: due dopo una L1 (45,3 e 81,4 s), tre dopo R1 |
| avvisi ASSIST | 4 L1 su 4 avvisi, cambio avvenuto in tutti |
| scatti delle regole del suono senza attacco | 0 su 4 |
| R1 di riserva senza effetto visto | 11 su 14 |
| colpi subiti | 5 dal numero del danno (74,4 · 75,8 · 84,4 · 84,7 · 99,0 s); 103,3 s non è un colpo; nessuno annunciato da croce o suono |

I quattro suoni coperti valevano 0,181 · 0,219 · 0,223 · 0,227: con la soglia vecchia (0,30) **nessuno** sarebbe partito, e 0,181 è sul filo. In battaglia il suono arriva più debole che in allenamento.
Confronto col solo giocatore (`schivata-1798810477`, 11 perfette su 40 R1, 13 colpi subiti in circa 150 s in campo, contro 5 in 77 s): nemici e durata diversi, non dice se Ludus sia meglio.

**Droni** (`laser.py`, `vita.py`, `laser_suono.py`, immagini). Due colpi sicuri (74,4 e 99,0 s, 5,8 % della vita l'uno); i più pesanti sono 75,8 s (11,5 %, robot da vicino) e 84,7 s (9,6 %, origine non vista).
- **A schermo il preavviso c'è**: 2-4 linee rosse sottili si incrociano sul personaggio, anche se il drone è alle spalle. Sette gruppi confermati nelle immagini: 73,9 · 92,7 · 97,1 · 98,5 s qui, 117,6 · 125,6 · 131,9 s in
  `schivata-1798810477` (stesso robot).
- **Tempi, misurabili in tre casi** (dalla prima immagine in cui `laser.py` le vede): colpo a +498/+564 e +499 ms; nel terzo il proprietario preme R1 a +362 ms e il suono della perfetta arriva a +634. Le linee durano 274-523 ms e
  spariscono 100-225 ms prima del colpo: aspettare la scomparsa è tardi. Le stime a occhio di prima (0,4-0,75 s) sono superate. Ipotesi da provare in ombra: R1 a circa +250 ms, cioè 250-380 ms prima del colpo.
- **Nel suono niente di misurabile**: somiglianza fra i quattro mirini 0,138 (sinistro 0,152, destro 0,132), a istanti presi a caso mediana 0,136 e 95° percentile 0,217; differenza fra i canali dentro il caso. Quattro casi: un suono debole può sfuggire.
- Cadenza: 19, 4,4 e 1,4 s fra un gruppo e l'altro, non regolare; i gruppi coperti dagli effetti possono mancare.
- **Rilevatore** (`laser.py`): due rette rosse sottili che attraversano l'immagine e si incrociano sul personaggio; conta la seconda. Mirini 0,60-0,92, soglia 0,57. Nei 77 s di `battaglia-1`: 3 gruppi presi su 4 (manca 92,7), la croce rossa di
  89,9 s e 2 falsi di una sola immagine (71,0 e 72,1 s). In `schivata-1798810477` (circa 150 s in campo): i 3 gruppi, 10 croci o rette isolate, fra cui due croci vere che il suono non supera (288,5 s a 0,128 e 294,7 s a 0,138).
  Con angoli lontani da 0 e 90 gradi e almeno 2 immagini di fila restano solo mirini, salvo il primo gruppo del 14:34 (117,6 s, una retta quasi verticale). Soglia scelta su `battaglia-1`.
- Costo in Python 20 ms a immagine. `color` non sa esprimerlo: nel motore c'è `red_cross` (sotto).

**Mirini dei droni su tutte le registrazioni** (DB.16; `laser_tutte.py` e `laser_conta.py`, 41,2 minuti in battaglia su 38 registrazioni, ripetizione dopo almeno 1 s). Regola: due rette accese per almeno 0,57, a 12 gradi o più, per 2 immagini di fila.

| Inclinazione ammessa dall'asse più vicino | scatti | al minuto | che cosa sono |
|---|---|---|---|
| tutte (0-45) | 63 | 1,53 | mirini e croci d'attacco insieme |
| **4-45, scelta per i mirini** | 6 | 0,15 | 5 mirini veri, 1 falso |
| 10-45 | 5 | 0,12 | 4 mirini veri, 1 falso |
| 4-45 con soglia 0,50 | 24 | 0,58 | perde precisione senza guadagnare mirini confermati |
| **0-3, croci dritte** | 54 | 1,31 | sotto |

- Mirini: 5 dei 7 confermati a occhio (mancano 92,7 s di `battaglia-1` e 117,6 s delle 14:34, una retta quasi verticale). Falsi: **1 in 41 minuti** (`due-controller-1`, 29,4 s: i fili rossi dell'attacco di Evelyn;
  con lei in campo può ripetersi). In allenamento non ci sono droni, quindi i falsi sono misurati su molto materiale e i mirini su due sole battaglie dello stesso robot. Soglia e inclinazione scelte guardando queste registrazioni.
- Dallo scatto (seconda immagine) al colpo: 466 e 430 ms nei due casi misurabili. `dodge_laser` preme R1 a +130 ms, cioè 300-340 ms prima del colpo: **ipotesi, mai provata**.
- Croci dritte: dove ci sono i suoni (41 scatti) 37 hanno il suono a 0,18 o più, 1 è una perfetta, 3 sono croci che il suono non supera (106,2 · 278,8 · 356,1 s delle 14:34); nessuno scatto senza croce.
  Arriva circa 80 ms dopo il suono (38-202): è un secondo indizio, non un sostituto. Regola `cross_seen`, solo per l'ombra: insieme a quelle del suono premerebbe due volte.
- **Nel motore** (`red_cross`, 1920×1080, build ottimizzata, server ARM con carico 50-80; il minimo di 200 immagini è il costo vero, la mediana misura la coda): mirini obliqui 2,2 ms, tutte le rette 2,6 ms, dritte 1,1 ms; mediane 7,6, 17 e 3,2 ms.
  Poi ottimizzato a parità di decisione (1600 immagini casuali, risposte identiche), misurato su x86 nel cloud: mediane 0,75 ms oblique, 0,9 tutte, 0,5 dritte coi mirini disegnati; **senza mirino, il caso tipico, 1,1-1,4 ms**
  con tutte le rette (prima 1,8-2,3). A 60 immagini/s il tempo per immagine è 16,7 ms. Sul PC di casa non è ancora misurato.
- `reflex test` di `dodge_laser` sul pezzo 73,0-74,8 s di `battaglia-1` scatta a 73 956 ms, la stessa immagine di `laser_conta.py`. Su 45 immagini di `battaglia-1` (73,0 e 92,0 s) e tre soglie (0,40 · 0,50 · 0,57) motore e Python si accendono negli stessi 11 istanti.

Non provato: l'attacco rosso con punti disponibili.
**Effetto sui giudizi, prima e dopo sugli stessi dati** (copia del 30/12 per Wuthering Waves e Star Rail, 604 dischi per Zenless; `ludus-tour --piani`, `--proposte`, `--classifica`):

| Gioco | Piani | Etichette dei pezzi liberi | Equipaggiamento proposto |
|---|---|---|---|
| Wuthering Waves | uguali, 25 | uguali, 780 pezzi | pezzi diversi per 4 personaggi su 26, punteggio atteso fino a ±2,6 (Zani, Jiyan, Danjin, Encore) |
| Honkai: Star Rail | nessuno, come prima | uguali, 2.209 pezzi | pezzi diversi per 24 personaggi su 55, punteggio atteso fino a ±4,0 |
| Zenless Zone Zero | nessuno, come prima | uguali, 505 pezzi | identico |

Nessun blocco né scarto cambia. Cambiano pezzi ancora a +0 quasi equivalenti fra loro, di cui conta il valore atteso.

**Apertura di un gioco nella finestra** (lettura e calcoli, build ottimizzata, dev-server carico: vale il tempo di CPU, due giri): Star Rail da 0,34 a 1,1 s, Wuthering Waves da 0,06 a 0,16 s,
Zenless da 1,6 a 1,8 s. I calcoli stanno fuori dal filo della finestra, che intanto mostra «Apro…»; lo stesso costo si paga a ogni bozza.

## Probabilità esatta delle secondarie, `odds.rs` (1/1/2027, dev-server carico, build ottimizzata, tempo di CPU di un filo)

Tutti i pezzi di un personaggio, nuovi, portati al massimo; fra parentesi la stessa domanda con le tabelle già in memoria.
`cargo test --release -p ludus-gear --lib misura_odds -- --ignored --nocapture`. Un giro solo.

| Totali chiesti insieme | Wuthering Waves, 5 | Star Rail, 6 | Zenless, 6 |
|---|---|---|---|
| Crit Rate | 0,8 ms, esatta | 0,3 ms, esatta | 0,1 ms, esatta |
| ATK (percentuale e piatta) | 1,1 ms, esatta | 10,7 ms (9,8), esatta | 0,4 ms, esatta |
| Crit Rate e Crit DMG con un massimo | 3,1 ms (2,1), esatta | 142 ms (140), esatta; **39 ms con O8** | 0,9 ms, esatta |
| tutti e tre | 39 ms (36), **fra 0,24 e 0,62** | 788 ms (679), **fra 0,10 e 0,78** | 86 ms, esatta |

Con tre totali, di cui ATK, le combinazioni sono troppe e si raggruppano (4.096): l'intervallo contiene il vero ma non basta a decidere. Tenerne 16.384 costa circa 2 s
e lo lascia largo 7 punti in Wuthering Waves e 27 in Star Rail: lì conviene la simulazione. Due totali in Star Rail e tre in Star Rail e Zenless superano i 50 ms voluti per il verdetto.
Memoria non misurata.
## Farm: principali per posto, contate sui pezzi (1/1/2027, `games/misura_tiri.py … --principali`)

Servono alle previsioni in giorni (E27, `games/<gioco>/drops.json`). Solo la rarità più alta, dagli inventari letti, in sola lettura. Percentuali; fra parentesi il numero dei siti (`handoff/obiettivi/FONTI.md`), non controllato nel gioco.

| Gioco, campione | Posto (n) | Misurato |
|---|---|---|
| Star Rail, reliquie a +0 | Corpo (295) | CRIT Rate 10,8 (10), CRIT DMG 11,2 (10), HP 20,3, ATK 18,3, DEF 17,6, cura 9,5, Effect Hit 12,2 |
| | Piedi (293) | velocità 15,7 (12), HP 28,0, ATK 34,8, DEF 21,5 |
| | Sfera (532) | elementi 7,5-10,9 (9 l'uno), HP 9,8, ATK 12,6, DEF 9,6 |
| | Corda (498) | energia 6,0 (5), Break 18,5 (16), HP 27,3, ATK 25,1, DEF 23,1 |
| | posti | Testa 312, Mani 298, Corpo 295, Piedi 293; Sfera 532, Corda 498: alla pari dentro il dominio |
| Zenless, primi 604 dischi S su 2.193 | 4 (70) | CRIT Rate 18,6, CRIT DMG 10,0, Anomaly Proficiency 14,3, HP 14,3, ATK 27,1, DEF 15,7 |
| | 5 (90) | HP 14,4, ATK 23,3, DEF 25,6, PEN 6,7, ghiaccio 12,2, fisico e fuoco 5,6, elettrico 4,4, etere 2,2, vento 0 |
| | 6 (122) | HP 18,9, ATK 16,4, DEF 17,2, Anomaly Mastery 19,7, Impact 13,9, Energy 13,9 |
| Wuthering Waves, Echo a +0 | costo 4 (72) | CRIT Rate 15,3 (19,7), CRIT DMG 19,4 (19,6) |
| | costo 3 (500) | elementi 10,0-10,6 (11,6-13,8), Energy 9,8 (6,1), ATK 10,8, HP 9,0, DEF 8,2 |
| | costo 1 (182) | ATK 47,3, HP 27,5, DEF 25,3 (un terzo l'una) |

Cosa regge e cosa no:
- Star Rail concorda con la wiki. In `drops.json` stanno le misure.
- **Wuthering Waves non concorda** col foglio della community (2.245, 2.689 e 1.581 Echo): i costi 3 e 1 del proprietario hanno più Energy e ATK%. Ipotesi, non provata: origine mista (non solo dai campi) o scarti.
  In `drops.json` stanno i numeri del foglio per tutti e tre i costi: il campione è più grande e non è ciò che resta dopo fusioni e scarti. Le misure qui sopra servono solo da confronto.
- **Zenless**: sui 2.193 dischi **non è misurato**, la lettura completa sta solo sul PC. I 604 sono i primi del magazzino: i posti non sono alla pari (70-122), quindi l'ordine non è casuale. Con la lettura completa si rifà:
  `python3 games/misura_tiri.py games/zzz/profile.json <shelf.json> --principali`.

## Rapporto sull'equipaggiamento, `ludus-tour <gioco> --rapporto` (1/1/2027, dev-server con carico 40-50, build di sviluppo)

| Dati | Pezzi, personaggi | Tempo di CPU | Attesa |
|---|---|---|---|
| Star Rail | 2.554, 55 (32 con una risposta) | 22 s | 2 min 55 s |
| Wuthering Waves | 502, 26 (7 con una risposta) | 0,8 s | 6 s |

- L'attesa dipende dal carico della macchina; la build ottimizzata non è misurata.
- Due giri sugli stessi dati danno lo stesso testo, byte per byte, in entrambi i giochi.
- Totali calcolati di The Herta, Jingliu e Jade rifatti con uno script a parte dai dati grezzi di StarRailRes, senza passare dal catalogo: uguali
  alla cifra mostrata, anche per Jingliu dopo lo scambio proposto.

Gli stessi tre confrontati con «Stats Details» nel gioco (1/1/2027, 22:43, sola lettura). Letto = base + aggiunta mostrate.

| | HP | ATK | DEF | SPD | CRIT Rate | CRIT DMG | Effect Hit | elemento |
|---|---|---|---|---|---|---|---|---|
| The Herta, letto | 2802 | 3319 | 941 | 136 | 65,1 | 129,7 | 31,1 | 22,4 |
| calcolato | 2803 | 3319 | 941 | 136 | 65,0 | 129,3 | 30,9 | 22,4 |
| Jingliu, letto | 3804 | 2269 | 817 | 145 | 72,6 | 122,2 | 15,9 | 55,8 |
| calcolato | 3802 | 2267 | 818 | 144 | 72,4 | 122,1 | 15,9 | **35,9**, poi 55,9 |
| Jade, letto | 2639 | 1883 | 947 | 139 | 52,3 | 108,9 | 4,3 | 71,2 |
| calcolato | **2538** | **1812** | **908** | 138 | 52,2 | 108,8 | 4,3 | 71,3 |
| calcolato col cono asceso | 2639 | 1883 | 946 | 138 | | | | |

- Lo scarto che resta (al più 2 punti, 1 di velocità, 0,4 %) è coerente con le secondarie mostrate senza i decimali tagliati.
- Jingliu: il bonus a tutti i danni del cono («A Secret Vow») era creduto fuori dalla scheda. Il gioco lo somma a ogni elemento: corretto.
- Jade: cono a livello 30 già asceso (30/40). Il livello salvato non lo dice; il rapporto lo dichiarava fra i dubbi e conta «prima dell'ascensione».
- I nodi delle Tracce risultano tutti presi, per questi tre.

Altre 13 schede lette il 1/1/2027 sera e confrontate il 2/1 con lo script a parte (Lynx col totale calcolato da Ludus):

| | Scarto massimo, letto − calcolato | Causa |
|---|---|---|
| Ruan Mei, Kafka, Black Swan, Silver Wolf, Feixiao, Dr. Ratio, Qingque, Lynx | HP +3,9, ATK +2,2, DEF +1,4, SPD +1, critico +0,3 | secondarie mostrate coi decimali tagliati: il gioco sta sempre sopra |
| Asta | HP +1,5 col cono prima dell'ascensione (50/50) | nessuna |
| Clara | HP −93, ATK −72, Physical −6,4 | tre nodi delle Tracce non presi (HP 6 %, ATK 8 %, Physical 6,4 %): si vedono spenti nella foto; cono 30/30 |
| Himeko | ATK −174, Effect RES −6, Fire −6,4 | quattro nodi non presi (ATK 6 % e 8 %, Effect RES 6 %, Fire 6,4 %) |

- «Tutti i nodi presi» non vale quindi per chi è meno cresciuto: chi non è ancora letto può avere un totale calcolato troppo alto. Lo scambio non ne risente quasi: la differenza viene dai pezzi.
- Welt e Sampo, letti, non hanno né cono né reliquie e non sono al livello massimo: fuori dal rapporto.
### Controprova di O2, O3 e O23 sui dati veri (2/1/2027, dev-server aarch64, build ottimizzata, `4ae4cb9`)

Copie locali dei dati letti l'1/1, con un test temporaneo non salvato nel repo.

**O2, ricerca dei pezzi insieme.** Sugli otto di Wuthering Waves, coi pezzi finiti del set e gli obiettivi di `aims.json`, `search` e `together` danno gli stessi esiti (Jinhsi: 0 e 1 scambio). Con 16 pezzi liberi 2-3 ms contro 39-45 ms.
Star Rail, 2.609 pezzi di cui 2.409 liberi, 16 personaggi col totale letto, 3 milioni di passi al più:

| | finite | tempo |
|---|---|---|
| col primo set della guida, come nel rapporto | 14 su 16 | 9-897 ms |
| senza nessun set | 5 su 16 | 0,08-4,2 s |

Le altre rispondono «non finito», mai «nessuna». Le due col set sono 1006 e 1314.

**O3, totale calcolato contro quello letto.** Calcolabile per 2 su 8: agli altri 6 manca il valore del personaggio (Yinlin, Xiangli Yao, Zani, Cantarella) o dell'arma (Jinhsi, Camellya) a livello 80, il catalogo ha solo il 90.

| | uguali entro le tolleranze | fuori |
|---|---|---|
| Changli | critici, energia, DEF (+1), HP (+5), bonus di danno | ATK 2.357 letto, 2.448 calcolato |
| Shorekeeper | critici, energia, ATK (+2), DEF (+1), bonus di danno | HP 38.394 letto, 39.811 calcolato |

Lo scarto è quello dei nodi dell'albero non presi, che il programma conta tutti e dichiara fra i dubbi. Gli script, che li tolgono, tornavano 8 su 8.

**O23, obiettivi ricavati contro gli otto `aims.json`.**

| Differenza | Chi | Perché |
|---|---|---|
| nessuna sul minimo di Energy Regen | Changli 110, Xiangli Yao 115, Shorekeeper 250, Camellya 100, Cantarella 135 | stessa guida |
| Energy Regen 120 invece di 110 | Zani | la guida dice 120; 110 era il minimo di una seconda fonte, che il programma non importa |
| nessun minimo di Energy Regen invece di 130 | Jinhsi | la guida non lo dà: non si inventa |
| Crit Rate oltre 50 da raggiungere, non solo da non peggiorare | tutti tranne Zani, che era già così, e Shorekeeper, che non ce l'ha | è la regola del proprietario, uguale per chi attacca |
| Energy Regen 250 da non peggiorare, non da raggiungere | Shorekeeper | una soglia di guida non è un ordine dell'utente |
| pesi dei bonus diversi | tutti | vengono dall'ordine della guida, non dalla parte di danno contata a mano |
| Cura assente; contano Energy Regen, Crit DMG e Liberation | Shorekeeper | la guida non nomina la cura |
| bonus di battaglia del set 0 invece di 30 | tutti tranne Zani e Shorekeeper, già a 0 | ciò che vale solo in battaglia non conta |
| set non scritti nell'obiettivo | tutti | si prendono dalla guida in uso; per Yinlin è Empyrean Anthem e non Void Thunder |
| bonus Electro assente | Yinlin | la guida in uso le dà ATK % ed Energy Regen a costo 3, e non Electro: da riguardare con la scelta del set |

## Verdetto su una richiesta, `aim.rs` e `forecast.rs` (2/1/2027, VM x86_64 con 4 vCPU, build ottimizzata, tempo di CPU di un filo)

`cargo test --release -p ludus-gear --test it misura_verdetto -- --ignored --nocapture`. Un giro solo, su inventari **finti**: 500 pezzi in Wuthering Waves, 2.550
in Star Rail, 2.200 in Zenless, quattro scelte di set, da uno a tre totali chiesti insieme, limiti larghi, 600 prove.

| Verdetto | senza simulazione | completo |
|---|---|---|
| coi pezzi che hai | 0-16 ms | uguale |
| impossibile | 4-56 ms | uguale |
| quasi impossibile | 32-135 ms | uguale: la regola si ferma subito |
| potenziando, Wuthering Waves | 36-48 ms | 48-268 ms |
| potenziando, Star Rail, 2 e 3 totali | 80 e 112 ms | 236 e 852 ms |
| potenziando, Zenless, 3 totali | 168 ms | 476 ms |

- «Completo sotto 1 s»: rispettato, con 600 prove invece di 1.000 (con 1.000 tre totali in Star Rail costavano 1,3 s). Il margine arriva a ±4 punti ed è detto.
- «Senza simulazione sotto 50 ms»: rispettato per chi ce l'ha già e coi pezzi che hai; non quando si sceglie dove potenziare (fino a 168 ms).
- Memoria in più: 6 MB al massimo in questo giro, 24 MB nel peggiore dei giri fatti prima. Il limite era 64.
- La disposizione di partenza (quali set in quali posti) si sceglie a piccoli passi: la probabilità è quella della strada trovata, e una migliore può esistere.
  Con ≥ 110 e due totali in Star Rail dice 10 %, e una disposizione provata a mano dava 28 %.

### Più richieste insieme, da una a cinque (O8, 2/1/2027, dev-server aarch64, build ottimizzata, tempo di CPU di un filo)

Stessi inventari finti, con HP e DEF come quarto e quinto totale. Un giro solo, un gioco per volta: `cargo test --release -p ludus-gear --test it misura_verdetto_hsr -- --ignored --nocapture` (anche `_wuwa`, `_zzz`).

| Completo, il caso peggiore | 1 | 2 | 3 | 4 | 5 totali |
|---|---|---|---|---|---|
| Wuthering Waves | 2 ms | 66 ms | 207 ms | 591 ms | circa 250 ms |
| Star Rail | 50 ms | 264 ms | 593 ms | 796 ms | **1.405 ms** |
| Zenless | 42 ms | circa 100 ms | 545 ms | circa 450 ms | circa 400 ms |

- Sotto 1 s e 64 MB ovunque (al più 9 MB in più), tranne **un caso su venti in Star Rail**: cinque totali, sul confine del 5 %. Lì il limite vero è 1,5 s.
- Senza simulazione, dove si sceglie dove potenziare: fino a 59 ms in Wuthering Waves, 381-564 ms in Star Rail con 4-5 totali. I 50 ms del piano valgono solo per chi ce l'ha già e per i pezzi che ha.
- Prima di O8 quattro totali in Star Rail prendevano 3 s e 150 MB nel solo limite teorico, e cinque non finivano in 50 s. Ora oltre tre totali si guardano le coppie, esatte, e tutti insieme con una prova per pesi: 32 ms.
  Ammette di più, quindi vicino al limite può dire «quasi impossibile» invece di «impossibile», mai il contrario.
- Dove le situazioni diverse sono molte le prove scendono da 600 fino a 200, e il margine arriva a ±6 punti ed è detto.
- Crit Rate e Crit DMG in Star Rail, calcolo esatto: da 142 a **39 ms**; tre totali in Zenless da 86 a 24 ms. I tre totali con ATK restano un intervallo largo, e si simula.

### Gli obiettivi nella finestra (O10, 2/1/2027, dev-server aarch64, build ottimizzata, copia locale dei dati veri)

| | Wuthering Waves (26 personaggi) | Star Rail (55) |
|---|---|---|
| stato di tutti, per l'elenco | 1,9 ms | 11,5 ms |
| copia dei dati sul filo della finestra | 4 ms | 7 ms |
| verdetto di uno, su un altro filo | 16-23 ms | 23-28 ms |
| effetto di una modifica sulle etichette | 0,6-0,7 s | 2,1-3,2 s |

Per questo il verdetto non aspetta l'effetto. Non misurato qui un «potenziando»: nella copia non ci sono totali letti, e quasi tutti rispondono «non certo» o «non lo so».

### Richieste che si escludono (O9, 2/1/2027, dev-server aarch64, build ottimizzata, un filo, 20 pezzi, quattro scelte di set)

Verdetto «impossibile» completo: gruppi, al più due compromessi e valori da soli. Tutte le richieste insieme troppo alte, cioè il caso peggiore (`tests/it/conflict.rs`).

| Richieste | Wuthering Waves | Star Rail | Zenless |
|---|---|---|---|
| 2 | 5-14 ms | 20 ms | 17 ms |
| 3 | 12 ms | 0,33 s (2,4 s prima di scartare chi non può più arrivarci) | 0,23 s |
| 4 | 0,14 s | 0,94 s | 0,71 s |
| 5 | 0,38 s | **2,3 s** | **1,6 s** |

- Fino a tre richieste (contando gli altri obbligatori) il compromesso è esatto, uguale a quello che si trova provando tutto. Dalla quarta, o con un massimo, ammette un po' di più ed è segnato `sure: false`; lì il passo è 1/128 di ciò che il totale può valere.
- Con cinque si supera l'1,5 s di O8, solo quando sono tutte fuori portata. Sta fuori dal filo della finestra.
- Dati veri: Jinhsi 100/300 → 100/255 oppure 65,5/300, 0,16 s; Jingliu con quattro richieste 0,6 s. `--rapporto` identico a prima riga per riga, tempi uguali (2,3 e 20 s).

### Gli otto personaggi veri di Wuthering Waves (2/1/2027, dev-server aarch64, build ottimizzata, `17911e0`)

`ludus-tour wuwa --obiettivo <nome> "crit_rate>=X"` sui dati salvati l'1/1; nessun file cambiato (somme di controllo prima e dopo). Ogni risposta 129-182 ms, lettura compresa.

| | Crit Rate letta | ≥ 50 | ≥ 70 | ≥ 90 |
|---|---|---|---|---|
| Changli | 91,1 | ce l'hai già | ce l'hai già | ce l'hai già |
| Jinhsi | 73,7 | ce l'hai già | ce l'hai già | quasi impossibile, 0,8 % (3,2 % senza mai fermarsi) |
| Xiangli Yao | 63,9 | ce l'hai già | quasi impossibile, 0 % (0,3 %) | quasi impossibile, 0 % |
| Yinlin | 62,7 | ce l'hai già | quasi impossibile: nessun set voluto si completa | come a 70 |
| Camellya | 61,5 | ce l'hai già | **potenziando**, 100 %: un Echo da 4, 142.600 esperienza | quasi impossibile, 0 % (0,4 %) |
| Cantarella | 55,8 | ce l'hai già | quasi impossibile, 0 % | quasi impossibile, 0 % |
| Shorekeeper | 12,5 | quasi impossibile, 0 % (0,6 %) | quasi impossibile, 0 % | impossibile insieme a Energy Regen |
| Zani | 7,4 | quasi impossibile, 0 % | quasi impossibile, 0 % | quasi impossibile, 0 % |

Con i verdetti `--rapporto` dura 1,1 s in Wuthering Waves e 18,5 s in Star Rail (20 verdetti). In Star Rail una richiesta singola costa circa 0,3 s, quasi tutti di lettura dei file:
i 18 s sono il calcolo degli scambi e delle prove, non i verdetti.

### Totali calcolati sotto il livello massimo, O3 e O7a (2/1/2027, dev-server aarch64)

Copie dei dati letti l'1/1; nel catalogo solo personaggi e armi rifatti dalle pagine in cache (Wuthering Waves 4.0.0, Star Rail 4.8.0): i valori al massimo non cambiano.

- **Wuthering Waves, calcolabili 8 su 8** (prima 2); 21 su 26 fra tutti. La crescita è una retta fra un'ascensione e l'altra: scarto massimo 0,12 HP su 68 personaggi. La seconda statistica dell'arma sale ogni 5 livelli.
- Totale letto contro calcolato dalla base letta, tolti i nodi che mancano: critici ed energia entro 0,1, DEF entro 1, HP entro 13, ATK entro 2 per 7 e **−2,4 per Jinhsi** (la tolleranza di O3 è 2).
- Nodi che spiegano lo scarto: a tutti e 8 mancano due nodi da 4,2 % della statistica principale; a Yinlin, Zani e Cantarella anche due da 2,8 % di Crit. Rate, a Xiangli Yao due da 2,8 % di Crit. DMG.
- **Star Rail, calcolabili 16 su 16** dei letti e 53 su 55. Dieci tornano entro 0,4 punti (ATK entro 2,2). Himeko, Clara, Welt e Sampo hanno nodi non presi; Jade un cono già asceso a 30/30. Tutti e cinque i casi sono fra i dubbi dichiarati.
- Un nodo che al livello del personaggio è ancora chiuso non si conta più (solo Star Rail: la fonte di Wuthering Waves non dice quando si apre).
- Peso: le basi passano da 45 a 224 kB in Wuthering Waves, da 338 a 378 in Star Rail.

### `--farm` di Star Rail prima e dopo O31 (2/1/2027)

Stessi dati, `45649a3` contro `5b371ae`: uscite di `--farm` e `--da-farmare` identiche. O31 usa la modalità in uso, ma in quei dati nessuno ne ha scelta una. Da fare: Path of Cavalier (Iron Cavalry,
corpo con Outgoing Healing Boost a Lingsha e Gallagher), settimo per resa: passa davanti perché lì manca un pezzo che nessuno possiede, mentre per chi cerca solo valori migliori il conto dei tentativi è ancora «non lo so».

### Resa dei domini in «Da farmare» (O15a, 2/1/2027)

Stessi dati di Star Rail (copia dell'1/1), e4e37c1 contro O15a. Tutte le rese sono **stime**: pezzi a giro, posti e set vengono da siti senza campione, e la principale dal campione del proprietario (295 corpi, 293 piedi), mai da giri contati.

| Riga | Dove | Giri in media | Energia |
|---|---|---|---|
| 1. Lingsha e 2. Gallagher, Corpo con Outgoing Healing Boost | Path of Cavalier | 40,4 | 1.617 |
| 3. Silver Wolf LV.999, Mani | Path of Possession | 4,1 | 164 |
| 4. Silver Wolf LV.999, Piedi con SPD | Path of Possession | 24,5 | 982 |

- **Ordine delle righe e Caverna non cambiano**: `--farm` è identico, da fare resta Path of Cavalier. Nel consiglio c'è un luogo solo, perché Silver Wolf LV.999 non è in build, e la resa decide solo fra luoghi alla pari. Le righe stavano già nell'ordine giusto.
- «Settimo su 17» è il posto di Cavalier nell'elenco delle migliorie (`farm::plans`), che non usa le rese. Nel rapporto, che le usa, è quarto (0,71 contro 1,87 del primo, Path of Jabbing Punch).
- Path of Cavalier costa in media 1.617 energia, circa 6,7 giorni a 240 al giorno, per un pezzo che serve a due. Se convenga prima delle migliorie è una scelta: `handoff/obiettivi/PROSSIMO.md`, Domande.
- **Wuthering Waves: nessuna resa**, `--da-farmare` identico. Il catalogo salvato non ha domini (`farm.domains` vuoto), quindi il luogo resta «non noto»; lo stesso per Zenless. Le rese ci sono, manca quale dominio dà quale set.
