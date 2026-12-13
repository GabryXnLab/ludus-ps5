"""Ricerca sul web per l'agente: SearXNG privato su dev-server, raggiunto dalla mesh (infra/searxng/)."""

from __future__ import annotations

import json
import os
import urllib.parse
import urllib.request
from pathlib import Path

DEFAULT_URL = "http://127.0.0.1:8101"
DEFAULT_CACHE = Path.home() / ".cache" / "ludus" / "search.json"


def searx_search(base: str | None = None, timeout_s: float = 8.0, cache: Path | None = DEFAULT_CACHE):
    """Callable `query → [{title, url, snippet}]` per `Agent(search=…)`. L'URL viene da `LUDUS_SEARCH_URL`;
    `off` (o vuoto) spegne lo strumento. Gli errori di rete salgono: l'agente li registra e prosegue.

    Le risposte non vuote si tengono in `cache` (JSON, query → risultati): cancello2-10 e 2-11 hanno dato 5 e 0
    risultati alla stessa query perché i motori di SearXNG erano sospesi (too many requests, CAPTCHA); con la
    cache la stessa query dà gli stessi risultati e i motori ricevono meno richieste."""
    base = os.environ.get("LUDUS_SEARCH_URL", DEFAULT_URL) if base is None else base
    if base in ("", "off"):
        return None

    def load() -> dict:
        try:
            return json.loads(cache.read_text()) if cache else {}
        except (OSError, ValueError):
            return {}

    def search(query: str) -> list[dict]:
        key = " ".join(query.lower().split())
        if (hit := load().get(key)) is not None:
            return hit
        url = f"{base.rstrip('/')}/search?{urllib.parse.urlencode({'q': query, 'format': 'json'})}"
        with urllib.request.urlopen(url, timeout=timeout_s) as r:
            data = json.load(r)
        hits = [
            {"title": h.get("title", ""), "url": h.get("url", ""), "snippet": h.get("content", "")}
            for h in data.get("results", [])
        ]
        if not hits and data.get("unresponsive_engines"):
            down = ", ".join(f"{e[0]} ({e[1]})" for e in data["unresponsive_engines"])
            raise RuntimeError(f"motori di ricerca non disponibili: {down}")
        if hits and cache:
            saved = load()
            saved[key] = hits
            cache.parent.mkdir(parents=True, exist_ok=True)
            tmp = cache.with_suffix(".tmp")
            tmp.write_text(json.dumps(saved, ensure_ascii=False))
            tmp.replace(cache)
        return hits

    return search
