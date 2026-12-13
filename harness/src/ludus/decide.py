"""Decisioni rapide (noul/choice/score) per l'harness: System One locale, ripiego su Jev.

ARCHITETTURA §8.4: System One (gratis) per le decisioni su testo, Jev come ripiego veloce
(le decisioni su immagini arriveranno con la percezione). Mai nel ciclo veloce; chi chiama ha sempre un comportamento senza AI per None.
"""

from __future__ import annotations

import base64
import json
import os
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
    backend: str  # "systemone" | "jev"


def _post(
    url: str, body: dict, timeout: float, key: str | None = None, extra: dict | None = None
) -> dict | None:
    headers = {"Content-Type": "application/json", **(extra or {})}
    if key:
        headers["Authorization"] = f"Bearer {key}"
    req = urllib.request.Request(
        f"{url}/v1/systemone", data=json.dumps(body).encode(), headers=headers, method="POST"
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.loads(resp.read())
    except (urllib.error.URLError, TimeoutError, OSError, ValueError):
        return None


def decide(state: dict | str, questions: dict) -> Decision | None:
    """Chiede a System One e, se non risponde in tempo, a Jev. None se nessuno dei due risponde."""
    env = os.environ
    body = {"state": state, "questions": questions}
    out = _post(
        env.get("LUDUS_SYSTEMONE_URL", SYSTEMONE_URL),
        {"model": env.get("LUDUS_SYSTEMONE_MODEL", "decider-2b"), **body},
        float(env.get("LUDUS_SYSTEMONE_TIMEOUT_S", "1.5")),
        env.get("LUDUS_SYSTEMONE_KEY"),
    )
    if out and "answers" in out:
        return Decision(out["answers"], "systemone")
    key = env.get("TYPESAFE_API_KEY")
    if not key:
        return None
    out = _post(
        env.get("LUDUS_JEV_URL", JEV_URL),
        {"model": env.get("LUDUS_JEV_MODEL", "jev-latest"), **body},
        float(env.get("LUDUS_JEV_TIMEOUT_S", "0.6")),
        key,
    )
    if out and "answers" in out:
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
    except (KeyError, TypeError, ValueError):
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
    except (KeyError, TypeError, ValueError):
        return None
    if choice not in candidates or conf < threshold:
        return None
    return choice, conf
