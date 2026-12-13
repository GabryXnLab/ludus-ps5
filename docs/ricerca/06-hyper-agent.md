# Ricerca 06 — Hyper-Agent (vecchio progetto del proprietario)

> Analisi scettica di `~/repos/hyper-agent` (clone di GabryXnLab/Hyper-Agent, 30 commit, gen-apr 2026) per
> decidere cosa importare in Ludus. Citata come [R6]. Verificato leggendo codice e storia git, non i README.
> Conclusione in una riga: **da importare quasi solo idee e dati di dominio; nessun codice di motore.**

## Inventario reale

Il branch `main` locale contiene ~9,6k righe, di cui ~2,1k di documentazione e ~7,5k di Python/UI.
Tutti i `.py` compilano (`py_compile`), ma **nessuna dipendenza è installata qui** (torch, zmq, cv2
assenti) e il progetto non risulta mai eseguito end-to-end: `CONTEXT.md` stesso elenca come «Blockers»
modelli non scaricati e zero registrazioni di gameplay; `models/`, `data/`, `reflexes/`, `adapters/`
contengono solo `.gitkeep`. Il codice è pensato per Windows + WSL2 + GPU NVIDIA (CUDA 12.1, RTX 3060+).

| Componente | Righe | Stato reale | Test | Note verificate |
|---|---|---|---|---|
| `modules/input_controller.py` | 666 | **funzionante in teoria** (pynput) + Kmbox seriale/UDP mai provato | no | mouse/tastiera, traiettorie «umane» (Bezier); nessun gamepad |
| `modules/symbolic_solver.py` | 543 | **codice reale, non collaudato**: formula danno HSR/Genshin, scipy/PuLP | no | set di reliquie «semplificato», `# ... altri set`; formule scritte a mano non verificate |
| `core/engine.py` | 596 | **parziale**: gestione moduli di gioco + loop 60 Hz | 10 test in `tests/test_core.py` (mai eseguiti qui) | `strategist.plan` chiamato con «context (mock per ora)» |
| `modules/reflex.py` | 469 | **scheletro con pesi casuali**: «Decision Mamba», ripiego LSTM | no | senza pesi addestrati `react()` emette azioni prive di senso; nessun dato per addestrarlo |
| `modules/orchestrator.py` | 466 | collante a tre thread (vision/brain/reflex) | no | dipende da tutto il resto, quindi non avviabile |
| `modules/brain.py` | 462 | **scheletro**: Zamba2-7B 4 bit, ripiego GPT-2 | no | function-calling con parsing regex di testo |
| `core/recorder.py` | 415 | **funzionante in teoria**: frame PNG + `inputs.jsonl` da pynput | no | formato ingenuo (PNG per frame), niente allineamento al frame |
| `modules/vision.py` | 359 | **scheletro**: «MambaVision», ripiego CNN **con pesi non addestrati** | `test_vision.py` (manuale) | cattura via mss o ponte ZMQ da Windows |
| `modules/memory_rag.py` | 347 | codice reale generico (ChromaDB + sentence-transformers, ripiego in RAM) | no | utile come idea, non specifico |
| `core/config.py`, `core/factory.py` | 288+133 | configurazione e generatore di «micro-reti» | parziale | `factory` crea reti vuote, non le addestra |
| `cloud_training/` (7 script + 2 guide) | ~1000 | **scritti per intero ma mai lanciati**: QLoRA MiniCPM-o-2_6 su RTX 3090 RunPod | no | stima ~0,44 $/h; il README ammette che servono 100-200 $ reali (vedi analisi critica) |
| `bridges/*_win.py` | 101+98 | cattura schermo/audio WASAPI su Windows → ZMQ | no | specifici di Windows, inutili per chiaki-ng su Linux |
| `modules/audio.py` | 115 | **solo ricevitore ZMQ**: `TODO: Caricare modello AudioMamba` | no | nessun riconoscimento |
| `training/` (5 file) | 89+31+18+15+13 | **stub**: `lora_trainer` fa `pass`; `distillation` addestra su `torch.rand` | no | `shadow_mode.validate` ritorna sempre `True` |
| `ui/` (server FastAPI + HTML/JS/CSS) | ~860 | dashboard web, mai collegata a dati veri | no | estetica sci-fi, nessuna idea riusabile |
| `modules/honkai_star_rail/manifest.json` | 19 | **vuoto**: `hours_observed: 0`, `adapters: []`, `detectors: []` | — | il «modulo HSR» è un manifesto |
| `AEGIS_MAMBA_ARCHITECTURE.md`, `CONTEXT.md` | 364+646 | documentazione, ~10% del repo | — | descrive come esistente ciò che non c'è |
| `critical_analysis.md.resolved` | 273 | **autocritica del proprietario (11 gen 2026)** | — | già concludeva: modelli mai caricati, training «scaffolding vuoto», latenza reale 40-60 ms, «sovraumano» irrealizzabile |

