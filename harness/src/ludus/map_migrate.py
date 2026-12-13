"""Migrazione dei record `nav` del registry alla mappa (M3, ARCHITETTURA §9.1).

`python -m ludus.map_migrate [--dry-run]`: ogni `ps5/nav/*.md` diventa una voce `route` draft (i
percorsi vecchi erano auto-certificati dall'agente: la verifica indipendente non c'è, quindi nessuno
stato tested si porta dietro); i dati letti dentro il cammino diventano voci `fact` datate. Il record
vecchio si ritira solo dopo che le voci nuove sono scritte, perciò una corsa interrotta si riprende.
"""

import argparse
import re
import sys
import unicodedata
from collections import Counter

from ludus.map import KINDS, Map
from ludus.registry import Workspace

_VALUE = r"\d[\d.,]*\s?(?:[KMGT]B|%)"
_DATUM = re.compile(rf"([A-ZÀ-Ý][\w' ]{{2,40}}?):\s*({_VALUE})")
_VERSION = re.compile(r"\b([Vv]ersione):?\s*(\d+(?:\.\d+)+)")
_HOME = re.compile(r"^(dalla\s+)?home(\s+ps5)?\b", re.IGNORECASE)
_LESSONS = re.compile(r"^#+\s*lezion", re.IGNORECASE | re.MULTILINE)


def _slug(text: str) -> str:
    plain = unicodedata.normalize("NFD", text.lower())
    plain = "".join(c for c in plain if not unicodedata.combining(c))
    return re.sub(r"[^a-z0-9]+", "_", plain).strip("_")


def goal_title(goal: str) -> str:
    first = re.split(r"(?<=[.?!])\s", goal.strip(), maxsplit=1)[0].rstrip(".?! ")
    if len(first) > 100:
        first = first[:97].rsplit(" ", 1)[0] + "..."
    return first


def parse_nav(text: str) -> tuple[str, str]:
    lines = [x.strip() for x in text.splitlines() if x.strip()]
    goal = ""
    if lines and lines[0].lower().startswith("obiettivo:"):
        goal = lines.pop(0).split(":", 1)[1].strip()
    return goal, " ".join(lines)


def extract_facts(path: str) -> tuple[str, list[tuple[str, str]]]:
    """Il cammino senza i valori letti e l'elenco (etichetta, valore)."""
    facts: list[tuple[str, str]] = []

    def datum(m: re.Match) -> str:
        facts.append((m.group(1).strip(), m.group(2).strip()))
        return m.group(1)

    clean = _DATUM.sub(datum, path)

    def version(m: re.Match) -> str:
        facts.append((m.group(1).capitalize(), m.group(2)))
        return m.group(1)

    return _VERSION.sub(version, clean), facts


def route_header(rec_id: str, goal: str, path: str) -> dict | None:
    steps = [s.strip() for s in path.split("→") if len(s.strip()) >= 2]
    if not steps:
        return None
    scope = rec_id.rsplit("/nav/", 1)[0] if "/nav/" in rec_id else "ps5"
    title = goal_title(goal) if len(goal_title(goal)) >= 3 else steps[-1][:100]
    return {
        "id": f"{scope}/map/route/{_slug(rec_id.rsplit('/', 1)[-1])}", "kind": "route", "title": title,
        "from": "ps5/map/page/home" if _HOME.match(steps[0]) else "any", "to": "unknown", "steps": steps,
    }


def _counts(mp: Map) -> Counter:
    c: Counter = Counter()
    for rec in mp.ws.find():
        if rec["kind"] in KINDS or rec["kind"] == "nav":
            c[(rec["kind"], rec["state"])] += 1
    return c


def _format(c: Counter) -> str:
    return ", ".join(f"{k}/{s}={n}" for (k, s), n in sorted(c.items())) or "vuoto"


def migrate(ws: Workspace, dry_run: bool = False, out=None) -> dict:
    out = out or sys.stdout
    mp = Map(ws)
    before = _counts(mp)
    live: dict[str, list[dict]] = {}
    for rec in ws.find("nav"):
        if rec["state"] != "retired":
            live.setdefault(rec["id"], []).append(rec)
    routes = facts = skipped = certified = 0
    for id, recs in sorted(live.items()):
        newest = max(recs, key=lambda r: r["version"])
        goal, path = parse_nav(ws.read_body(newest))
        clean, found = extract_facts(path)
        header = route_header(id, goal, clean)
        if header is None:
            skipped += 1
            print(f"saltato {id}: nessun cammino", file=out)
            continue
        certified += any(t.get("result") == "pass" for r in recs for t in r.get("tests", []))
        scope = header["id"].split("/map/", 1)[0]
        fact_headers = [
            {"id": f"{scope}/map/fact/{_slug(label)}", "kind": "fact", "title": label, "value": value,
             "read_at": newest["created"]}
            for label, value in found if len(label) >= 3 and _slug(label)
        ]
        routes += 1
        facts += len(fact_headers)
        if dry_run:
            continue
        mp.write(header, f"Migrato da {id} v{newest['version']}.\nObiettivo originale: {goal}")
        for fh in fact_headers:
            mp.write(fh, f"Letto dal cammino migrato da {id}.")
        for r in recs:
            ws.retire(id, r["version"], "superseded")
    notes = sorted(p for p in ws.root.rglob("notes.md") if _LESSONS.search(p.read_text(errors="replace")))
    after = before if dry_run else _counts(mp)
    print(f"{'DRY-RUN ' if dry_run else ''}nav letti: {len(live)} (con un test pass: {certified}, "
          f"portati comunque come draft), route {routes}, fact {facts}, saltati {skipped}", file=out)
    print(f"prima: {_format(before)}", file=out)
    print(f"dopo:  {_format(after)}", file=out)
    print(f"sezioni lezioni in notes.md NON migrate (sono per compito): {len(notes)}", file=out)
    return {"routes": routes, "facts": facts, "skipped": skipped, "notes": len(notes)}


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--dry-run", action="store_true", help="conta senza scrivere")
    args = ap.parse_args(argv)
    migrate(Workspace(), args.dry_run)
    return 0


if __name__ == "__main__":
    sys.exit(main())
