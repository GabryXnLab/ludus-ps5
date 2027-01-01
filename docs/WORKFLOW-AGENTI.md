# Workflow degli agenti di sviluppo in Ludus

> Come si **costruisce** Ludus con Claude Code (o OpenCode con qualunque modello). Applica la
> ricetta condivisa `ottimizza-claude` (revisione applicata: riga «Workflow degli agenti» del `CLAUDE.md`) — testo completo (fonte unica, non
> copiata qui) in `~/.claude/skills/ottimizza-claude/RICETTA.md`. Questo file dice **come ogni sezione vale qui**.
> Da non confondere con l'harness *dentro* Ludus (ARCHITETTURA §8), che però segue la stessa
> filosofia: costo = turni × contesto.

## La legge, in una riga

Ogni turno rilegge tutto il contesto: **meno turni** (dati di partenza giusti, comandi in parallelo,
niente attese in ciclo) e **meno contesto** (poco caricato a ogni turno, letture a pezzi, lavoro
voluminoso a subagenti che muoiono dopo). Uno spreco si toglie alla causa, mai tagliando verifiche.

## Sezione per sezione

| § ricetta | Come vale in Ludus | Dove |
|---|---|---|
| 1 Contesto fisso | `CLAUDE.md` instradatore ≤ ~20 KB; i fatti stanno in `docs/`; i documenti grandi (`ROADMAP`, `ARCHITETTURA`, `ricerca/*`, questa ricetta) **mai letti interi**: `rg -n` e la sezione. MCP inutili negati, skill di sistema spente in `.claude/settings.json` | `CLAUDE.md`, `.claude/settings.json` |
| 2 Briefing | hook SessionStart → `scripts/agent/session-brief.sh` (ramo, modifiche, handoff attivi, commit). Tabella aree in `CLAUDE.md`; `ctx.mjs`/`areas.json` solo se il repo supera ~5 aree o ~30k righe | `scripts/agent/` |
| 3 Verifica | `scripts/agent/verify.sh` sul diff (esce 3 = non finito, né verde né rosso; cargo check/test per `crates/`, ruff/pytest per `harness/`, segnaposto nei documenti); `--full` per tutto. Stop-hook di autocorrezione (`cargo check` incrementale) da aggiungere in F0.9 quando esiste codice. Nessun revisore a cascata: il diff lo rilegge il principale | `scripts/agent/verify.sh` |
| 4 Guardie | globali della macchina (context-guard, guard-bash-comune, agent-model-guard) + `scripts/agent/guard-bash.sh`: uv e mai pip, niente formattatori su file interi, niente segreti in git, build senza timeout, **niente input alla PS5 vera fuori dai collaudi** | `scripts/agent/guard-bash.sh` |
| 5 Subagenti | modello sempre deciso; 1-3 voci per agente; brief comune in `scripts/agent/brief-subagente.md` (il prompt non lo ricopia); mappa di un `esploratore` prima di voci su > ~5 file; parallelo solo su file diversi, al massimo 2 build insieme su `ludus-pc` (4 core) | `.claude/agents/`, brief |
| 6 Contesto dell'orchestratore | si misura: 150k delega, 250k chiude la voce, 350k `chiudi-sessione` | hook globale |
| 7 Continuità | handoff in `handoff/<fase>/` (README con riga **Stato**, `voci.json` con `passes`), skill `riprendi` / `chiudi-sessione` / `piano`, stato unico in `docs/STATUS.md` | `handoff/`, `.claude/skills/` |
| 8 Misurare | `kit/consumi.py`, `kit/audit.py`, `kit/tempi-build.py`; `analista-consumi` dopo un'ondata di subagenti | `~/.claude/skills/ottimizza-claude/kit/` |
| 9 Scelte e libertà | in `CLAUDE.md` §Scelte e libertà | `CLAUDE.md` |
| 10 Cache ed effort | modello e MCP decisi a inizio sessione; `effort: low` agli agenti di sola lettura e ai collaudi | `.claude/agents/*.md` |
| 11 Build | Rust sulla macchina: sccache e pulizia delle target li dà `build-kit/locale` (il progetto non mette `RUSTC_WRAPPER` né `CARGO_*` superflue). Le build per `ludus-pc` (x86, chiaki-ng) passano da `scripts/agent/remoto.sh` (modello Athena, F0.9). CI, quando servirà, secondo `build-kit` | `build-kit`, `scripts/agent/remoto.sh` |

