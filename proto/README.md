# proto/ — contratti di Ludus

Unica fonte dei formati fra `ludusd` (Rust), `harness` (Python), app e artefatti
(ARCHITETTURA §2). Contratti **congelati** (CLAUDE.md, regola 4): si cambiano solo con una voce
dedicata, aggiornando insieme schema, esempi e il § di ARCHITETTURA.

| Schema | Cosa | ARCHITETTURA |
|---|---|---|
| `schemas/lan.schema.json` | albero di un'azione LAN dopo il parser; grammatica del testo in `lan.md` | §4.1 |
| `schemas/command.schema.json` | richiesta del client (`cmd`) o risposta di `ludusd` (`ok`) sul socket; comprese le impostazioni (`settings_*`) | §2 |
| `schemas/event.schema.json` | una riga del flusso di eventi sul socket Unix (JSON Lines) | §2, §4, §6, §7, §8.1 |
| `schemas/observation.schema.json` | forma strutturata dell'osservazione compatta resa in testo da `observe()` | §8.3 |
| `schemas/rule.schema.json` | regola di riflesso, validata prima del carico | §6 |
| `schemas/registry.schema.json` | record di `workspace/registry.jsonl` | §9 |

Convenzioni comuni:

- JSON Schema draft 2020-12; `$id` in `https://ludus.local/proto/…` (non è un URL raggiungibile:
  i `$ref` fra file si risolvono localmente).
- Coordinate di schermo (`roi`, `box`) nel **frame logico 1280×720** `[x, y, larghezza, altezza]`:
  la percezione scala dalla risoluzione reale (640×360 di `chiaki-tap`, finestra PipeWire).
- Tempi in millisecondi interi (`*_ms`), `t` degli eventi in secondi dall'avvio della sessione.
- Priorità delle tracce: `safety` > `owner` > `reflex` > `skill` > `plan` (§4).

Esempi: `examples/valid/<schema>.jsonl` (per `lan`, coppie `{"text", "ast"}`: riferimento dorato dei
due parser) ed `examples/invalid/<schema>.jsonl` (`{"why", "doc"}`). Il test è
`harness/tests/test_proto.py` (`uv run --directory harness pytest -q tests/test_proto.py`).
