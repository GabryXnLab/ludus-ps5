# Agenti AI che giocano da pixel (e audio): stato dell'arte a ottobre 2026

Scopo: capire cosa è già stato fatto, cosa ha funzionato e cosa possiamo riusare in Ludus (chiaki-ng + controller virtuale PS5, PC Ryzen 5 2400G senza GPU dedicata, LLM cloud + Jev). Ogni dato ha l'URL della fonte. Dove un dato non è verificato o le fonti si contraddicono è scritto. Le pagine sono state lette tramite estratti automatici, non integralmente: i numeri vanno ricontrollati sul paper prima di usarli in un progetto.

## 1. Mappa rapida: due famiglie di agenti

| Famiglia | Esempi | Come decide | Azioni | Hardware |
| :--- | :--- | :--- | :--- | :--- |
| A. VLM/LLM generico + harness (chiamate lente, 1 azione per turno) | Cradle, Claude/Gemini Plays Pokémon, Jev Plays Pokémon, PokéAgent, benchmark | prompt + screenshot + memoria, API cloud | tasti discreti, skill/codice, pathfinder | nessuno locale, tutto API |
| B. Modello visione-azione addestrato (policy end-to-end, chunk di azioni) | VPT, NitroGen, Open-P2P, Lumine, Game-TARS, JARVIS-VLA, CombatVLA, SIMA 2 | rete addestrata su ore di gameplay umano | tastiera/mouse o gamepad a 5-30 Hz | GPU (da consumer a 4x H20) |

Lezione trasversale: la famiglia A è lenta (secondi per azione) ma generale e senza addestramento; la B è reattiva ma richiede GPU e dati, e spesso non segue istruzioni lunghe. I sistemi migliori combinano i due livelli (Lumine, SIMA 2, Optimus-2, e i vincitori PokéAgent: LLM che scrive script poi distillati).

## 2. Famiglia B: modelli visione-azione

### 2.1 NVIDIA NitroGen (dicembre 2025, CVPR 2026) - il più vicino al nostro caso (gamepad)

