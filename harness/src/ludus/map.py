"""Mappa: memoria durevole dell'agente sopra il registry (ARCHITETTURA §9.1).

La verità sono i file `<ambito>/map/<kind>/<nome>.vN.md` e `registry.jsonl`; `map.sqlite` è un
indice FTS5 derivato, sempre ricostruibile.
"""

import json
import math
import re
import sqlite3
import unicodedata

from ludus.registry import AUTHOR, RegistryError, Workspace

KINDS = ("page", "route", "lesson", "fact")
# Jaccard sulle parole di title+contenuto: sopra la soglia due voci dello stesso kind e ambito
# sono la stessa conoscenza riscritta (tarata in test_map: riscritture ~0.8-0.9, voci diverse < 0.5)
SIMILARITY = 0.7
# Indice nel prompt: solo route e lesson (le page e i fact si trovano con recall), al più INDEX_MAX righe,
# perché il prompt di sistema resti quasi costante al crescere della mappa (M8: +247 % a 200 voci con una riga per voce)
INDEX_KINDS, INDEX_MAX = ("route", "lesson"), 6
_ID = re.compile(r"^(ps5|shared|games/[a-z0-9_-]+)/map/(page|route|lesson|fact)/[a-z0-9_]+$")
_REQUIRED = {
    "page": ("screen_title", "items"),
    "route": ("from", "to", "steps"),
    "lesson": ("text",),
    "fact": ("value", "read_at"),
}
_ALLOWED = {
    "id", "kind", "title", "tags", "screen_title", "items", "exits", "from", "to", "steps",
    "text", "evidence", "value", "read_at", "exec", "params", "source",
}
_ROUTE_ONLY = ("exec", "params", "source")
_X = re.compile(r"(^|\s)X(\s|:|$)")
_FTS_FIELDS = ("title", "tags", "screen_title", "items", "steps", "text", "value")
_CONTENT_FIELDS = {
    "page": ("screen_title", "items"), "route": ("steps",), "lesson": ("text",), "fact": ("value",),
}


class MapError(RegistryError):
    pass


def _scope(id: str) -> str:
    return id.split("/map/", 1)[0]


def _words(text: str) -> set[str]:
    plain = unicodedata.normalize("NFD", text.lower())
    plain = "".join(c for c in plain if not unicodedata.combining(c))
    return set(re.findall(r"\w+", plain))


def _flat(value) -> str:
    return " ".join(value) if isinstance(value, list) else str(value or "")


def _content_words(h: dict) -> set[str]:
    return _words(" ".join([h["title"], *(_flat(h.get(f)) for f in _CONTENT_FIELDS[h["kind"]])]))


def _check_header(h: dict) -> None:
    if not isinstance(h, dict):
        raise MapError("intestazione non è un oggetto")
    for k in ("id", "kind", "title"):
        if k not in h:
            raise MapError(f"intestazione: manca «{k}»")
    if h["kind"] not in KINDS:
        raise MapError(f"kind «{h['kind']}» non valido")
    if not isinstance(h["id"], str) or not _ID.match(h["id"]) or h["id"].split("/")[-2] != h["kind"]:
        raise MapError(f"id non valido o incoerente col kind: {h['id']}")
    if not 3 <= len(h["title"]) <= 100:
        raise MapError("title deve avere 3-100 caratteri")
    extra = set(h) - _ALLOWED
    if extra:
        raise MapError(f"campi non ammessi: {sorted(extra)}")
    for k in _REQUIRED[h["kind"]]:
        if not h.get(k):
            raise MapError(f"{h['kind']}: manca «{k}»")
    if h["kind"] != "route" and any(k in h for k in _ROUTE_ONLY):
        raise MapError(f"{h['kind']}: exec, params e source valgono solo per una route")
    for i, step in enumerate(h.get("exec") or []):
        _check_step(i, step)


def _check_step(i: int, step) -> None:
    """Passo di `route.exec` (ARCHITETTURA §9.1): do+expect, focus+via, read."""
    if not isinstance(step, dict):
        raise MapError(f"exec[{i}]: non è un oggetto")
    if "do" in step:
        if _X.search(str(step["do"])) and not step.get("expect"):
            raise MapError(f"exec[{i}]: «{step['do']}» con ✕ senza expect")
        if step.get("risk", "none") not in ("none", "confirm"):
            raise MapError(f"exec[{i}]: risk «{step['risk']}» non valido (none|confirm)")
    elif "focus" in step:
        if step.get("via") not in ("UP", "DN", "LT", "RT"):
            raise MapError(f"exec[{i}]: focus senza via UP|DN|LT|RT")
    elif "read" not in step:
        raise MapError(f"exec[{i}]: atteso do, focus o read")


