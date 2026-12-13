"""Prova dal vivo di `goto` (F2.7): 10 destinazioni senza LLM, partendo da `ps5.home`.

    LUDUS_COLLAUDO=1 python -m ludus.nav_trial [--dest ps5.impostazioni ...] [--nav nav.json] [--out report.json]

Gli archi seminati sono macro che partono da un fuoco azzerato: il fuoco non fa parte dell'id della
schermata e la PS5 lo ricorda (nella barra in alto della home UP riporta al fuoco di prima, p.es. l'avatar:
LT×5 lo riporta su «Giochi»). Ogni ✕ passa da `x_guard` (snap fresco + expect), solo se la schermata
letta ora è la sorgente di un arco con ✕.
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path

from .daemon import Daemon, DaemonError
from .nav import NavGraph, workspace_dir

HOME = "ps5.home"
SETTINGS = "ps5.impostazioni"
HOLD_MS = 150  # con 80 ms (predefinito) la PS5 perde pressioni nelle raffiche di 14+ tasti
_VOCI = [  # ordine della lista Impostazioni
    "guida", "accessibilita", "rete", "utenti", "famiglia", "sistema", "archiviazione", "audio",
    None,  # Schermo e video: dà un popup, non si usa
    "accessori", "dati_salvati", "notifiche", "catture",
]

DESTS = [
    SETTINGS, "ps5.impostazioni_accessibilita", "ps5.impostazioni_rete", "ps5.impostazioni_sistema",
    "ps5.impostazioni_audio", "ps5.impostazioni_accessori", "ps5.impostazioni_notifiche",
    "ps5.centro_controllo", "ps5.home_media", HOME,
]
# Destinazioni da cui la prova parte invece che dalla home (la home «da un'altra schermata»).
START = {HOME: "ps5.home_media"}


def _seq(*keys: str) -> str:
    return "\n".join(keys)


# La home resta ps5.home col fuoco in qualunque riga (schede delle attività, Raccolta giochi sotto la riga dei giochi):
# un solo UP lì non arriva alle schede e il ✕ finale avviava il gioco a fuoco (ZZZ, corsa 10, t19/t22). UP×4 porta
# il fuoco sulle schede da ogni riga (provato su ludus-pc, sessione 6); sulle schede UP non fa nulla.
_TOP = ["UP"] * 4


def seed_edges() -> list[tuple[str, str, str]]:
    edges = [
        (HOME, _seq(*_TOP, *["LT"] * 5, "RT", "RT", "RT", "X"), SETTINGS),
        (HOME, _seq(*_TOP, *["LT"] * 5, "RT", "X"), "ps5.home_media"),
        ("ps5.home_media", _seq(*_TOP, "LT", "X"), HOME),
        (HOME, "PS", "ps5.centro_controllo"),
        (SETTINGS, "PS", "ps5.centro_controllo"),
        ("ps5.centro_controllo", "O", HOME),
        (SETTINGS, "O", HOME),
    ]
    for k, voce in enumerate(_VOCI):
        if voce:
            page = f"ps5.impostazioni_{voce}"
            edges.append((SETTINGS, _seq(*[f"UP:{HOLD_MS}"] * 14, *[f"DN:{HOLD_MS}"] * k, "X"), page))
            edges.append((page, "O", SETTINGS))
    return edges


def seed(graph: NavGraph) -> int:
    """Aggiunge gli archi provati a mano solo se assenti (le corse ripartono con un grafo con qualche cammino);
    gli archi già nel grafo, imparati o degradati, restano com'erano."""
    n = 0
    for edge in seed_edges():
        if edge not in graph.edges:
            graph.edges[edge] = [3, 0]
            n += 1
    return n


def screen_of(daemon: Daemon) -> str | None:
    return daemon.request("status")["status"].get("screen") or None


