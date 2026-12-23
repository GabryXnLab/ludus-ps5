"""Latenza p50/p95 di `gate` su System One, urgente e normale (richiesta «decide urgente», punto 5).

  uv run --directory harness python -m ludus.decide_bench [-n 300] [--timeout 10]

Da lanciare sul dispositivo del gioco, col tunnel attivo e LUDUS_SYSTEMONE_URL/KEY come in uso.
Manda solo il testo delle osservazioni di `tests/data/observations.jsonl`; col livello urgente quel
testo arriva ai fornitori e le chiamate contano nel budget. Nessun ripiego su Jev: si misura System
One. Il timeout è largo per vedere la latenza vera; `entro il timeout in uso` dice quante risposte
starebbero sotto LUDUS_SYSTEMONE_TIMEOUT_S.
"""

from __future__ import annotations

import argparse
import itertools
import json
import os
import time
from collections import Counter
from pathlib import Path

from . import decide as D
from .observe import delta, render

DATA = Path(__file__).resolve().parents[2] / "tests/data/observations.jsonl"
GOAL = "reach the library and then read the first game titles"


def states() -> list[str]:
    obs = [json.loads(line) for line in DATA.read_text().splitlines()]
    return [
        f"Goal: {GOAL}\nCurrent observation:\n{render(delta(prev, cur))}"
        for prev, cur in itertools.pairwise(obs)
    ]


def percentile(values: list[float], q: float) -> float:
    v = sorted(values)
    return v[min(len(v) - 1, int(q * len(v)))] if v else float("nan")


def measure(n: int, timeout: float, urgent: bool) -> dict:
    cases = states()
    question = {"q": {"type": "noul", "instructions": D.GATE_Q}}
    times, served, failed = [], Counter(), 0
    for i in range(n):
        body = {"state": cases[i % len(cases)], "questions": question}
        t = time.monotonic()
        out = D._systemone(body, timeout, urgent=urgent)
        dt = time.monotonic() - t
        if not out or "answers" not in out:
            failed += 1
            continue
        times.append(dt)
        usage = out.get("usage") or {}
        served[(usage.get("backend"), usage.get("service_tier"), usage.get("downgrade"))] += 1
    limit = float(os.environ.get("LUDUS_SYSTEMONE_TIMEOUT_S", "1.5"))
    return {
        "n": n,
        "failed": failed,
        "p50": percentile(times, 0.5),
        "p95": percentile(times, 0.95),
        "within": sum(t <= limit for t in times),
        "limit": limit,
        "served": served,
    }


def main(argv: list[str] | None = None) -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("-n", type=int, default=300, help="chiamate per livello")
    ap.add_argument("--timeout", type=float, default=10.0, help="taglio della misura, in secondi")
    args = ap.parse_args(argv)
    for urgent in (False, True):
        r = measure(args.n, args.timeout, urgent)
        print(
            f"{'urgent' if urgent else 'normale'}: n {r['n']}, fallite {r['failed']}, "
            f"p50 {r['p50']:.2f}s, p95 {r['p95']:.2f}s, "
            f"entro il timeout in uso ({r['limit']}s) {r['within']}/{r['n']}"
        )
        for (backend, tier, downgrade), count in r["served"].most_common():
            print(f"  backend={backend} service_tier={tier} downgrade={downgrade}: {count}")


if __name__ == "__main__":
    main()