def _split(text: str) -> tuple[dict, str]:
    first, _, body = text.partition("\n")
    try:
        header = json.loads(first)
    except json.JSONDecodeError as e:
        raise MapError(f"intestazione illeggibile: {e}") from None
    _check_header(header)
    return header, body


def _reliability(rec: dict) -> float:
    s, f = rec.get("successes", 0), rec.get("failures", 0)
    return (s + 1) / (s + f + 2)


def _query(text: str) -> str:
    words = sorted(_words(text))
    return " OR ".join(f'"{w}"' for w in words)


class Map:
    def __init__(self, workspace: Workspace):
        self.ws = workspace
        self.db_path = workspace.root / "map.sqlite"

    # --- lettura dei record correnti ---

    def _live(self) -> dict[str, list[dict]]:
        """Versioni non ritirate per id (solo kind della mappa), dalla più vecchia."""
        live: dict[str, list[dict]] = {}
        for rec in self.ws.find():
            if rec["kind"] in KINDS and rec["state"] != "retired":
                live.setdefault(rec["id"], []).append(rec)
        for recs in live.values():
            recs.sort(key=lambda r: r["version"])
        return live

    def _current(self) -> dict[str, dict]:
        """Versione attiva per id: l'ultima tested/promoted, o la draft se non ce n'è.
        Una draft nuova non scalza una versione provata finché non passa tested."""
        cur: dict[str, dict] = {}
        for id, recs in self._live().items():
            proven = [r for r in recs if r["state"] in ("tested", "promoted")]
            cur[id] = (proven or recs)[-1]
        return cur

    def _newest(self) -> dict[str, dict]:
        return {id: recs[-1] for id, recs in self._live().items()}

    def _supersede_older(self, id: str, version: int) -> None:
        for rec in self._live().get(id, []):
            if rec["version"] < version:
                self.ws.retire(id, rec["version"], "superseded")

    def _load(self, rec: dict) -> tuple[dict, str]:
        try:
            return _split(self.ws.read_body(rec))
        except (OSError, UnicodeDecodeError) as e:
            raise MapError(f"{rec['id']}: file illeggibile: {e}") from None
        except MapError as e:
            raise MapError(f"{rec['id']}: {e}") from None

    # --- scrittura ---

    def write(self, header: dict, body: str = "", author: str = AUTHOR) -> dict:
        _check_header(header)
        header = dict(header)
        cur = self._newest()
        target = header["id"]
        if target not in cur:
            words = _content_words(header)
            best, best_sim = None, 0.0
            for other_id, rec in cur.items():
                if rec["kind"] != header["kind"] or _scope(other_id) != _scope(target):
                    continue
                other, _ = self._load(rec)
                ow = _content_words(other)
                sim = len(words & ow) / len(words | ow) if words | ow else 0.0
                if sim > best_sim:
                    best, best_sim = other_id, sim
            if best is not None and best_sim >= SIMILARITY:
                target = header["id"] = best
        prev = cur.get(target)
        if prev is not None:
            old_header, old_body = self._load(prev)
            if old_header == header and old_body.strip() == body.strip():
                return prev
        text = json.dumps(header, ensure_ascii=False) + "\n" + body.rstrip("\n") + "\n"
        rec = self.ws.draft(header["kind"], target, text, author)
        if prev is not None and prev["state"] == "draft":
            self.ws.retire(prev["id"], prev["version"], "superseded")
        self.rebuild_index()
        return rec

    def read(self, id: str, draft: bool = False) -> tuple[dict, str]:
        """Versione attiva; con `draft=True` l'ultima scritta anche se non ancora provata."""
        rec = (self._newest() if draft else self._current()).get(id)
        if rec is None:
            raise MapError(f"{id} non esiste")
        return self._load(rec)

    def state(self, id: str) -> str:
        rec = self._current().get(id)
        if rec is None:
            raise MapError(f"{id} non esiste")
        return rec["state"]

    def mark_tested(self, id: str, evidence: dict) -> dict:
        """Prova l'ultima versione; se passa, le precedenti si ritirano come superseded."""
        rec = self._newest().get(id)
        if rec is None:
            raise MapError(f"{id} non esiste")
        out = self.ws.mark_tested(id, rec["version"], evidence)
        if out["state"] in ("tested", "promoted"):
            self._supersede_older(id, out["version"])
        self.rebuild_index()
        return out

    # --- esiti e invalidazione ---

    def outcome(self, id: str, ok: bool, ps5_version: str | None = None, draft: bool = False) -> dict:
        """Esito d'uso della versione attiva (con `draft=True` dell'ultima scritta). Il primo
        esito ok di una draft la porta a tested e ritira le precedenti."""
        rec = (self._newest() if draft else self._current()).get(id)
        if rec is None:
            raise MapError(f"{id} non esiste")
        if ok and rec["state"] == "draft":
            self.ws.mark_tested(id, rec["version"], {"kind": "live", "result": "pass"})
            self._supersede_older(id, rec["version"])
        if ps5_version:
            self._track_ps5_version(ps5_version)
        return self.ws.record_use(id, rec["version"], ok, ps5_version)

    def _track_ps5_version(self, version: str) -> None:
        # File a parte e non il ps5_version dei record: questo si aggiorna solo con un uso ok, e un esito
        # fallito con la versione nuova rimarcherebbe tutto a ogni chiamata.
        path = self.ws.root / "ps5_version.txt"
        known = path.read_text().strip() if path.exists() else None
        if known == version:
            return
        if known is not None:
            self.mark_all_recheck()
        path.write_text(version + "\n")

    def mark_all_recheck(self) -> int:
        cur = self._current()
        for rec in cur.values():
            self.ws.set_recheck(rec["id"], rec["version"], True)
        return len(cur)

    # --- indice nel prompt ---

    def _listed(self, scope: str | None, include_draft: bool | tuple[str, ...] = False) -> list[dict]:
        """`include_draft`: True tutte le bozze, una tupla di kind solo le bozze di quei kind."""
        def ok(r: dict) -> bool:
            if r["state"] in ("tested", "promoted"):
                return True
            return r["state"] == "draft" and (include_draft is True or (bool(include_draft) and r["kind"] in include_draft))

        return [
            r for r in self._current().values()
            if ok(r) and not r.get("recheck")
            and (scope is None or r["id"].startswith(scope.rstrip("/") + "/"))
        ]

    def index(self, scope: str | None = None) -> list[str]:
        return [
            f"{r['id']} — {self._load(r)[0]['title']}"
            for r in sorted(self._listed(scope), key=lambda r: r["id"])
        ]

    def prompt_index(self, limit: int = INDEX_MAX) -> tuple[list[str], int]:
        """Righe dell'indice per il prompt (route e lesson più affidabili, ordinate per id) e quante voci verificate
        restano fuori (si raggiungono con recall)."""
        listed = self._listed(None)
        chosen = sorted((r for r in listed if r["kind"] in INDEX_KINDS), key=lambda r: (-_reliability(r), r["id"]))
        chosen = sorted(chosen[:limit], key=lambda r: r["id"])
        return [f"{r['id']} — {self._load(r)[0]['title']}" for r in chosen], len(listed) - len(chosen)

    # --- ricerca ---

    def rebuild_index(self) -> None:
        rows = []
        for rec in self._current().values():
            h, _ = self._load(rec)
            rows.append((rec["id"], *(_flat(h.get(f)) for f in _FTS_FIELDS)))
        self.db_path.unlink(missing_ok=True)
        self._exclude_from_git()
        con = sqlite3.connect(self.db_path)
        try:
            con.execute(
                "CREATE VIRTUAL TABLE m USING fts5(id UNINDEXED, "
                + ", ".join(_FTS_FIELDS)
                + ", tokenize='unicode61 remove_diacritics 2')"
            )
            con.executemany(f"INSERT INTO m VALUES ({','.join('?' * (len(_FTS_FIELDS) + 1))})", rows)
            con.commit()
        finally:
            con.close()

    def _exclude_from_git(self) -> None:
        exclude = self.ws.root / ".git" / "info" / "exclude"
        if exclude.parent.is_dir():
            old = exclude.read_text() if exclude.exists() else ""
            if "map.sqlite" not in old.split():
                exclude.write_text(old + ("" if old.endswith("\n") or not old else "\n") + "map.sqlite\n")

    def _fresh(self) -> bool:
        reg = self.ws.registry_path
        return self.db_path.exists() and (not reg.exists() or self.db_path.stat().st_mtime_ns > reg.stat().st_mtime_ns)

    def recall(
        self, query: str, k: int = 5, scope: str | None = None, include_draft: bool | tuple[str, ...] = False
    ) -> list[tuple[str, str, float]]:
        match = _query(query)
        if not match:
            return []
        if not self._fresh():
            self.rebuild_index()
        allowed = {r["id"]: r for r in self._listed(scope, include_draft)}
        con = sqlite3.connect(self.db_path)
        try:
            # pesi: title e tags contano più del corpo
            rows = con.execute(
                "SELECT id, title, bm25(m, 0.0, 3.0, 3.0, 2.0, 1.0, 1.0, 1.0, 1.0) FROM m WHERE m MATCH ?",
                (match,),
            ).fetchall()
        finally:
            con.close()
        out = [
            (i, t, -b * _reliability(allowed[i])) for i, t, b in rows
            if i in allowed and math.isfinite(b)
        ]
        out.sort(key=lambda x: (-x[2], x[0]))
        return out[:k]
