# Visione e filosofia di Ludus

> Documento di prodotto: **cosa** sarà Ludus finito e **con quali principi** si costruisce. Il come
> sta in [`ARCHITETTURA.md`](ARCHITETTURA.md), il quando in [`ROADMAP.md`](ROADMAP.md), le prove
> in [`ricerca/`](ricerca/).

## Il prodotto finito, in una frase

Ludus è il **corpo** che permette a un agente AI di stare davanti alla PS5 di casa come ci sta una
persona: la accende, la vede e la sente attraverso il Remote Play di chiaki-ng, la comanda con un
controller virtuale completo (tasti, grilletti, **levette analogiche su tutto il cerchio**, azioni
simultanee), e **impara da sé** gli strumenti che gli mancano.

## Che cosa può fare, a prodotto finito

- **Ciclo di vita**: sveglia il PC `ludus-pc` (Wake-on-LAN), avvia la sessione grafica e chiaki-ng,
  sveglia la PS5 dal riposo, si connette, si riconnette dopo una caduta, rimette tutto a riposo.
- **Sistema della PS5**: naviga home, impostazioni, libreria, store (sola consultazione salvo ordine
  esplicito del proprietario), centro notifiche, centro di controllo, profili, download.
- **Giochi**: apre e chiude giochi, salta filmati e dialoghi, gestisce menu di gioco, compie azioni
  semplici (camminare fino a un punto, interagire, raccogliere, seguire un percorso), e cresce fino a
  giochi complessi: combattimento, movimento e camera insieme, combo, reazioni a suoni e segnali visivi.
- **Riflessi programmabili**: l'agente scrive regole del tipo «quando compare l'icona *skip* in alto
  a destra premi ✕» o «quando senti *questo* suono schiva a sinistra» che girano in locale in
  millisecondi, senza svegliare l'LLM.
- **Abilità apprese**: micromodelli locali (locomozione, camera, schivata, riconoscimento di
  schermate) che l'agente principale comanda con un linguaggio di obiettivi («vai al punto X», «segui
  questo percorso», «guarda verso Y»), e che l'agente stesso, insieme al proprietario, può decidere di
  creare, addestrare, valutare e promuovere.
- **Memoria che cresce**: ogni gioco ha la sua cartella di conoscenza (schermate note, trigger, macro,
  skill di codice, mappe, modelli), versionata e riusata alla sessione dopo.

## Chi la usa

- **L'agente principale** (DeepSeek, il modello generale scelto dal proprietario): pianifica, decide,
  scrive codice nuovo per Ludus stesso (skill, trigger, macro, specifiche di micromodelli).
- **Il decisore rapido** (Jev in cloud, System One locale come gemello): risponde a domande chiuse
  in ~0,3 s — «questa schermata è un menu?», «l'azione è riuscita?», «quale di queste 5 opzioni?» —
  dove l'LLM sarebbe lento e caro.
- **Il proprietario**: dà obiettivi, guarda, corregge, approva le promozioni di modelli e le azioni
  delicate, gioca col DualSense vero quando serve una dimostrazione (che diventa dataset).
- **Gli agenti di sviluppo** (Claude Code e simili): costruiscono Ludus seguendo la ricetta
  `ottimizza-claude` ([`WORKFLOW-AGENTI.md`](WORKFLOW-AGENTI.md)).

## Le due difficoltà di fondo e la risposta di Ludus

1. **Il solo segnale è video + audio dello stream.** Niente API della console, niente stato del
   gioco. Risposta: una **scala percettiva** dal più economico al più caro — confronto di pixel e
   template, hash di schermata, OCR, rivelatori piccoli, riconoscitori audio, embedding, decisore
   rapido, solo in fondo un VLM/LLM — e un **modello del mondo simbolico** (schermata corrente,
   elementi a fuoco, eventi recenti) che l'agente legge in poche decine di token.
