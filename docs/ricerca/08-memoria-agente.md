# R8 — Memoria dell'agente: cammini, schermate, combinazioni di tasti

Domanda del proprietario (2026-11-01 sera): il sistema con cui DeepSeek annota e ricorda cammini, schermate e
combinazioni di tasti regge quando le scoperte crescono? Va letto da sessioni a contesto zero, deve restare veloce ed
economico. Qui: stato attuale (verificato sul codice e su `ludus-pc`), cosa fanno i progetti simili, giudizio, proposta.

## 1. Cosa c'è oggi (2026-11-01, commit 31d0401)

| Deposito | Dove | Cosa | Come rientra nell'agente |
|---|---|---|---|
| Grafo `nav.json` | `harness/src/ludus/nav.py`, `~/ludus-workspace/ps5/nav.json` | archi schermata→LAN→schermata con contatori ok/ko (80 archi su ludus-pc) | non nel prompt; solo `goto` (strumento dell'agente da 31d0401) |
| Percorsi `done(route=…)` | `agent.py` `_save_route`/`_routes`, `ps5/nav/*.md` nel registry | testo «Home → Impostazioni → Sistema → …» (4 percorsi su ludus-pc) | tutti nel prompt di sistema, al più 20 × 300 caratteri, i più recenti |
| Note | `tool_note`, `notes.md` nella cartella del compito | testo libero per sezione | solo se si riprende *lo stesso* compito, ultimi 16 000 caratteri |
| Macro e trigger | `registry.py`, `ps5/macros/` | LAN senza X, ciclo draft→tested→promoted | le promosse nel prompt (oggi 0) |
| Schermate di ludusd | `ludus-sense/src/screens.rs`, fixture + `TextRule` | dHash e regole sul titolo | la `scr=` dell'osservazione |

Difetti verificati:
1. **Auto-certificazione**: `_save_route` segna il percorso `tested/pass` sulla parola dell'agente (`done(success)`),
   senza la verifica indipendente che il corridore fa con `expect_text`. Un percorso sbagliato entra nel prompt come
   «riuscito».
2. **Dati mescolati ai cammini**: un percorso salvato contiene «Spazio libero: 84,31 GB»: un dato che invecchia,
   presentato come procedura.
3. **Niente scelta per pertinenza**: tutti i percorsi (fino a 20) vanno nel prompt qualunque sia l'obiettivo; oltre i
   20 i più vecchi spariscono anche se sono gli unici utili. Le note non passano da un compito all'altro.
4. **Tre depositi scollegati** (archi, testo, note) senza precedenza; `nav_trial.seed` riscrive a ogni corsa gli archi
   provati a mano sopra quelli imparati.
5. **Nessuna invalidazione**: dopo un aggiornamento della PS5 un percorso rotto resta «tested» per sempre (nessun
   contatore di fallimenti sui percorsi, nessuna versione del software di sistema).
6. **Il cancello si contamina**: le corse del cancello 2 salvano nello stesso workspace (`ps5/nav/` ha già i percorsi di
   c02 e c05): dalla corsa successiva quei compiti non sono più «mai visti».

## 2. Cosa fanno i progetti simili

- **AutoDroid** (MobiCom 2024): esplora l'app senza compito, costruisce il grafo delle transizioni dell'interfaccia
  e un LLM ne ricava una tabella «funzione dell'interfaccia → cammino» che entra nel prompt quando serve. 71 % di
  successo con GPT-4 su 158 compiti. Il nostro `nav.json` è la metà grezza; manca la tabella descritta a parole.
- **AppAgentX** (2025): memoria come grafo di pagine ed elementi; le sequenze ripetute diventano **scorciatoie**
  eseguibili come un'azione sola; se la scorciatoia non vale, si torna alle azioni di base. Meno tempo e più successo
  di AppAgent. È il ruolo che `goto` può avere per i percorsi promossi.
- **Agent Workflow Memory** (ICML 2025): dai compiti riusciti si estraggono *routine di sottocompiti* (descrizione +
  passi, con segnaposti) e si danno all'agente **solo quelle pertinenti**: +24,6 % e +51,1 % relativi su Mind2Web e
  WebArena, meno passi. La lezione: sottocompiti riusabili, non trascrizioni dei compiti interi.
- **Mobile-Agent-E** (NeurIPS 2025): memoria lunga a due tipi, **Tips** (lezioni generali) e **Shortcuts** (sequenze
  eseguibili), aggiornate da un riflettore dopo ogni compito; il guadagno cresce lungo i compiti in serie. Rischio
  dichiarato: una scorciatoia eseguita su uno stato percepito male.
- **MAGNET** (2026): i flussi descritti solo a testo sono fragili ai cambi visivi; servono ancore sull'aspetto degli
  elementi. Per noi le ancore sono il testo letto dall'OCR (decisione del proprietario: testo visibile, non coordinate).
- **Cradle** (ICML 2025, RDR2 e altri giochi): moduli separati per memoria, riflessione e cura delle abilità; le
  abilità si generano e si aggiornano per compito.
- **Voyager**: libreria di abilità cercata per somiglianza della descrizione; le guide pratiche avvertono che la sola
  ricerca vettoriale peggiora oltre qualche centinaio di voci: servono etichette e deduplica in scrittura.
- **Memorie che invecchiano** (benchmark STALE, 2026): gli agenti quasi mai si accorgono da soli che un ricordo è
  scaduto (3,3 % delle voci vecchie segnalate). L'invalidazione va resa **meccanica** (contatori, versione), non
  affidata all'LLM.

## 3. Giudizio

Per la scala di oggi (4 percorsi, 80 archi) il sistema **basta**. Il formato a testo visibile è quello giusto e
coincide con quello che usano AutoDroid e AWM. **Non regge la crescita** che il proprietario prevede:
- il prompt cresce con tutto ciò che si scopre, invece che con ciò che serve al compito;
- cancella in silenzio oltre 20 voci;
- non distingue procedure, dati e lezioni;
- certifica da sé i percorsi e non si accorge quando si rompono.

I difetti 1 e 6 falsano già oggi le misure del cancello. Non serve una dipendenza nuova (database a grafo o
vettoriale): con poche centinaia di voci in italiano bastano file di testo nel workspace git, un indice compatto e una
ricerca per parole.

## 4. Proposta: un'unica «mappa della PS5» nel workspace

Un solo deposito, `workspace/ps5/mappa/`, a voci piccole in Markdown con un'intestazione (stessa vita del registry:
draft → tested → promoted → retired). Quattro tipi, come nella letteratura:

| Tipo | Contenuto | Chi lo scrive | Esempio |
|---|---|---|---|
| `schermata` | titolo, voci visibili in ordine, uscite note («Sistema» → schermata …) | **ludusd/harness da soli**, dall'OCR a ogni schermata nuova (costo LLM zero) | `impostazioni_sistema.md` |
| `percorso` | sottocompito con segnaposto, passi col testo visibile, eventuale arco per `goto` | l'agente con `done(route)`, **tested solo dopo la verifica del giudizio** | «apri la pagina `<voce>` delle Impostazioni» |
| `lezione` | regola generale breve con l'evidenza | l'agente (`note` in sezione `lezioni`), deduplicata | «sulla barra in alto della home LT/RT spostano il fuoco fra le icone» |
| `fatto` | dato letto con **data** e versione del sistema | l'agente | «spazio libero 84,31 GB (2026-10-31)» |

Ogni voce porta `ok`, `ko`, `ultimo_ok` e la `versione` del software della PS5 in cui è stata provata.

**Lettura (contesto zero, prompt stabile per la cache):**
- nel prompt di sistema va solo un **indice**, una riga di circa 15 token per voce promossa (id + descrizione), ordinato
  per id: resta uguale fra i turni e fra le corse finché la mappa non cambia;
- uno strumento `ricorda(query)` restituisce le 3-5 voci più pertinenti per parole chiave (BM25 su titolo, descrizione
  ed etichette). Facoltativo il riordino con System One `score`, che è gratis;