- Modello generalista da gamepad: 40.000 ore, oltre 1.000 giochi, tratte da 71.000 ore di video pubblici con overlay del controller; pesi, dataset e simulatore rilasciati ([arXiv 2601.02427](https://arxiv.org/html/2601.02427v1), [sito](https://nitrogen.minedojo.org/)).
- Architettura (da GR00T N1, senza encoder di linguaggio/stato): ViT SigLIP 2 su frame RGB 256x256 (256 token per frame) + Diffusion Transformer con conditional flow matching; contesto di un solo frame passato (più frame non aiutano); chunk di 16 azioni per predizione; 16 passi di Euler ([arXiv HTML](https://arxiv.org/html/2601.02427v1)). Circa 493 milioni di parametri ([model card HF](https://huggingface.co/nvidia/NitroGen)).
- Spazio d'azione per le levette: 4 valori continui per i due stick + 16 bottoni binari (d-pad, 4 facciali, 2 spalle, 2 grilletti, 2 click stick, start, back). Il paper dà il chunk come 16x24 senza spiegare la discrepanza con 20 dimensioni; la model card parla di uscita 21x16 con 17 bottoni: dimensioni esatte da verificare nel codice ([arXiv](https://arxiv.org/html/2601.02427v1), [model card](https://huggingface.co/nvidia/NitroGen)). I grilletti sono binari, non analogici.
- Dataset: label ricavati da un modello SegFormer che legge l'overlay del controller nel video (stick su griglia 11x11, R² joystick 0,84; accuratezza bottoni 0,96); tenuti solo i chunk con almeno il 50% di timestep con input non nullo (arXiv sopra). Idea riusabile: etichettare gameplay PS5 registrato con un parser dell'overlay o direttamente con i nostri log di input.
- Risultati: valutazione umana su 10 giochi/30 task; fine-tuning su gioco nuovo fino a +52% relativo contro training da zero (stessa fonte). Limiti dichiarati: solo "sistema 1" reattivo, nessuna pianificazione a lungo termine né istruzioni testuali; bias verso giochi d'azione; rumore nei label; divergenza dalle riprese dopo 1-3 minuti. Il paper non riporta frame rate né latenza o hardware di inferenza (arXiv sopra).
- Uso: `serve.py` (server di inferenza) + `play.py --process <exe>` solo per giochi Windows ([model card](https://huggingface.co/nvidia/NitroGen)). Licenza: "NVIDIA License", probabilmente non commerciale; il dataset su un mirror è CC BY-NC-4.0, non confermato sul repo ufficiale ([ricerca web](https://huggingface.co/datasets/llla2486/NitroGen)). Per uso personale in casa non è un blocco, va comunque letta.
- Riusabilità: pesi aperti, 0,5 B parametri è piccolo; ma DiT a 16 passi + SigLIP su iGPU/CPU non è stato misurato da nessuno: ipotesi da collaudare. L'uscita (2 stick + bottoni) mappa quasi 1:1 su un DualSense virtuale.

### 2.2 Open-P2P / Pixels2Play (Player2, gennaio 2026)

- Transformer decoder-only da zero, 150M-1,2B parametri, 8.300 ore umane su oltre 40 giochi 3D, obiettivo 20 Hz su GPU consumer; misurati 80/64/62/40 FPS (150M/300M/600M/1,2B) su RTX 5090 ([arXiv 2601.04575](https://arxiv.org/html/2601.04575v2), [pagina progetto](https://elefant-ai.github.io/open-p2p)).
- Input: frame 192x192, primi 6 strati di EfficientNet, 1-4 token visivi per frame; testo di istruzione con EmbeddingGemma (frozen); token opzionale "thinking" (stessa fonte).
- Azione: 8 token per passo (4 tasti, mouse x/y, 2 bottoni mouse); un piccolo action decoder espande un solo latente in tutta l'azione (circa 5x più veloce). Il mouse è discretizzato a quantili e al momento dell'inferenza si campiona dentro il bin con una normale troncata (sigma 96 per x, 22 per y) - tecnica utile anche per le levette (stessa fonte).
- Cosa ha funzionato: più dati e modello riducono la "causal confusion" (copiare l'azione precedente); stessa funzione di resize in training e inferenza, RGB meglio di YUV; correzioni DAgger (<1% dei dati) contro il distribution shift. Limiti: istruzioni solo semplici, gap training/inferenza per la compressione video, valutazione umana su 1-2 minuti (stessa fonte). Codice, dati e checkpoint pubblici; licenza specifica non letta.
- Rilevante per noi: la compressione video di Remote Play è esattamente il tipo di gap training/inferenza che citano.

### 2.3 Lumine (ByteDance Seed, novembre 2025) - Genshin Impact

- Qwen2-VL-7B; 1.731 ore di pre-training su gameplay, 200 ore di istruzioni, 15 ore di ragionamento ([arXiv 2511.08892](https://arxiv.org/html/2511.08892v1)).
- Osservazione 1280x720 ogni 200 ms (5 Hz); azioni come testo a 30 Hz: ogni passo da 200 ms contiene sei chunk da 33 ms, ognuno con 0-4 tasti (un token per tasto); mouse (dx, dy) interi in (-1000, 1000) eseguiti in modo fluido sui 200 ms (stessa fonte). Questo è lo schema da copiare per una levetta: un valore intero per asse per sotto-passo, più chunk per ogni frame.
- Pensiero ibrido: ragionamento (circa 37 token, uno ogni circa 3,2 s) solo quando serve, dopo cambi di ambiente o fine task; finestra di 20 coppie immagine-azione come memoria breve, il ragionamento come memoria lunga e il contesto viene svuotato a ogni nuovo ragionamento; nelle ablation il picco è a 10 frame di storia (stessa fonte).
- Hardware: 4 NVIDIA H20 con tensor parallelism, W8A8, speculative decoding, KV-cache a stile StreamingLLM, CUDA graphs: primo chunk senza ragionamento circa 114 ms, con ragionamento circa 234 ms; input visivi vecchi di circa 200 ms (stessa fonte). Fuori portata per il nostro PC.
- Risultati: storia principale di Mondstadt (5 ore) a ritmo quasi umano; trasferimento zero-shot a Wuthering Waves, Honkai: Star Rail, Black Myth: Wukong. Fallimenti: nemici duri a 0%, quasi metà degli errori sono di percezione (bersagli piccoli mancati) (stessa fonte). Pesi: l'estratto letto non lo dice ("open recipe"); non verificato.

### 2.4 Game-TARS / UI-TARS-2 (ByteDance Seed, 2025)

- Game-TARS: spazio d'azione unificato di primitive native `mouseMove(dx,dy)`, `mouseClick`, `keyPress`, più Think/LongThinking/No-Op; azioni allineate nel tempo a intervalli di circa 50-100 ms; oltre 500B token, oltre 500 giochi, 20k ore ([arXiv 2510.23691](https://arxiv.org/html/2510.23691v1)).
- Sparse thinking: ragionamento solo dove un modello senza pensiero sbaglierebbe; Minecraft success 55% (nessun pensiero), 45% (pensiero sempre), 63% (sparse) con 37 token medi per passo contro 68 (stessa fonte). Conferma Lumine: pensare poco e a tratti.
- Memoria a due livelli: finestra di 32k token con osservazioni e coppie ReAct; i passi espulsi tengono solo il testo del pensiero (oltre 2.000 passi a basso costo) (stessa fonte).
- Su MCU/Minecraft: 72,0% embodied contro 42,1% di UI-TARS-1.5 e 30,0% di JARVIS-VLA; batte GPT-5, Gemini-2.5-Pro, Claude-4-Sonnet su ViZDoom (stessa fonte). Pesi: non indicato nell'estratto.
- UI-TARS-2: agente GUI con RL multi-turno; media normalizzata 59,8 su 15 giochi (circa 60% dell'umano), 2,4x OpenAI CUA e 2,8x Claude Computer Use ([arXiv 2509.02544](https://arxiv.org/abs/2509.02544), numeri dal sommario). Il mio estratto non mostra legami diretti con Game-TARS.

### 2.5 DeepMind SIMA e SIMA 2

- SIMA 2 (Gemini come nucleo) agisce da schermo con tastiera e mouse virtuali; ragiona, conversa, segue istruzioni con immagini; impara in giochi nuovi con auto-miglioramento: Gemini genera task e ricompense ([arXiv 2512.04797](https://arxiv.org/abs/2512.04797), [DeepMind](https://deepmind.google/sima)). Base indicata come Gemini Flash-Lite da una survey, non dalla fonte primaria ([survey 2605.09965](https://arxiv.org/html/2605.09965)).
- Limiti dichiarati: task lunghi con verifica dell'obiettivo, memoria corta (finestra di contesto tenuta piccola per la bassa latenza), controllo fine di tastiera/mouse ancora aperto ([DeepMind](https://deepmind.google/blog/sima-2-an-agent-that-plays-reasons-and-learns-with-you-in-virtual-3d-worlds/)). Solo anteprima di ricerca per pochi: non riusabile. Non ho trovato frequenza di azione né hardware.
- Idea riusabile: ciclo di auto-miglioramento "LLM propone task + dà il premio" (stesso principio che vorremmo per micromodelli e trigger creati dagli agenti).

### 2.6 VLA su Minecraft e combattimento: JARVIS-VLA, CombatVLA, Optimus

- JARVIS-VLA: Qwen2-VL (7B e 2B); azioni su 51 token meno usati del vocabolario; mouse x/y in bin con codifica mu-law; 7B a circa 5,5 FPS, 2B a 8 FPS, 2B a 15 FPS con chunk di 2; training su 32 A800; "Act from Visual Language Post-training": post-training su VQA/captioning/grounding prima dell'imitazione, +40% sul miglior baseline; codice, modelli e dati rilasciati ([arXiv 2503.16365](https://arxiv.org/html/2503.16365)). Il paper è incoerente sulla GPU di inferenza (RTX 3090 in un punto, 4 A800 in un altro).
- CombatVLA: 3B parametri, video-azione da "action tracker", formato action-of-thought con inferenza troncata (50x di accelerazione dichiarata); test su 13 task in Black Myth: Wukong e Sekiro; promessi action tracker, dataset, pesi ([pagina progetto](https://combatvla.github.io/), [ICCV 2025](https://openaccess.thecvf.com/content/ICCV2025/papers/Chen_CombatVLA_An_Efficient_Vision-Language-Action_Model_for_Combat_Tasks_in_3D_ICCV_2025_paper.pdf)). Una sintesi di terzi riporta 1,85 s/chiamata contro 61,68 s di Cradle (5 chiamate) e 90,23 s di VARP: non verificato sul paper ([papernotes](https://en.papernotes.org/ICCV2025/robotics/combatvla_an_efficient_vision-language-action_model_for_combat_tasks_in_3d_actio/)).
- Optimus-2/3: MLLM pianificatore che scompone in sotto-obiettivi + policy condizionata a obiettivo-osservazione-azione (GOAP); dataset MGOA con 25.000 video; Optimus-3 con Mixture-of-Experts per task ([Optimus-3 arXiv 2506.10357](https://arxiv.org/html/2506.10357v2), [sintesi Optimus-2](https://liner.com/review/optimus2-multimodal-minecraft-agent-with-goalobservationaction-conditioned-policy)). È l'esempio canonico "pianificatore lento + esecutore veloce".

### 2.7 OpenAI VPT (2022) - la base di tutto

- Pochi dati umani etichettati addestrano un modello a dinamica inversa (IDM, non causale: vede passato e futuro) che etichetta video non etichettati; behavior cloning su 70.000 ore; interfaccia nativa tastiera/mouse a 20 Hz; contractor data, ambiente, codice e pesi aperti ([OpenAI](https://openai.com/blog/vpt/), [arXiv 2206.11795](https://arxiv.org/abs/2206.11795)). Dettagli sulla discretizzazione del mouse non verificati qui (non sono riuscito a leggere il PDF).
- Rilevanza: NitroGen e GameWAM ripetono lo schema (IDM/parser che etichetta video). Per Ludus, un IDM piccolo permetterebbe di etichettare le registrazioni dei nostri stessi run.

## 3. Famiglia A: harness su LLM/VLM generici

### 3.1 Cradle (BAAI, General Computer Control)

- Sei moduli: raccolta informazioni, auto-riflessione, inferenza del task, cura delle skill, pianificazione azioni, memoria; backbone GPT-4o (temperatura 0); input un breve clip video dell'ultima azione, output tastiera/mouse ([arXiv 2403.03186](https://arxiv.org/html/2403.03186v3)).
- Azione: l'LLM genera funzioni-codice ("skill") che incapsulano input a basso livello (tasto premuto/tenuto/rilasciato, mouse, rotella); le skill sono recuperate per similarità di embedding (stessa fonte). Memoria episodica a k=5 + riassunto ricorrente a lungo termine.
- Frame a 2 fps; RDR2 e Stardew in pausa mentre il modello risponde (stessa fonte). Risultati RDR2: "Follow Dutch" 5/5, "Protect Dutch" 1/5 in 461 passi, "Search for Supplies" 1/5. Falliscono combattimento in tempo reale, ricerca, percezione spaziale in interni; l'audio non è usato; costo e latenza segnalati ma non quantificati.
- Lezione: l'approccio "skill come codice generato dall'agente" è esattamente quello che serve a Ludus (agenti che si creano tool), ma i giochi in tempo reale richiedono pausa o un esecutore veloce.

### 3.2 Voyager (2023)

- LLM (GPT-4, solo query black-box) con curriculum automatico, libreria di skill (programmi indicizzati per embedding della descrizione) e ciclo di prompting iterativo con il codice come spazio d'azione; 3,3x oggetti unici, 2,3x distanza, tappe tecnologiche fino a 15,3x più veloci; codice e prompt aperti ([arXiv 2305.16291](https://arxiv.org/abs/2305.16291)). Usa l'API di Mineflayer (stato strutturato, non pixel): in Ludus non abbiamo quello, ma il modello "libreria di skill verificate riusabili" vale.

### 3.3 Claude Plays Pokémon

- Strumenti: pressione tasti, knowledge base autogestita nel prompt, navigator (il modello indica un punto sullo schermo e il tool muove il personaggio), e dopo ogni tasto uno screenshot + dati strutturati letti dall'emulatore (es. posizione) ([ZenML su Anthropic](https://www.zenml.io/llmops-database/building-and-deploying-a-pokemon-playing-llm-agent-at-anthropic), [Twitch](https://www.twitch.tv/claudeplayspokemon/about)).
- Memoria: circa 30 azioni, poi riassunto a "fisarmonica"; la knowledge base sopravvive ai riassunti. Lezioni: l'ingegneria ha tolto complessità col tempo e a ogni nuovo modello si cancellano le toppe; Pokémon misura l'orizzonte lungo meglio dei benchmark standard (ZenML).
- Aggiornamento 2026: Opus 4.7 ha battuto Pokémon Red a maggio 2026; Gemini ha vinto con harness via via più semplici; una modifica notevole dell'harness: poter premere A più volte in un passo di ragionamento nei dialoghi ([LessWrong, Bradshaw](https://www.greaterwrong.com/posts/sehJYg5Yny9fvpbpt/a-year-late-claude-finally-beats-pokemon/comment/tKft4gyymY5d92xqQ), [podcast](https://www.audible.com.au/podcast/ITEM_NAME/B0H1X4N45D)). Opus 4.5 con harness minimale: miglioramento di visione e uso del contesto, ma ancora bloccato e dipendente dalle note; la visione è definita "un vero problema" ([LessWrong follow-up](https://www.lesswrong.com/posts/gogZyeistdaDFuhbG/claude-plays-pokemon-opus-4-5-follow-up)).

### 3.4 Gemini Plays Pokémon (Joel Zhang)

- Ogni turno: screenshot annotato + dump testuale (posizioni oggetti, proprietà e navigabilità dei tile) + lettura RAM (PP, mosse, inventario, perché il modello ricordava male) + mappa persistente a nebbia di guerra in XML + elenco dei tile raggiungibili non visti + obiettivi primario/secondario/terziario reinseriti a ogni reset ([blog Joel](https://blog.jcz.dev/the-making-of-gemini-plays-pokemon)).
- Un solo tasto per turno; ogni 100 turni riassunto e contesto rifatto; un'istanza "critic" riesamina e scrive un walkthrough; sub-agenti con contesto pulito per pathfinding e per i puzzle dei massi (sono istanze di Gemini 2.5 Pro, non algoritmi); fase Yellow Legacy con meta-tool `define_agent`, `call_agent`, `run_code`, notepad, tool personalizzati ([blog](https://blog.jcz.dev/the-making-of-gemini-plays-pokemon), [report Gemini 2.5](https://arxiv.org/html/2507.06261)). Esattamente il modello "gli agenti si creano da soli strumenti e sub-agenti".
- Fallimenti documentati: oltre circa 100k token il modello cade in loop (8 ore intorno a un cortile recintato); memoria stantia (0 PP allucinati) risolta con valori live da RAM; critic che sbaglia direzioni; pathfinder che inventa scorciatoie; "panico" a basso HP; un cambio di prompt ha causato un loop di 100 ore; 2.5 Flash fallisce navigazione che 2.5 Pro supera (blog sopra). Run da 813 e 406 ore.

### 3.5 "Jev Plays Pokémon Red" - Jev usato davvero come decisore

- Un utente (Christian Mathiesen, Frigade) ha fatto giocare Pokémon Red fino alla Hall of Fame con Jev: 37 h 40 min, 16.150 decisioni, circa 39,2 M di token in ingresso (circa 2.400 per decisione), circa 1,65 dollari totali, mediana 0,4 s per decisione, 16 sconfitte totali della squadra, 15 tentativi all'Elite Four ([pagina](https://jev-pokemon.vercel.app), [riepilogo](https://aipicks.jp/tool/jev-plays-pok-mon-red)).
- Architettura (README): l'harness legge la RAM dell'emulatore (mai la scrive), classifica la modalità (dialoghi/menu, overworld, battaglia), calcola le opzioni legali con fatti (matchup, danni stimati, "2 aree verso l'obiettivo") e Jev sceglie una opzione; navigazione con A* su griglia di collisioni più grafo di regioni; milestone definiscono l'obiettivo; opzioni già provate senza effetto sono marcate; se un errore si ripete, l'harness campiona un'alternativa e come ultima risorsa ricarica il checkpoint; chiamate loggate in JSONL con probabilità e latenza; throttling di 300 ms / 90 al minuto e cache ([repo](https://github.com/christianmat/jev-pokemon)). Il README non parla di immagini in ingresso: lo stato è strutturato.
- Lezione per noi: Jev regge un gioco intero se il problema è ridotto a "scegli tra N opzioni calcolate"; senza una guida non usciva da Pallet Town ([riepilogo](https://aipicks.jp/tool/jev-plays-pok-mon-red)). Su una PS5 non c'è RAM: lo stato strutturato dovremmo ricavarlo da pixel/audio con trigger e micromodelli.

## 4. Benchmark: cosa misurano e cosa mostrano

- **VideoGameBench** (arXiv 2505.18134): 23 giochi Game Boy/GBC/MS-DOS (10 di test, 3 segreti), solo pixel + descrizione di obiettivi/controlli; Gemini 2.5 Pro completa 0,48% (tempo reale) e 1,6% (Lite, il gioco aspetta il modello); DOOM II e Link's Awakening a 0% di progresso; modi di fallimento: "knowing-doing gap" (tasto giusto, posizione sbagliata), memoria sovrascritta, loop, progressi allucinati, errori visivi ([abstract](https://arxiv.org/abs/2505.18134), [sintesi](https://www.emergentmind.com/papers/2505.18134)). La latenza è un fattore, ma non l'unico.
- **BALROG** (ICLR 2025): BabyAI, Crafter, TextWorld, Baba Is AI, MiniHack, NetHack; molti modelli peggiorano con la rappresentazione visiva; tutti lontani dal risolvere NetHack ([arXiv 2411.13543](https://arxiv.org/abs/2411.13543v2)). Il dato 34,9% di DeepSeek-R1 viene da NVIDIA ([blog](https://developer.nvidia.com/blog/benchmarking-agentic-llm-and-vlm-reasoning-for-gaming-with-nvidia-nim/)).
- **lmgame-Bench** (ICLR 2026): 6 giochi piattaforma/puzzle/narrativa con API Gym, 13 modelli ([arXiv 2505.15146](https://arxiv.org/abs/2505.15146), [codice](https://github.com/lmgame-org/GamingAgent)).
- **Orak** (Krafton): 12 giochi in 6 generi (Street Fighter III, Super Mario, Ace Attorney, Pokémon Red...) con interfaccia MCP; i modelli proprietari battono gli open tranne nei giochi di combattimento; rilasciato dataset di traiettorie per fine-tuning ([arXiv 2506.03610](https://arxiv.org/html/2506.03610v3), [codice](https://github.com/krafton-ai/Orak)). L'interfaccia MCP è il modello giusto per esporre il controller agli agenti.
- **PokéAgent Challenge** (NeurIPS 2025, paper marzo 2026): tracce battaglia (Showdown) e speedrun Pokémon Emerald (15 milestone fino alla prima palestra). VLM grezzi senza harness: praticamente 0%. Scaffold migliori: MCP con pathfinding A*, pulsanti, retrieval di conoscenza; orchestratore con sub-agenti (battaglia, riflessione, puzzle, verifica obiettivi); compattazione automatica del contesto. Vincitore speedrun: Heatz (Scripted Policy Distillation: l'LLM scompone e scrive policy scriptate, poi distillate e rifinite con RL), 40:13 contro 18 min del miglior umano; secondo posto con PPO ricorrente puro; entrambi i migliori usano RL, più del doppio più veloci del miglior harness solo-LLM (1:29:17). Gemini 3 Flash il più rapido tra i baseline (circa 2:24 di media nel confronto riportato); Claude Sonnet 4.5 più variabile e 3-4x più costoso. Colli di bottiglia: localizzazione, stima della distanza di un'azione, rilevamento dell'obiettivo ("VLM-SLAM") ([arXiv 2603.15563](https://arxiv.org/html/2603.15563)).
- **Audio**: quasi nessun agente di gioco lo usa (Cradle esplicitamente no). OmniPlay (5 giochi con indizi audio e video concordi o in conflitto) è l'unico benchmark trovato ([arXiv 2508.04361](https://arxiv.org/html/2508.04361)); 4D Escape Room (marzo 2026) testa indizi audio/visivi a tempo ([arXiv 2603.15467](https://arxiv.org/html/2603.15467v1)). Terreno vergine per Ludus.

## 5. Progetti con PS5 / Remote Play / capture card

- Non ho trovato nessun progetto pubblico che usi chiaki-ng o Remote Play con un agente AI. chiaki-ng è alla v1.10.0 (3 aprile 2026) ([pkg.go.dev](https://pkg.go.dev/github.com/streetpea/chiaki-ng), [repo](https://github.com/streetpea/chiaki4deck)).
- Più vicino: **PS5_DevLoop** (griches): DualSense virtuale iniettato da un payload su PS5 con jailbreak (stato inserito ogni 8 ms, quindi il timing è sulla console) + cattura frame; `grab` circa 1 s a 3840x2160, `shot` circa 3 s; solo stills; testato su firmware 13.60; stick e grilletti non verificati ([repo](https://github.com/griches/PS5_DevLoop)). Non applicabile a una PS5 non modificata, ma il contratto CLI (`press`, `hold`, `seq down down cross:300 wait:1000`) è un buon modello di API per agenti.

## 6. Spazio d'azione per le levette: confronto

| Sistema | Levetta/mouse | Frequenza | Chunk |
| :--- | :--- | :--- | :--- |
| NitroGen | 2 stick continui (4 valori) + 16 bottoni binari | non dichiarata | 16 azioni, DiT a 16 passi |
| Open-P2P | mouse x/y a bin quantili, campionamento nel bin | 20 Hz | 8 token per azione, decoder che espande 1 latente |
| Lumine | (dx, dy) interi in (-1000, 1000), esecuzione fluida | osserva 5 Hz, agisce 30 Hz | 6 sotto-chunk da 33 ms per frame |
| Game-TARS | `mouseMove(dx,dy)` relativo, tasti | passi di circa 50-100 ms | azioni allineate al tempo |
| JARVIS-VLA | mouse x/y con mu-law | 5-15 FPS | chunk 2 per il 2B |
| VPT | mouse/tastiera nativi | 20 Hz | uno per passo |
| Cradle / Pokémon | codice/skill o 1 tasto per turno | 0,5-2 fps o 1 per turno | nessuno |

Quindi: lo standard di fatto è continuo (diffusion/flow, NitroGen) o discretizzato in bin non lineari (mu-law, quantili: più risoluzione vicino allo zero) con più sotto-passi per frame (Lumine). Gli LLM generici non muovono le levette: generano comandi di alto livello ("vai a X", "tieni stick avanti 600 ms") che un esecutore traduce.

## Implicazioni per Ludus

1. Tre livelli di decisione, come i sistemi migliori: LLM (DeepSeek) per obiettivi e piani ogni diversi secondi o a eventi; Jev per scelte rapide tipizzate; un esecutore veloce locale per le levette. Lumine e Game-TARS mostrano che il ragionamento va a tratti (circa una volta ogni 3 s, sparse thinking 63% contro 45% con pensiero continuo) ([Lumine](https://arxiv.org/html/2511.08892v1), [Game-TARS](https://arxiv.org/html/2510.23691v1)).
2. Fasi 1-3 (accendere, menu, store, aprire giochi, azioni semplici) sono "famiglia A": menu discreti, un tasto per turno, pausabili. Non serve alcun VLA per iniziare; Jev ha chiuso un intero Pokémon Red con 0,4 s mediani e circa 1,65 $ ([jev-pokemon](https://jev-pokemon.vercel.app)).
3. Ridurre ogni decisione a "scegli tra N opzioni con fatti calcolati" come fa il repo di Jev Pokémon, perché Jev risponde a domande tipizzate ([repo](https://github.com/christianmat/jev-pokemon)). Le opzioni per i menu PS5 vanno ricavate da OCR/detector di elementi di UI sullo schermo, non dal VLM puro.
4. Il vero ostacolo non è l'azione ma la percezione: errori visivi sono quasi metà degli errori di Lumine, "VLM-SLAM" per PokéAgent, vista definita un "vero problema" per Claude ([Lumine](https://arxiv.org/html/2511.08892v1), [PokéAgent](https://arxiv.org/html/2603.15563), [LessWrong](https://www.lesswrong.com/posts/gogZyeistdaDFuhbG/claude-plays-pokemon-opus-4-5-follow-up)). Investire in annotazioni sullo schermo (griglie, cursori, testo OCR) e in verifiche "l'azione ha cambiato lo schermo?".
5. Sostituire lo stato RAM con trigger di pixel/audio: le harness Pokémon vincono perché leggono RAM (PP, posizione, party) e correggono l'allucinazione ([Gemini blog](https://blog.jcz.dev/the-making-of-gemini-plays-pokemon)). Su PS5 il surrogato sono micromodelli/template per HP, mappa, prompt di tasti, testo; gli agenti devono potersene creare di nuovi.
6. Strumenti e sub-agenti creati dall'agente sono già provati: `define_agent`, `call_agent`, `run_code`, notepad, tool personalizzati in Gemini Plays Pokémon; libreria di skill di Voyager e Cradle ([blog](https://blog.jcz.dev/the-making-of-gemini-plays-pokemon), [Voyager](https://arxiv.org/abs/2305.16291), [Cradle](https://arxiv.org/html/2403.03186v3)). Prevedere un registro di skill verificate con test.
7. Il pathfinder/navigator come strumento ("indica un punto, il tool lo raggiunge") compensa la debolezza spaziale (Claude, Gemini, PokéAgent). In un gioco 3D equivale a "vai verso questo bersaglio" eseguito dall'esecutore veloce, non dall'LLM.
8. Memoria: obiettivi reinseriti a ogni reset, riassunto ogni 30-100 passi, knowledge base che sopravvive ai riassunti, contesto sotto circa 100k token per evitare i loop ([Gemini](https://blog.jcz.dev/the-making-of-gemini-plays-pokemon), [Claude](https://www.zenml.io/llmops-database/building-and-deploying-a-pokemon-playing-llm-agent-at-anthropic)). Per DeepSeek, contesto breve + note persistenti è la regola.
9. Antiloop obbligatorio nell'harness: opzioni già provate marcate, campionamento di alternative, checkpoint/ritorno a un punto sicuro (repo Jev Pokémon). Su PS5 il "checkpoint" è un salvataggio/menu noto; prevedere la procedura per tornare alla home.
10. Latenza: VideoGameBench dimostra che anche con pausa i VLM falliscono, quindi il tempo reale non è la sola causa ([arXiv](https://arxiv.org/abs/2505.18134)). Per giochi che non si possono mettere in pausa (la PS5 non si ferma) serve un esecutore locale che continui ad agire tra una chiamata e l'altra (Lumine: input vecchi 200 ms).
11. Levette (fase 4): se non c'è un modello pronto, partire da primitive parametriche ("stick sinistro (x,y) per T ms", rampe, "tieni fino a trigger") che l'LLM compone come script, sul modello di `seq` di PS5_DevLoop e delle skill di Cradle. Discretizzare gli assi non linearmente (mu-law/quantili) e fare più sotto-passi per decisione (Lumine) è lo standard ([Open-P2P](https://arxiv.org/html/2601.04575v2), [JARVIS-VLA](https://arxiv.org/html/2503.16365)).
12. NitroGen è il candidato di partenza per un esecutore reattivo da gamepad: 493M parametri, pesi aperti, uscita 2 stick + bottoni che corrisponde a un DualSense ([model card](https://huggingface.co/nvidia/NitroGen)). Va misurato su 2400G (CPU/Vega): nessuna latenza o requisito GPU è pubblicato, e `play.py` supporta solo Windows. Test da fare: tempo per chunk di 16 azioni con 16 passi di flow matching, ridotti a 4-8 passi.
13. Alternativa più leggera: Open-P2P 150M (80 FPS su una 5090) è addestrato da zero e adatto a 20 Hz, ma su tastiera/mouse e senza gamepad ([arXiv](https://arxiv.org/html/2601.04575v2)); utile come ricetta per un micromodello nostro (EfficientNet + decoder piccolo).
14. NitroGen è "solo reattivo", senza istruzioni né pianificazione e diverge dopo 1-3 minuti ([arXiv](https://arxiv.org/html/2601.02427v1)): va usato come esecutore con obiettivi brevi dati dall'LLM e con verifica a eventi, non come agente autonomo.
15. Il fine-tuning con pochi dati conta: +52% relativo con 30 ore (NitroGen), Open-P2P con <1% di correzioni DAgger. Ludus dovrebbe registrare ogni sessione (video, audio, input virtuale con timestamp) come dataset proprio, che in più ci evita l'IDM/parser dell'overlay.
16. La compressione video di Remote Play sarà un gap di dominio: i modelli addestrati su video di YouTube o a risoluzione 256x256/192x192 vedono comunque artefatti; riprodurre in training la stessa pipeline di decodifica e di resize (lezione Open-P2P: stesso resize, RGB meglio di YUV) ([arXiv](https://arxiv.org/html/2601.04575v2)).
17. Audio come differenziatore: nessun agente di gioco serio lo usa; benchmark ancora piccoli (OmniPlay). Per Ludus trigger audio economici (suono di notifica, jingle di caricamento, dialoghi) rimpiazzano molti polling visivi ([OmniPlay](https://arxiv.org/html/2508.04361)).
18. Il distillare "LLM scrive policy scriptate, poi RL/distillazione" ha vinto PokéAgent con 2x di velocità sul miglior LLM puro ([arXiv](https://arxiv.org/html/2603.15563)): è la strada per far creare agli agenti micromodelli e trigger. Pianificare un banco prova (replay di sessioni) per distillare e valutare.

## Non verificato / rischi

- Pesi di Lumine, Game-TARS, GameWAM e licenze di NitroGen/Open-P2P non confermati; discretizzazione del mouse di VPT non letta; confronti di latenza di CombatVLA solo da una sintesi di terzi.
- Nessun numero pubblicato su inferenza di NitroGen/Open-P2P su CPU o iGPU: ogni stima per il 2400G è ipotesi finché non misurata.
- Gli arXiv con prefisso 26xx/2609 sono citati come comparsi nelle ricerche; GameWAM e la survey 2609.16679 non sono stati letti.

## Fonti

Gli URL sono inline in ogni sezione. Indice per progetto:
NitroGen https://arxiv.org/html/2601.02427v1 · Open-P2P https://arxiv.org/html/2601.04575v2 · Lumine https://arxiv.org/html/2511.08892v1 · Game-TARS https://arxiv.org/html/2510.23691v1 · UI-TARS-2 https://arxiv.org/abs/2509.02544 · SIMA 2 https://arxiv.org/abs/2512.04797 · JARVIS-VLA https://arxiv.org/html/2503.16365 · CombatVLA https://combatvla.github.io/ · Optimus-3 https://arxiv.org/html/2506.10357v2 · VPT https://openai.com/blog/vpt/ · Cradle https://arxiv.org/html/2403.03186v3 · Voyager https://arxiv.org/abs/2305.16291 · Gemini Plays Pokémon https://blog.jcz.dev/the-making-of-gemini-plays-pokemon · Claude Plays Pokémon https://www.zenml.io/llmops-database/building-and-deploying-a-pokemon-playing-llm-agent-at-anthropic · Jev Pokémon https://github.com/christianmat/jev-pokemon · VideoGameBench https://arxiv.org/abs/2505.18134 · BALROG https://arxiv.org/abs/2411.13543v2 · lmgame-Bench https://arxiv.org/abs/2505.15146 · Orak https://arxiv.org/html/2506.03610v3 · PokéAgent https://arxiv.org/html/2603.15563 · OmniPlay https://arxiv.org/html/2508.04361 · PS5_DevLoop https://github.com/griches/PS5_DevLoop · chiaki-ng https://github.com/streetpea/chiaki4deck · survey 2026 https://arxiv.org/html/2605.09965