## Ruoli in questo progetto

| Agente | Modello | Quando |
|---|---|---|
| principale (orchestratore) | opus | contratti (`proto/`, LAN, eventi, regole, artefatti), mixer e arbitro, scelte di architettura, lettura delle misure |
| `esploratore` (globale) | haiku | localizzare `file:riga` prima delle voci larghe |
| `correttore` | sonnet | difetti dalla causa al test |
| `collaudatore` | haiku | collaudi sulla PS5 vera via `ssh ludus-pc` con passi e attese dati (`LUDUS_COLLAUDO=1`) |
| subagenti implementatori | sonnet | contorno con contratto: scaffolding, bench, client API, CLI, rilevatori |
| ricerca web | sonnet | quando un'ipotesi della roadmap richiede fonti (come `docs/ricerca/`) |

Esecutori esterni (DeepSeek, Antigravity, System One/Jev) e criteri di modello generali: tabella Esecutori della ricetta §5; qui solo i ruoli propri di Ludus.

Si creano altri ruoli (`integratore`, `scrittore-test`, `archivista`) solo quando servono davvero.

## Regole specifiche di Ludus per chi sviluppa

1. **La PS5 è reale e condivisa**: ogni input alla console passa da un collaudo dichiarato; mai
   acquisti, cancellazioni, modifiche dell'account. I test usano `fixtures/` (frame, audio, log).
2. **`ludus-pc` è il PC di casa del proprietario**: prima di toccarlo leggere la wiki (`infra-wiki`,
   `Dispositivi/ludus-pc/`), dopo averlo cambiato aggiornarla nella stessa sessione (percorso rapido
   della skill `infra-wiki`). Fuori rete 01:00–08:00.
3. **Contratti congelati** (ARCHITETTURA §4, §4.1, §6, §7, §8.3, §9): si cambiano solo con una voce
   dedicata, perché gli artefatti dell'agente ne dipendono.
4. **Ogni *[stima]* è un debito**: chi la misura aggiorna `docs/MISURE.md` e toglie la marca.
5. **Patch a chiaki-ng tutto-o-niente**: un solo punto d'aggancio, rebase a ogni update, ripiego
   senza patch sempre funzionante (stessa regola delle patch di Serpantinum).

## Misure dalla sessione c46cb312 (2026-11-01, type_text, 264 turni, ~$12)

- `verify.sh` muto su un errore di ruff: 5 rilanci (grep, tail, pytest, cargo, ruff) per trovare una
  variabile inutilizzata. Ora, se il filtro non trova righe, stampa la coda dell'output.
- Dopo `deploy-ludusd.sh` 5 chiamate di `sleep`/`ssh status` a mano: lo script ora attende `ludus status`.
- Prove da 20 stringhe lette con 8 `grep/awk` sul log: `prova-tastiera.py` stampa `FALLITA` con le ultime
  8 mosse e un `RIEPILOGO`; basta `tail` del log. Un solo job `run_in_background`, nessun polling.
- ~65 letture di fila (`sed -n` su agent.py, keyboard.py, effect.rs): oltre 5 letture di codice
  per progettare una correzione le fa un `esploratore` con `file:riga` richiesto.

## Misure dalla sessione ff663b31 (2026-11-01, fase 2, ~$9, 200 turni)

- 37 `sed`/`grep` di fila per diagnosticare da soli un difetto del trial (lettura di trial.py, nav.py, agent.py): sono le
  stesse «oltre 5 letture di codice» di c46cb312, da dare a un `esploratore` con `file:riga` richiesto.
- 10 attese: 3 `until … sleep` sui trial lunghi (già job in background, legittimi) e 4 volte `ludus up` + ciclo di
  `ludus status` a mano dopo ogni deploy: `deploy-ludusd.sh --su` lo fa in una chiamata.
- Correttore opus (~$2,9) per una causa già diagnosticata dall'orchestratore (titolo non letto dalla cache): sonnet bastava.