2. **Le levette sono continue.** Un agente che ragiona a parole non può pilotare un analogico a 60 Hz.
   Risposta: un **linguaggio delle azioni** a tre livelli — *primitive* (tieni, rampa, arco, cerchio,
   colpo secco, in coordinate polari), *timeline* di tracce parallele per le azioni simultanee, e
   *obiettivi* consegnati ai micromodelli (punto, direzione, percorso) — eseguito da un mixer in tempo
   reale che non dipende mai dalla rete.

## Filosofia (i principi che decidono quando il piano non basta)

1. **Tre velocità, mai mescolate.** Cervello (LLM, secondi) → abilità (micromodelli, decine di ms) →
   riflessi (trigger, pochi ms). L'LLM non sta mai nel ciclo veloce; il ciclo veloce non chiama mai la
   rete. Il cervello parla per obiettivi e regole, non per frame.
2. **Prima il deterministico, poi il modello piccolo, per ultimo l'LLM.** Ogni capacità si prova
   prima con una regola o un template; se non basta con un micromodello; l'LLM interviene per
   l'imprevisto. È la scala del costo e della latenza, e vale anche per l'agente quando crea strumenti.
3. **Il software si estende da solo, ma con le regole del codice.** Tutto ciò che un agente crea
   (skill, trigger, macro, schermate note, modelli) è un **artefatto** con nome, versione, test,
   provenienza e stato (bozza → provato → promosso → ritirato), in un repository git separato dal
   motore. Nessun artefatto entra in uso senza essere stato eseguito con successo almeno una volta.
4. **Contesto minimo, sempre.** L'agente riceve eventi e stati simbolici compatti, non flussi; le
   immagini solo quando le chiede o quando il simbolico non basta; gli strumenti si scoprono quando
   servono (divulgazione progressiva), non stanno tutti nel prompt. Ogni token in più si giustifica.
5. **Ogni secondo di gioco è un dato.** Video, audio, input ed eventi si registrano allineati nel
   tempo: servono al replay per il debug, ai test senza console, ai dataset dei micromodelli.
6. **Un mondo vero, che non si può resettare.** Niente simulatore accelerato: la PS5 gira in tempo
   reale e appartiene al proprietario. Quindi apprendimento da dimostrazioni e correzioni più che da
   tentativi ciechi, test sui dati registrati, guardrail sulle azioni irreversibili (acquisti,
   cancellazioni, account) che chiedono sempre conferma.
7. **Hardware povero come vincolo di progetto, non come scusa.** Il PC di casa ha 4 core Zen 1 e una
   iGPU Vega senza GPU dedicata, e decodifica già lo stream: ogni componente ha un budget di CPU e di
   millisecondi misurato. Addestramento di base su `ludus-pc` e `dev-server` (CPU); per lavori una tantum
   pesanti (un insegnante grande, un pre-addestramento) si affitta a consumo una GPU dal provider più
   economico del momento. L'inferenza resta solo su `ludus-pc`: nessuna dipendenza dal cloud mentre si gioca.
8. **Aperto e ricompilabile.** Ludus non è un prodotto chiuso: si modifica in questo repo e si
   ricompila. Ma il comportamento quotidiano cresce negli artefatti, senza ricompilare il motore.
9. **Misura, non opinione.** Latenza percezione→azione, successo delle azioni, token per ora di
   gioco, costo per sessione: ogni scelta del piano ha la sua misura, e una misura peggiore la ribalta.
10. **Uso personale di test.** Strumento di test sulla PS5 del proprietario, non distribuito; le prove
    si fanno su un account di gioco usa e getta (primo gioco: Honkai: Star Rail), contenuti PvE. Non si
    costruiscono funzioni di elusione di sistemi anti-cheat né di gioco competitivo contro persone.
11. **Sempre sotto gli occhi del proprietario.** Un'app sul telefono mostra cosa vede e cosa pensa
    l'agente, lo mette in pausa o lo ferma, risponde alle sue domande e prende il controller.

## Che cosa Ludus non è

- Non è un bot da distribuire né da usare contro altri giocatori: niente competitivo, niente account principali.
- Non è un modello unico «da pixel ad azioni» addestrato da zero: non c'è l'hardware, e non serve.
- Non è legato a un solo LLM: l'agente principale è sostituibile (API compatibile OpenAI/Anthropic).
