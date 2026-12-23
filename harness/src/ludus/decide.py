"""Decisioni rapide (noul/choice/score) per l'harness: System One (livello urgente), ripiego su Jev.

ARCHITETTURA §8.4: System One per le decisioni su testo, con `X-Service-Tier: urgent` (il testo può
uscire verso i fornitori di ai-stack: niente segreti né dati personali); Jev diretto solo se System One
non risponde. Le immagini vanno solo a Jev. Mai nel ciclo veloce; chi chiama ha sempre un comportamento
senza AI per None.
"""

from __future__ import annotations

import base64
import http.client
import json
import os
import queue
import threading
import urllib.error
import urllib.request
import uuid
from dataclasses import dataclass

# Su ludus-pc System One arriva dal servizio utente ludus-systemone-tunnel (inoltro SSH verso
# dev-server): nessuna porta del server è aperta, quindi l'URL resta su loopback.
SYSTEMONE_URL = "http://127.0.0.1:11436"
JEV_URL = "https://api.typesafe.ai"


@dataclass(frozen=True)
class Decision:
    answers: dict
    backend: str  # `usage.backend` di System One; "systemone" se manca, "jev" per il ripiego diretto
    service_tier: str | None = None  # livello servito (`usage.service_tier`), per il log
    downgrade: str | None = None  # perché non è stato servito il livello chiesto (`usage.downgrade`)


def _post(
    url: str, body: dict, timeout: float, key: str | None = None, extra: dict | None = None
) -> dict | None:
    """`_request` con `timeout` sull'intera chiamata: quello di urllib vale per ogni lettura dal socket,
    e una risposta a gocce non lo raggiungerebbe mai. None anche allo scadere."""
    done: queue.SimpleQueue = queue.SimpleQueue()

    def run() -> None:
        try:
            done.put((_request(url, body, timeout, key, extra), None))
        except Exception as e:  # noqa: BLE001 — risale a chi chiama
            done.put((None, e))

    threading.Thread(target=run, daemon=True, name="decide").start()
    try:
        out, error = done.get(timeout=timeout)
    except queue.Empty:
        return None
    if error:
        raise error
    return out