- `goto` resta l'esecuzione diretta dei percorsi che sono pura navigazione (le «scorciatoie» di AppAgentX).

Al primo turno l'harness mette nel messaggio iniziale l'esito di `ricorda(obiettivo)`. Così l'agente parte già con le
2-3 voci giuste senza spendere un turno, come la selezione per pertinenza di AWM.

**Manutenzione meccanica (niente LLM a ogni turno):**
- **in scrittura**: deduplica per id normalizzato e per testo quasi uguale; un percorso nuovo con lo stesso
  sottocompito diventa la versione successiva, non una voce in più;
- **verifica**: `tested` solo se il giudizio indipendente del corridore o `expect_text` conferma. Il `done` dell'agente
  da solo lascia la voce `draft`, visibile come «da provare»;
- **invalidazione**: un percorso o arco che fallisce 2 volte di fila esce dall'indice come «da riverificare» (non si
  cancella: regola 1). Quando cambia la versione del software della PS5 (letta da c02), tutte le voci passano a «da
  riverificare» e tornano promosse al primo uso riuscito;
- **consolidamento** dopo ogni corsa (una chiamata DeepSeek corta, ~0,001 $): unisce le lezioni ripetute e trasforma
  i percorsi ripetuti in sottocompiti con segnaposto (il passo «induzione» di AWM). È facoltativo: si misura prima di
  tenerlo.

**Cancello e regressione:** le corse di misura usano una copia del workspace (`LUDUS_WORKSPACE` temporaneo, preso
dallo stato prima della corsa) e non scrivono in quello vero, altrimenti i compiti «mai visti» smettono di esserlo.

## 5. Ordine consigliato, ognuno con la sua misura

1. **Subito, piccolo**: workspace isolato nelle corse del cancello (difetto 6) e percorsi `draft` finché il giudizio
   non li conferma (difetto 1). Test sulle fixture.
2. Separare i `fatti` datati dai percorsi e le lezioni dalle note del compito (le note oggi restano nella cartella
   del compito).
3. Schermate scritte da sole dall'OCR (`schermata`), unite agli archi di `nav.json`: è la tabella di AutoDroid, senza
   costo LLM.
4. Indice nel prompt + `ricorda(query)` + iniezione al primo turno; i 20 percorsi interi escono dal prompt.
5. Invalidazione per contatori e versione della PS5.
6. Consolidamento dopo la corsa, solo se la misura lo giustifica.

**Misura** (come Mobile-Agent-E, compiti in serie): una famiglia di compiti nuovi corsa due volte, a mappa vuota e a
mappa piena. Si confrontano turni, costo e successo, e i token del prompt di sistema al crescere delle voci (obiettivo:
costanti a parità di compito). I numeri vanno in `docs/MISURE.md`.

## Fonti

- AutoDroid: https://arxiv.org/html/2308.15272v4
- AppAgentX: https://arxiv.org/abs/2503.02268
- Agent Workflow Memory: https://proceedings.mlr.press/v267/wang25bx.html
- Mobile-Agent-E: https://arxiv.org/pdf/2501.11733
- MAGNET: https://arxiv.org/html/2601.19199v1
- Cradle: https://baai-agents.github.io/Cradle
- Voyager (sintesi secondaria): https://agentwiki.org/voyager
- STALE (sintesi secondaria): https://www.emergentmind.com/topics/stale.md
- Chain-of-Memory: https://arxiv.org/abs/2506.18158

## 6. Modelli che imparano da soli e architettura scelta (2026-11-01, richiesta del proprietario)