## Misure dalle sessioni 681937a4, e966b7e3, c46cb312 (2026-11-01, fase 2)

- Orchestratore opus 242-363 turni, contesto 53k → 200-235k, ~$11-16 a sessione; i subagenti pesano $0-5.
  Costo = turni × contesto: ~95% sta nell'orchestratore, che lavora a mano il ciclo «sonda → correggi → ricollauda».
- Le raccolte di consigli (mappa.sh, delega oltre 5 letture, vedi.sh) sono già in nota e brief ma le sessioni
  continuano a fare 50-100 letture di fila: il consiglio non basta, la causa è che il ciclo sulla PS5/ludus-pc è
  sequenziale (una sonda per turno) e `context-guard` non lo vede, perché `ssh`, `vedi.sh` e `Read` di immagini
  azzerano il contatore delle letture. Proposta alla ricetta (non fatta qui, è globale): contare `ssh … status/ls/cat`
  e `Read` di PNG nella raffica.
- 681937a4: 16 turni su un DNS di `ludus-pc` (non della voce) una sonda per turno: nota dell'autopilota con tetto di tre sonde.
- Non verificato: se spostare la chiusura da 250k a ~170k nelle sessioni dell'autopilota (partono da 53k) tagli il
  costo; stima ~-18% per sessione, da misurare prima di cambiare la soglia.

## Misure dalle sessioni 098e6979, fb4924e0, ff663b31 (2026-11-01, fase 2)

- Costo: orchestratore opus $8-10 a sessione (161-204 turni, contesto max 176-206k), subagenti $2-4: giù dai $11-16
  delle sessioni precedenti, con contesto sempre sotto 250k. Nessuna sessione ha toccato la soglia di chiusura.
- Sprechi residui, tutti già coperti da regole esistenti (autopilota.sh «RICERCHE», brief, `deploy-ludusd.sh --su`):
  36-45 letture di fila nell'orchestratore (098e6979: effect.rs, server.rs, harness; fb4924e0: map.py, test; sono la
  progettazione a mano, sotto i ~5 file «nucleo» ma in raffica) e 10 attese in ff663b31 (3 legittime sui trial lunghi,
  il resto `ludus up` + polling di `status`, ora nello script).
- Subagenti: 8-16 letture iniziali del correttore senza `file:riga` nel prompt (3 segnalazioni di context-guard); un
  correttore opus ($2,9) su causa già diagnosticata. Il prompt del correttore dà `file:riga` e la causa; opus solo con
  `Perché opus:` e causa davvero ignota.
- Non verificato: se le letture di fila dell'orchestratore calino dopo la nota «RICERCHE»: il costo per sessione è già
  sceso, ma non c'è un confronto a parità di voci. Nessuna nuova regola aggiunta: un'altra nota non sposta la causa
  (il contatore di context-guard non vede ssh/Read di PNG, proposta alla ricetta già scritta sopra).

## Misure dalle sessioni 0b3be399, 40ed39f6, 74d6bd6b (2026-11-02, fase 2)

- Costo: orchestratore opus $4-9 (96-202 turni, contesto max 138-178k), subagenti ~$0,1 (solo `esploratore` haiku, 7-8
  chiamate, contesto max 47k): giù ancora dai $8-10 della revisione precedente, mai oltre 150-180k.
- Letture di fila 28-53, ma sono ciclo «sonda → modifica di `agent.py`/`screens.rs` → test» sull'orchestratore (nucleo),
  non esplorazione: `mappa.sh` usato 0 volte, `sed -n` a finestre 7-14 volte per sessione su file da 1341 righe.
  Nessuna regola nuova: la causa (contatore di `context-guard` che non vede ssh/Read di PNG) è nella proposta alla ricetta.
- Attese: 74d6bd6b 6 `while ssh is-active; sleep` e 40ed39f6 3 `until`, una per trial lungo (un solo turno ciascuna, già
  un job per trial); 0b3be399 3 `sleep 45-150` + `ludus status` a mano per sbirciare un trial: costano 3 turni, trascurabili.
- Non verificato: se `run_in_background` per l'attesa dei trial risparmi turni (il Bash in primo piano blocca ma non
  rilegge il contesto); nessuna correzione applicata.
