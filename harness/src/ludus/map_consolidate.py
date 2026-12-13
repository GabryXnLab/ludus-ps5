"""Consolidamento della mappa dopo la corsa (M7, ARCHITETTURA §9.1).

`python -m ludus.map_consolidate [--dry-run] [--scope ps5]`: una sola chiamata a DeepSeek Flash
unisce le lezioni ripetute e generalizza i percorsi simili con `<segnaposto>`. Il risultato nasce
sempre `draft` e cita gli id d'origine; gli originali restano dove sono (li ritirerà una conferma).
Spento di default: nessun chiamante automatico, si accende solo dopo la misura di M8.
"""

import argparse
import json
import re
import sys
from dataclasses import dataclass, field

from ludus.llm import DeepSeek, LlmError, cost_usd, is_peak
from ludus.map import SIMILARITY, Map, MapError, _check_header, _content_words, _scope
from ludus.map_migrate import _slug
from ludus.registry import Workspace

MAX_COST_USD = 0.002
MAX_OUT_TOKENS = 600
TAG = "consolidato"
_PLACEHOLDER = re.compile(r"<[^<>\s][^<>]*>")
_SYSTEM = (
    "Sei il manutentore della memoria di un agente che usa una PS5. Ricevi voci `lesson` (regole) e "
    "`route` (percorsi) già scritte. Rispondi SOLO con un oggetto JSON: "
    '{"lessons":[{"merge":[id,id,...],"title":"...","text":"..."}],'
    '"routes":[{"merge":[id,id,...],"title":"...","steps":["...","..."]}]}. '
    "`lessons`: unisci in una sola regola le lezioni che dicono la stessa cosa (almeno 2 id). "
    "`routes`: se più percorsi fanno la stessa cosa con parti diverse, scrivi un percorso generale "
    "che sostituisce le parti variabili con <segnaposto> nei passi (almeno 2 id). Usa solo gli id "
    "dati, non inventare fatti, titoli di 3-100 caratteri, in italiano. Niente da unire: liste vuote."
)


@dataclass
class Report:
    before: dict[str, int] = field(default_factory=dict)
    after: dict[str, int] = field(default_factory=dict)
    written: list[str] = field(default_factory=list)
    discarded: int = 0
    cost_usd: float = 0.0
    called: bool = False


def _estimate(messages: list[dict]) -> int:
    return sum(len(m["content"]) for m in messages) // 3 + 1


def _messages(entries: list[dict]) -> list[dict]:
    user = "\n".join(json.dumps(e, ensure_ascii=False) for e in entries)
    return [{"role": "system", "content": _SYSTEM}, {"role": "user", "content": user}]


def _entries(mp: Map, scope: str) -> list[dict]:
    out = []
    for id in sorted(mp._current()):
        if _scope(id) != scope:
            continue
        h, _ = mp.read(id)
        if h["kind"] not in ("lesson", "route") or TAG in h.get("tags", []):
            continue
        e = {"id": id, "title": h["title"]}
        if h["kind"] == "lesson":
            e["text"] = h["text"]
        else:
            e.update({"from": h["from"], "to": h["to"], "steps": h["steps"]})
        out.append(e)
    return out


def _fit(entries: list[dict], llm: DeepSeek) -> list[dict]:
    """Toglie voci dalla coda finché il costo peggiore (picco, uscita al massimo) sta nel tetto."""
    peak = is_peak(llm.clock())
    while entries:
        if cost_usd(0, _estimate(_messages(entries)), MAX_OUT_TOKENS, peak) <= MAX_COST_USD:
            return entries
        entries = entries[:-1]
    raise LlmError(f"nemmeno una voce sta nel tetto di {MAX_COST_USD} $")


def _parse(content: str | None) -> dict:
    text = (content or "").strip()
    text = re.sub(r"^```(?:json)?\s*|\s*```$", "", text)
    data = json.loads(text)
    if not isinstance(data, dict):
        raise json.JSONDecodeError("la risposta non è un oggetto", text, 0)
    return data


