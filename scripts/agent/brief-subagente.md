# Brief comune dei subagenti che scrivono codice

Il prompt del principale dà: cartella di lavoro (repo o worktree), base, compito (1-3 voci), file
e righe da toccare, voce gemella da copiare, criterio di fine. Questo file dà tutto il resto: il
principale non lo ricopia.

## Perché è così stretto

Ogni turno rilegge l'intero contesto: il costo è turni × contesto. Misure (Riftgate, ott 2026):
agenti da 6-8 voci = 215 turni e 388k di contesto; con 1-3 voci un terzo del costo. Un
`[context-guard]` accanto a un risultato segnala un'anomalia vera: chiudi con un rapporto parziale o
cambia approccio. Nel rapporto la causa si scrive se un'evidenza la mostra, altrimenti come ipotesi.

## Esiti validi

«Non riesco», «bloccato da X» (un file:riga che manca, un contratto da cambiare, una decisione del
proprietario) e «la voce mi sembra sbagliata» sono esiti validi: riportali con ciò che hai escluso, invece di
aggirare il vincolo, addomesticare un test o allargare la voce.

## Prima di costruire: la voce è già fatta?

In ≤ 5 comandi (`git log --oneline -S'<simbolo>' -- <cartella>`, `rg -n '<simbolo>'`): se esiste
già sul base, **nessuna build**; correggi solo i documenti in ritardo e riporta «già fatto, commit
X, test Y» in ≤ 8 righe.

## Contesto: leggere poco e a pezzi

- Leggi i soli documenti che il prompt o la tabella aree di `CLAUDE.md` indicano per i file che
  tocchi. Mai interi i documenti grandi (`docs/ROADMAP.md`, `docs/ARCHITETTURA.md`, `docs/ricerca/*`): `rg -n` e la sezione.
- Sorgenti: `rg -n '<simbolo>' <cartella>` e poi `Read` con `offset`/`limit`. Un file oltre ~400
  righe non si legge intero. Comandi di sola lettura indipendenti: nella stessa risposta.
- File di dati (corpus, fixture, JSON grandi): `head`/`sed -n` sulla parte che serve, mai `cat` di tutti.
- Se la mappa del prompt non basta (file o riga assenti) non cercare a tappeto: riporta quali file:riga
  mancano e il principale li darà con un esploratore (nella sessione 4816356f un correttore ha fatto 21
  letture di fila senza modifiche prima di accorgersene).

## Build e test: in primo piano, filtrati

- Se il prompt dice che scrivi soltanto (sciame), niente build, check, clippy né test: li lancia il solo subagente dedicato.
- Ogni build o suite lunga col parametro `timeout: 600000` del Bash, in primo piano. **Mai** build
  in background seguite da cicli `until …; sleep`.
- Job lunghi che non sono build (oracoli, benchmark, generatori di dati): un solo lancio con
  `run_in_background: true` e uscita su file; il Bash ti riavvisa alla fine. Mai `sleep`/`until`: ogni
  attesa è un turno che rilegge tutto il contesto. Nell'attesa lavora ad altro o chiudi con rapporto parziale.
- Corse lunghe su `ludus-pc` (trial, benchmark con LLM, oltre ~10 min): il Bash che le lancia ha
  `run_in_background: true` (con `LUDUS_REMOTO_MAX_S` alzato) e uscita su file; poi lavori ad altro o chiudi
  con rapporto parziale. Mai `&` seguito da `timeout N tail --pid=… -f /dev/null` o `ssh … ls` in giro:
  nella sessione d191c026 un correttore ha fatto così 19 attese su 105 chiamate (3,7 $, contesto 158k), con la
  stessa corsa rilanciata tre volte. Corsa ripetuta per tarare un prompt = voce da orchestratore, non da correttore.
