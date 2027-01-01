"""Mappa (ricorda, leggi, impara, percorsi, lezioni, atlante), parte di `Agent`."""

from __future__ import annotations

import json
import re
import sqlite3
from datetime import UTC, datetime

from .map import MapError
from .map_migrate import goal_title
from .map_text import entry_text, page_id, route_slug
from .prompts import RECALL_SEARCH_HINT
from .registry import RegistryError
from .screen_text import _VOLATILE, focused

RECALL_K, RECALL_MAX_K = 3, 5
_MAP_ERRORS = (RegistryError, OSError, sqlite3.Error)

class MemoryTools:
    """Usa `map`, `perc`, `workdir` e `log` di `Agent`."""

    def _recall(self, query: str, k: int = RECALL_K) -> str:
        # Le lezioni in bozza (scritte da un compito fallito) escono anche prima della conferma: altrimenti lo stesso
        # sbaglio si ripete in ogni compito fino a una conferma che non arriva mai (cancello2-4…6: c05 e c08 0/3).
        hits = self.map.recall(query, k, include_draft=("lesson",))
        out = []
        for id, _title, _score in hits:
            text = entry_text(*self.map.read(id))
            if self.map.state(id) == "draft":
                self.recalled_drafts.add(id)
                text = "[bozza, non verificata: da controllare a schermo] " + text
            out.append(text)
        return "\n\n".join(out)

    def tool_ricorda(self, query: str, k: int = RECALL_K) -> str:
        try:
            out = self._recall(query, max(1, min(int(k), RECALL_MAX_K)))
        except _MAP_ERRORS as e:
            return f"mappa illeggibile ora (non vuota): {e}"
        out = out or f'nessuna voce verificata per "{query}": esplora a schermo'
        if self.search and not self.searches:
            out += RECALL_SEARCH_HINT
        return out

    def tool_leggi(self, id: str) -> str:
        try:
            return entry_text(*self.map.read(id.strip()))
        except (RegistryError, OSError) as e:
            return f"non letta: {e}"

    def tool_impara(self, kind: str, title: str, text: str, evidence: str | None = None,
                    scope: str | None = None) -> str:  # fmt: skip
        if kind not in ("lesson", "fact"):
            return "kind deve essere lesson o fact"
        header = {"id": f"{(scope or 'ps5').strip().strip('/')}/map/{kind}/{route_slug(title)}", "kind": kind,
                  "title": title.strip()[:100]}
        if kind == "lesson":
            header |= {"text": text.strip(), "evidence": (evidence or "").strip() or f"corsa {self.workdir.name}"}
        else:
            header |= {"value": text.strip(), "read_at": datetime.now(UTC).isoformat(timespec="seconds")}
        try:
            rec = self.map.write(header, f"Scritto dall'agente nella corsa {self.workdir.name}.")
        except (RegistryError, OSError) as e:
            return f"rifiutata: {e}"
        return f"ok, {rec['id']} v{rec['version']} ({rec['state']}: entra nell'indice dopo una conferma)"

    def _save_failure_lesson(self, goal: str, lesson: str) -> str:
        """Bozza di lezione da un compito fallito, con id dall'obiettivo: un nuovo fallimento sullo stesso obiettivo
        ne scrive una versione nuova invece di accumulare voci."""
        header = {"id": f"ps5/map/lesson/evita_{route_slug(goal)}"[:90].rstrip("_"), "kind": "lesson",
                  "title": f"Da evitare: {goal.strip()}"[:100], "text": lesson.strip(),
                  "evidence": f"corsa {self.workdir.name}: compito fallito"}
        try:
            rec = self.map.write(header, f"Scritta alla fine di un compito fallito, corsa {self.workdir.name}.")
        except (RegistryError, OSError) as e:
            return f"ok (lezione non salvata: {e})"
        self.failure_lesson = (rec["id"], rec["version"])
        return f"ok, lezione {rec['id']} v{rec['version']} salvata come bozza"

    def _save_route(self, goal: str, route: str, summary: str) -> str:
        """Percorso riuscito descritto col testo (decisione del proprietario: non coordinate né tasti), provato da
        questa corsa. Resta `draft`: la parola dell'agente non lo prova, lo conferma il corridore (trial.py) o il
        proprietario; solo le voci tested/promoted entrano nell'indice."""
        steps = [s.strip() for s in re.split(r"→|\n", route) if len(s.strip()) >= 2]
        if not steps:
            return "ok (percorso non salvato: nessun passo)"
        title = goal_title(goal)
        header = {
            "id": "ps5/map/route/" + route_slug(goal), "kind": "route",
            "title": title if len(title) >= 3 else steps[-1][:100],
            "from": page_id(self.start_screen) or "any",
            "to": page_id(self.perc.scr["id"] if self.perc.scr else None) or "unknown", "steps": steps,
        }
        try:
            rec = self.map.write(header, f"Obiettivo: {goal}\nRiepilogo: {summary}")
        except (RegistryError, OSError) as e:
            return f"ok (percorso non salvato: {e})"
        self.saved_route = (rec["id"], rec["version"])
        return f"ok, percorso salvato come {rec['id']} v{rec['version']}"

    def _atlas_id(self, title: str) -> str:
        return page_id(self.perc.scr["id"] if self.perc.scr else None) or f"ps5/map/page/{route_slug(title)}"

    def _atlas_page(self, lines: list[str], boxes: list[list[int]]) -> None:
        """Atlante senza LLM: dalla lettura OCR che l'agente ha già fatto, la page della schermata (draft)."""
        title = next(iter(lines), "").strip()[:60]
        if len(title) < 3 or not any(c.isalpha() for c in title):
            return
        items = [t.strip() for t in lines[1:] if t.strip() and not _VOLATILE.search(t)][:20]
        if not items:
            return
        pid = self._atlas_id(title)
        self._last_read = (pid, lines, boxes)
        self._pages[pid] = (title, items)
        self._atlas_write(pid)

    def _atlas_exit(self, before: str, zone: list[int] | None, after: str) -> None:
        to = page_id(after)
        if self._last_read is None or to is None or zone is None:
            return
        src, lines, boxes = self._last_read
        n = focused(boxes[:20], zone)
        if src not in self._pages or src == to or n is None or n > len(lines):
            return
        if page_id(before) not in (None, src):
            return
        self._exits.setdefault(src, {})[lines[n - 1].strip()] = to
        self._atlas_write(src)

    def _atlas_write(self, pid: str) -> None:
        title, items = self._pages[pid]
        exits = dict(self._exits.get(pid, {}))
        sig = json.dumps([title, items, exits], ensure_ascii=False)
        if self._atlas_done.get(pid) == sig:
            return
        try:
            try:
                old, _ = self.map.read(pid, draft=True)
            except MapError as e:
                if "non esiste" not in str(e):
                    raise
                old = {}
            merged = {x["item"]: x["to"] for x in old.get("exits", [])} | exits
            header = {"id": pid, "kind": "page", "title": f"Schermata {title}", "screen_title": title, "items": items}
            if merged:
                header["exits"] = [{"item": k, "to": v} for k, v in merged.items()]
            self.map.write(header, "Atlante automatico: letto dall'OCR durante la corsa.")
        except _MAP_ERRORS as e:
            self.log("map_error", where="atlante", id=pid, error=str(e)[:300])
            return
        self._atlas_done[pid] = sig