def make_guard(daemon: Daemon, graph: NavGraph, snap_dir: Path):
    x_sources = {s: d for (s, a, d) in graph.edges if "X" in a.split("\n")}
    counter = iter(range(1, 10**6))
    snap_dir.mkdir(parents=True, exist_ok=True)

    def guard():
        cur = screen_of(daemon)
        if cur not in x_sources:
            raise DaemonError(f"✕ rifiutato dalla prova: {cur} non è la sorgente di un arco con ✕")
        frame = daemon.request("snap", path=str(snap_dir / f"snap-{next(counter):04d}.png")).get("frame")
        if frame is None:
            raise DaemonError("snap senza frame: ludusd anteriore alla regola ✕")
        return frame, f"si apre {x_sources[cur].removeprefix('ps5.')} (schermata della PS5, nessun avvio di giochi)"

    guard.sources = frozenset(x_sources)
    return guard


def settle(daemon: Daemon, want: str, wait_s: float = 4.0) -> str | None:
    end = time.monotonic() + wait_s
    while True:
        cur = screen_of(daemon)
        if cur == want or time.monotonic() >= end:
            return cur
        time.sleep(0.3)


def go_home(daemon: Daemon, graph: NavGraph, guard) -> bool:
    for _ in range(4):
        if screen_of(daemon) == HOME:
            return True
        daemon.request("act", lan="O")
        settle(daemon, HOME, 1.5)
    if screen_of(daemon) == HOME:
        return True
    return graph.goto(daemon, HOME, x_guard=guard, settle_s=1.5).ok


def run(daemon: Daemon, graph: NavGraph, dests: list[str], snap_dir: Path) -> list[dict]:
    guard = make_guard(daemon, graph, snap_dir)
    rows = []
    for dest in dests:
        if not go_home(daemon, graph, guard):
            raise SystemExit(f"non riesco a tornare alla home (schermata {screen_of(daemon)}): prova interrotta")
        if dest in START and not graph.goto(daemon, START[dest], x_guard=guard, settle_s=1.5).ok:
            raise SystemExit(f"partenza {START[dest]} non raggiunta: prova interrotta")
        t0 = time.monotonic()
        res = graph.goto(daemon, dest, x_guard=guard, settle_s=1.5)
        final = settle(daemon, dest) if res.ok else screen_of(daemon)
        rows.append({
            "dest": dest, "ok": res.ok and final == dest, "steps": res.steps,
            "s": round(time.monotonic() - t0, 1), "final": final, "reason": res.reason,
        })
        print(rows[-1], flush=True)
    go_home(daemon, graph, guard)
    return rows


def table(rows: list[dict]) -> str:
    out = [f"{'destinazione':36} {'esito':6} {'passi':>5} {'tempo':>7}  arrivo"]
    for r in rows:
        out.append(f"{r['dest']:36} {'ok' if r['ok'] else 'FALLITA':6} {r['steps']:>5} {r['s']:>6}s  {r['final']} ({r['reason']})")
    n = sum(r["ok"] for r in rows)
    out.append(f"totale {n}/{len(rows)}")
    return "\n".join(out)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--dest", nargs="*", default=DESTS)
    ap.add_argument("--nav", type=Path, default=None)
    ap.add_argument("--out", type=Path, default=None)
    a = ap.parse_args(argv)
    graph = NavGraph.load(a.nav)
    seeded = seed(graph)
    daemon = Daemon()
    daemon.request("subscribe")  # senza, _observe non vede mai la fine dell'azione
    snap_dir = workspace_dir() / "nav_trial"
    try:
        rows = run(daemon, graph, a.dest, snap_dir)
    finally:
        graph.save(a.nav)
        daemon.close()
    print(table(rows))
    out = a.out or snap_dir / f"report-{time.strftime('%Y%m%d-%H%M%S')}.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    seen = [[s_, a_.replace("\n", " "), d_, ok, fail] for (s_, a_, d_), (ok, fail) in sorted(graph.edges.items()) if fail or ok != 3]
    print("archi osservati:", *seen, sep="\n  ")
    out.write_text(json.dumps({"seeded": seeded, "rows": rows, "osservati": seen}, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"report: {out}")
    return 0 if sum(r["ok"] for r in rows) / len(rows) >= 0.9 else 1


if __name__ == "__main__":
    sys.exit(main())
