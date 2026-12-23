---
progetto: autopiloti-remoti
urgenza: quando-possibile
stato: fatta
---
# `scripts/agent/mattino.sh`: la sveglia delle 08:10 scatta solo se c'è lavoro per il PC di casa

Decisione D6 del proprietario (2026-12-20), voce F5-10 di `handoff/autopiloti-remoti` in agent-skills (`FASE-5.md`).

- Oggi: `mattino.sh` (timer `ludus-mattino`, 08:10) fa il WoL del PC di casa ogni mattina, anche quando nessun autopilota ha lavoro per lui;
  è un'accensione senza lavoro, che il piano energia di F5 vuole evitare.
- Voluto: la sveglia passa dalla **porta unica** (`ap-remoti sveglia <host>`, che applica l'ora minima da spento e le soglie di lavoro) e scatta
  solo se c'è lavoro per quel PC. Senza lavoro lo script esce con una riga di log («nessun lavoro per il PC, non sveglio») e **non** esegue
  la parte che rilancia l'autopilota di Ludus su quel PC. L'avvio dell'autopilota resta com'è quando la sveglia scatta.
- Contratto atteso: il comando di sveglia dice in uscita se ha svegliato, se non c'era lavoro o se è troppo presto (con l'ora prevista);
  `mattino.sh` distingue i tre esiti e il ciclo dei 6 tentativi riprova solo nel caso «svegliato ma non risponde».
- Provare: un caso in cui il comando risponde «nessun lavoro» (nessun WoL, nessun lancio) e uno in cui risponde «sveglia» (comportamento di oggi).
- Dipende da F5-10 (porta unica dell'emulatore condiviso): prima che esista, la richiesta resta aperta.

## Esito

2026-12-22. `mattino.sh` passa dalla porta unica (`"$LUDUS_SVEGLIA" wake`): uscita ≠ 0 = rifiuto (una riga di log col motivo
ricevuto, nessun altro tentativo, nessun rilancio, uscita 0). Con uscita 0 si prosegue come prima; la sveglia si ripete (3 in
tutto, entro i 45 minuti dell'unità) solo se il PC non risponde via ssh. Il contratto reale ha due soli esiti: «nessun lavoro» non è distinto dagli altri rifiuti.
Prova senza rete: `scripts/agent/mattino-test.sh`. Non provato dal vivo (timer delle 08:10, `ap-remoti`, ludus-pc).
