"""Workspace degli artefatti dell'agente (ARCHITETTURA §9): file versionati, registry.jsonl, git.

Il registro è append-only: ogni cambio di stato o contatore aggiunge un record per la stessa
(id, versione) e l'ultimo vince. Nessun percorso assoluto fuori da `root`, così funziona anche
nella sandbox del REPL con root sotto /work.
"""

import json
import os
import re
import subprocess
from datetime import datetime
from pathlib import Path

from ludus import lan

AUTHOR = "ludus-agent"
_GIT_ENV = {
    "GIT_AUTHOR_NAME": AUTHOR,
    "GIT_AUTHOR_EMAIL": "ludus-agent@ludus.local",
    "GIT_COMMITTER_NAME": AUTHOR,
    "GIT_COMMITTER_EMAIL": "ludus-agent@ludus.local",
}
_DIRS = ("ps5/screens", "ps5/macros", "ps5/triggers", "games", "shared")
# kind → estensione
# Pattern di `id` in proto/schemas/registry.schema.json (§9): un id fuori pattern rende il registro non valido
# (dal vivo 2026-11-28: la macro «home_a_riga_icone_libreria» del 2026-10-31 nel workspace vero).
_ID_RE = re.compile(r"^(ps5|shared|games/[a-z0-9_-]+)/[a-z0-9_./-]+$")

_KINDS = {
    "macro": ".lan", "trigger": ".json", "nav": ".md",
    "page": ".md", "route": ".md", "lesson": ".md", "fact": ".md",
    # il sidecar del campione (sound.schema.json); il .wav con lo stesso nome lo scrive `ludus sound cut`
    "sound": ".json",
}
# fallimenti di fila oltre i quali una voce va riverificata (ARCHITETTURA §9.1)
RECHECK_STREAK = 2
_RULE_REQUIRED = ("id", "owner", "scope", "when", "do")


class RegistryError(ValueError):
    pass


def _now() -> str:
    return datetime.now().astimezone().isoformat(timespec="seconds")


def default_root() -> Path:
    return Path(os.environ.get("LUDUS_WORKSPACE") or Path.home() / "ludus-workspace")


def _validate_json(text: str, schema: str) -> dict:
    """Valida `text` con `proto/schemas/<schema>.schema.json`; senza jsonschema o senza lo schema,
    controlla solo i campi obbligatori delle regole."""
    try:
        doc = json.loads(text)
    except json.JSONDecodeError as e:
        raise RegistryError(f"{schema} non è JSON: {e}") from None
    schema_path = Path(__file__).resolve().parents[3] / "proto" / "schemas" / f"{schema}.schema.json"
    try:
        from jsonschema import Draft202012Validator
    except ImportError:
        Draft202012Validator = None
    if Draft202012Validator is None or not schema_path.exists():
        if schema == "rule" and (not isinstance(doc, dict) or any(k not in doc for k in _RULE_REQUIRED)):
            raise RegistryError(f"regola: servono i campi {_RULE_REQUIRED}")
        return doc
    errors = list(Draft202012Validator(json.loads(schema_path.read_text())).iter_errors(doc))
    if errors:
        raise RegistryError(f"{schema} non valido: {errors[0].message}")
    return doc


# Tetto di durata del `do` di una regola di assistenza (ARCHITETTURA §6, K3).
ASSIST_MAX_MS = 1000
# Pausa del mixer fra i passi di una sequenza (`STEP_GAP_MS` in crates/ludus-reflex): il demone la conta.
STEP_GAP_MS = 40