def _build(kind: str, item, sent: dict[str, dict], scope: str) -> tuple[dict, str]:
    if not isinstance(item, dict):
        raise MapError("voce non è un oggetto")
    ids = item.get("merge")
    if not isinstance(ids, list) or len(set(ids)) < 2 or not all(isinstance(i, str) for i in ids):
        raise MapError("merge: servono almeno 2 id")
    ids = sorted(set(ids))
    if any(i not in sent or f"/map/{kind}/" not in i for i in ids):
        raise MapError("merge: id che non ho inviato")
    title = item.get("title")
    if not isinstance(title, str):
        raise MapError("manca il titolo")
    header = {"id": f"{scope}/map/{kind}/{_slug(title)[:60]}", "kind": kind, "title": title,
              "tags": [TAG], "evidence": "Consolidata da: " + ", ".join(ids)}
    if kind == "lesson":
        header["text"] = item.get("text")
        if not isinstance(header["text"], str):
            raise MapError("text non valido")
    else:
        steps = item.get("steps")
        if not isinstance(steps, list) or not all(isinstance(s, str) for s in steps):
            raise MapError("steps non valido")
        if not any(_PLACEHOLDER.search(s) for s in steps):
            raise MapError("percorso senza segnaposto: non è generalizzato")
        header["steps"] = steps
        for k in ("from", "to"):
            vals = {sent[i][k] for i in ids}
            header[k] = vals.pop() if len(vals) == 1 else ("any" if k == "from" else "unknown")
    _check_header(header)
    return header, "Origini: " + ", ".join(ids)


def consolidate(mp: Map, llm: DeepSeek, scope: str = "ps5", dry_run: bool = False) -> Report:
    rep = Report()
    entries = _entries(mp, scope)
    for kind in ("lesson", "route"):
        rep.before[kind] = sum(1 for e in entries if f"/map/{kind}/" in e["id"])
    rep.after = dict(rep.before)
    if rep.before["lesson"] < 2 and rep.before["route"] < 2:
        return rep
    entries = _fit(entries, llm)
    reply = llm.chat(_messages(entries), max_tokens=MAX_OUT_TOKENS)
    rep.called, rep.cost_usd = True, reply.usage.cost_usd
    try:
        data = _parse(reply.message.get("content"))
    except json.JSONDecodeError:
        rep.discarded += 1
        return rep
    sent = {e["id"]: e for e in entries}
    existing = mp._newest()
    for kind, key in (("lesson", "lessons"), ("route", "routes")):
        items = data.get(key, [])
        if not isinstance(items, list):
            rep.discarded += 1
            continue
        for item in items:
            try:
                header, body = _build(kind, item, sent, scope)
                words = _content_words(header)
                for oid, rec in existing.items():
                    if rec["kind"] != kind or _scope(oid) != scope:
                        continue
                    ow = _content_words(mp._load(rec)[0])
                    if oid == header["id"] or (words | ow and len(words & ow) / len(words | ow) >= SIMILARITY):
                        raise MapError(f"troppo simile a {oid}: finirebbe come sua versione")
                if not dry_run:
                    mp.write(header, body)
            except MapError:
                rep.discarded += 1
                continue
            rep.written.append(header["id"])
            rep.after[kind] += 1
    return rep


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--dry-run", action="store_true", help="chiama il modello e valida, senza scrivere")
    ap.add_argument("--scope", default="ps5")
    args = ap.parse_args(argv)
    try:
        rep = consolidate(Map(Workspace()), DeepSeek(), args.scope, args.dry_run)
    except (LlmError, MapError) as e:
        print(f"errore: {e}", file=sys.stderr)
        return 1
    verb = "da scrivere" if args.dry_run else "scritte"
    for kind in ("lesson", "route"):
        print(f"{kind}: prima {rep.before[kind]}, dopo {rep.after[kind]}")
    print(f"{verb}: {len(rep.written)}  scartate: {rep.discarded}  costo: {rep.cost_usd:.6f} $"
          + ("" if rep.called else "  (nessuna chiamata: niente da unire)"))
    for id in rep.written:
        print(f"  {id}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
