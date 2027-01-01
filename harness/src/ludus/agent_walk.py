"""Camminatore di route (percorri, percorri_tutti), parte di `Agent`."""

from __future__ import annotations

import json
from datetime import UTC, datetime

from .agent_memory import _MAP_ERRORS
from .map import MapError
from .map_text import route_slug


class WalkTools:
    """Usa `map`, `daemon`, `ocr`, `perc` e `tool_observe` di `Agent`."""

    def _walkable_routes(self) -> list[str]:
        out = []
        try:
            for rec in sorted(self.map._listed(None), key=lambda r: r["id"]):
                if rec["kind"] == "route" and self.map.read(rec["id"])[0].get("exec"):
                    out.append(rec["id"])
        except _MAP_ERRORS + (MapError,) as e:
            self.log("map_error", where="walk", error=str(e)[:300])
        return out

    def _walk_setup(self, id: str):
        """(header, eyes, demone) o un messaggio d'errore."""
        if id not in self.walk_routes:
            return f"route sconosciuta o senza exec: {id}"
        if self._walk_daemon is None:
            from .walk_eyes import ZoneDaemon

            self._walk_daemon = ZoneDaemon(self.daemon)
        if self.walk_eyes is None:
            if self.ocr is None:
                return "percorri richiede l'OCR (--ocr)"
            from .walk_eyes import OcrEyes

            self.walk_eyes = OcrEyes(self._walk_daemon, self.ocr, self.workdir / "walk")
        return self.map.read(id)[0], self.walk_eyes, self._walk_daemon

    def _walk_resync(self) -> None:
        # Come goto: il camminatore consuma gli eventi del socket.
        self.perc.scr = None
        self._status()
        self.looked = False
        self.focus_zone = None
        self.focus_what = ""
        self.edge_move = None
        self.columns.clear()

    def _walk_facts(self, header: dict, reads: dict[str, list[str]], tag: str = "") -> list[str]:
        scope = header["id"].rsplit("/map/", 1)[0]
        ids = []
        for name, lines in reads.items():
            if not "".join(lines).strip():
                continue  # pagina non letta: un fact senza valore non si scrive
            fid = f"{scope}/map/fact/build_{route_slug('_'.join(x for x in (tag, name) if x))}"
            self.map.write({"id": fid, "kind": "fact", "title": f"Letto da {header['id'].rsplit('/', 1)[1]}: {name}",
                            "value": "\n".join(lines), "read_at": datetime.now(UTC).isoformat(timespec="seconds")},
                           f"Letto dal camminatore, corsa {self.workdir.name}.")
            ids.append(fid)
        return ids

    def _walk_text(self, id: str, res, facts: list[str]) -> str:
        if res.ok:
            out = f"percorri {id}: ok ({res.done} passi)"
        else:
            out = f"percorri {id}: fermato {json.dumps(res.stop, ensure_ascii=False)} dopo {res.done} passi"
        return out + (f"; fatti in bozza: {', '.join(facts)}" if facts else "")

    def tool_percorri(self, id: str, params: dict | None = None) -> str:
        from .walk import walk

        setup = self._walk_setup(id)
        if isinstance(setup, str):
            return setup
        header, eyes, d = setup
        params = {k: str(v) for k, v in (params or {}).items()}
        res = walk(d, header, eyes, params, owner=self.owner, map_=self.map)
        facts = self._walk_facts(header, res.reads, "_".join(params.values()))
        self._walk_resync()
        self.last_act_ok = res.ok
        return f"{self._walk_text(id, res, facts)}\n{self.tool_observe(1)}"

    def tool_percorri_tutti(self, id: str, next: str, key: str = "focus", max: int = 50,
                            params: dict | None = None) -> str:
        from .walk import _act, sweep, walk

        setup = self._walk_setup(id)
        if isinstance(setup, str):
            return setup
        header, eyes, d = setup
        params = {k: str(v) for k, v in (params or {}).items()}
        keyed = eyes.title if key == "title" else eyes.focused
        last = {}

        def body():
            last["res"] = walk(d, header, eyes, params, owner=self.owner, map_=self.map)
            return last["res"]

        items = sweep(body, lambda: _act(d, next) not in (None, "none"), keyed, max)
        lines, facts = [], []
        for k, res in items:
            f = self._walk_facts(header, res.reads, "_".join([*params.values(), str(k or "")]))
            facts += f
            lines.append(self._walk_text(f"{id} [{k}]", res, f))
        self._walk_resync()
        self.last_act_ok = bool(items) and all(r.ok for _, r in items)
        return f"percorri_tutti {id}: {len(items)} elementi\n" + "\n".join(lines) + f"\n{self.tool_observe(1)}"
