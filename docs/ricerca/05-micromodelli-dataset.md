# Ricerca 05 — Micromodelli di gameplay, dataset e addestramento su CPU

Data: 2026-10-30. Hardware: addestramento su ludus-pc (Ryzen 5 2400G, 4c/8t, AVX2, 14 GB, niente GPU) o dev-server (Ampere A1 ARM64, 4 OCPU/24 GB, temporaneamente 16/32); inferenza solo su ludus-pc, che decodifica anche lo stream. Convenzione: i fatti hanno l'URL; **[stima]** = ragionamento mio senza misura (da collaudare, vedi "Implicazioni"). La percezione (OCR, template, rivelatori, audio) è in `02-percezione-video-audio.md` e qui non si ripete.

## 1. Sintesi operativa

- Su una PS5 reale, in tempo reale e senza simulatore, il **RL online è fuori portata**: la strada è **behavior cloning (BC) + DAgger + controllori classici** come insegnanti/baseline. Il RL "serio" costa miliardi di frame (DD-PPO: 2,5 miliardi di frame su 64 GPU in meno di 3 giorni, https://arxiv.org/abs/1911.00357) o GPU (DIAMOND CS:GO: 12 giorni su una RTX 4090, https://ar5iv.labs.arxiv.org/html/2405.12399).
- Il vantaggio di Ludus rispetto a VPT/NitroGen: **le azioni sono note per costruzione** (il controller virtuale le emette noi, il DualSense umano si registra), quindi **non serve un inverse dynamics model** per etichettare. Serve solo per riusare video altrui.
- Le reti utili sono minuscole (0,1-5 M parametri, 5-30 MMAC) e girano a 20-60 Hz su 1-2 core [stima]; l'addestramento di una abilità è questione di **minuti-ore su CPU** [stima], non di giorni.
- Per la locomozione la base è **senza ML**: pure pursuit/PID su una stima di posa o su un bearing a schermo; il modello appreso entra dove la stima è fragile (ostacoli, terreno, camera) ed è addestrato per **BC condizionato all'obiettivo con rietichettatura a posteriori**.

## 2. Imitation learning da gameplay: cosa si prende in prestito

### 2.1 VPT (OpenAI)
- Idea: pochi dati etichettati con azioni addestrano un **inverse dynamics model non causale**, che poi etichetta video web senza input; poi BC sulle pseudo-etichette (https://arxiv.org/abs/2206.11795).
- IDM: ~0,5 miliardi di pesi, 128 frame 128×128, conv 3D iniziale "estremamente importante"; addestrato su 1.962 h di dati di appaltatori; 90,6 % accuratezza sui tasti, R² 0,97 sul mouse. Ablazione: sotto 10 h nessun risultato utile, 50+ h funziona, **plateau intorno a 100 h** (https://ar5iv.labs.arxiv.org/html/2206.11795). Frame ridotti da 640×360 a 128×128: "il più piccolo in cui la GUI è ancora leggibile" (stessa fonte).
- Per Ludus: la lezione trasferibile è la **risoluzione minima** (128×128 bastano per azioni) e il fatto che l'IDM è ~100× più efficiente in dati di un BC (stessa fonte); un IDM piccolo non serve finché registriamo le azioni noi.

### 2.2 NitroGen (NVIDIA)
- Dataset: ~40.000 h su >1.000 giochi, azioni gamepad estratte dagli overlay del controller nei video (https://arxiv.org/abs/2601.02427, https://arxiv.org/pdf/2601.02427). Scheda dataset: ~30k video annotati, ~15 miliardi di frame, 164 GB di Parquet; **i video non ci sono, solo ID/URL**; 17 pulsanti booleani + due levette `j_left`/`j_right` in [-1,1]; etichette prodotte da un modello interno; licenza **CC BY-NC 4.0, solo ricerca e sviluppo** (https://huggingface.co/datasets/nvidia/NitroGen).
- Modello: SigLIP2 + DiT di diffusione, ~493 M parametri, input 256×256, licenza NVIDIA non commerciale; il supporto indicato è giochi Windows (https://huggingface.co/nvidia/NitroGen). Fine-tuning su giochi nuovi: fino a +52 % relativo di successo rispetto all'addestramento da zero (https://arxiv.org/abs/2601.02427).
- **Distillabile?** Non eseguibile a 20-60 Hz su CPU [stima: 493 M parametri ≈ 1 GFLOP per token-patch × centinaia di patch, troppo]. Usi realistici: (a) come **insegnante offline** su frame registrati da noi per pseudo-etichettare (lento, ma offline e su dev-server; peso 2-3 GB da verificare); (b) come fonte di **pre-addestramento della levetta** solo se si recuperano i video dagli URL (rischi di copyright/ToS, non lo propongo). La licenza NC va bene per un progetto personale ma blocca qualunque uso commerciale futuro.

### 2.3 Counter-Strike BC (Pearce & Zhu)
- Rete: EfficientNetB0 (6 stadi) + ConvLSTM, input 280×150, 16 fps su una GPU da gioco. Dati: 5,5 M frame (95 h, 680 GB) scaricati da server pubblici + 3,3 h di dimostrazioni pulite per il fine-tuning (https://ar5iv.labs.arxiv.org/html/2104.04258, https://arxiv.org/abs/2104.04258).
- Lezioni dirette: **BC su dati grandi e rumorosi poi fine-tuning su poche dimostrazioni pulite**; con 10 min di dati nuovi per mappa il punteggio sale da 0,2-0,5 a 0,7-1,0 uccisioni/min; ~20 h di dati puliti da soli equivalgono a ~2 h con pre-addestramento; **discretizzare il mouse** (19×13 classi) invece della regressione MSE evita di mediare tra bersagli; ConvLSTM meglio dei frame impilati per navigare (stessa fonte).
- Per Ludus: le uscite della levetta come **classificazione su bin** (es. 9×9 o 17 bin per asse), non regressione.

### 2.4 Policy di LeRobot: ACT e Diffusion Policy
- **ACT**: ~80 M parametri, 50 dimostrazioni (~10-20 min), 5 h su una RTX 2080 Ti, 0,01 s/passo, chunk k=100 a 50 Hz con temporal ensembling (https://ar5iv.labs.arxiv.org/html/2304.13705, https://arxiv.org/abs/2304.13705). Il chunking riduce l'errore composto; per Ludus è utile come **idea** (predire K azioni future e fondere) più che come rete: ResNet18 + transformer da 80 M è troppo per CPU a 30 Hz [stima].
- **Diffusion Policy**: chunk di 50 azioni, DDIM a 50 passi in ALOHA Unleashed; con poche dimostrazioni ACT con rete piccola è più facile da mettere a punto (https://arxiv.org/pdf/2410.13126). Il campionamento iterativo (anche 10 passi) costa troppo su CPU per il ciclo veloce [stima]; sulle fonti secondarie si parla di 5-10 Hz (https://claru.ai/glossary/diffusion-policy, **non verificato**).
- **Goal-conditioned BC**: GCSL rietichetta ogni traiettoria con l'obiettivo che ha realmente raggiunto e poi fa BC: niente reward, niente dimostrazioni, usa dati off-policy (https://arxiv.org/abs/1912.06088). È il metodo giusto per la locomozione (§3.3).
- **SmolVLA** (450 M, ~100 M l'action expert) gira "anche su CPU" ma è un VLA da robot, non un micromodello a 30 Hz (https://www.emergentmind.com/papers/2506.01844). Non adatto al ciclo veloce.

### 2.5 Altri progetti di gioco (solo come metodo)
- **Lumine**: Qwen2-VL-7B, percepisce a 5 Hz e produce azioni a 30 Hz con action chunking; 2.424 h raccolte, 1.731 h filtrate (idle e jitter tolti) per il pre-training, ~200 h con istruzioni (classificatore addestrato su 165 h di etichette umane + GPT-4.1 per le istruzioni), 15 h di monologhi (https://arxiv.org/abs/2511.08892). Lezioni: **filtrare i segmenti inattivi**, separare la frequenza di percezione (lenta) da quella di azione (veloce), etichettare le istruzioni con un LLM. È la stessa divisione di Ludus (LLM lento / micromodello veloce).
- **Dreamer 4**: primo agente a ottenere diamanti in Minecraft da dati solo offline, con ~100× meno dati di VPT, imparando "nell'immaginazione" di un world model che usa pochissimi dati con azioni e molti video senza (https://danijar.com/project/dreamer4/). Gira su una GPU: fuori portata a pixel per la nostra CPU.

## 3. Locomozione e navigazione 3D da pixel

### 3.1 Cosa dice la letteratura
- Point-goal navigation: con GPS+bussola l'obiettivo è quasi risolto (DD-PPO), ma **senza GPS+bussola da soli RGB è un problema aperto** (https://ar5iv.labs.arxiv.org/html/1911.00357). Traduzione: "vai al punto X" richiede una **stima di posa/odometria**; imparare tutto da pixel con un piccolo modello non è realistico senza miliardi di frame.
- Schema "insegnante privilegiato → studente a pixel" (Learning by Cheating): prima un agente che vede la verità di fondo, poi uno studente solo-visione lo imita (https://arxiv.org/abs/1912.12294). In Ludus l'insegnante privilegiato può essere un **controllore classico che usa informazioni che il modello finale non avrà** (posa dalla minimappa, marker, bearing dall'LLM-VLM), e lo studente la rete piccola su pixel.

### 3.2 Base senza ML: pure pursuit / PID
- Pure pursuit: curvatura κ = 2·sin(α)/L_d con α angolo tra direzione e punto di lookahead; lookahead corto stringe ma oscilla, lungo è liscio ma taglia le curve; versione adattiva L_d = K·v + L_min (https://av2.readthedocs.io/en/latest/theory/pure-pursuit.html; originale Coulter, CMU-RI-TR-92-01, https://www.ri.cmu.edu/publications/implementation-of-the-pure-pursuit-path-tracking-algorithm/).
- Adattamento a un personaggio con levetta [stima]: l'uscita non è sterzo ma il vettore (x,y) della levetta sinistra = direzione desiderata in coordinate relative alla camera; se si conosce il bearing β dell'obiettivo rispetto al centro dello schermo, levetta = (sin β, cos β)·velocità, con un PID/rampa su β per ruotare la camera (levetta destra) finché |β| < soglia.
- **Quando basta il classico**: obiettivo visibile a schermo (bearing noto da un rivelatore/template/VLM), terreno aperto, camera controllabile. **Quando serve ML**: ostacoli e ostacoli dinamici, percorsi con salti/scale, camera automatica che ruota da sola, obiettivo non visibile e stima di posa instabile. Regola: partire classico, registrare i log, addestrare il modello solo sui punti in cui il classico fallisce.

### 3.3 Modello appreso: BC condizionato all'obiettivo
- Ingresso: ultimi 2-4 frame ridotti (grigio o RGB piccolo) + vettore obiettivo (bearing, distanza, flag "visibile") + ultima azione. Uscita: due levette come classi su bin + (opz.) 2-3 pulsanti (salto/sprint) [stima]. Rietichettatura a posteriori (GCSL): ogni segmento di log diventa un esempio per "vai nella direzione in cui poi ti sei effettivamente mosso", purché si abbia una stima del movimento effettivo (flusso ottico/ripetizione di marker). Fonte del metodo: https://arxiv.org/abs/1912.06088.
- **Odometria visiva leggera**: flusso ottico denso (OpenCV Farnebäck/DIS) su 160×90 e media per regioni per stimare rotazione camera e avanzamento; costo [stima] 2-6 ms per frame a quella risoluzione su un core Zen1 (da misurare). Alternativa a costo zero: la **minimappa** o un marcatore a schermo (percezione, doc 02).
- Un caso importante per Ludus: molti giochi hanno la camera legata alla levetta destra; l'LLM deve poter dire "guarda la porta", quindi **camera e locomozione sono due micromodelli separati** con l'obiettivo espresso come bearing comune (§7).

## 4. Piccoli modelli su CPU a 20-60 Hz

### 4.1 Stima del costo di calcolo
- MobileNet v1: 569 MMAC e 4,2 M parametri a 224×224; con moltiplicatore di larghezza 0,25 e 224 scende a 41 MMAC/0,5 M parametri; a risoluzione 128 con larghezza 1,0 sono 186 MMAC (https://ar5iv.labs.arxiv.org/html/1704.04861). Una CNN su 128×72 grigio, 4-6 strati, è più piccola: **5-30 MMAC** [stima].
- Zen1 (Ryzen 2400G): AVX2 con unità FMA a 128 bit, 4 core; picco fp32 teorico nell'ordine di 200 GFLOPS totali, reali 10-20 % per conv piccole [stima] ⇒ 20 MMAC (40 MFLOP) in **~1-3 ms su un core**, ~15-30 Hz con margine su 1 core, 60 Hz su 2 [stima]. Da misurare davvero con `onnxruntime` e `benchncnn` mentre lo stream è decodificato (il decoder condivide L3 e i core).
- Regola: **1 thread per micromodello** (`intra_op_num_threads=1`), più micromodelli in parallelo su core diversi, piuttosto che un modello su 4 thread che disturba il decoder [stima].

### 4.2 Runtime
- **ONNX Runtime CPU** è la scelta di partenza: quantizzazione dinamica/statica con API Python, statica consigliata per CNN con dati di calibrazione, tipi U8U8/U8S8/S8S8 (https://onnxruntime.ai/docs/performance/model-optimizations/quantization.html). Fonte secondaria segnala che su x86-64 S8S8 con QOperator è lento e consiglia QDQ (**non verificato**: da provare). Guadagno int8 su Zen1 senza VNNI: modesto [stima 1,3-2×]; con reti da pochi ms il fp32 spesso basta, quindi **quantizzare solo se il profilo lo richiede**.
- **ncnn Vulkan** sulla Vega 11: nessun dato pubblicato trovato per Vega; i risultati Phoronix per una GPU AMD generica danno ~10 ms per mobilenet e ~7 ms per squeezenet_ssd (https://mail.openbenchmarking.org/result/2603299-NE-AMDCOMPUT70) su una GPU non identificata. Per reti minuscole il lancio dei kernel Vulkan e la copia di memoria dominano: **la CPU è probabilmente meglio** e libera la iGPU per il decoder hardware [stima]. Da misurare con `benchncnn`.

### 4.3 Distillazione da modelli grandi
- Schema: un VLM/LLM lento etichetta (offline) i frame registrati con intenzione ("verso la porta", "fermo"), il micromodello impara dalle etichette. Lumine usa lo stesso schema (classificatore + LLM per le istruzioni, https://arxiv.org/abs/2511.08892); VPT lo applica con l'IDM come "insegnante" (https://arxiv.org/abs/2206.11795). Per Ludus l'insegnante può essere DeepSeek (testo) o un VLM locale lento su dev-server, **mai nel ciclo di controllo** [stima].

## 5. Addestramento su CPU

### 5.1 Quanto costa [stima, da misurare]
- Una CNN da 20 MMAC: forward+backward ≈ 3× il forward ⇒ ~120 MFLOP/campione. Con 20 GFLOPS effettivi su 4 core ludus-pc ≈ **~150 campioni/s**; 100k campioni per epoca ≈ 11 min, 20 epoche ≈ 3-4 h. Con 16 OCPU su dev-server ≈ 3-4× più veloce, ma i campioni vanno copiati (vedi §6). Riferimento sul lato opposto: ACT ha bisogno di 5 h su una 2080 Ti (https://ar5iv.labs.arxiv.org/html/2304.13705), cioè ~100× i nostri FLOP: **no ACT/DP a pixel interi su CPU**.
- Dati in RAM: 1 h a 20 Hz = 72k frame; 128×72 uint8 grigio = 9,2 KB ⇒ **~660 MB/ora** grezzi [stima aritmetica]. 14 GB bastano per ~10 h di dataset di una abilità; oltre, streaming da MP4/Parquet.
- Su **ARM64 Ampere (Neoverse N1)**: PyTorch ufficiale per AArch64 usa oneDNN+ACL; immagini Arm testate su Neoverse N1 e V1, ma "per valutazione"; opzione bf16 solo dove l'hardware la supporta (non la dà N1, quindi fp32) (https://hub.docker.com/r/armswdev/pytorch-arm-neoverse). I miglioramenti dichiarati (2×, torch.compile) sono per **inferenza** su Neoverse (https://developer.arm.com/community/arm-community-blogs/b/servers-and-cloud-computing-blog/posts/faster-pytorch-inference-kleidi-arm-neoverse). Non ho trovato benchmark di training su Altra/N1: **misurare**.

### 5.2 Alternative al RL online (in ordine di convenienza)
1. **BC puro** su dimostrazioni umane: veloce, ma errori composti (https://arxiv.org/abs/1011.0686).
2. **DAgger**: il modello guida, un insegnante (umano col DualSense, o il controllore classico) corregge, i dati aggregati rientrano nell'addestramento; è dimostrato su Super Tux Kart e Super Mario Bros (https://arxiv.org/abs/1011.0686). È **il** ciclo giusto per Ludus: l'utente interviene col controller e l'intervento è l'etichetta.
3. **GCSL / rietichettatura a posteriori**: apprendimento da log dell'agente stesso, senza reward (https://arxiv.org/abs/1912.06088).
4. **Insegnante privilegiato → studente**: §3.1.
5. **Offline RL** (CQL/IQL) su log: richiede reward ben definiti e molti dati; non lo consiglio per i primi micromodelli [stima].
6. **World model piccolo / RL nel sogno**: DIAMOND 381 M parametri e 12 giorni su una 4090 per CS:GO (https://ar5iv.labs.arxiv.org/html/2405.12399); Dreamer 4 su una GPU (https://danijar.com/project/dreamer4/). Con le sole CPU: **no** a pixel. Possibile solo un modello di dinamica a bassa dimensionalità (posizione minimappa, velocità) [stima], utile per pianificare, non per RL pesante.

## 6. Dataset: registrazione, formato, etichettatura

### 6.1 Formato
- **LeRobotDataset v3**: Parquet per stati/azioni/timestamp, MP4 per le telecamere (più episodi per file, sharding per camera), metadati (`meta/info.json`, `stats.json`, `tasks.jsonl`, `episodes/`) con offset di episodio, `delta_timestamps` per finestre di frame passati, streaming da Hub, `finalize()` obbligatorio prima del push (https://huggingface.co/docs/lerobot/lerobot-dataset-v3). Richiede `lerobot >= 0.4.0` (stessa fonte).
- Valutazione per Ludus [stima]: adottare il **formato** (Parquet+MP4+meta) per compatibilità con strumenti e con la ricerca, ma scrivere un **registratore proprio** leggero (il loader di LeRobot porta con sé torch e dipendenze robotiche); l'MP4 di una camera a 128×72 pesa pochissimo, ma attenzione ai seek: un MP4 con più episodi richiede timestamp assoluti (https://docs.daft.ai/en/stable/datasets/lerobot/). In alternativa, per i dati già ridotti, `npz`/HDF5 con frame uint8 in memoria mappata è più semplice e veloce da campionare a caso.
- Registrare **sempre**: frame a risoluzione ridotta (128×72 o 160×90) **e** un clip a risoluzione piena a bassa frequenza per rietichettare in futuro; azione emessa (levette in float + pulsanti), timestamp monotonico, **stato di contesto** (abilità attiva, obiettivo dell'LLM), flag "intervento umano", versione del modello che guidava. Senza flag di intervento non si fa DAgger.
- Frequenza di campionamento: quella del ciclo di controllo (20-30 Hz) [stima]; Lumine percepisce a 5 Hz e agisce a 30 Hz (https://arxiv.org/abs/2511.08892).

### 6.2 Quanti dati per una abilità
Numeri trovati: ACT 50 dimostrazioni (~10-20 min) per compiti robotici (https://ar5iv.labs.arxiv.org/html/2304.13705); CS:GO 10 min di dati nuovi migliorano molto un modello pre-addestrato, ~2 h con pre-addestramento ≈ ~20 h senza (https://ar5iv.labs.arxiv.org/html/2104.04258); l'IDM di VPT satura a ~100 h (https://ar5iv.labs.arxiv.org/html/2206.11795). Per un micromodello di Ludus: **~20-60 min di dimostrazioni guidate + 2-4 cicli DAgger da 10-15 min** per una abilità ristretta in un gioco [stima]; 3-10 h per una locomozione generale in un gioco 3D [stima]. Il pre-addestramento condiviso tra giochi (backbone congelato o piccolo) è l'unico modo di scendere sotto.

### 6.3 Etichettatura semi-automatica e active learning
- Filtrare idle e jitter come Lumine (https://arxiv.org/abs/2511.08892); NitroGen richiede lo stesso filtro IDLE per riprodurre i risultati (https://huggingface.co/datasets/nvidia/NitroGen).
- Un VLM/LLM può assegnare **etichette di fase** ("in corsa", "bloccato contro un muro", "nel menu") su frame campionati e il decisore Ludus le verifica; un classificatore a 2B addestrato su 165 h di etichette umane ha servito per annotare 200 h in Lumine (stessa fonte): analogamente, **poche centinaia di etichette umane** per un classificatore piccolo.
- Active learning [stima]: registrare per ogni passo l'entropia della distribuzione sulle azioni; chiedere all'utente (o all'insegnante classico) di intervenire dove l'entropia è alta o dove il rivelatore di "bloccato" scatta.
- Versionamento: manifest per dataset con hash dei file, versione dello schema, modello che l'ha prodotto; i dati non vanno in git (pesano), solo il manifest. DVC/git-lfs non servono per pochi GB [stima]; rsync + manifest sul bucket condiviso.
- Augmentation: variazioni di luminosità/contrasto/colore e di nitidezza sono già in LeRobot (`ColorJitter`, `SharpnessJitter`, applicate solo in addestramento, i dati grezzi restano intatti: https://huggingface.co/docs/lerobot/lerobot-dataset-v3). Aggiungere: piccole traslazioni (±4 px), rumore, dropout di frame; **non** specchiare orizzontalmente senza invertire l'asse x della levetta e della camera [stima].

## 7. Pipeline per far creare micromodelli all'agente

Non ho trovato un riferimento pubblicato per "agente che crea micromodelli"; quanto segue è progettazione mia [stima] costruita sui vincoli sopra.

1. **Specifica dichiarativa** (YAML/JSON, validata dallo schema): `nome`, `gioco`, `tipo` (`classificatore` | `regressore` | `politica`), `ingresso` (ROI in coordinate normalizzate, risoluzione, grigio/RGB, numero di frame, sorgenti extra: obiettivo, ultima azione), `uscite` (classi o assi/bin), `dati` (dataset, filtri, split per sessione), `budget` (ore di CPU, MMAC massimi, latenza massima su ludus-pc), `metrica` e `soglia di promozione`.
2. **Template di architettura fissi** (pochi): CNN 4-6 strati, MLP su feature, ConvLSTM/GRU piccolo. L'agente sceglie parametri, non scrive architetture libere: meno superficie d'errore e di sicurezza.
3. **Coda di job su dev-server** (file di job + worker singolo; niente broker): il worker prende il dataset dal bucket, addestra con budget di tempo, esporta ONNX (+ int8 se richiesto), scrive metriche e curve. Rispettare il carico di dev-server (altri servizi): `nice` e un job alla volta [stima]. Il training su ludus-pc è per i casi offline notturni quando non si gioca.
4. **Valutazione automatica**: set tenuto da parte **per sessione** (mai frame casuali: i frame vicini sono quasi uguali e gonfiano le metriche); metriche per tipo (accuratezza per classe e confusione; per la levetta: errore angolare medio, % entro 15°; per la politica anche *replay a ciclo aperto* sui log: accordo con l'azione dell'insegnante). Obbligatorio: **benchmark di latenza su ludus-pc** (p50/p99 con lo stream in decodifica) prima della promozione.
5. **Promozione e rollback**: stati `candidato → ombra → attivo → archiviato`. In **modalità ombra** il modello predice mentre guida il vecchio e si misura l'accordo; l'attivazione è per gioco/abilità; il modello precedente resta pronto, e uno scarto di prestazioni nel runtime (tasso di interventi umani, tasso di "bloccato") fa tornare indietro automaticamente.
6. **Registro dei modelli**: `registro.jsonl` (id, spec, hash dataset, hash ONNX, metriche, latenza, data, stato, autore: agente o utente) più i file in una cartella versionata; il formato JSONL è già quello usato nell'infra-wiki, quindi coerente con il resto.
7. **Con l'utente**: l'agente propone la spec e un piano di raccolta ("guidami per 15 minuti verso 3 tipi di porta"); l'utente gioca con il DualSense, il registratore etichetta con `intervento=umano`; l'agente lancia il job e riferisce le metriche in linguaggio semplice; l'utente approva la promozione.
8. **Guardrail**: tetto di CPU/tempo per job; no download di modelli esterni da parte dell'agente; ogni modello nuovo parte in ombra; i modelli "di riflesso" (schivata) hanno sempre un fallback classico.

## 8. Interfaccia agente principale → micromodello di locomozione

L'LLM (secondi) non emette azioni ma **obiettivi**; il micromodello (20-60 Hz) li esegue. Contratto proposto [stima], coerente con l'idea Lumine di separare percezione lenta e azione veloce (https://arxiv.org/abs/2511.08892):

- **Comando** `locomozione.vai(obiettivo, vincoli)` dove `obiettivo` è uno di:
  - `direzione {bearing_deg, rispetto: camera|mondo}`;
  - `punto_schermo {x, y}` normalizzati (da rivelatore/VLM), con aggiornamento continuo;
  - `waypoint_relativo {dx, dy}` rispetto al personaggio, con la minimappa o l'odometria;
  - `segui_percorso [punti]` con `lookahead`;
  - `bersaglio {etichetta}` risolto dal rivelatore (es. "porta");
  - `ferma`.
- **Vincoli**: `velocità` (0-1), `precisione` (raggio di arrivo), `timeout_s`, `evita` (liste di classi), `camera: libera|ferma|segui`.
- **Condizioni di stop** valutate dal modulo veloce: arrivo (distanza < soglia o oggetto sotto al mirino per N frame), timeout, **bloccato** (flusso ottico ~0 con levetta piena per > T s), **perso l'obiettivo** (rivelatore non lo vede per N frame), **schermata cambiata** (menu/caricamento: rivelatore di contesto), intervento umano (DualSense mosso dall'utente), nuovo comando.
- **Feedback** all'LLM (evento, non flusso): `{stato: arrivato|bloccato|perso|timeout|interrotto, distanza_residua, tempo, ultimi_frame_chiave(1-2 miniature), modello_id}`. Il LLM decide un recupero ("gira a sinistra e riprova") o cambia obiettivo. La telemetria continua resta locale.
- **Stato dei comandi**: coda a 1 elemento con sostituzione; ogni comando ha `id` per scartare risposte tardive dell'LLM.
- L'LLM non è nel ciclo di sicurezza: schivata e "non cadere nel vuoto" sono riflessi locali con priorità superiore alla locomozione.

## Implicazioni per Ludus

1. **Non fare RL online sulla PS5**: nessun simulatore e tempo reale ⇒ usare BC + DAgger + GCSL + controllori classici (https://arxiv.org/abs/1011.0686, https://arxiv.org/abs/1912.06088).
2. **Registratore di sessione dal giorno 1**: frame ridotto 128×72 + clip a piena risoluzione sparso + azione emessa + obiettivo LLM + flag intervento umano + versione del modello. Senza flag non esiste DAgger.
3. **Formato**: schema compatibile LeRobot v3 (Parquet+MP4+meta) ma registratore proprio; per l'addestramento caricare in RAM un `npz` uint8 (~660 MB/ora a 20 Hz [stima]) (https://huggingface.co/docs/lerobot/lerobot-dataset-v3).
4. **Locomozione v0 senza ML**: bearing + PID/pure pursuit sulla levetta, camera con rampa su β; il modello appreso arriva solo dove il v0 fallisce (§3.2).
5. **Modello di locomozione v1**: CNN da 5-30 MMAC su 128×72, 2-4 frame, uscite a bin come classi (lezione CS:GO); obiettivo come vettore ausiliare; rietichettatura a posteriori dai log (§3.3).
6. **Budget di latenza**: 1-3 ms per inferenza su 1 core [stima]; fissare un tetto di 15 MMAC e verificare p99 con lo stream attivo prima di promuovere.
7. **Runtime**: ONNX Runtime CPU, 1 thread per micromodello; int8 solo se il profilo lo chiede; ncnn Vulkan solo dopo `benchncnn` sulla Vega (nessun dato pubblico trovato).
8. **Dove addestrare**: job brevi (< 1 h) su ludus-pc quando non si gioca; job lunghi/molti dati su dev-server, con i dataset nel bucket condiviso e `nice`; misurare prima il training PyTorch su N1 (nessun benchmark pubblicato trovato).
9. **NitroGen non è una scorciatoia**: 493 M parametri e licenza non commerciale (https://huggingface.co/nvidia/NitroGen), dataset senza video (https://huggingface.co/datasets/nvidia/NitroGen). Si può usare, al massimo, come insegnante offline su frame nostri; il valore vero è il **formato dello spazio azione** (17 pulsanti + 2 levette in [-1,1]), da adottare come standard interno di Ludus.
10. **Non usare ACT/Diffusion Policy come rete di controllo**; prendere solo l'idea del chunking (predire 3-8 azioni future con media pesata) per ridurre il tremolio (https://arxiv.org/abs/2304.13705).
11. **Cicli DAgger corti con l'utente**: sessioni da 10-15 minuti, 2-4 cicli per abilità; ordine di grandezza per una abilità ristretta ~20-60 min di dati [stima] (confronto: CS:GO guadagna molto con 10 min nuovi, https://ar5iv.labs.arxiv.org/html/2104.04258).
12. **Filtri sui dati**: scartare idle e jitter prima di addestrare (come Lumine e NitroGen), e dividere train/test per sessione, mai per frame.
13. **Pipeline di creazione modelli con template fissi** (§7): l'agente compila una spec dichiarativa, non scrive architetture; coda di job a worker singolo su dev-server; stati candidato→ombra→attivo con rollback automatico e registro JSONL.
14. **Promozione solo con latenza misurata su ludus-pc**, non su dev-server: le due CPU hanno prestazioni e set di istruzioni diversi.
15. **Interfaccia LLM→micromodello a obiettivi** con stop espliciti (arrivo, bloccato, perso, timeout, interrotto) e feedback a eventi; coda a un elemento con `id` (§8).
16. **Riflessi locali (schivata, caduta) a priorità più alta** e con fallback classico: l'LLM, di secondi, non può stare nel ciclo di sicurezza.
17. **World model e RL nel sogno: rimandare** (DIAMOND 12 giorni su 4090, https://ar5iv.labs.arxiv.org/html/2405.12399); eventualmente un modello di dinamica a bassa dimensione su posizione e velocità.
18. **Distillazione**: DeepSeek o un VLM locale lento etichettano fasi e intenzioni **offline** su frame registrati; il micromodello impara dalle etichette verificate dal decisore; mai nel ciclo di controllo.
19. **Prima misura da fare su ludus-pc** (mezza giornata): latenza di una CNN 20 MMAC con ORT 1 e 2 thread con chunk di stream decodificato; flusso ottico DIS su 160×90; throughput di training PyTorch a 4 core. I numeri [stima] di questo documento dipendono da queste tre misure.
20. **Licenze**: NitroGen CC BY-NC / licenza NVIDIA non commerciale; tenere i pesi di terzi fuori da qualunque distribuzione di Ludus.

## Fonti

- VPT: https://arxiv.org/abs/2206.11795 , https://ar5iv.labs.arxiv.org/html/2206.11795 , https://github.com/openai/Video-Pre-Training
- NitroGen: https://arxiv.org/abs/2601.02427 , https://huggingface.co/nvidia/NitroGen , https://huggingface.co/datasets/nvidia/NitroGen
- Counter-Strike BC: https://arxiv.org/abs/2104.04258 , https://ar5iv.labs.arxiv.org/html/2104.04258
- ACT: https://arxiv.org/abs/2304.13705 , https://ar5iv.labs.arxiv.org/html/2304.13705
- Diffusion Policy: https://arxiv.org/abs/2303.04137 ; ALOHA Unleashed: https://arxiv.org/pdf/2410.13126 ; secondaria: https://claru.ai/glossary/diffusion-policy
- SmolVLA: https://www.emergentmind.com/papers/2506.01844
- LeRobotDataset v3: https://huggingface.co/docs/lerobot/lerobot-dataset-v3 ; Daft (seek MP4): https://docs.daft.ai/en/stable/datasets/lerobot/
- DAgger: https://arxiv.org/abs/1011.0686 ; GCSL: https://arxiv.org/abs/1912.06088 ; Learning by Cheating: https://arxiv.org/abs/1912.12294
- DD-PPO: https://arxiv.org/abs/1911.00357 , https://ar5iv.labs.arxiv.org/html/1911.00357
- DIAMOND: https://arxiv.org/abs/2405.12399 , https://ar5iv.labs.arxiv.org/html/2405.12399 ; Dreamer 4: https://arxiv.org/abs/2509.24527 , https://danijar.com/project/dreamer4/
- Lumine: https://arxiv.org/abs/2511.08892
- MobileNet: https://arxiv.org/abs/1704.04861 , https://ar5iv.labs.arxiv.org/html/1704.04861
- Pure pursuit: https://www.ri.cmu.edu/publications/implementation-of-the-pure-pursuit-path-tracking-algorithm/ , https://av2.readthedocs.io/en/latest/theory/pure-pursuit.html
- ONNX Runtime quantizzazione: https://onnxruntime.ai/docs/performance/model-optimizations/quantization.html
- ncnn Vulkan (OpenBenchmarking): https://mail.openbenchmarking.org/result/2603299-NE-AMDCOMPUT70
- PyTorch su Arm: https://hub.docker.com/r/armswdev/pytorch-arm-neoverse , https://developer.arm.com/community/arm-community-blogs/b/servers-and-cloud-computing-blog/posts/faster-pytorch-inference-kleidi-arm-neoverse
- Documento precedente: `docs/ricerca/02-percezione-video-audio.md`
