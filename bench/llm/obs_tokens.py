"""Token reali delle osservazioni compatte (F2.4): ogni osservazione del set, nella sequenza con i
delta come la vedrebbe l'agente, mandata a deepseek-flash con max_tokens=1; i token dell'osservazione
sono prompt_tokens meno quelli di un messaggio vuoto. Uso: uv run --directory harness python ../bench/llm/obs_tokens.py
"""

import json
import os
import statistics
import sys
import urllib.request
from pathlib import Path

from ludus.observe import delta, render

ROOT = Path(__file__).resolve().parents[2]


def _key() -> str:
    if "DEEPSEEK_API_KEY" in os.environ:
        return os.environ["DEEPSEEK_API_KEY"]
    for line in (ROOT / ".env").read_text().splitlines():
        if line.startswith("DEEPSEEK_API_KEY="):
            return line.split("=", 1)[1].strip().strip("\"'")
    sys.exit("DEEPSEEK_API_KEY mancante")


def prompt_tokens(key: str, text: str) -> int:
    body = {
        "model": "deepseek-flash",
        "thinking": {"type": "disabled"},
        "max_tokens": 1,
        "messages": [{"role": "user", "content": text}],
    }
    req = urllib.request.Request(
        "https://api.deepseek.com/chat/completions",
        json.dumps(body).encode(),
        {"Authorization": f"Bearer {key}", "Content-Type": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=60) as resp:
        return json.load(resp)["usage"]["prompt_tokens"]


def main() -> None:
    key = _key()
    lines = (ROOT / "harness/tests/data/observations.jsonl").read_text().splitlines()
    base = prompt_tokens(key, ".") - 1
    full, part, prev = [], [], None
    for cur in map(json.loads, lines):
        obs = delta(prev, cur)
        n = prompt_tokens(key, render(obs)) - base
        (part if obs.get("delta") else full).append(n)
        prev = cur
    allt = full + part
    print(json.dumps({
        "osservazioni": len(allt), "media": round(statistics.mean(allt), 1),
        "intere": {"n": len(full), "media": round(statistics.mean(full), 1), "max": max(full)},
        "delta": {"n": len(part), "media": round(statistics.mean(part), 1), "max": max(part)},
    }, ensure_ascii=False))


if __name__ == "__main__":
    main()
