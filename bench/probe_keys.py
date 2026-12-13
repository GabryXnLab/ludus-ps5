"""F0.12: da ludus-pc, una chiamata minima a DeepSeek e a Jev con le chiavi di ~/.config/ludus/.env.

Stampa solo esito e latenza, mai le chiavi né le intestazioni.
  uv run --directory harness python ../bench/probe_keys.py [percorso .env]
"""

import json
import os
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path


def load_env(path: Path) -> dict:
    out = {}
    for line in path.read_text().splitlines():
        if "=" in line and not line.lstrip().startswith("#"):
            k, v = line.split("=", 1)
            out[k.strip()] = v.strip().strip("'\"")
    return out


def post(url: str, key: str, body: dict) -> tuple[int | str, float, dict]:
    req = urllib.request.Request(
        url, data=json.dumps(body).encode(), method="POST",
        headers={"Content-Type": "application/json", "Authorization": f"Bearer {key}"},
    )
    t = time.monotonic()
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return r.status, time.monotonic() - t, json.loads(r.read())
    except urllib.error.HTTPError as e:
        return e.code, time.monotonic() - t, {}
    except (urllib.error.URLError, TimeoutError, OSError) as e:
        return type(e).__name__, time.monotonic() - t, {}


def main() -> int:
    env = load_env(Path(sys.argv[1] if len(sys.argv) > 1 else
                        os.path.expanduser("~/.config/ludus/.env")))
    ok = True
    code, dt, out = post("https://api.deepseek.com/chat/completions", env["DEEPSEEK_API_KEY"], {
        "model": "deepseek-flash", "max_tokens": 5,
        "messages": [{"role": "user", "content": "Rispondi solo: ok"}],
    })
    ok &= code == 200
    usage = out.get("usage", {})
    print(f"deepseek: {code} in {dt:.2f}s, modello {out.get('model')}, "
          f"token {usage.get('prompt_tokens')}/{usage.get('completion_tokens')}")
    code, dt, out = post("https://api.typesafe.ai/v1/systemone", env["TYPESAFE_API_KEY"], {
        "model": "jev-latest", "state": "PlayStation 5 home screen with game tiles",
        "questions": {"home": {"type": "noul", "instructions": "Is this a console home screen?"}},
    })
    ok &= code == 200
    print(f"jev: {code} in {dt:.2f}s, risposta {out.get('answers')}")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