Fuori dal branch `main` (solo su `origin/master` e `origin/hsr-builder`): **`hsr_builder/`** (~1,7k righe
Python: OCR reliquie, valutatore, controller mouse, `configs/characters/seele.yaml`), un progetto
separato e più piccolo per HSR su PC; la sua stessa `README` ha tutte le caselle «Implementate» *non spuntate*.
Nella storia (commit `eb40b00`, poi cancellati) stanno 4 documenti di progetto precedenti (`docs/hyper_agent_final.md`
1974 righe, architettura a 5 livelli VLM + MCTS + world model RSSM): stessa natura, solo carta.

**Verdetto sull'inventario:** funzionante provato = 0 componenti. Codice plausibile ma non collaudato: input,
recorder, solver, RAG, ponte ZMQ. Tutto il resto è scheletro o documento. Il merito del repo è la
lucidità finale dell'`critical_analysis`, non il codice.

## Valutazione delle idee

Hardware di riferimento di Ludus: Ryzen 2400G, iGPU Vega senza ROCm, 14 GB, **nessuna GPU**; addestramento
solo CPU. Le idee di Hyper-Agent presuppongono 12-24 GB di VRAM NVIDIA.

| Idea | Supporto/evidenza | Su hardware Ludus | Verdetto | Motivo |
|---|---|---|---|---|
| Doppia velocità System 1/System 2 | coerente con Lumine, GR00T (già in R1/R4) | sì, è la tesi di Ludus | **ADOTTARE** (già adottata) | Ludus ha le tre velocità; nulla da importare |
| MambaVision come visione 60 Hz | paper reale (NVlabs), ma nessun test di latenza in repo | no: serve CUDA/kernel `mamba-ssm`, nessuna CPU | **SCARTARE** | una CNN piccola ONNX int8 + template fa lo stesso senza kernel CUDA |
| Decision Mamba come riflesso | paper di offline RL (arXiv 2406.05427) su benchmark, non su frame di gioco | no: pesi non addestrabili senza GPU e senza dati | **SCARTARE** | i riflessi di Ludus sono regole deterministiche (§6); i micromodelli sono CNN/MLP fisse |
| Zamba2-7B come cervello locale | modello reale, Q4 ~5,5 GB | no: 14 GB di RAM, 4 core Zen 1, nessuna GPU | **SCARTARE** | Ludus usa DeepSeek V4.1 Flash via API; un 7B su CPU darebbe secondi per token |
| AudioMamba/SSAMBA | paper reali; in repo **non implementato** | no | **SCARTARE** | l'audio di gioco è a campione: log-mel + correlazione (ARCH §5.3), più semplice e misurabile |
| Late fusion audio+video in un latente | plausibile in ricerca | no (richiede modello addestrato) | **SCARTARE** | in Ludus audio e video producono eventi simbolici separati |
| IDM + VPT su video YouTube dei pro | VPT (OpenAI) reale ma con ~2k h etichettate a mano + cluster; l'autocritica: ~30 % di errore dell'IDM | no | **SCARTARE** | le azioni di Ludus sono note per costruzione (R5); già valutato in R1 |
| DPO con punteggio di gioco | DPO è per LLM, non per policy a 60 Hz | no | **SCARTARE** | punteggio non osservabile dalla PS5; Ludus usa DAgger/GCSL (R5) |
| Training cloud RunPod (QLoRA 3090) | script completi ma mai lanciati; costo reale 100-200 $ (autocritica) | l'ARCH vieta cloud GPU (VISIONE §7) | **ADATTARE** | tenere solo come opzione a consumo per un lavoro una tantum (distillazione offline di un teacher su frame registrati), previa decisione del proprietario; mai nel percorso critico |
| QLoRA di un VLM (MiniCPM-o) per «capire la UI di ogni gioco» | fine-tuning VLM funziona, ma 8B su CPU è inutilizzabile in inferenza | no | **SCARTARE** | Jev/DeepSeek fanno già la classificazione semantica; i riconoscitori sono piccoli |
| Distillazione teacher VLM → student CNN (`TeacherStudentLoop`) | idea valida, implementazione finta (`torch.rand`) | sì se il teacher è Jev/DeepSeek e lo student è ONNX CPU | **ADATTARE** | già in R5 §etichettatura; Ludus la deve chiamare per nome in `forge` (vedi sotto) |
| Rehearsal buffer 20 % dati vecchi | tecnica standard contro l'oblio | sì, costo nullo | **ADATTARE** | micromodelli per gioco riaddestrati più volte: mescolare dati vecchi nel `spec.yaml` di `forge` |
| Shadow mode per promuovere adapter | ottima pratica; in repo `return True` | sì | **ADOTTARE** (già in ARCH §11 «ombra») | nulla da aggiungere |
| Golden clips (estrarre i segmenti utili) | pratica comune (Lumine filtra idle/jitter) | sì, sui dati registrati | **ADATTARE** | filtro idle/jitter e ritaglio dei segmenti in `rec`→`forge` (R1 lo cita già per Lumine) |
| Modulo per gioco (manifest, detectors, adapters, memoria) | struttura sensata, contenuto vuoto | sì, come cartella di dati | **ADATTARE** | corrisponde a `workspace/games/<id>/` (vedi sezione dedicata) |
| MCTS + world model RSSM (docs storici) | DreamerV3 reale; richiede simulazione | no: la PS5 non si simula né si resetta | **SCARTARE** | VISIONE principio 6 |
| Memoria RAG episodica (ChromaDB) | funziona, ma Ludus ha già `note`/`notes.md` | sì, ma pesante | **ADATTARE** | meglio file di testo + `rg`/indice piccolo (R4); niente ChromaDB per migliaia di voci |
| Solver simbolico (scipy/PuLP) per build/rotazioni | ottimizzazione classica, corretta in principio | sì, CPU banale | **ADATTARE** | come *skill Python del gioco* chiamata dall'LLM, non come modulo del motore; utile in giochi a numeri come HSR |
| Ingestione guide/patch note («Zamba legge URL, estrae regole») | idea giusta, ma serve un LLM con web | solo agenti di sviluppo con web | **ADATTARE** | fare l'ingestione *offline* una tantum e scrivere `notes.md`/`knowledge/` del gioco (vedi proposte) |
| Input stealth Kmbox (spoofing VID/PID) | hardware mai acquistato | non serve | **SCARTARE** | inoltre contraddice VISIONE principio 10 (nessuna elusione); `uinput` è sufficiente |
| Traiettorie del mouse «umane» (Bezier) | utile per anti-bot | irrilevante per un gamepad | **SCARTARE** | le levette hanno primitive proprie (LAN §4.1) |
| Ponte Windows→WSL2 via ZMQ | funzionante in teoria | non applicabile | **SCARTARE** | Ludus legge da chiaki-ng su Linux, memoria condivisa |
| Dashboard web FastAPI | UI vuota | inutile ora | **SCARTARE** | Ludus ha CLI + log JSONL; una UI viene dopo le misure |
| Kill switch, `max_session_hours`, pausa a bassa confidenza (`config.yaml`) | buon senso | sì | **ADATTARE** | verificare che ARCH §4 (sicurezza) e §12 abbiano tetto di durata sessione e pausa a confidenza bassa (vedi proposte) |
| Curiosity-driven exploration (docs storici) | idea RL nota (ICM/RND), mai implementata | no, serve RL online | **SCARTARE** | la PS5 non si resetta; l'esplorazione la guida l'agente a parole |
| Manifest con `training_phase`/ore osservate | semplice | sì | **ADATTARE** | campi analoghi nel `registry.jsonl` per gioco (stato bozza→promosso già c'è) |

## Ricerca e tutorial importati

**Risultato netto: non esistono tutorial YouTube nel repo.** Ho cercato `youtu`, `youtube`, `tutorial`,
`video` e ogni URL in tutti i commit di tutti i rami (incl. file cancellati e docs storici). Le sole occorrenze
di «YouTube» sono nei *piani* di addestramento («guarda i video dei pro su YouTube», `AEGIS_MAMBA_ARCHITECTURE.md:102`;
`critical_analysis.md.resolved:114`), senza alcun link o titolo. L'unico «tutorial» è un tipo di contenuto
(`type="tutorial"` in `hyper_agent_final.md:230`) dell'ingestione guide. **Non importo nulla di inventato:
se il proprietario ricorda video specifici, vanno forniti da lui.** Nessuna ricerca web «fatta»: la
bibliografia è di 5 voci in `AEGIS_MAMBA_ARCHITECTURE.md` righe 356-360 più 4 paper e 3 repo in `hyper_agent_final.md` (Appendice B).

### Link presenti nel repo (verificati)

| Fonte | Link/riferimento | Cosa insegna | Già in Ludus? |
|---|---|---|---|
| AEGIS riga 356 | https://github.com/NVlabs/MambaVision | MambaVision (CVPR 2025), backbone ibrido Mamba-Transformer per la visione | no, e scartato |
| AEGIS riga 357 | https://huggingface.co/Zyphra/Zamba-7B-v1 | scheda modello Zamba 7B (nota: citato come «Zamba2 Technical Report», ma il link è Zamba **v1**; Zamba2 ha pagine diverse) | no, scartato |
| AEGIS riga 358 | https://arxiv.org/abs/2406.05427 | verificato: *Decision Mamba: A Multi-Grained State Space Model with Self-Evolution Regularization for Offline RL* (Lv, Deng, Chen, Wang, Nie) | no, scartato |
| AEGIS riga 359 | https://arxiv.org/abs/2506.07339 | verificato: *Real-Time Execution of Action Chunking Flow Policies* (Black, Galliker, Levine) — esecuzione asincrona di chunk d'azione senza pause tra un chunk e l'altro | **assente da R1-R5**: concetto affine al mixer a tracce di §4; vedi proposta 5 |
| AEGIS riga 360 | https://arxiv.org/abs/2312.00752 | Mamba: modellazione di sequenze a tempo lineare (Gu, Dao) | no, irrilevante su CPU |
| `cloud_training/README.md:193` | https://huggingface.co/openbmb/MiniCPM-o-2_6 | VLM 8B multimodale scelto per il fine-tuning | no, scartato |
| `cloud_training/README.md:192` | https://huggingface.co/settings/tokens | pagina dei token HF (non una fonte) | — |
| `hyper_agent_final.md` App. B (storico, commit `eb40b00`) | titoli senza URL: *Lumine* (2025), *DreamerV3* (2023), *LoRA* (2021), *AlphaGo Zero* (2017); repo Qwen2-VL, ONNX Runtime, FAISS | contesto generale | **Lumine sì** (R1 §2.3), il resto no |

Il repo non aggiunge quindi nulla che Ludus non abbia già in R1-R5, tranne il pointer a *Real-Time Execution of Action
Chunking* (arXiv 2506.07339), che R1-R5 non citano (verificato con `rg`).

## Specializzazione per gioco

**Come era pensata (docs storici `hyper_agent_final.md` §5.1 e `engine.py`):** un «modulo» per gioco, cartella
`modules/<gioco>/` con `manifest.json` (id, versione, fase `bootstrap`, ore osservate/autonome), `adapters/` (un LoRA
per personaggio/compito), `detectors/` (ONNX per barre HP, indicatori), `world_model/`, `memory/` (episodica FAISS +
grafo semantico + buffer di rehearsal), `strategist/` (database team, ottimizzatore build, rotazioni), `recordings/`.
Ciclo: bootstrap di 2 h di imitazione del proprietario → esplorazione → specializzazione. `CoreEngine.create_new_game_module`
crea la cartella e `spawn_micro_network` genera reti vuote. **Nulla di tutto ciò è stato popolato**; il solo modulo (HSR)
è un manifesto con liste vuote.

**Mappatura su Ludus** (`workspace/games/<id>/`, ARCH §9):

| Concetto Hyper-Agent | Equivalente Ludus | Differenza voluta |
|---|---|---|
| `manifest.json` (fase, ore) | riga in `workspace/registry.jsonl` + `notes.md` | stato per artefatto, non per gioco; aggiungere solo ore di gioco registrate |
| `detectors/*.onnx` | `models/` (puntatori) + `screens/` (template, hash, ROI) | **prima** template/OCR; ONNX solo se non bastano (cascata §5.2) |
| `adapters/` LoRA per personaggio | `skills/*.py` + `macros/` (+ profilo di squadra) | niente LoRA del cervello; l'LLM è generale, la specializzazione è dati/codice |
| `world_model/`, `memory/` FAISS | `notes.md` + playbook nel prefisso (F3.2) | contesto minimo; recupero per divulgazione progressiva |
| `strategist/` (team, rotazioni) | `skills/` di calcolo (solver, tabelle) + `knowledge/` | codice che l'LLM chiama, testato e versionato |
| `reflexes/<gioco>.pt` | `triggers/*.json` (contratto §6) | regole dichiarative provabili su clip, non pesi opachi |
| `recordings/` | sessioni `rec` (LeRobot) fuori da git | stesso concetto |
| bootstrap 2 h di imitazione | dimostrazioni del proprietario col DualSense (F5) | già in ARCH §10-§11 |

**Cosa manca a `games/<id>/` rispetto all'idea:** una cartella `knowledge/` (tabelle di dominio: elementi/debolezze, formule
di danno, ordine dei turni) separata da `notes.md` (che sono osservazioni dell'agente) e un profilo di **squadra/build**
(`teams/*.json`) per giochi con personaggi. Non servono altri tipi di artefatto: bastano due sottocartelle.

## Honkai: Star Rail

Specifico di HSR nel repo (da `main` e da `origin/master:hsr_builder/`):

| Elemento | Dove | Contenuto | Riusabile in Ludus? |
|---|---|---|---|
| Formula del danno e bonus set | `symbolic_solver.py:60-85` | `ATK × moltiplicatore × (1 + CRIT) × DEF × RES × (1 + bonus)`; due set | **parzialmente**: la struttura è la nota formula pubblica, ma non verificata contro dati del gioco; validare prima di fidarsi |
| Regioni UI `HSRRegions` | `hsr_builder/vision/screen_capture.py` | ROI in pixel a **1920×1080 PC** (tasto TP, pannello reliquie, `BATTLE_AUTO_BUTTON`, `BATTLE_END_INDICATOR`) | **no**: coordinate stimate («andranno calibrate»), per interfaccia mouse; su PS5 l'interfaccia mostra icone-tasto del pad e cambia layout |
| Posizioni click `HSRPositions` | `hsr_builder/input/controller.py` | click assoluti per menu, reliquie, Calyx, auto-battle, 2×velocità | **no** (mouse), ma indica quali funzioni esistono: Auto, 2× velocità, ripeti sfida |
| Valutatore reliquie | `hsr_builder/game/relic_evaluator.py` | punteggio 40 % main stat + 40 % substat + 20 % roll, soglie S-F, lock/discard | **idea sì, codice no**: gestione inventario è fuori scope della Fase 3 |
| OCR in italiano | `hsr_builder/vision/ocr.py` | EasyOCR, nomi stat in italiano | **no**: RapidOCR ONNX su CPU (ARCH §5.2); la lingua del gioco va decisa col proprietario |
| Profilo personaggio | `configs/characters/seele.yaml` | stat target, set, main stat per slot, priorità substat (nomi italiani) | **come esempio di formato** di `knowledge/`/`teams/` |
| Logica di combattimento a turni | — | **assente**: nessuna euristica di battaglia, nessun riconoscimento dei turni; il motore chiama `BATTLE_AUTO` e basta | nulla da riusare |
| Schermate | — | nessuna libreria di schermate, nessun hash/template reale | nulla da riusare |

**Conclusione:** per il «combattimento a turni» richiesto dalla macrofase 3 il repo non fornisce niente. L'unica indicazione
pratica è che HSR ha una modalità **Auto** e un'accelerazione **2×** (il codice le tocca). Ipotesi da verificare sulla
PS5: delegare il grosso del combattimento a Auto e far intervenire l'agente solo per scelte (bersaglio, abilità, ultimate)
e per riconoscere «battaglia finita». Il resto della conoscenza di HSR (debolezze, ordine dei turni) va raccolto da zero.

## Cosa manca a Ludus

Priorità: A = prima di Cancello 3, B = prima di Fase 5-6, C = quando serve.

| # | Idea | Cosa fare | Dove toccare | Pri. |
|---|---|---|---|---|
| 1 | **Cartella `knowledge/` per gioco** (tabelle di dominio) accanto a `notes.md`, con formato fisso (JSON/YAML) e fonte dichiarata | aggiungere `knowledge/` e `teams/` all'albero di `games/<id>/`; la scheda sorgente (guida, patch) è un campo | ARCH §9 (albero `workspace/`), ROADMAP F3.2 | A |
| 2 | **Seed della conoscenza fatto offline** da un agente di sviluppo con accesso web (guide, wiki, patch notes) e non dal DeepSeek a runtime, per ridurre token e allucinazioni; l'agente runtime legge solo il risultato compresso | nuova voce: «seed del gioco» prima del primo avvio, con verifica a campione sul video | ROADMAP F3.2 (aggiungere sottovoce), WORKFLOW-AGENTI | A |
| 3 | **Skill di calcolo** (danno atteso, ordine dei turni, confronto abilità) come `skills/*.py` con test su casi noti, chiamate dall'LLM invece di far «ragionare» il modello a mente | prevedere nel contratto delle skill un tipo «calcolo puro» senza accesso al pad | ARCH §7/§9, ROADMAP F3.12 (set di prova con calcoli) | B |
| 4 | **Delegare ai meccanismi del gioco** (Auto-battle, 2× velocità, salto dialoghi, ripeti) prima di costruire logica di combattimento: censire per gioco le funzioni native che tolgono lavoro e verificare che sulla PS5 esistano | voce di ricognizione in `notes.md`; test «battaglia vinta con Auto + 1 intervento» | ROADMAP F3 (criterio del cancello «combattimento a turni ≥ 80 %»), VISIONE «Giochi» | A |
| 5 | **Esecuzione asincrona di chunk** (arXiv 2506.07339): il mixer a 125 Hz deve potere accodare il chunk successivo mentre il precedente è in corso, senza pause né salti | controllare che il contratto del mixer a tracce lo preveda esplicitamente; test di continuità sulle forme d'onda | ARCH §4.1 e §4 (mixer), ROADMAP F3.5 | B |
| 6 | **Rehearsal e regressione dei micromodelli**: ogni riaddestramento mescola una quota fissa di dati vecchi e si confronta con un set congelato prima della promozione | campo `rehearsal_ratio` e `golden_eval` in `spec.yaml`; criterio «non peggiora il set storico» | ARCH §11, ROADMAP F5 | B |
| 7 | **Teacher→student dichiarato**: etichettare frame registrati con Jev/DeepSeek (con soglia di confidenza e controllo a campione) e addestrare lo student ONNX; mai su etichette finte | tipo di job `distill` in `forge`; costo token stimato per N frame | ARCH §11, ROADMAP F5/F6 | B |
| 8 | **Limiti di sessione**: durata massima, pausa automatica a bassa confidenza, arresto d'emergenza dal proprietario (tasto/CLI) | verificare che ARCH §4 e §12 li prevedano come impostazioni; se mancano, aggiungerli | ARCH §4 (sicurezza), §12 | A |
| 9 | **Filtro idle/jitter e ritaglio di «golden clips»** dalle registrazioni prima di costruire dataset | passo di `rec`→`forge`; riduce lo spazio disco e il tempo CPU | ARCH §10-§11 | C |
| 10 | **Opzione cloud a consumo** per un lavoro di addestramento una tantum (non il percorso quotidiano): decisione esplicita del proprietario, con tetto di spesa; la VISIONE oggi la esclude | domanda aperta, non un compito | VISIONE §7, ROADMAP «Domande aperte» | C |
| 11 | **Lezione di processo**: Hyper-Agent ha prodotto ~10k righe senza una sola misura. Mantenere il vincolo che nessun componente entri finché la sua misura di uscita (Fase 0) non è registrata | nessun cambiamento; è già filosofia 9 | VISIONE principio 9 | — |

Non importare: dashboard, ponti Windows, Kmbox, qualunque modello Mamba/Zamba/MiniCPM, ChromaDB, i LoRA del cervello.

## Limiti di questa analisi

- Non ho eseguito il codice (dipendenze assenti) né riprodotto le stime di latenza o VRAM.
- Non ho letto riga per riga i 2k di `hyper_agent_final.md` storici: ho letto indice, §5 e Appendice B e cercato link/parole chiave su tutto.
- L'affermazione che la modalità Auto/2× di HSR esista su PS5 è un'ipotesi (dal codice PC); va verificata in Fase 3.
- Se i «tutorial YouTube» esistono altrove (note personali, cronologia del browser), vanno forniti: il repo non li contiene.
