"""Distillatore deterministico delle demo del proprietario (DA.4, regole in handoff/traccia-d/FASE-A.md §Distillazione).

    python -m ludus.demo distill <cartella> [--scope games/hsr] [--workspace W] [--nav nav.json]

Dalla cartella di una demo (`steps.jsonl` di `crates/ludusd/src/demo.rs` + keyframe `key/`) escono, senza LLM: le
`page` dei keyframe (titolo e voci dall'OCR), gli archi di `nav.json` per i passi a effetto `screen` e le `route` con
`exec` per il camminatore (`walk.py`). Tutto `draft` con autore `owner`: diventa `tested` solo con un replay riuscito.

OCR: quello dell'harness (`ocr_process.RestartingOcr`); se nella cartella c'è `ocr.json` lo sostituisce (fixture senza PNG):
`{"frames": {"key/0001-post.png": "<pagina>"}, "pages": {"<pagina>": {"lines": [...], "boxes": [[x, y, w, h], ...]}}}`.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path

from .agent import _VOLATILE, focused, route_slug, shown_lines
from .map import Map
from .nav import NavGraph, default_path
from .registry import Workspace

OWNER = "owner"
DIRS = ("UP", "DN", "LT", "RT")
# Fascia del titolo: la stessa di `trial.header_crop` (30 % × 8 % in alto a sinistra, a 1280×720).
TITLE_W, TITLE_H = 384, 58
CUT = re.compile(r"\b(salvage|discard)\b", re.IGNORECASE)  # la route si tronca prima
CONFIRM = re.compile(r"\b(enhance|level up)\b", re.IGNORECASE)  # risk confirm; Equip/Switch/Unequip liberi
MAX_ITEMS = 20

# keyframe (percorso relativo) → (righe, riquadri a 1280×720), o None se non si legge
Ocr = Callable[[str], tuple[list[str], list[list[int]]] | None]


@dataclass
class Frame:
    title: str
    lines: list[str]
    boxes: list[list[int]]

    def label(self, zone) -> str | None:
        i = focused(self.boxes, zone)
        return self.lines[i - 1].strip() if i else None


@dataclass
class Report:
    pages: list[str] = field(default_factory=list)
    edges: int = 0
    routes: list[str] = field(default_factory=list)
    notes: list[str] = field(default_factory=list)


def json_ocr(folder: Path) -> Ocr:
    data = json.loads((folder / "ocr.json").read_text(encoding="utf-8"))

    def read(rel: str):
        page = data["pages"].get(data["frames"].get(rel, ""))
        return (page["lines"], page["boxes"]) if page else None

    return read


def process_ocr(folder: Path) -> Ocr:
    from .ocr_process import RestartingOcr

    proc = RestartingOcr()

    def read(rel: str):
        p = folder / rel
        return proc.read(p.read_bytes()) if p.is_file() else None

    return read


def _frame(raw) -> Frame | None:
    if raw is None:
        return None
    lines, boxes = shown_lines(*raw)
    if not lines:
        return None
    top = [i for i, (x, y, w, h) in enumerate(boxes) if x < TITLE_W and y + h / 2 < TITLE_H]
    t = top[0] if top else 0
    return Frame(lines[t].strip(), lines, boxes)


def _page_id(scope: str, title: str) -> str:
    return f"{scope}/map/page/{route_slug(title)}"


def _describe(step: dict) -> str:
    if "focus" in step:
        return f"{step['via']} fino a «{step['label']}»"
    if "read" in step:
        return f"leggi la pagina ({step['read']})"
    exp = step.get("expect", {})
    arrive = exp.get("title") or exp.get("text") or exp.get("effect")
    return f"{step['do']} → «{arrive}»" + (" (chiede conferma)" if step.get("risk") == "confirm" else "")


def distill(folder: Path, scope: str, map_: Map, graph: NavGraph, ocr: Ocr) -> Report:
    folder = Path(folder)
    rep = Report()
    steps = [json.loads(line) for line in (folder / "steps.jsonl").read_text(encoding="utf-8").splitlines() if line.strip()]
    cache: dict[str, Frame | None] = {}

    def frame(rel: str | None) -> Frame | None:
        if not rel:
            return None
        if rel not in cache:
            cache[rel] = _frame(ocr(rel))
        return cache[rel]

    written: set[str] = set()

    def write_page(f: Frame) -> str:
        pid = _page_id(scope, f.title)
        items = [t.strip() for t in f.lines if t.strip() and t.strip() != f.title and not _VOLATILE.search(t)][:MAX_ITEMS]
        if pid not in written and items and len(f.title) >= 3:
            header = {"id": pid, "kind": "page", "title": f"Schermata {f.title}", "screen_title": f.title, "items": items}
            rec = map_.write(header, f"Distillata dalla demo {folder.name}.", author=OWNER)
            written.add(pid)
            rep.pages.append(rec["id"])
        return pid

    routes: list[tuple[str, str, list[dict]]] = []  # (from, to, exec)
    cur: list[dict] = []
    start: str | None = None
    end: str | None = None
    root: str | None = None
    label: str | None = None  # etichetta a fuoco nel momento della pressione
    cut = False
    prev_post: Frame | None = None

    def close():
        nonlocal cur, start
        if cur and start and end:
            routes.append((start, end, cur))
        cur, start = [], None

    for s in steps:
        pre = frame(s.get("pre")) or prev_post
        post = frame(s.get("post"))
        prev_post = post or prev_post
        pre_id = write_page(pre) if pre else None
        post_id = write_page(post) if post else None
        root = root or pre_id
        lan, effect = s.get("lan"), s.get("effect")
        if effect == "screen" and pre_id and post_id and lan:
            graph.record(pre_id, lan, post_id)
            rep.edges += 1
        if cut:
            continue
        if not lan or effect in (None, "none"):
            rep.notes.append(f"passo {s['n']}: {lan or '?'} senza effetto, scartato")
        elif lan in DIRS and effect == "focus":
            arrived = post.label(s.get("zone")) if post else None
            last = cur[-1] if cur else None
            if arrived is None:
                cur.append({"do": lan, "expect": {"effect": "focus"}})
            elif last and last.get("via") == lan and "label" in last:
                last["n"] += 1
                last["label"] = arrived
            else:
                cur.append({"via": lan, "n": 1, "label": arrived})
            label = arrived
        else:
            words = " ".join(filter(None, [label, post.title if post else None]))
            if CUT.search(words):
                rep.notes.append(f"passo {s['n']}: {lan} su «{words}» (Salvage/Discard): route troncata qui")
                cut = True
                continue
            step: dict = {"do": lan}
            if post and pre and post.title != pre.title:
                step["expect"] = {"title": re.escape(post.title)}
            else:
                anchor = next((t for t in (post.lines if post else []) if pre is None or t not in pre.lines), None)
                step["expect"] = {"text": re.escape(anchor)} if anchor else {"effect": effect}
            if CONFIRM.search(words):
                step["risk"] = "confirm"
            cur.append(step)
            label = None
        if cur and start is None:
            start = pre_id
        if post_id:
            end = post_id
        if s.get("read") and post:
            name = route_slug(s.get("mark") or post.title)
            cur.append({"read": name})
            start = start or pre_id or post_id
        if effect == "screen" and post_id == root and cur:
            close()
    close()

    for k, (src, dst, exe) in enumerate(routes, 1):
        for st in exe:
            if "label" in st:
                st["focus"] = f"^{re.escape(st['label'])}$"
                st["max"] = min(50, max(12, 2 * st["n"]))
        steps_text = [_describe(st) for st in exe]
        for st in exe:
            st.pop("label", None)
        exe = [{k2: st[k2] for k2 in ("do", "expect", "risk", "focus", "via", "max", "n", "read") if k2 in st} for st in exe]
        title = f"Da {src.rsplit('/', 1)[1]} a {dst.rsplit('/', 1)[1]} (demo {folder.name})"[:100]
        header = {
            "id": f"{scope}/map/route/demo_{route_slug(folder.name)[:40]}_{k}", "kind": "route", "title": title,
            "from": src, "to": dst, "steps": steps_text, "exec": exe, "source": f"demo:{folder.name}",
        }
        rec = map_.write(header, "Distillata senza LLM dalla demo del proprietario: nomi e tagli da rivedere.", author=OWNER)
        rep.routes.append(rec["id"])
    return rep


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    d = sub.add_parser("distill", help="demo → page, archi, route draft")
    d.add_argument("folder", type=Path)
    d.add_argument("--scope", default="ps5")
    d.add_argument("--workspace", type=Path)
    d.add_argument("--nav", type=Path)
    a = ap.parse_args(argv)
    ws = Workspace(a.workspace)
    ws.init()
    nav_path = a.nav or default_path()
    graph = NavGraph.load(nav_path)
    ocr = json_ocr(a.folder) if (a.folder / "ocr.json").is_file() else process_ocr(a.folder)
    rep = distill(a.folder, a.scope, Map(ws), graph, ocr)
    graph.save(nav_path)
    print(json.dumps(rep.__dict__, ensure_ascii=False, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