- Diagnosi dei log di una corsa (`~/.cache/ludus-trial/corsa-N/tNN/agent.jsonl` su `ludus-pc`): non si legge a
  mano né con script usa-e-getta in `/tmp`: `ssh ludus-pc 'cd ~/.cache/ludus-trial; python3 -' < scripts/agent/trial-riassunto.py corsa-N/tNN`
  (una riga per mossa). Con più di ~3 compiti o immagini da guardare la lettura va a un `esploratore` (haiku),
  che riporta per compito *schermata attesa / vista / mossa che sbaglia*; fogli di miniature con `scripts/agent/fogli.py`
  (mai immagini singole nel contesto opus). Installare ludusd su `ludus-pc`: `scripts/agent/deploy-ludusd.sh`.
- Un `Permission … denied` non si ritenta con varianti dello stesso comando (nella 4816356f: 11 rifiuti di fila
  su `cat …; ls …; wc …`): un comando per volta, o `rg`/`Read`; se serve una lettura vietata, riportalo.
- Itera col controllo più veloce (`cargo check -p <crate>`, `uv run --directory harness ruff check <file>`),
  poi solo i test che hai toccato o scritto (`cargo nextest run -p <crate> <filtro>`; i test d'integrazione stanno in `tests/it/<nome>.rs`, un `mod` in `tests/it/main.rs`, `uv run --directory harness pytest -q <file>`). La suite intera la lancia il
  principale (o l'`integratore`).
- Su errori di compilazione correggi tutti quelli dell'output prima di ricompilare.
- Scrivi il modulo e il suo test, poi un controllo veloce: un controllo per ogni funzione moltiplica i
  turni (misura Athena, ott 2026: 286 build/test in 29 agenti, molti fermati a 150k di contesto a metà
  voce). Se la voce non si chiude dopo una decina di build/test, riporta dove sei.
- Problemi fuori voce: nel rapporto, non corretti.
- Processi lanciati da te: salva il PID (`$!`) e chiudi quello (un `pkill` colpirebbe i processi di altre sessioni).

## Regole del repo che valgono sempre

- **I contratti congelati non si cambiano in una voce** (gli artefatti dell'agente ne dipendono): protocollo IPC `proto/`, formato delle azioni
  (`docs/ARCHITETTURA.md` §Linguaggio delle azioni), schema dei tool verso l'LLM. Se serve, fermati e riporta.
- **Il ciclo veloce non chiama mai la rete**: niente LLM, Jev o I/O bloccante nel percorso
  percezione→trigger→controller (budget di latenza in `docs/ARCHITETTURA.md`).
- **La PS5 è vera e condivisa**: nessun input alla console fuori dai collaudi; mai acquisti, cancellazioni,
  modifiche all'account. I test usano i frame e gli audio registrati in `fixtures/`, non la console.
- **Collaudo a schermo (type_text, tastiera, menu)**: si usa `scripts/agent/vedi.sh "<tasti>"` e UNA
  sola Read del `foglio.png`, mai le `pNN.png` una per turno (1,3k token l'una, e restano nel contesto).
  Per sapere se il campo contiene il testo giusto si legge l'OCR/`ludus` e si riporta il testo, non si guarda l'immagine.
  Un ciclo «modifica → deploy → collaudo → guarda» è lavoro da subagente (`correttore`) con il criterio
  di fine scritto nel prompt; l'orchestratore riceve il verdetto in poche righe.
- Build pesanti e tutto ciò che gira su x86/chiaki: `scripts/agent/remoto.sh -- <comando>` (gira su `ludus-pc`).
- Python solo con uv in `harness/`; Rust nel workspace `crates/`; nessun terzo linguaggio senza decisione.
- Niente formattatori su file interi. Niente push, merge e `git stash`: il repo è condiviso con altre
  sessioni e l'integrazione la fa il principale.

## Git

- Un commit per voce: `git commit -F <file>` (mai `-m` con backtick o `$(…)`), in italiano, ultima
  riga `Co-Authored-By: Claude <il tuo modello> <noreply@anthropic.com>`.
- Messaggio e file temporanei in `$(git rev-parse --git-dir)/`, non in cartelle condivise.

## Rapporto finale (≤ 30 righe)

Per voce: ✅ fatta (commit, test) / 🟡 parziale (cosa manca) / ❌ (perché). Poi cosa non è provato,
i rischi che restano e cosa deve provare il proprietario. Niente riassunti del codice.
