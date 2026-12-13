# Ricerca 02 — Percezione video e audio a bassa latenza per Ludus

Data: 2026-10-30. Hardware di riferimento: Ryzen 5 2400G (4c/8t, AVX2), Vega 11 (gfx902), 14 GB RAM, nessuna GPU dedicata, CPU spesso già carica. Convenzione: i fatti hanno l'URL tra parentesi; le **[stima]** sono ragionamenti miei senza misura (da collaudare sul PC, vedi "Implicazioni"); le **[non verificato]** sono dati di terzi che non ho potuto confermare alla fonte.

## 1. Come ottenere frame e audio da chiaki-ng

### 1.1 Dove passano i dati nel sorgente (verificato leggendo il repo)

Il repo ha `lib` (libchiaki, C), `gui` (Qt/QML), `cli` (solo `discover` e `wakeup`, nessun comando di stream: https://raw.githubusercontent.com/streetpea/chiaki-ng/main/cli/src/main.c, righe 60-62 **[confermato 2026-10-30]**). Quindi non esiste un client headless già pronto in chiaki-ng.

- **Video**: `StreamSession` registra `chiaki_session_set_video_sample_cb(&session, chiaki_ffmpeg_decoder_video_sample_cb, ffmpeg_decoder)` (https://raw.githubusercontent.com/streetpea/chiaki-ng/main/gui/src/streamsession.cpp, riga ~585). Il decoder FFmpeg di libchiaki espone `chiaki_ffmpeg_decoder_pull_frame()` che restituisce un `ChiakiFfmpegFrame { AVFrame *frame; double pts; double duration; bool recovered; }`, più un callback `frame_available_cb` (https://raw.githubusercontent.com/streetpea/chiaki-ng/main/lib/include/chiaki/ffmpegdecoder.h). `chiaki_ffmpeg_decoder_init` accetta `hw_decoder_name` e un `hw_device_ctx` (se nullo usa decodifica software): `av_hwdevice_find_type_by_name` (https://raw.githubusercontent.com/streetpea/chiaki-ng/main/lib/src/ffmpegdecoder.c).
- **Render**: la GUI usa libplacebo su Vulkan (`pl_queue`, `pl_renderer`, `AV_PIX_FMT_VULKAN` in `gui/src/qmlmainwindow.cpp`: https://raw.githubusercontent.com/streetpea/chiaki-ng/main/gui/src/qmlmainwindow.cpp). Con decode hardware il frame resta in memoria GPU; per analizzarlo serve un `av_hwframe_transfer_data` verso CPU (costo di copia, vedi sotto).
- **Audio**: `chiaki_opus_decoder_set_cb(&opus_decoder, AudioSettingsCb, AudioFrameCb, this)` in `StreamSession`; il callback riceve `int16_t *buf, size_t samples_count` già **PCM s16 decodificato**, con header `ChiakiAudioHeader {channels, bits, rate, frame_size}` (https://raw.githubusercontent.com/streetpea/chiaki-ng/main/lib/include/chiaki/opusdecoder.h, https://raw.githubusercontent.com/streetpea/chiaki-ng/main/lib/include/chiaki/audio.h). `StreamSession::PushAudioFrame` lo inoltra all'uscita audio Qt.
- **Test**: `test/ffmpegdecoder.c` istanzia il decoder senza GUI, quindi libchiaki è usabile come libreria da un binario proprio (https://github.com/streetpea/chiaki-ng/tree/main/test).
- **Licenza**: AGPL-3.0 (https://github.com/streetpea/chiaki-ng). Un fork o un binario che linka libchiaki deve restare AGPL: va bene per un uso personale, ma da tenere presente se Ludus fosse distribuito.

### 1.2 Opzioni a confronto

| Opzione | Latenza aggiunta (stima) | Pro | Contro |
| :--- | :--- | :--- | :--- |
| **A. Fork/patch di chiaki-ng**: nel punto dove `StreamSession` riceve il frame/PCM, copiare (Y plane o frame ridotto) in un ring buffer in memoria condivisa (memfd/`/dev/shm`) e PCM su socket | **~0 ms** oltre al decode già fatto (copia di un piano Y 1080p ≈ 2 MB: **[stima]** < 1 ms); audio: un solo frame Opus da 5-10 ms **[stima]** | Frame nativi, senza ricompressione, con `pts` e `recovered` (frame corrotti da ignorare); audio PCM pulito, indipendente da altre app; nessun prompt del portale | Manutenzione del fork a ogni update (la memoria utente impone patch tutto-o-niente compatibili con gli update); Flatpak va ricompilato o patchato; AGPL; il frame GPU va scaricato |
| **B. Binario proprio su libchiaki** (sessione, registrazione, input in C o via binding) | uguale ad A | Nessuna GUI, meno CPU (niente Qt/QML/libplacebo); decode a scelta (SW o VAAPI) | Si riscrive la gestione sessione/registrazione/discovery/controller; la libreria non ha API stabile pubblica; molto più lavoro di A |
| **C. pyremoteplay** (Python) | alto **[stima]**: decode CPU di default | API già pronta (stream A/V esposto, emulazione DualShock); `pip` (https://pypi.org/project/pyremoteplay/0.7.5/, https://pyremoteplay.readthedocs.io/en/latest/readme.html) | Decode su CPU in PyAV (hardware solo ricompilando PyAV); elenca come problemi aperti "Audio stutters" e "Add support for HDR"; solo LAN; Ludus userebbe due client diversi (chiaki-ng per l'umano, questo per gli agenti) **[non verificato]** il supporto PS5 attuale e HEVC |
| **D. Cattura esterna: PipeWire screencast** della finestra/monitor (xdg-desktop-portal-hyprland) | +1-2 frame di compositor **[stima]** ≈ 17-35 ms; con DMA-BUF zero copy ma poi readback | Non tocca chiaki-ng; funziona con qualunque client; cattura anche il menu Hyprland se serve | Il portale chiede conferma/token e ha bug noti (stream che si blocca, token da ripulire: https://github.com/sebascode/SpectraControl_App/issues/62; screencopy DMA-BUF che blocca xdph: https://github.com/hyprwm/xdg-desktop-portal-hyprland/issues/434); `max_fps` non sempre rispettato (consegna ~54 fps con cap 30: https://github.com/hyprwm/xdg-desktop-portal-hyprland/issues/440); la finestra deve essere visibile; il frame è già riscalato dal compositor e ricomprime colore |
| **F. Audio da monitor PipeWire** (`pw-record`/`pw-cat`, sink monitor) | `--latency` di default 100 ms, regolabile (https://docs.pipewire.org/page_man_pw-cat_1.html) | Funziona con qualunque app | Cattura anche l'audio di altre app sul sink (si isola con un sink virtuale dedicato a Chiaki **[non verificato]** sintassi `--target`/monitor sulla versione in uso) **[confermato 2026-10-30 sulla man page: `--target=VALUE`, `--latency=VALUE[units]` con predefinito 100 ms; la versione su `ludus-pc` resta da controllare]**; l'audio è già passato per il buffer di uscita di Qt (+20-60 ms **[stima]**) |

**Raccomandazione**: A come strada principale (meno latenza, nessun prompt, PCM isolato), D+F come ripiego rapido per un prototipo senza toccare chiaki-ng. B solo se si vuole eliminare la GUI per recuperare CPU.

## 2. Analisi video economica (ordinata per costo)

### 2.1 Livello 0: gratis, quasi sempre sufficiente

- **Template matching OpenCV con ROI**: è il metodo di MAA e ALAS. ALAS ritaglia l'immagine attorno alla posizione attesa del bottone (`offset`) e chiama `cv2.matchTemplate(..., TM_CCOEFF_NORMED)` con soglia `similarity=0.85` (https://raw.githubusercontent.com/LmeSzinc/AzurLaneAutoScript/master/module/base/button.py); in alternativa un controllo del solo colore medio sull'area (`appear_on(threshold=10)`). Costo con ROI piccola **[stima]**: 0,05-2 ms per template su un core. Per un'icona in alto a destra una ROI di 200x120 px e un template 48x48 sono ~1 ms.
- **Confronto di colore medio / istogramma su ROI**: ALAS `appear_on` (link sopra) e il `ColorMatch` di MAA/MaaFramework (conta i pixel in un intervallo HSV/RGB, opzionalmente solo il blocco connesso più grande: https://raw.githubusercontent.com/MaaXYZ/MaaFramework/main/docs/en_us/3.1-PipelineProtocol.md). Costo **[stima]** < 0,1 ms. Ottimo per barre vita, cerchi di caricamento, evidenziazioni di menu.
- **Perceptual hash (dHash)** **[confermato 2026-10-31: già in uso in `crates/ludus-sense/src/screens.rs` (`dhash`, `dhash_roi`), 10 classi riconosciute sulle fixtures in fase 1]**: ridurre a 9x8 in scala di grigi e confrontare i bit adiacenti; 64 bit, distanza di Hamming con soglia tipica 5-10 bit su 64 (https://mojoauth.com/security-guides/dhash-in-python.md). Per riconoscere "questa è la schermata home PS5 / lo store / il menu pausa" confrontando con una libreria di hash di riferimento: **[stima]** < 0,5 ms per frame più il ridimensionamento. Limiti: sensibile a overlay, notifiche e animazioni; non adatto a crop o scorrimenti (stessa fonte). Meglio calcolarlo su più ROI fisse (barra alta, area centrale, barra bassa) e confrontare ciascuna.
- **Diff di frame / scene change**: differenza assoluta tra frame ridotti (es. 160x90 in grigio), con soglia sulla frazione di pixel cambiati. **[stima]** < 0,3 ms. Serve per decidere *quando* eseguire analisi più costose (un'analisi pesante solo su schermata stabile da N frame) e per "stuck detection". ALAS lo fa con `stuck_record_add` nelle chiamate `appear` (https://raw.githubusercontent.com/LmeSzinc/AzurLaneAutoScript/master/module/base/base.py).
- **Costo medio**: tutto il livello 0 su un frame ridotto 640x360 è dell'ordine di **1-5 ms su un core [stima]** per decine di regole; a 30 Hz di analisi ≈ 3-15 % di un core.

### 2.2 Livello 1: OCR veloce

- RapidOCR (modelli PP-OCR in ONNX Runtime). Misure disponibili sono su altre CPU: su Apple M2 il detector PP-OCRv4 mobile ≈ **172,6 ms** e il recognizer ≈ **17,4 ms** per esecuzione (https://rapidai.github.io/RapidOCRDocs/main/blog/2026/02/28/coreml-vs-cpu-provider-onnxruntime-rapidocr); una vecchia misura con PP-OCRv3 su i5-10400F dava ~1,18 s per immagine intera (https://github.com/Jeffrey98-AI/RapidOCR/blob/main/python). **Stima sul 2400G**: 0,3-0,8 s per un frame intero (detector è il costo dominante e scala con la superficie), 20-60 ms per riga già ritagliata (solo recognizer).
- **Regola**: l'OCR non va mai sul frame intero in un ciclo reattivo. Usarlo (a) su ROI fisse dove il testo è atteso (titolo del menu, nome del gioco), (b) solo quando il diff dice che la schermata è cambiata e stabile, (c) in thread a bassa priorità. MAA fa esattamente così: l'algoritmo `OcrDetect` ha `roi` e `text` e il testo viene confrontato con una lista, con `ocrReplace` per correggere errori frequenti (https://raw.githubusercontent.com/MaaAssistantArknights/MaaAssistantArknights/dev/docs/en-us/protocol/task-schema.md).
- MaaFramework espone anche `color_filter` per binarizzare prima dell'OCR (v5.8: stessa pagina di MaaFramework), che migliora molto il testo piccolo su sfondo complesso.
- Tesseract non l'ho misurato: **[non verificato]**.
- **[confermato 2026-10-31]** `rapidocr` 3.10.0 su PyPI (Python ≥ 3.8, backend `onnxruntime`, modelli PP-OCR scaricati al primo uso: `PP-OCRv6_rec_small`); su una fixture della libreria legge correttamente il testo italiano dell'interfaccia («Raccolta giochi», «Ordina per: Nome (A - Z)», «Memoria di archiviazione della console…»). Tempi su dev-server (aarch64, 16 core, non è la CPU di `ludus-pc`): **1.153 ms** sul frame 1280×720 intero, **839 ms** su una striscia 1280×120 (domina il detector) **[misura]**: conferma la regola sotto e indica che sulle ROI va usato il solo recognizer su riquadri già noti. Il tempo sul 2400G si misura in F2.1.

### 2.3 Livello 2: rivelatori piccoli

- YOLO11n a 640 px: 39,5 mAP COCO, 2,6 M parametri, 6,5 GFLOPs, **56,1 ms su CPU in ONNX** (CPU non specificata dalla pagina; https://docs.ultralytics.com/models/yolo11). Su 4 core Zen del 2400G, con la CPU già carica: **[stima]** 60-120 ms a 640, 25-50 ms a 320. Sufficiente per 8-15 Hz, non per reazioni al frame.
- Pro: un rivelatore addestrato su pochi esempi (icone dell'interfaccia PS5, pulsanti) è più robusto del template a cambi di scala/tema. Contro: serve un dataset e l'addestramento (si può fare altrove, es. dev-server).
- **OmniParser V2** (YOLOv8 per regioni interattive + Florence-2 per le didascalie): 0,6 s/frame su A100, 0,8 s su 4090 (https://labs.ai.azure.com/innovations/omniparserv2/); il rivelatore è AGPL, il captioner MIT (https://replicate.com/microsoft/omniparser-v2). Per le interfacce PS5 (non standard) il guadagno è dubbio e sul 2400G sarebbe dell'ordine dei secondi **[stima]**: non adatto al ciclo reattivo, al massimo "una tantum" su schermata nuova.

### 2.4 Livello 3: embedding e VLM piccoli

- **Embedding (CLIP/SigLIP piccoli)** per "questa schermata assomiglia a...": MobileCLIP-S0 ha 11,4 M parametri per l'encoder immagine (latenza dichiarata dalla scheda 1,5 ms, hardware non indicato: https://huggingface.co/apple/MobileCLIP2-B/blob/main/README.md **[non verificato]** il dispositivo); una conversione ONNX di MobileCLIP2-S0 riporta 25 ms su CPU, con la stessa pagina che altrove dà 112 ms (incoerente: https://huggingface.co/felixhrdyn/mobileclip2-s0-onnx). **Stima sul 2400G**: 30-120 ms per immagine. Uso corretto: riconoscere la *schermata* confrontando un embedding con una libreria di embedding etichettati (cosine), non descrivere. Sostituisce dHash quando questo fallisce per overlay.
- **VLM piccoli**: misure CPU affidabili sono rare. SmolVLM2-256M su Intel Core Ultra 7 265K con OpenVINO: 47 token/s in decodifica, primo token dopo 0,42 s (PyTorch: 0,72 token/s e 5,15 s) (https://huggingface.co/blog/openvino-vlm). Quella CPU è molto più veloce del 2400G e usa OpenVINO (non disponibile su AMD): **stima sul 2400G** con llama.cpp, 256M: primo token 3-8 s, decode 5-15 token/s; 500M-2B (SmolVLM, Moondream, Florence-2, Qwen-VL): 10-60 s per immagine con risposta lunga. Florence-2 base ONNX: dato solo su RK3588 (4,5 s per caption dettagliata a 768x768; https://huggingface.co/happyme531/Florence-2-base-ft-ONNX-RKNN2) e un ordine di grandezza di 1-3 s su CPU moderna senza fonte solida (https://docs.curiosity.ai/florence2-sharp/advanced/performance) **[non verificato]**.
- **Conclusione**: i VLM locali sono troppo lenti e, dato che Jev risponde a domande tipizzate su immagini in ~0,3 s (dato della richiesta), conviene delegare a Jev tutto ciò che è semantico e usare i VLM locali solo se serve l'offline. Il VLM locale non va mai nel ciclo reattivo.

## 3. Accelerazione su iGPU Vega 11 (gfx902) su Linux

- **ROCm/MIGraphX: non utilizzabile.** gfx902 (Raven/Picasso) non compare nelle tabelle ufficiali; AMD dichiara che se la GPU non è in tabella non è supportata (https://rocm.docs.amd.com/en/latest/release/gpu_os_support.html, https://lists.debian.org/debian-ai/2023/04/msg00007.html); un commit gem5 annota che gfx902 non è ufficialmente supportata da ROCm e che rocBLAS non funziona (https://gem5.googlesource.com/public/gem5/+/e2e18d41e1c6d532be5740e79a61f073020c3ebc). La pagina di installazione MIGraphX elenca solo Instinct (https://rocm.docs.amd.com/projects/ai-ecosystem/en/latest/inference/migraphx.html). In ONNX Runtime l'EP ROCm è deprecato e rimosso dalla 1.23 a favore di MIGraphX (https://onnxruntime.ai/docs/execution-providers/; la nota di rilascio la ho vista solo via mirror: https://github.com/jchunk-io/jchunk/pull/89). Quindi in ONNX Runtime restano **CPU EP** (e forse WebGPU, non verificato su Linux/Vega).
- **Vulkan (ncnn, llama.cpp, MNN)**: è la strada praticabile con Mesa RADV. Per Vega, il backend Vulkan di llama.cpp è indicato come funzionante (https://bestllmfor.com/guide/compiler-llama-cpp-vulkan/); discussione prestazioni Vulkan: https://github.com/ggml-org/llama.cpp/discussions/10879. Dati ncnn Vulkan sul Ryzen 3 2200G (Vega 8, versione 20200916), ms: shufflenet-v2 ≈ 2,7, mobilenet-v3 ≈ 3,7, blazeface ≈ 1,4, yolov4-tiny ≈ 6,2, squeezenet ≈ 12,8, mobilenet ≈ 12,1, vgg16 ≈ 33,9 (https://openbenchmarking.org/result/2009285-FI-2009260PT20&export=html; l'abbinamento riga/test è inferito dallo snippet, **[non verificato]**). La Vega 11 è ~40 % più grande della Vega 8 **[stima]**.
- **Vincolo**: l'iGPU condivide la banda DDR4 con la CPU e con il rendering di chiaki-ng (libplacebo/Vulkan) e con il decode VAAPI. Ogni inferenza sull'iGPU compete con il rendering dello stream: rischio di scatti nel video che l'umano guarda. **[stima]** L'iGPU vale la pena solo per modelli piccoli tipo MobileNet/YOLO-n via ncnn (3-10 ms contro 30-60 ms su CPU), non per VLM, e va misurato l'impatto sui frame dello stream.
- **Quanto vale rispetto ai 4 core**: per CNN piccole 3-8x più veloce **[stima da ncnn su Vega 8]**; ma con la CPU già carica la differenza decisiva è la *prevedibilità*: l'iGPU libera i core per il decode. Per il primo prototipo: solo CPU (OpenCV + ONNX Runtime), l'iGPU come ottimizzazione misurata dopo.

## 4. Audio

- **Classificatori generici su AudioSet**:
  - YAMNet: 521 classi, esempi da 0,96 s con passo 0,48 s, serve almeno ~975 ms di audio per la prima uscita; attivazioni sigmoid (multi-etichetta) (https://github.com/tensorflow/models/blob/master/research/audioset/yamnet/README.md, https://huggingface.co/audiomagic/yamnet-onnx). Latenza minima = finestra: **~1 s** di ritardo di rilevamento, troppo alto per "schiva". Latenza di calcolo ~15-30 ms su Raspberry Pi 4 (**[non verificato]** fonte: https://applied-ee.github.io/embedded/docs/edge-ai/audio-speech/audio-classification/); trascurabile sul 2400G **[stima]**.
  - PANNs: CNN14 mAP 0,431, 80,8 M parametri; MobileNetV2 mAP 0,383, 4,08 M parametri, 2,81 G multi-add (https://arxiv.org/pdf/1912.10211). MobileNetV2: **[stima]** 20-60 ms per finestra su CPU.
  - CLAP (LAION): classificazione zero-shot con query testuali ("Sound of a dog"), embedding da 512 dimensioni, audio < 10 s (https://huggingface.co/laion/clap-htsat-fused, https://github.com/LAION-AI/CLAP). L'encoder HTSAT è pesante: **[stima]** 150-500 ms per clip sul 2400G. Utile per etichettare e cercare, non per reazioni rapide.
- **Eventi sonori di gioco** (jingle, "ding", esplosioni, avviso nemico): sono suoni *sintetici e identici ad ogni occorrenza* (campioni di gioco, stesso mixaggio), quindi un classificatore generico è sprecato. Metodi a latenza di decine di ms:
  - **Cross-correlazione normalizzata** del segnale (o dell'inviluppo) con il template registrato: FFT, ~1 ms per finestra **[stima]**; robusta se il volume è stabile e non c'è musica che copre.
  - **MFCC+DTW** su un esempio: copre variazioni di velocità; **[stima]** 5-20 ms per confronto con finestra da 0,5 s.
- **Few-shot da un singolo esempio registrato**: l'agente registra 1-3 secondi dal monitor PCM (con la patch A l'audio è già isolato), si calcolano spettrogramma log-mel e template; il trigger lo cerca con cross-correlazione sull'inviluppo + verifica sullo spettrogramma. In alternativa, embedding (YAMNet/CLAP) di quell'esempio e confronto cosine in uscita da una finestra scorrevole: più tollerante a rumore, ma ritardo = finestra del modello. Non ho trovato in letteratura un sistema pronto per questo caso preciso: **[non verificato]**, è da prototipare.
- **Latenza end-to-end audio (stima)**: frame Opus 5-10 ms + coda rete/jitter buffer di chiaki + finestra di analisi 50-250 ms per template corti → **~60-300 ms** dal suono alla decisione, a seconda di quanto è lungo l'inizio distintivo.

## 5. Motore di trigger: lezioni da MAA e ALAS

### 5.1 MAA (MaaAssistantArknights / MaaFramework)

Schema task in JSON (https://raw.githubusercontent.com/MaaAssistantArknights/MaaAssistantArknights/dev/docs/en-us/protocol/task-schema.md):
- `algorithm`: `MatchTemplate` (soglia `templThreshold` 0,8), `OcrDetect` (lista `text`, `fullMatch`), `JustReturn` (nessun riconoscimento, solo azione), `FeatureMatch` (SIFT).
- `roi` `[x,y,w,h]` in coordinate normalizzate a 1280x720: la scala viene gestita dal framework, quindi le regole non dipendono dalla risoluzione dello stream. "Restringere la roi migliora la velocità."
- `action`: `ClickSelf`, `ClickRect`, `DoNothing`, `Stop`, `Swipe`, `Input`; `preDelay`/`postDelay`; `maxTimes` + `exceededNext` (limite di esecuzioni e dove andare dopo); `cache` (cerca prima nell'ultima posizione trovata); `next` (lista ordinata, prima che corrisponde vince), `sub`; `reduceOtherTimes`; `baseTask` e task template `A@B` con ereditarietà.
- Il flusso è **un grafo di stati**: ogni task controlla solo i propri `next`, non l'intera schermata. Questo limita il costo per frame a poche regole attive.

MaaFramework (successore generalizzato, Pipeline Protocol v5.x: https://raw.githubusercontent.com/MaaXYZ/MaaFramework/main/docs/en_us/3.1-PipelineProtocol.md):
- Cicla `while(!hit && !timeout) { foreach(next); sleep_until(rate_limit); }`: `rate_limit` (ms minimi per round), `timeout` (default 20 s, -1 = infinito), `on_error`, `inverse` (la condizione è l'assenza), `max_hit`, `anchor`, `repeat`, `repeat_delay`, `repeat_wait_freezes` (attesa che lo schermo smetta di cambiare), recognizer `DirectHit`, `TemplateMatch`, `FeatureMatch`, `ColorMatch`, `OCR`, `NeuralNetworkClassify`/`NeuralNetworkDetect` (modelli ONNX), `And`/`Or` composti, `Custom`.
- Distinzione `roi` (dove cercare) / `box` (dove l'ho trovato) / `target` (dove agire, con `target_offset`).
- Azioni ricche: `Click`, `Swipe`, `LongPress`, `ClickKey`, `TouchDown/Move/Up`, `KeyDown/Up`, `Shell`, `Screencap`, `Custom`.
- **Il formato è dichiarativo e fatto per essere scritto da altri**: bene per un LLM che genera regole.

### 5.2 ALAS (AzurLaneAutoScript)

Il codice (https://raw.githubusercontent.com/LmeSzinc/AzurLaneAutoScript/master/module/base/base.py, button.py, timer.py) mostra il pattern imperativo:
- `appear(button, offset, interval, similarity, threshold)`: se `interval` è dato, ogni bottone ha un `Timer(interval)` per nome; se il timer non è scaduto restituisce False, e quando il bottone compare lo si resetta. Questo è il **debounce / rate limit per regola** (evita di cliccare dieci volte lo stesso pulsante mentre l'animazione è ancora a schermo).
- `appear_then_click`: condizione e azione in una chiamata; `wait_until_appear`, `wait_until_disappear`; `interval_reset`/`interval_clear` per azzerare i timer.
- `Timer` doppio: limite di tempo **e** numero di accessi, "per robustezza su dispositivi lenti dove il tempo di screenshot supera il limite" (timer.py). Rilevante per Ludus: i tempi vanno espressi anche in frame analizzati, non solo in secondi.
- `stuck_record_add` registra i bottoni controllati per rilevare un'automazione bloccata.
- `Button(area, color, button)` unisce area, colore medio atteso (check economico) e template (check preciso): due stadi, il primo scarta quasi tutto a costo zero.
- `ButtonGrid` per griglie regolari di slot.

## 6. Formato di osservazione verso l'LLM

Dati sul tema reperiti sul web sono scarsi; quanto segue è una proposta ragionata **[stima]**, tranne dove citato.
- ~~DeepSeek via API non vede immagini~~ **[corretto 2026-10-31]**: `deepseek-flash` accetta immagini (`input_modalities` text+image, ~580 token per un PNG 720p, ricerca 04 §1); resta valido che il default è il testo e l'immagine si chiede solo quando serve. Jev su immagine risponde in ~0,3 s con ~1.000 token a 640×360 (ricerca 04 §7); quindi all'LLM di ragionamento va un **testo strutturato** prodotto dalla percezione locale e da Jev. Il costo in token conta più della banda.
- **Forma consigliata**: un oggetto compatto con (a) `screen`: etichetta della schermata riconosciuta + confidenza (es. `home`, `store`, `pausa`, `gioco:<nome>`), (b) `focus`: elemento selezionato nel menu (OCR su ROI di evidenziazione), (c) `elems`: lista breve di elementi con ID numerico, etichetta e riquadro normalizzato a 3 cifre (stile set-of-mark: l'agente risponde "premi sull'elemento 7"), (d) `events`: trigger scattati dall'ultimo turno, (e) `audio`: eventi sonori con tempo.
- **[confermato 2026-10-31]** la forma è fissata nel contratto congelato `proto/schemas/observation.schema.json` (ARCHITETTURA §8.3), che F2.4 rispecchia; i ~50-150 token restano **[stima]** da misurare in F2.4.
- **Delta**: dal secondo turno inviare solo i campi cambiati (`+`/`-`/`~`), più un `hash` di schermata per dire "invariato" in pochi token. ~50-150 token per turno invece di 300-600 **[stima]**.
- **Griglie**: per giochi senza UI testuale, una griglia a celle (es. 8x4) con codici di cella è più economica di coordinate pixel e coerente con il tipo di domande tipizzate di Jev (sì/no, scelta, punteggio per cella).
- **Immagine solo su richiesta**: l'agente chiede uno screenshot ridotto (es. 512x288 JPEG) quando la descrizione non basta; il default è testo.

## Implicazioni per Ludus

1. **Frame e audio dal fork di chiaki-ng (opzione A)**: patch in `StreamSession` che copia il piano Y ridotto in memoria condivisa e il PCM s16 (`AudioFrameCb`) su socket Unix. Latenza aggiunta **< 2 ms** per frame **[stima]**; il Flatpak va ricompilato o patchato con un permesso per la cartella condivisa **[non verificato]**.
2. **Prototipo senza fork**: PipeWire screencast di Hyprland (token salvato) a 30 fps; latenza **~35-70 ms** dal frame mostrato alla disponibilità **[stima]**, accettabile per UI e menu, non per riflessi.
3. **Decode hardware (VAAPI)** per liberare la CPU, con riduzione a ~640x360 *prima* del download: **~1-3 ms** di copia **[stima]**. Da misurare a vuoto con `vainfo` e il carico CPU del client.
4. **Ciclo di percezione a 30 Hz** su frame 640x360 grigio+colore: budget **~5 ms per frame** su un core (≈ 15 % di un core). Dentro questo budget: diff+dHash+decine di ROI colore/template.
5. **Cascata a costo crescente**: colore ROI (< 0,1 ms) → template (0,1-2 ms) → OCR su ROI (20-60 ms, thread separato) → Jev (~300 ms). L'OCR a schermo intero (0,3-0,8 s) è vietato nel ciclo.
6. **Trigger "compare l'icona skip"**: template su ROI fissa con soglia 0,85 e `stable_ms` 60-100 ms: latenza totale dalla comparsa al comando **~70-150 ms** (1-2 frame di stabilità a 30 Hz + 15-40 ms di rete Remote Play per l'input **[stima]**).
7. **Trigger audio**: cross-correlazione su finestra scorrevole da 100-250 ms, aggiornata ogni 20-50 ms; rilevamento **~60-300 ms** dopo l'inizio del suono. YAMNet (finestra 0,96 s) serve solo per classificare, non per "schiva".
8. **Registrazione few-shot di un suono**: l'agente chiede "registra 2 s"; il sistema salva PCM+log-mel dal monitor; la regola audio parte subito con soglia di correlazione da tarare su 3-5 occorrenze (calibrazione di Ludus, dato non reperibile in letteratura).
9. **Riconoscimento schermata PS5**: libreria di 20-50 schermate di riferimento (home, store, notifiche, pausa) con dHash su 3 ROI **+** embedding MobileCLIP come ripiego (30-120 ms **[stima]**). Se la distanza è ambigua, domanda tipizzata a Jev (~300 ms) e salvataggio della nuova schermata nella libreria.
10. **Niente VLM locale nel percorso reattivo**: SmolVLM/Florence-2/Qwen-VL sul 2400G richiedono secondi o decine di secondi per immagine **[stima]**; il semantico va a Jev (~300 ms) o all'LLM via testo.
11. **ONNX Runtime solo CPU EP**: ROCm/MIGraphX non supportano gfx902 (link in §3). YOLO11n a 320 px **~25-50 ms** su CPU **[stima]**: usare solo se un template non regge (icone che cambiano scala) e a bassa frequenza (≤ 10 Hz).
12. **Vulkan (ncnn) sull'iGPU come ottimizzazione successiva**: CNN piccole **~3-10 ms** **[stima da Vega 8]**, ma attenzione alla contesa di banda e al rendering libplacebo dello stream; abilitarla solo dopo aver misurato l'effetto sui frame dello stream.
13. **Formato regole = JSON stile MaaFramework** (`recognition`, `roi`, `target`, `next`, `rate_limit`, `timeout`, `inverse`, `max_hit`) con aggiunte per Ludus: `cooldown_ms`, `stable_ms`/`hold_frames`, `ttl_s`, `priority`, `owner` (agente che l'ha creata). L'LLM le genera e il motore le valida con schema JSON prima di caricarle.
14. **Isteresi e debounce**: attivazione dopo `hold_frames` consecutivi veri, riarmo dopo `release_frames` falsi, `cooldown_ms` per regola come l'`interval` di ALAS. Senza questo, un'icona che lampeggia produce raffiche di input.
15. **Sicurezza di esecuzione**: un limite globale di input/secondo e un kill switch umano; le regole create dagli agenti hanno `ttl_s` e `max_fires` obbligatori; una regola che scatta oltre una soglia viene sospesa e segnalata (come `maxTimes`/`exceededNext` di MAA).
16. **Osservazione all'LLM ~60-150 token/turno** con `screen`, `focus`, `elems` numerati, `events`, `audio` e delta; immagine solo su richiesta e a 512x288. DeepSeek riceve testo, Jev le immagini.
17. **Collaudo prima di scegliere**: misurare sul PC (a) tempo reale di `matchTemplate` su ROI 200x120, (b) RapidOCR su ROI 400x60, (c) YOLO11n 320 ONNX, (d) MobileCLIP-S0, (e) decode VAAPI con carico CPU, (f) latenza di cattura PipeWire. Sono 6 misure da 10 minuti che sostituiscono tutte le **[stima]** di questo rapporto.
18. **Rischio principale**: la manutenzione del fork di chiaki-ng a ogni update. Mitigazione: patch minima e tutto-o-niente (coerente con la regola delle patch Serpantinum), un unico punto d'aggancio nel callback frame/audio, e il ripiego D+F sempre funzionante.

## Fonti

- chiaki-ng repo: https://github.com/streetpea/chiaki-ng
- chiaki-ng `cli/src/main.c`: https://raw.githubusercontent.com/streetpea/chiaki-ng/main/cli/src/main.c
- chiaki-ng `ffmpegdecoder.h`: https://raw.githubusercontent.com/streetpea/chiaki-ng/main/lib/include/chiaki/ffmpegdecoder.h
- chiaki-ng `ffmpegdecoder.c`: https://raw.githubusercontent.com/streetpea/chiaki-ng/main/lib/src/ffmpegdecoder.c
- chiaki-ng `opusdecoder.h`: https://raw.githubusercontent.com/streetpea/chiaki-ng/main/lib/include/chiaki/opusdecoder.h
- chiaki-ng `audio.h`: https://raw.githubusercontent.com/streetpea/chiaki-ng/main/lib/include/chiaki/audio.h
- chiaki-ng `streamsession.cpp`: https://raw.githubusercontent.com/streetpea/chiaki-ng/main/gui/src/streamsession.cpp
- chiaki-ng `qmlmainwindow.cpp`: https://raw.githubusercontent.com/streetpea/chiaki-ng/main/gui/src/qmlmainwindow.cpp
- pyremoteplay: https://pypi.org/project/pyremoteplay/0.7.5/ , https://pyremoteplay.readthedocs.io/en/latest/readme.html
- xdg-desktop-portal-hyprland: https://wiki.hypr.land/0.41.0/Hypr-Ecosystem/xdg-desktop-portal-hyprland/ , https://github.com/hyprwm/xdg-desktop-portal-hyprland/issues/440 , https://github.com/hyprwm/xdg-desktop-portal-hyprland/issues/434 , https://github.com/sebascode/SpectraControl_App/issues/62
- pw-cat (PipeWire): https://docs.pipewire.org/page_man_pw-cat_1.html
- MAA task schema: https://raw.githubusercontent.com/MaaAssistantArknights/MaaAssistantArknights/dev/docs/en-us/protocol/task-schema.md
- MaaFramework Pipeline Protocol: https://raw.githubusercontent.com/MaaXYZ/MaaFramework/main/docs/en_us/3.1-PipelineProtocol.md
- ALAS sorgenti: https://raw.githubusercontent.com/LmeSzinc/AzurLaneAutoScript/master/module/base/base.py , https://raw.githubusercontent.com/LmeSzinc/AzurLaneAutoScript/master/module/base/button.py , https://raw.githubusercontent.com/LmeSzinc/AzurLaneAutoScript/master/module/base/timer.py
- dHash: https://mojoauth.com/security-guides/dhash-in-python.md
- RapidOCR: https://rapidai.github.io/RapidOCRDocs/main/blog/2026/02/28/coreml-vs-cpu-provider-onnxruntime-rapidocr , https://github.com/Jeffrey98-AI/RapidOCR/blob/main/python
- YOLO11: https://docs.ultralytics.com/models/yolo11
- OmniParser V2: https://labs.ai.azure.com/innovations/omniparserv2/ , https://replicate.com/microsoft/omniparser-v2
- MobileCLIP: https://huggingface.co/apple/MobileCLIP2-B/blob/main/README.md , https://huggingface.co/felixhrdyn/mobileclip2-s0-onnx
- SmolVLM2 OpenVINO: https://huggingface.co/blog/openvino-vlm
- Florence-2: https://huggingface.co/happyme531/Florence-2-base-ft-ONNX-RKNN2 , https://docs.curiosity.ai/florence2-sharp/advanced/performance
- ROCm/gfx902: https://rocm.docs.amd.com/en/latest/release/gpu_os_support.html , https://lists.debian.org/debian-ai/2023/04/msg00007.html , https://gem5.googlesource.com/public/gem5/+/e2e18d41e1c6d532be5740e79a61f073020c3ebc , https://rocm.docs.amd.com/projects/ai-ecosystem/en/latest/inference/migraphx.html
- ONNX Runtime EP: https://onnxruntime.ai/docs/execution-providers/ , https://github.com/jchunk-io/jchunk/pull/89
- ncnn Vulkan su Vega 8: https://openbenchmarking.org/result/2009285-FI-2009260PT20&export=html
- llama.cpp Vulkan: https://github.com/ggml-org/llama.cpp/discussions/10879 , https://bestllmfor.com/guide/compiler-llama-cpp-vulkan/
- YAMNet: https://github.com/tensorflow/models/blob/master/research/audioset/yamnet/README.md , https://huggingface.co/audiomagic/yamnet-onnx , https://applied-ee.github.io/embedded/docs/edge-ai/audio-speech/audio-classification/
- PANNs: https://arxiv.org/pdf/1912.10211
- CLAP: https://github.com/LAION-AI/CLAP , https://huggingface.co/laion/clap-htsat-fused