Vincoli: costo simile a DeepSeek V4.1 Flash, esecuzione su `ludus-pc`. `ludus-pc` ha un Ryzen 5 PRO 2400G (8 thread), 14 GB
di RAM, una GPU integrata Vega senza CUDA e il 67 % di disco usato. È stato misurato il 2026-11-01. Il criterio è
che cosa impara senza addestramento specifico e quanto costa per ogni scrittura e ogni lettura.

| Candidato | Cosa fa | Verdetto per Ludus |
|---|---|---|
| **NVIDIA Kumo Relational / Tabular** | modello di base pre-addestrato una volta; impara il compito *nel contesto* (fino a 10 000 esempi), senza addestrare pesi; batte XGBoost su 41 compiti relazionali | **scartato**: chiede GPU NVIDIA Ampere o superiori (L4, A10G, H100), su `ludus-pc` non gira; il servizio NIM è a pagamento; il problema (tabelle, previsioni) non è il nostro (procedure di navigazione). **Se ne adotta il principio**: niente addestramento, la conoscenza è contesto scelto bene |
| TabPFN v2 / TabICL | apprendimento nel contesto su tabelle piccole | scartato: ~15 s su CPU per 455 righe (0,06 s con un solo stimatore). Per l'affidabilità di un arco bastano i contatori con una media bayesiana |
| Titans, Nested Learning, test-time training | memoria nei pesi aggiornata durante l'inferenza | scartato: servono i pesi del modello (DeepSeek è un'API); un LLM locale sul 2400G è troppo lento per il ciclo dell'agente |
| Mem0, Zep/Graphiti, Letta | servizi di memoria generici | scartati: una chiamata LLM per ogni scrittura, servizi in più (Neo4j), punteggi di benchmark contestati fra i produttori (Mem0 94 % secondo Mem0, 49 % secondo terzi); il nostro dominio è già strutturato (schermate e archi) |
| Database vettoriale + embedding | ricerca semantica | rimandato: sotto ~1000 voci in italiano basta BM25. Un embedding ONNX su CPU (onnxruntime 1.31 c'è già su ludus-pc) si aggiunge **solo se** la misura del richiamo di BM25 non basta (voce M8) |

**Architettura scelta (tutto locale, nessuna dipendenza nuova):**
1. **Verità**: voci in Markdown con un'intestazione JSON nel workspace git (`ps5/mappa/<tipo>/`, `games/<id>/mappa/`).
   Il ciclo di vita e i contatori stanno nel registry (§9 di ARCHITETTURA, esteso).
2. **Indice derivato**: SQLite FTS5 con BM25 (`sqlite3` della libreria standard, FTS5 verificato su ludus-pc, SQLite
   3.53.1), ricostruibile dai file. È una cache, mai la verità.
3. **Affidabilità**: media di Beta(ok+1, ko+1) per voce e per arco, più la versione della PS5. La «decadenza» è
   meccanica, senza LLM.
4. **Esecuzione**: i percorsi di sola navigazione diventano archi di `goto` (scorciatoie, AppAgentX).
5. **Scrittura automatica a costo zero**: le schermate nuove le scrive l'harness con l'OCR. L'LLM scrive solo
   percorsi, lezioni e fatti.
6. **Consolidamento** dopo la corsa con DeepSeek Flash (≤ 0,002 $), da misurare prima di tenerlo.
7. **Imparare senza LLM** resta compito dei micromodelli di `forge` (ARCHITETTURA §11) per la percezione e il
   gioco. La mappa è la parte simbolica.

Fonti aggiunte: Kumo Relational https://huggingface.co/blog/nvidia/kumo-relational · scheda Kumo Tabular
https://build.nvidia.com/nvidia/kumo-tabular/modelcard · Titans https://arxiv.org/pdf/2501.00663 · Nested Learning
https://arxiv.org/pdf/2512.24695 · TabICL https://arxiv.org/pdf/2502.05564 · confronto Mem0/Zep
https://vectorize.io/articles/mem0-vs-zep