def _assist_ms(node: dict) -> int:
    """Durata del `do` di una regola assist; `RegistryError` per ciò che non è tasto o grilletto."""
    kind = node["kind"]
    if kind == "press":
        if node["button"] == "PS":
            raise RegistryError("assist: PS non è ammesso")
        return node["hold_ms"]
    if kind == "trigger":
        return node["ms"]
    if kind == "parallel":
        return max(t.get("at_ms", 0) + _assist_ms(t["action"]) for t in node["tracks"])
    if kind == "sequence":
        steps = node["steps"]
        return sum(_assist_ms(s) for s in steps) + STEP_GAP_MS * (len(steps) - 1)
    raise RegistryError(f"assist: solo tasti e grilletti, non {kind}")


def _validate_rule(text: str) -> None:
    rule = _validate_json(text, "rule")
    if isinstance(rule, dict) and rule.get("assist"):
        try:
            ms = _assist_ms(lan.parse(rule["do"]))
        except lan.LanError as e:
            raise RegistryError(f"assist: do non è LAN: {e}") from None
        if ms > ASSIST_MAX_MS:
            raise RegistryError(f"assist: do dura {ms} ms, oltre {ASSIST_MAX_MS}")


class Workspace:
    def __init__(self, root: str | Path | None = None):
        self.root = Path(root) if root is not None else default_root()
        self.registry_path = self.root / "registry.jsonl"

    # --- struttura e git ---

    def init(self) -> None:
        """Crea ciò che manca; non tocca file, cartelle né repo esistenti."""
        self.root.mkdir(parents=True, exist_ok=True)
        for d in _DIRS:
            (self.root / d).mkdir(parents=True, exist_ok=True)
        if not self.registry_path.exists():
            self.registry_path.touch()
        if not (self.root / ".git").exists():
            self._git("init", "-q")

    def _git(self, *args: str) -> str:
        r = subprocess.run(
            ["git", "-C", str(self.root), *args],
            check=False, capture_output=True, text=True, env={**os.environ, **_GIT_ENV},
        )
        if r.returncode != 0:
            raise RegistryError(f"git {args[0]}: {r.stderr.strip()}")
        return r.stdout.strip()

    # --- registro ---

    def _read(self) -> dict[tuple[str, int], dict]:
        """Ultimo record per (id, versione). Una lettura fallita solleva: non è «vuoto»."""
        if not self.registry_path.exists():
            return {}
        latest: dict[tuple[str, int], dict] = {}
        for n, line in enumerate(self.registry_path.read_text().splitlines(), 1):
            if not line.strip():
                continue
            try:
                rec = json.loads(line)
            except json.JSONDecodeError as e:
                raise RegistryError(f"registry.jsonl riga {n}: {e}") from None
            latest[(rec["id"], rec["version"])] = rec
        return latest

    def _append(self, rec: dict) -> dict:
        with self.registry_path.open("a+b") as f:
            # Una riga completa ma senza a capo (scrittura interrotta sull'ultimo byte) si fonderebbe con la
            # successiva, rendendo illeggibile l'intero registro.
            torn = f.seek(0, os.SEEK_END) > 0 and f.seek(-1, os.SEEK_END) >= 0 and f.read(1) != b"\n"
        with self.registry_path.open("a") as f:
            f.write(("\n" if torn else "") + json.dumps(rec, ensure_ascii=False) + "\n")
        return rec

    def _record(self, id: str, version: int) -> dict:
        rec = self._read().get((id, version))
        if rec is None:
            raise RegistryError(f"{id} v{version} non esiste")
        return rec

    # --- ciclo di vita ---

    def draft(self, kind: str, id: str, body: str | dict, author: str = AUTHOR) -> dict:
        if kind not in _KINDS:
            raise RegistryError(f"kind «{kind}» non supportato ({', '.join(_KINDS)})")
        if ".." in id.split("/") or not _ID_RE.match(id):
            raise RegistryError(f"id non valido: {id} (es. ps5/macros/nome, shared/…, games/<gioco>/…)")
        text = body if isinstance(body, str) else json.dumps(body, indent=2, ensure_ascii=False)
        try:
            if kind == "macro":
                lan.parse(text)
            elif kind == "trigger":
                _validate_rule(text)
            elif kind == "sound":
                _validate_json(text, "sound")
            elif not text.strip():
                raise RegistryError(f"{kind} vuoto")
        except lan.LanError as e:
            raise RegistryError(f"macro non valida: {e}") from None

        versions = [v for (i, v) in self._read() if i == id]
        version = max(versions, default=0) + 1
        # Un file senza record (processo morto fra scrittura e registro) non si sovrascrive: si salta il numero.
        while (self.root / f"{id}.v{version}{_KINDS[kind]}").exists():
            version += 1
        rel = f"{id}.v{version}{_KINDS[kind]}"
        path = self.root / rel
        self.init()
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text if text.endswith("\n") else text + "\n")
        rec = {
            "id": id, "kind": kind, "version": version, "author": author, "state": "draft",
            "path": rel, "created": _now(),
        }
        if versions:
            rec["supersedes"] = max(versions)
        return self._append(rec)

    def mark_tested(self, id: str, version: int, evidence: dict) -> dict:
        """`evidence`: {kind: clip|sandbox|live, result: pass|fail, ref?, detail?}.
        Con result=fail il test è registrato ma lo stato resta com'è."""
        rec = dict(self._record(id, version))
        if rec["state"] in ("promoted", "retired"):
            raise RegistryError(f"{id} v{version} è {rec['state']}")
        test = {"at": _now(), **evidence}
        if test.get("result") not in ("pass", "fail"):
            raise RegistryError("evidence.result deve essere pass o fail")
        rec["tests"] = [*rec.get("tests", []), test]
        if test["result"] == "pass":
            rec["state"] = "tested"
        return self._append(rec)

    def promote(self, id: str, version: int) -> dict:
        rec = dict(self._record(id, version))
        if rec["state"] != "tested":
            raise RegistryError(f"{id} v{version} è {rec['state']}: si promuove solo da provato")
        self._git("add", "--", rec["path"], "registry.jsonl")
        self._git("commit", "-q", "--allow-empty", "-m", f"promosso {id} v{version}")
        rec["commit"] = self._git("rev-parse", "--short", "HEAD")
        rec["state"] = "promoted"
        self._append(rec)
        self._git("add", "--", "registry.jsonl")
        self._git("commit", "-q", "-m", f"registro: {id} v{version} promosso")
        return rec

    def retire(self, id: str, version: int, reason: str) -> dict:
        rec = dict(self._record(id, version))
        rec["state"] = "retired"
        rec["retired_reason"] = reason
        return self._append(rec)

    def record_use(self, id: str, version: int, ok: bool, ps5_version: str | None = None) -> dict:
        rec = dict(self._record(id, version))
        key = "successes" if ok else "failures"
        rec["successes"] = rec.get("successes", 0)
        rec["failures"] = rec.get("failures", 0)
        rec[key] += 1
        if ok:
            rec["fail_streak"] = 0
            rec["last_ok"] = _now()
            rec["recheck"] = False
            if ps5_version:
                rec["ps5_version"] = ps5_version
        else:
            rec["fail_streak"] = rec.get("fail_streak", 0) + 1
            if rec["fail_streak"] >= RECHECK_STREAK:
                rec["recheck"] = True
        return self._append(rec)

    def set_recheck(self, id: str, version: int, value: bool = True) -> dict:
        rec = dict(self._record(id, version))
        rec["recheck"] = value
        return self._append(rec)

    # --- consultazione ---

    def find(self, kind: str | None = None, state: str | None = None) -> list[dict]:
        return [
            r for r in self._read().values()
            if (kind is None or r["kind"] == kind) and (state is None or r["state"] == state)
        ]

    def get(self, id: str) -> dict | None:
        promoted = [r for r in self.find(state="promoted") if r["id"] == id]
        return max(promoted, key=lambda r: r["version"], default=None)

    def read_body(self, rec: dict) -> str:
        return (self.root / rec["path"]).read_text()
