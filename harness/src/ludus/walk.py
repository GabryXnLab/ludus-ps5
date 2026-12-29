"""Camminatore: esegue `route.exec` (ARCHITETTURA §9.1, contratto K2) ad anello chiuso, senza LLM.

Ogni passo `do` aspetta l'effetto e verifica `expect`; un ritentativo, poi stop con l'osservazione. `focus` va per
etichetta, `read` legge la pagina, `risk: confirm` chiede al proprietario prima del ✕. Algoritmo:
handoff/traccia-d/FASE-A.md §Camminatore. Gli occhi (OCR di titolo, pagina, fuoco) li passa il chiamante.
"""

from __future__ import annotations

import re
import time
from collections.abc import Callable
from dataclasses import dataclass, field
from typing import Protocol

from .daemon import DaemonError
from .nav import EFFECT_WAIT_S, _has_x

ACTION_WAIT_S = 3.0  # attesa massima della fine dell'azione e del suo effetto
RETRY_S = 1.0  # pausa prima dell'unico ritentativo di verifica
_END = {"action.done": True, "action.cancelled": False, "action.preempted": False}


class Eyes(Protocol):
    def title(self) -> str: ...  # fascia del titolo (OCR, ~110 ms)
    def page(self) -> list[str]: ...  # pagina intera
    def focused(self) -> str | None: ...  # etichetta a fuoco; None se non si legge
    def snap(self) -> str: ...  # percorso di un frame per `look` del ✕


@dataclass
class WalkResult:
    ok: bool
    done: int = 0  # passi completati
    reads: dict[str, list[str]] = field(default_factory=dict)
    # al primo passo fallito: indice, motivo, atteso, osservato
    stop: dict | None = None


def _fill(value, params: dict[str, str]):
    if isinstance(value, str):
        return re.sub(r"<([a-z0-9_]+)>", lambda m: params.get(m.group(1), m.group(0)), value)
    if isinstance(value, dict):
        return {k: _fill(v, params) for k, v in value.items()}
    return value


def _fill_step(step: dict, params: dict[str, str]) -> dict:
    """In `focus` ed `expect`, che sono regex, il valore di un parametro vale alla lettera."""
    literal = {k: re.escape(v) for k, v in params.items()}
    return {k: _fill(v, literal if k in ("focus", "expect") else params) for k, v in step.items()}


def _act(daemon, lan: str, **extra) -> str | None:
    """Manda `act` e ne aspetta la fine e l'effetto; restituisce l'effetto ("none" se non arriva), None se fallita."""
    try:
        aid = daemon.request("act", lan=lan, **extra)["action_id"]
    except DaemonError:
        return None
    end = time.monotonic() + ACTION_WAIT_S
    finished = False
    while not finished:
        e = daemon.next_event(end - time.monotonic())
        if e is None:
            return None
        if e.get("type") in _END and e.get("action_id") == aid:
            if not _END[e["type"]]:
                return None
            finished = True
    effect_end = time.monotonic() + EFFECT_WAIT_S
    while (e := daemon.next_event(effect_end - time.monotonic())) is not None:
        if e.get("type") == "action.effect" and e.get("action_id") == aid:
            return e.get("effect") or "none"
    return "none"


def _check(expect: dict, effect: str, eyes: Eyes) -> str | None:
    """None se `expect` è soddisfatto, sennò l'osservazione che non torna."""
    if "effect" in expect and expect["effect"] != effect:
        return f"effetto {effect}"
    if "title" in expect:
        title = eyes.title()
        if not re.search(expect["title"], title, re.IGNORECASE):
            return f"titolo «{title}»"
    if "text" in expect:
        page = "\n".join(eyes.page())
        if not re.search(expect["text"], page, re.IGNORECASE):
            return f"pagina «{page[:200]}»"
    return None


def _approved(answer: str | None) -> bool:
    return bool(answer) and answer.strip().lower().startswith("approvato")


def walk(daemon, route: dict, eyes: Eyes, params: dict[str, str] | None = None, owner: Callable | None = None,
         blind: bool = False, pause: Callable[[float], None] = time.sleep, map_=None) -> WalkResult:
    """Esegue `route["exec"]`. `owner(domanda) → risposta | None` (`ludus.owner.gateway_owner`): senza, un passo
    `risk: confirm` ferma il cammino. `blind`: solo le azioni, senza verifiche (misura DA.6). Con `map_` l'esito (riuscito o
    fallito) va in `Map.outcome`."""
    params = params or {}
    res = WalkResult(ok=False)

    def stop(i: int, reason: str, expected=None, observed=None) -> WalkResult:
        res.stop = {"step": i, "reason": reason, "expected": expected, "observed": observed}
        if map_ is not None and not blind:
            map_.outcome(route["id"], False)
        return res

    for i, raw in enumerate(route["exec"]):
        step = _fill_step(raw, params)
        if "do" in step:
            lan, expect = step["do"], step.get("expect") or {}
            extra = {}
            if _has_x(lan):
                if step.get("risk") == "confirm" and not blind:
                    question = f"{route['id']}: sto per premere ✕ ({expect or lan}). Procedo?"
                    if owner is None or not _approved(owner(question)):
                        return stop(i, "non approvato", expect)
                    daemon.request("approve", ttl_ms=10_000)
                extra = {"look": eyes.snap(), "expect": expect.get("title") or expect.get("text") or route["title"]}
            effect = _act(daemon, lan, **extra)
            if effect is None:
                return stop(i, "azione non finita", expect)
            if not blind and expect:
                seen = _check(expect, effect, eyes)
                if seen is not None:
                    pause(RETRY_S)
                    seen = _check(expect, effect, eyes)
                if seen is not None:
                    return stop(i, "expect", expect, seen)
        elif "focus" in step:
            if blind:
                for _ in range(step.get("n", 0)):
                    if _act(daemon, step["via"]) is None:
                        return stop(i, "azione non finita", step["focus"])
            else:
                label = None
                for _ in range(step.get("max", 12) + 1):
                    label = eyes.focused()
                    if label is None and "n" in step:
                        # fuoco illeggibile: il conteggio registrato
                        for _ in range(step["n"]):
                            _act(daemon, step["via"])
                        break
                    if label is not None and re.search(step["focus"], label, re.IGNORECASE):
                        break
                    if _act(daemon, step["via"]) is None:
                        return stop(i, "azione non finita", step["focus"], label)
                else:
                    return stop(i, "focus non trovato", step["focus"], label)
        else:
            res.reads[step["read"]] = eyes.page()
        res.done = i + 1
    res.ok = True
    if map_ is not None and not blind:
        map_.outcome(route["id"], True)
    return res


def sweep(body: Callable[[], object], next_: Callable[[], bool], key: Callable[[], str | None], max_: int = 50) -> list:
    """Ripete `body` su ogni elemento: legge `key` (es. il nome dopo la selezione), poi `next_` (False = nessun
    effetto). Si ferma quando la chiave si ripete, quando `next_` non ha effetto o a `max_`. Restituisce
    [(chiave, esito di body)]."""
    out, seen = [], set()
    for _ in range(max_):
        k = key()
        if k in seen:
            break
        seen.add(k)
        out.append((k, body()))
        if not next_():
            break
    return out
