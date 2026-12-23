---
progetto: ai-stack
urgenza: quando-possibile
stato: aperta
---
# `harness/src/ludus/decide.py`: `decide()` con `X-Service-Tier: urgent` sul tunnel SSH, Jev diretto solo come ripiego

Voce `dl-41` del piano «decisioni a livelli» di ai-stack (guida: `docs/LIVELLI.md`; contratto: `docs/API.md` §Livelli). Stessa forma della richiesta per `ds` di agent-skills.

- Serve per: `gate` e `verify` (e gli altri `_noul`) chiedono una decisione sul testo dell'osservazione di gioco, fuori dal ciclo veloce, con un timeout stretto; è il caso del livello
  **urgente** (dati tecnici propri: obiettivo e osservazioni testuali del gioco, mai segreti né dati di terzi), che ha lo stesso scopo del doppio tentativo che oggi si fa a mano.
- Oggi (letto il 2026-12-18): `decide(state, questions)` chiama `_post` verso `LUDUS_SYSTEMONE_URL` (loopback `127.0.0.1:11436`, inoltro SSH del servizio utente
  `ludus-systemone-tunnel` dal dispositivo del gioco al server di ai-stack, nessuna porta aperta), `model: decider-2b`, timeout `LUDUS_SYSTEMONE_TIMEOUT_S` 1,5 s; se non risponde,
  Jev diretto (`LUDUS_JEV_URL`, `TYPESAFE_API_KEY`, timeout 0,6 s). Restituisce `Decision(answers, backend)` con `backend` `systemone` o `jev`; `None` se nessuno risponde, e il chiamante ha
  sempre un comportamento senza AI.
- Contratto atteso:
  1. **Chiamata principale**: aggiungere a `_post` verso System One l'intestazione `X-Service-Tier: urgent` (parametro `extra`, già presente) mantenendo URL del tunnel, `LUDUS_SYSTEMONE_KEY`
     (`Authorization: Bearer`) e il corpo invariato. Il timeout va alzato quanto serve a Gemini/Jev entro il budget di System One (da misurare; proposta 2,5 s, resta sotto il tetto del ciclo lento).
     L'inoltro SSH non cambia: l'intestazione passa com'è.
  2. **Risposta**: stessa forma (`answers`); nel `Decision` conservare `backend` leggendo `usage.backend` (`gemini`, `jev`, `native`, `llama-swap`), non più il solo `systemone`/`jev`, e
     `usage.service_tier`/`usage.downgrade` per il log; `Decision.backend` è una stringa libera, nessun chiamante deve dipendere dai due valori vecchi (da controllare con `rg backend harness/`).
  3. **Ripiego**: Jev diretto resta solo se System One non risponde (errore di rete, timeout, `5xx`), come oggi; se risponde, anche servito in locale (`service_tier: normal`), la risposta vale.
  4. **Esclusioni**: `classify_screen` (immagini, solo Jev vede le immagini) non cambia e non usa l'urgente: le schermate non sono dati di cui qui si è deciso l'invio ai fornitori; l'urgente vale
     per le decisioni su testo. Chi vuole mandare osservazioni che possono contenere dati personali deve restare sul livello normale (senza intestazione), che non esce mai dalla macchina.
  5. **Provare**: un test con un server finto che controlla l'intestazione, e una misura di latenza p50/p95 su qualche centinaio di `gate`, prima e dopo, perché il budget dell'urgente può superare il tetto di oggi.
- Riferimenti: `docs/API.md` §Livelli e `docs/LIVELLI.md` di ai-stack; `harness/src/ludus/decide.py` (`_post`, `decide`, `_noul`, `gate`, `verify`).

- 2026-12-22: fatti i punti 1-4 e il test con server finto del punto 5; aggiunto `python -m ludus.decide_bench` (p50/p95, normale e urgente). Mancano la misura di latenza vera sul dispositivo del gioco e la scelta del timeout (resta 1,5 s, `LUDUS_SYSTEMONE_TIMEOUT_S`).
