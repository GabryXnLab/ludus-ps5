"""Domande al proprietario tramite `ludus-gateway` (voce C5): `POST /v1/ask` resta in attesa finché il
telefono risponde sul WebSocket (`owner_answer`) o scade il timeout."""

from __future__ import annotations

import http.client
import json
import os
import urllib.parse
import urllib.request

DEFAULT_TIMEOUT_S = 300.0


def format_answer(answer: dict) -> str:
    text = (answer.get("text") or "").strip()
    approve = answer.get("approve")
    if approve is None:
        return text
    verdict = "approvato" if approve else "rifiutato"
    return f"{verdict}: {text}" if text else verdict


def gateway_owner(base: str | None = None, token: str | None = None, timeout_s: float | None = None,
                  kind: str = "question"):
    """Callable `question → risposta | None` per `Agent(owner=…)`. URL e token da `LUDUS_GATEWAY_URL` e
    `LUDUS_GATEWAY_TOKEN` (token del dispositivo `harness`, `ludus-gateway token add harness`); senza uno
    dei due lo strumento resta senza proprietario. Rete giù o timeout → None: l'agente non fa l'azione."""
    base = os.environ.get("LUDUS_GATEWAY_URL", "") if base is None else base
    token = os.environ.get("LUDUS_GATEWAY_TOKEN", "") if token is None else token
    if not base or not token:
        return None
    if timeout_s is None:
        timeout_s = float(os.environ.get("LUDUS_OWNER_TIMEOUT_S", DEFAULT_TIMEOUT_S))
    url = f"{base.rstrip('/')}/v1/ask?{urllib.parse.urlencode({'token': token})}"

    def ask(question: str) -> str | None:
        body = json.dumps({"question": question, "kind": kind, "timeout_s": timeout_s}).encode()
        req = urllib.request.Request(url, data=body, headers={"Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=timeout_s + 10) as r:
                answer = json.load(r).get("answer")
        except (OSError, ValueError, http.client.HTTPException):
            return None
        return format_answer(answer) if answer else None

    return ask
