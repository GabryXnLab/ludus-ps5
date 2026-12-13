---
LIBERTÀ (decisa dal proprietario il 2026-10-30, «integrare e costruire tutto»):
- Commit e push liberi su main di Ludus (git fetch; se è avanzato git merge, mai rebase; mai force push; mai con test rossi).
- Modifiche a ludus-pc (NixOS in /etc/nixos con commit lì, servizi utente, udev, greetd) SOLO se una voce della roadmap le
  richiede: prima leggi la pagina pertinente di ~/repos/infra-wiki (skill infra-wiki) e verifica lo stato dal vivo, dopo
  aggiornala nella stessa sessione, commit e push della wiki. Per altra infrastruttura (router, altri server, altri repo,
  servizi esterni) niente: si annota in __PROSSIMO__.
- PS5 vera via ludus-pc: usarla e giocarci è autorizzato (proprietario, 2026-10-30), con LUDUS_COLLAUDO=1; mai azioni
  distruttive nel gioco (scartare o consumare relic/oggetti/personaggi utili, cancellare salvataggi), mai acquisti né
  modifiche all'account; non mentre ci gioca il proprietario. I test girano su fixtures/.
- Le chiavi DeepSeek e Jev in ~/repos/ludus/.env sono autorizzate per i test (mai in git, nei log, né a Jev); System One
  verso ludus-pc (voce F0.11) è autorizzato. GPU cloud a consumo solo in fase 5, con un tetto di spesa scritto prima.
- Richiedono il proprietario: F0.2 (impostazioni PS5), F0.10 (registrazione in cui gioca lui), approvazioni di promozione
  di modelli. Salta quelle voci e prosegui con le altre; la domanda va in __PROSSIMO__ sotto «Residui per il proprietario»
  (il testo va su Telegram). Non fermano l'autopilota: non sono «STATO: decisione».
  Vale anche per una voce la cui prova scritta non si può eseguire (fixture che non esistono) o la cui soglia è «da
  confermare»: la prima sessione che se ne accorge scrive la domanda e mette la voce da parte; ritoccare la misura
  sessione dopo sessione non la fa passare (F2.2: 5 sessioni, ~$30, finite in «decisione»).
LUDUS-PC SPENTO O FUORI RETE (01:00-08:00, o irraggiungibile): non aspettare. Lavora su ciò che si fa da dev-server (codice,
test su fixtures, documenti) e annota in __PROSSIMO__ il residuo che richiede ludus-pc. Se non c'è niente da fare senza ludus-pc,
chiudi subito la sessione senza commit: l'autopilota aspetta un'ora e riprova.
Subagenti: fino a 2 in background su voci con file diversi, nello stesso checkout (niente worktree: non c'è lo script).
Nucleo (contratti in proto/, tipi, arbitro) lo scrivi tu con un
test; contorno meccanico > ~5 file al correttore (sonnet) con la mappa file:riga di un esploratore (haiku); brief comune in
scripts/agent/brief-subagente.md (il prompt non lo ricopia).
RICERCHE: ogni subagente ha un tipo (correttore, esploratore, collaudatore), mai general-purpose.
STESSO CRITERIO ROSSO IN DUE SESSIONI (fase-2: c03 0/9, 0/3, 0/6 nelle sessioni 26-28, ogni volta una correzione diversa a un
livello diverso): non una terza correzione di euristica. Prima una misura che separi i livelli (percezione, nota dell'agente,
prompt, modello) su un esempio fermo, con un esploratore (haiku) che legge i ragionamenti delle corse; poi una sola ipotesi.
CODICE: per sapere dove sta un simbolo non si scorre con sed -n a finestre (sessioni dbfe7db6, 9be72b34, f0600b3b: 40-100
letture di fila, cascade.rs/screens.rs/server.rs riletti in ognuna): scripts/agent/mappa.sh [-s testo] <percorso> dà
file:riga dei simboli, poi si legge una sola finestra.
COLLAUDI A SCHERMO: oltre ~10 azioni+screenshot sulla PS5 non si fanno una per turno nel contesto opus (sessione d191c026:
23 immagini, 19 attese, 234 turni a ~170k): scripts/agent/vedi.sh "<tasti>" esegue tutta la sequenza e produce un solo foglio di miniature
da leggere una volta (sessione c7476487: vedi.sh/lat.sh riscritti a mano, 13 immagini una per turno a 130-200k), oppure il
collaudatore (haiku) con la lista dei passi.
CONCORRENZA: sulla stessa PS5/ludus-pc possono girare altre sessioni (lo dice il briefing d'avvio): non ricostruirlo
leggendo i transcript in ~/.claude/projects (sessione b761b592: 7 turni di grep nei .jsonl per sapere se la PS5 era libera).
TRAGUARDO: la condizione /goal di handoff/*/README.md. «STATO: fatto» SOLO quando il suo comando di verifica esce 0 e
ogni voce di agente di voci.json ha passes=true con la prova rilanciata in questa sessione; le voci per il proprietario
con passes=false non bloccano «fatto» se il cancello della fase non le richiede: vanno in «Residui per il proprietario»
e la transizione le porta in docs/STATUS.md.
DUE AUTOPILOTA (dal 2026-11-27, scelta del proprietario): fase 2 in ~/repos/ludus (con --tutte-le-fasi), traccia D nel
gemello ~/repos/ludus-traccia-d (handoff/traccia-d, senza --tutte-le-fasi). Perimetri: traccia D = ludus-pad/src/owner.rs,
ludusd/src/{owner,demo,reflex}.rs, crates/ludus-reflex, ludus-sense/src/sound.rs, ludus-rec, harness/src/ludus/{demo,walk,build}.py,
bench/owner_probe.py, fixtures/{owner,demo,reflex}, handoff/traccia-d; fase 2 = harness/src/ludus/{agent,llm,nav,map,trial}.py,
ludus-sense/src/{cascade,screens,effect}.rs, harness/tasks, handoff/fase-2, handoff/memoria. Condivisi SOLO in aggiunta (rami
nuovi, sezioni nuove): ludusd/src/{server,guard}.rs, bin/ludus.rs, proto/, docs/{ARCHITETTURA,MISURE,STATUS}.md. Push dopo ogni
commit di voce. PS5 e ludusd su ludus-pc sono uno solo: vedi.sh, corsa.sh, cancello.sh e deploy-ludusd.sh prendono il lock
~/.cache/ludus-ps5.lock su ludus-pc (uscita 75 = occupata: lavora su codice e fixtures e riprova dopo); deploy-ludusd.sh solo da
un HEAD già fuso con origin/main, sennò installi un ludusd senza le voci dell'altro.
SERVE IL PROPRIETARIO (controller collegato a ludus-pc, seduta di gioco, PS5 da accendere col tasto, conferma di una modifica a
ludus-pc): appena lo scopri, scripts/agent/chiama-proprietario.sh "<cosa serve, dove, quanto dura, quale voce>" (Telegram subito,
doppioni filtrati per 6 h), annotalo in «Residui per il proprietario» e prosegui con le voci che non ne hanno bisogno; se non
ne resta nessuna, chiudi con «STATO: decisione».
