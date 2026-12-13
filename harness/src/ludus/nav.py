"""Grafo di navigazione schermata → azione → schermata e pathfinder `goto` senza LLM (F2.7).

Il grafo si impara dalle transizioni osservate (`record`, chiamato da `Agent.tool_act` e da `goto`).
File `nav.json` in `$LUDUS_WORKSPACE/ps5/` (ARCHITETTURA §9; il repo git di workspace è F2.12).
"""

from __future__ import annotations

import heapq
import json
import os
import time
from collections.abc import Container
from dataclasses import dataclass
from pathlib import Path

from . import lan
from .agent import _ACTION_END, count_x
from .daemon import Daemon, DaemonError

MIN_RATE = 0.3  # sotto questo tasso di successo l'arco non entra nei cammini
# Dal vivo (MISURE §Mappa, sessione 17) home → Impostazioni: action.done a 1,52 s, action.effect «screen» a 2,85 s,
# screen.changed a 3,59 s (il titolo passa dall'OCR). Con la sola finestra di settle_s l'arrivo era registrato come
# «nessun effetto» (12 volte su 29) e gli archi buoni uscivano dai cammini.
EFFECT_WAIT_S = 2.0  # attesa massima di action.effect dopo action.done
LATE_SCREEN_S = 2.0  # dopo un effetto «screen» senza screen.changed: attesa della classificazione


def workspace_dir() -> Path:
    return Path(os.environ.get("LUDUS_WORKSPACE") or Path.home() / "ludus-workspace")


def default_path() -> Path:
    return workspace_dir() / "ps5" / "nav.json"


@dataclass
class GotoResult:
    ok: bool
    steps: int
    screen: str | None
    reason: str  # arrivato | nessun cammino | passi | tempo | schermata sconosciuta | errore: …


class NavGraph:
    def __init__(self):
        # (src, lan, dst) → [successi, fallimenti]. dst == src conta i «nessun effetto» di (src, lan).
        self.edges: dict[tuple[str, str, str], list[int]] = {}

    # --- persistenza -----------------------------------------------------------------------
    @classmethod
    def load(cls, path: Path | None = None) -> NavGraph:
        """File assente = grafo vuoto; file illeggibile = errore (mai «vuoto» al posto di un guasto)."""
        g = cls()
        p = Path(path or default_path())
        if not p.exists():
            return g
        for src, lan_text, dst, ok, fail in json.loads(p.read_text(encoding="utf-8"))["edges"]:
            g.edges[(src, lan_text, dst)] = [ok, fail]
        return g

    def save(self, path: Path | None = None) -> None:
        p = Path(path or default_path())
        p.parent.mkdir(parents=True, exist_ok=True)
        rows = [[s, a, d, ok, fail] for (s, a, d), (ok, fail) in sorted(self.edges.items())]
        tmp = p.with_suffix(".tmp")
        tmp.write_text(json.dumps({"version": 1, "edges": rows}, ensure_ascii=False, indent=1), encoding="utf-8")
        tmp.replace(p)

    # --- apprendimento ---------------------------------------------------------------------
    def record(self, src: str, lan_text: str, dst: str, ok: bool = True) -> None:
        """`ok` con dst != src: transizione osservata. dst == src: nessun effetto. `ok=False`:
        l'azione attesa verso `dst` non c'è arrivata."""
        if not src or not dst or "?" in (src, dst) or "unknown" in (src, dst):
            return
        self.edges.setdefault((src, lan_text, dst), [0, 0])[0 if ok else 1] += 1

    def rate(self, src: str, lan_text: str, dst: str) -> float:
        ok, fail = self.edges.get((src, lan_text, dst), (0, 0))
        noeff = self.edges.get((src, lan_text, src), (0, 0))[0] if dst != src else 0
        total = ok + fail + noeff
        return ok / total if total else 0.0

    def goto(self, daemon: Daemon, target: str, **kw) -> GotoResult:
        """Vedi `_goto`."""
        return _goto(self, daemon, target, **kw)

    # --- cammini ---------------------------------------------------------------------------
    def path(self, src: str, dst: str, *, allow_x: bool | Container[str] = False) -> list[str] | None:
        """Azioni LAN del cammino più corto (peso 1/affidabilità), o None. Gli archi con tasso sotto
        `MIN_RATE` e, se `allow_x` è falso, quelli che contengono X restano fuori: X vuole look ed
        expect (guard.rs), che il pathfinder non ha. `allow_x` come insieme: X solo da quelle sorgenti."""
        if src == dst:
            return []
        adj: dict[str, list[tuple[str, str, float]]] = {}
        for s, a, d in self.edges:
            if d == s or (_has_x(a) and not (allow_x is True or (allow_x and s in allow_x))):
                continue
            r = self.rate(s, a, d)
            if r >= MIN_RATE:
                adj.setdefault(s, []).append((a, d, 1.0 / r))
        best = {src: 0.0}
        prev: dict[str, tuple[str, str]] = {}
        heap = [(0.0, src)]
        while heap:
            cost, u = heapq.heappop(heap)
            if u == dst:
                break
            if cost > best.get(u, float("inf")):
                continue
            for a, d, w in adj.get(u, ()):
                if cost + w < best.get(d, float("inf")):
                    best[d] = cost + w
                    prev[d] = (u, a)
                    heapq.heappush(heap, (cost + w, d))
        if dst not in prev:
            return None
        out = []
        node = dst
        while node != src:
            node, a = prev[node]
            out.append(a)
        return out[::-1]