def _request(
    url: str, body: dict, timeout: float, key: str | None, extra: dict | None
) -> dict | None:
    """None: nessuna risposta (rete, timeout, 5xx). {}: risposta arrivata ma inservibile."""
    headers = {"Content-Type": "application/json", **(extra or {})}
    if key:
        headers["Authorization"] = f"Bearer {key}"
    req = urllib.request.Request(
        f"{url}/v1/systemone", data=json.dumps(body).encode(), headers=headers, method="POST"
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            out = json.loads(resp.read())
    except urllib.error.HTTPError as e:
        return None if e.code >= 500 else {}
    except (OSError, http.client.HTTPException):  # URLError e TimeoutError sono OSError
        return None
    except (ValueError, RecursionError):  # JSON rotto o annidato oltre misura
        return {}
    return out if isinstance(out, dict) else {}


def _systemone(body: dict, timeout: float, *, urgent: bool = True) -> dict | None:
    """Chiamata a System One, di norma al livello urgente (stessi tre esiti di `_post`)."""
    env = os.environ
    return _post(
        env.get("LUDUS_SYSTEMONE_URL", SYSTEMONE_URL),
        {"model": env.get("LUDUS_SYSTEMONE_MODEL", "decider-2b"), **body},
        timeout,
        env.get("LUDUS_SYSTEMONE_KEY"),
        {"X-Service-Tier": "urgent"} if urgent else None,
    )


def decide(state: dict | str, questions: dict) -> Decision | None:
    """Chiede a System One e, solo se non risponde, a Jev. None senza una risposta utilizzabile."""
    env = os.environ
    body = {"state": state, "questions": questions}
    out = _systemone(body, float(env.get("LUDUS_SYSTEMONE_TIMEOUT_S", "1.5")))
    if out is not None:
        if not isinstance(out.get("answers"), dict):
            return None
        usage = out.get("usage")
        usage = usage if isinstance(usage, dict) else {}
        return Decision(
            out["answers"],
            usage.get("backend") or "systemone",
            usage.get("service_tier"),
            usage.get("downgrade"),
        )
    key = env.get("TYPESAFE_API_KEY")
    if not key:
        return None
    out = _post(
        env.get("LUDUS_JEV_URL", JEV_URL),
        {"model": env.get("LUDUS_JEV_MODEL", "jev-latest"), **body},
        float(env.get("LUDUS_JEV_TIMEOUT_S", "0.6")),
        key,
    )
    if out and isinstance(out.get("answers"), dict):
        return Decision(out["answers"], "jev")
    return None

# Formulazione misurata (MISURE §F2.6): «serve agire ora?» dà sì a tutto (2/13), elencare cosa conta come sorpresa 13/13.
GATE_Q = (
    "Is something unexpected or important happening (a notification, an unknown screen, a failed action, "
    "or the goal being reached), as opposed to routine progress such as moving the focus?"
)
VERIFY_Q = "Does the observation after the action match the expected outcome?"


def _noul(state: str, instructions: str, threshold: float) -> bool | None:
    d = decide(state, {"q": {"type": "noul", "instructions": instructions}})
    try:
        p = float(d.answers["q"]["noul"]) if d else None
    except (KeyError, TypeError, ValueError, OverflowError):
        return None
    if p is None:
        return None
    if p >= threshold:
        return True
    if p <= 1 - threshold:
        return False
    return None


def gate(goal: str, obs_text: str, *, threshold: float = 0.7) -> bool | None:
    """True se serve svegliare l'agente, False se no, None se non risponde o è incerto."""
    return _noul(
        f"Goal: {goal}\nCurrent observation:\n{obs_text}",
        GATE_Q,
        threshold,
    )


def verify(expect: str, before: str, after: str, *, threshold: float = 0.7) -> bool | None:
    """True se dopo l'azione l'esito è quello atteso, False se no, None se non risponde o è incerto."""
    return _noul(
        f"Expected outcome: {expect}\nObservation before the action:\n{before}\n"
        f"Observation after the action:\n{after}",
        VERIFY_Q,
        threshold,
    )


def classify_screen(
    png: bytes,
    candidates: dict[str, str],
    *,
    threshold: float = 0.6,
    instructions: str = "Which screen is shown in `screen`?",
) -> tuple[str, float] | None:
    """Classe dell'immagine (id, confidenza) con Jev `choice`; solo Jev vede le immagini."""
    env = os.environ
    key = env.get("TYPESAFE_API_KEY")
    if not key or not candidates:
        return None
    ref = f"{uuid.uuid4()}-screen"
    fmt = "jpg" if png[:3] == b"\xff\xd8\xff" else "png"
    body = {
        "model": env.get("LUDUS_JEV_MODEL", "jev-latest"),
        "state": {"screen": ref},
        "assets": {ref: {"type": "image", "format": fmt, "data_base64": base64.b64encode(png).decode()}},
        "questions": {
            "screen": {
                "type": "choice",
                "instructions": instructions,
                "criteria": candidates,
            }
        },
    }
    out = _post(
        env.get("LUDUS_JEV_URL", JEV_URL),
        body,
        float(env.get("LUDUS_JEV_TIMEOUT_S", "0.6")),
        key,
        {"TypeSafe-Danger-Zone-Images": "true"},
    )
    try:
        a = out["answers"]["screen"]
        choice, conf = a["choice"], float(a["confidence"])
    except (KeyError, TypeError, ValueError, OverflowError):
        return None
    # `not >=` e non `<`: una confidenza NaN non passa.
    if not isinstance(choice, str) or choice not in candidates or not conf >= threshold:
        return None
    return choice, conf
