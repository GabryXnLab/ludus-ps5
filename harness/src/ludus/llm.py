"""Client DeepSeek (API OpenAI-compatibile) con costo per chiamata (ARCHITETTURA §8, F2.5).

La cache del prefisso di DeepSeek è automatica (blocchi da 128 token, MISURE §F0.6): basta che il
prefisso dei messaggi resti identico fra le chiamate; qui si legge solo quanto ha colpito.
Prezzi e fasce di picco: docs/ricerca/04 §1 (pagina ufficiale riletta il 2026-10-31).
"""

from __future__ import annotations

import hashlib
import http.client
import json
import os
import re
import time
import urllib.error
import urllib.request
from collections.abc import Callable
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path

BASE_URL = "https://api.deepseek.com"
MODEL = "deepseek-flash"
# USD per 1M token, fuori picco; il picco costa il doppio.
PRICE_HIT, PRICE_MISS, PRICE_OUT = 0.003, 0.15, 0.60
_ROOT = Path(__file__).resolve().parents[3]

Transport = Callable[[str, dict, dict, float], dict]


def is_peak(now: datetime) -> bool:
    """01:00-04:00 e 06:00-10:00 UTC, lunedì-venerdì (i festivi cinesi non sono contati)."""
    now = now.astimezone(UTC)
    return now.weekday() < 5 and (1 <= now.hour < 4 or 6 <= now.hour < 10)


def cost_usd(hit: int, miss: int, out: int, peak: bool) -> float:
    k = 2.0 if peak else 1.0
    return k * (hit * PRICE_HIT + miss * PRICE_MISS + out * PRICE_OUT) / 1e6


def load_key() -> str | None:
    if key := os.environ.get("DEEPSEEK_API_KEY"):
        return key
    # Il .env del repo su dev-server; su ludus-pc la copia sincronizzata non lo porta (ignorato da git).
    for env in (_ROOT / ".env", Path.home() / ".config/ludus/.env"):
        if env.is_file():
            for line in env.read_text().splitlines():
                if line.startswith("DEEPSEEK_API_KEY="):
                    return line.split("=", 1)[1].strip().strip("\"'")
    return None


@dataclass
class Usage:
    hit: int = 0
    miss: int = 0
    out: int = 0
    latency_s: float = 0.0
    cost_usd: float = 0.0

    def add(self, other: Usage) -> None:
        self.hit += other.hit
        self.miss += other.miss
        self.out += other.out
        self.latency_s += other.latency_s
        self.cost_usd += other.cost_usd


@dataclass
class Reply:
    message: dict  # il messaggio «assistant» così com'è, da rimettere nella cronologia
    usage: Usage
    finish_reason: str
    req: str = ""  # impronta della richiesta senza i tempi «t=…» (vedi request_digest)
    fingerprint: str = ""  # system_fingerprint del backend, se l'API lo dà


_T_STAMP = re.compile(r"\bt=\d+(?:\.\d+)?")


def request_digest(messages: list[dict], tools: list[dict] | None) -> str:
    """Due corse a temperatura 0 con la stessa impronta e risposte diverse dicono che il bivio è di DeepSeek, non
    dell'osservazione: i tempi «t=…» delle osservazioni si tolgono perché cambiano a ogni corsa."""
    raw = json.dumps([messages, tools or []], sort_keys=True, ensure_ascii=False)
    return hashlib.sha256(_T_STAMP.sub("t=", raw).encode()).hexdigest()[:12]


class LlmError(RuntimeError):
    pass


def _http(url: str, body: dict, headers: dict, timeout: float) -> dict:
    req = urllib.request.Request(url, json.dumps(body).encode(), headers, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.load(resp)
    except urllib.error.HTTPError as e:
        raise LlmError(f"HTTP {e.code}: {e.read()[:300].decode(errors='replace')}") from None
    # `HTTPException`: corpo troncato (non è un OSError). `ValueError`: JSON tagliato quando manca Content-Length.
    except (urllib.error.URLError, TimeoutError, OSError, http.client.HTTPException, ValueError) as e:
        raise LlmError(f"rete: {e}") from None


class DeepSeek:
    def __init__(
        self,
        key: str | None = None,
        *,
        model: str | None = None,
        base_url: str | None = None,
        thinking: bool | None = None,
        temperature: float = 0.0,
        max_tokens: int = 800,
        timeout_s: float = 60.0,
        transport: Transport = _http,
        clock: Callable[[], datetime] = lambda: datetime.now(UTC),
    ):
        self.key = key if key is not None else load_key()
        self.model = model or os.environ.get("LUDUS_DEEPSEEK_MODEL", MODEL)
        self.base_url = base_url or os.environ.get("LUDUS_DEEPSEEK_URL", BASE_URL)
        # LUDUS_DEEPSEEK_THINKING=1: varianza-28 c03 rigiocato a turno fermo, col thinking e l'elenco intero
        # delle voci DeepSeek apriva Sistema 4/4, senza thinking a temperatura 0 mai (MISURE §Varianza).
        self.thinking = thinking if thinking is not None else os.environ.get("LUDUS_DEEPSEEK_THINKING") == "1"
        # Il predefinito dell'API è 1,0: cancello2-10/2-11 e regressione-30-1/30-2 a codice uguale differivano di 2-4
        # compiti, per scelte diverse dell'agente (goto e rotte salvate usate in una corsa e non nell'altra).
        self.temperature = temperature
        self.max_tokens = max_tokens
        self.timeout_s = timeout_s
        self.transport = transport
        self.clock = clock

    def chat(self, messages: list[dict], tools: list[dict] | None = None, max_tokens: int | None = None) -> Reply:
        if not self.key:
            raise LlmError("DEEPSEEK_API_KEY mancante (ambiente o .env)")
        body: dict = {
            "model": self.model,
            "messages": messages,
            "max_tokens": max_tokens or self.max_tokens,
            "thinking": {"type": "enabled" if self.thinking else "disabled"},
            "temperature": self.temperature,
        }
        if tools:
            body["tools"] = tools
        headers = {"Authorization": f"Bearer {self.key}", "Content-Type": "application/json"}
        t0 = time.monotonic()
        for attempt in range(3):
            try:
                data = self.transport(f"{self.base_url}/chat/completions", body, headers, self.timeout_s)
                break
            except LlmError as e:
                # Un handshake TLS scaduto chiudeva il compito intero (corsa 8, t16): la rete si ritenta, HTTP no.
                if attempt == 2 or not str(e).startswith("rete:"):
                    raise
        latency = time.monotonic() - t0
        try:
            choice = data["choices"][0]
            u = data.get("usage", {})
            msg = dict(choice["message"])
        except (KeyError, IndexError, TypeError, ValueError):
            raise LlmError(f"risposta inattesa: {str(data)[:300]}") from None
        hit = u.get("prompt_cache_hit_tokens", 0)
        miss = u.get("prompt_cache_miss_tokens", u.get("prompt_tokens", 0) - hit)
        out = u.get("completion_tokens", 0)
        usage = Usage(hit, miss, out, latency, cost_usd(hit, miss, out, is_peak(self.clock())))
        # Senza thinking reasoning_content non va rimandato; col thinking l'API lo pretende nella cronologia dopo
        # una chiamata di tool (HTTP 400 «must be passed back», 2026-11-03).
        if not self.thinking:
            msg.pop("reasoning_content", None)
        return Reply(msg, usage, choice.get("finish_reason", ""), request_digest(messages, tools),
                     str(data.get("system_fingerprint") or ""))