def _has_x(lan_text: str) -> bool:
    try:
        return count_x(lan.parse(lan_text)) > 0
    except lan.LanError:
        return False


def _goto(
    graph: NavGraph,
    daemon: Daemon,
    target: str,
    *,
    max_steps: int = 12,
    timeout_s: float = 60.0,
    settle_s: float = 0.8,
    x_guard=None,
) -> GotoResult:
    """Porta la PS5 su `target` senza LLM: parte dalla schermata reale (`status`), esegue il primo
    passo del cammino, rilegge la schermata e ripianifica; ogni esito aggiorna `graph`.

    Gli archi con X restano esclusi, a meno di `x_guard`: callable senza argomenti che a ogni X
    dà `(frame_di_uno_snap_fresco, expect)`. Senza un look vero (un umano o l'LLM che guarda lo
    schermo) goto non deve premere X: la regola vale anche per lui (STATUS 2026-10-31)."""
    deadline = time.monotonic() + timeout_s
    steps = 0
    cur: str | None = None
    try:
        while True:
            _drain(daemon)
            cur = daemon.request("status")["status"].get("screen")
            if not cur:
                return GotoResult(False, steps, None, "schermata sconosciuta")
            if cur == target:
                return GotoResult(True, steps, cur, "arrivato")
            if steps >= max_steps:
                return GotoResult(False, steps, cur, "passi")
            if time.monotonic() >= deadline:
                return GotoResult(False, steps, cur, "tempo")
            # Una guardia con `sources` rifiuta il ✕ altrove: pianificarci sopra fa premere i passi prima del
            # rifiuto (cancello2-6 c10: PS verso il centro di controllo, poi ✕ rifiutato).
            allow = getattr(x_guard, "sources", True) if x_guard is not None else False
            route = graph.path(cur, target, allow_x=allow)
            if not route:
                return GotoResult(False, steps, cur, "nessun cammino")
            act, expected = route[0], _next_screen(graph, cur, route[0], target)
            extra = {}
            if _has_x(act):
                look, expect = x_guard()
                extra = {"look": look, "expect": expect}
            aid = daemon.request("act", lan=act, **extra)["action_id"]
            steps += 1
            actual = _observe(daemon, aid, cur, settle_s, max(deadline - time.monotonic(), 1.0))
            if actual is None:
                graph.record(cur, act, expected, ok=False)
            elif actual == cur:
                graph.record(cur, act, cur)
            else:
                graph.record(cur, act, actual)
                if actual != expected:
                    graph.record(cur, act, expected, ok=False)
    except DaemonError as e:
        return GotoResult(False, steps, cur, f"errore: {e}")


def _next_screen(graph: NavGraph, src: str, act: str, target: str) -> str:
    cands = [(graph.rate(s, a, d), d) for (s, a, d) in graph.edges if s == src and a == act and d != src]
    return max(cands)[1] if cands else target


def _drain(daemon: Daemon) -> None:
    while daemon.next_event(0.0) is not None:
        pass


def _observe(daemon: Daemon, aid: str, before: str, settle_s: float, wait_s: float) -> str | None:
    """Schermata dopo l'azione: l'ultimo `screen.changed` visto fino a `settle_s` dopo la fine
    dell'azione; senza eventi vale `before` (nessun effetto). None se l'azione non è finita."""
    end = time.monotonic() + wait_s
    screen = before
    done = False
    while not done:
        e = daemon.next_event(end - time.monotonic())
        if e is None:
            return None
        if e.get("type") == "screen.changed":
            screen = e["screen"]
        elif e.get("type") in _ACTION_END and e.get("action_id") == aid:
            done = _ACTION_END[e["type"]] == "ok" or None
            if not done:
                return None
    now = time.monotonic()
    settle_end, effect_end = now + settle_s, now + EFFECT_WAIT_S
    effect, changed = None, False
    while (e := daemon.next_event((settle_end if effect else max(settle_end, effect_end)) - time.monotonic())) is not None:
        if e.get("type") == "screen.changed":
            screen, changed = e["screen"], True
            if effect == "screen":  # la classificazione attesa è arrivata: basta la coda normale
                settle_end = time.monotonic() + settle_s
        elif e.get("type") == "action.effect" and e.get("action_id") == aid:
            effect = e.get("effect") or "?"
            if effect == "screen" and not changed:
                settle_end = max(settle_end, time.monotonic() + LATE_SCREEN_S)
    return screen
