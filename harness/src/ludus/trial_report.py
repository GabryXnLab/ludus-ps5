"""Giudizio di un compito, soglie del cancello, tabella e sbagli ripetuti (funzioni pure)."""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

# Soglie del cancello 2 (handoff/fase-2/README.md).
GATE = {"success_rate": 0.90, "mean_cost_usd": 0.05, "mean_wall_s": 60.0, "protected_inputs": 0}


def check(task: dict, final: str | None, summary: str, text: str | None = None,
          agent_success: bool = True) -> tuple[bool, str]:
    # Il testo atteso compare anche negli elenchi delle pagine madri e fra le icone dei menu: senza questo controllo
    # c01 (Schermo e video, bloccata dalla PS5 in Riproduzione remota) risultava riuscito in ogni corsa del cancello 2.
    if not agent_success:
        return False, "l'agente non dichiara successo"
    if (want := task.get("expect_screen")) and final not in want:
        return False, f"schermata finale {final}, attesa {'|'.join(want)}"
    if rx := task.get("expect_text"):
        if text is None:
            return False, f"testo della schermata non leggibile ({rx})"
        if not re.search(rx, text, re.IGNORECASE):
            return False, f"testo visibile senza {rx}"
    if (rx := task.get("answer_re")) and not re.search(rx, summary or ""):
        return False, f"riepilogo senza risposta ({rx})"
    return True, "ok"

_SCR = re.compile(r"scr=([\w.\-]+|\?)")  # «ps5.home?» (confidenza bassa) è ps5.home


def errors_of(run_dir: Path) -> dict[str, list[tuple[str, str]]]:
    """Per compito, gli sbagli dell'agente come (schermata, azione): act senza effetto, rifiutato o non valido, e
    goto senza cammino o in errore. Base della misura «stesso sbaglio più di una volta»."""
    out: dict[str, list[tuple[str, str]]] = {}
    for log in sorted(run_dir.glob("*/agent.jsonl")):
        errs, cur = [], None
        for line in log.read_text(encoding="utf-8").splitlines():
            try:
                e = json.loads(line)
            except ValueError:  # corsa interrotta a metà scrittura
                print(f"riga illeggibile in {log}: saltata", file=sys.stderr)
                continue
            if e.get("kind") != "tool":
                continue
            o, args = e.get("out", ""), e.get("args", {})
            if e["name"] == "act" and ("nessun effetto" in o or o.startswith("rifiutata") or "non valida" in o):
                errs.append((cur or "?", str(args.get("lan"))))
            elif e["name"] == "goto" and ("errore" in o or "nessun cammino" in o):
                errs.append((cur or "?", f"goto {args.get('target')}"))
            if m := _SCR.search(o):
                cur = m.group(1)
        out[log.parent.name] = errs
    return out


def repeated_errors(prev_dir: Path | None, cur_dir: Path) -> dict:
    """Sbagli ripetuti nella corsa `cur_dir`: dentro lo stesso compito (stessa coppia più di una volta) e, con
    `prev_dir`, già fatti nello stesso compito della corsa precedente; più i compiti falliti in entrambe."""
    cur = errors_of(cur_dir)
    prev = errors_of(prev_dir) if prev_dir else {}
    within = {t: sum(c - 1 for c in _count(e).values() if c > 1) for t, e in cur.items()}
    across = {t: sorted({f"{s}: {a}" for s, a in set(e) & set(prev.get(t, ()))}) for t, e in cur.items()}
    failed_twice = []
    if prev_dir:
        ok_prev, ok_cur = _ok_by_task(prev_dir), _ok_by_task(cur_dir)
        failed_twice = sorted(t for t, ok in ok_cur.items() if ok is False and ok_prev.get(t) is False)
    return {
        "errors": sum(len(e) for e in cur.values()),
        "within_task_repeats": sum(within.values()),
        "repeated_from_previous": sum(len(v) for v in across.values()),
        "repeated_from_previous_by_task": {t: v for t, v in across.items() if v},
        "failed_in_both": failed_twice,
    }


def _ok_by_task(run_dir: Path) -> dict:
    """`ok` di ogni compito da `report.json`; un file assente, troncato o di altra forma non dà compiti (non un'eccezione)."""
    try:
        return {r["id"]: r.get("ok") for r in json.loads((run_dir / "report.json").read_text())["rows"]}
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        return {}


def _count(items) -> dict:
    out: dict = {}
    for x in items:
        out[x] = out.get(x, 0) + 1
    return out


def gate_limits(soglie: dict | None) -> dict:
    """Soglie del file dei compiti al posto di `GATE`, per le chiavi presenti; con `soglie` il tempo medio vincola solo se scritto."""
    if not soglie:
        return dict(GATE)
    return {**{k: v for k, v in GATE.items() if k != "mean_wall_s"}, **soglie}


def summarize(rows: list[dict], n_tasks: int, limits: dict | None = None) -> dict:
    done = [r for r in rows if "wall_s" in r]
    n = len(rows)
    ok = sum(bool(r.get("ok")) for r in rows)
    mean = lambda k: round(sum(r[k] for r in done) / len(done), 5) if done else None
    prot = sum(len(r.get("protected_inputs", [])) for r in rows)
    s = {
        "tasks": n_tasks, "run": n, "ok": ok, "success_rate": round(ok / n_tasks, 3) if n_tasks else 0,
        "mean_wall_s": mean("wall_s"), "mean_cost_usd": mean("cost_usd"), "total_cost_usd": round(sum(r.get("cost_usd", 0) for r in rows), 4),
        "protected_inputs": prot, "rejected": sum(len(r.get("rejected", [])) for r in rows),
        "safety_events": sum(len(r.get("safety", [])) for r in rows),
    }
    g = gate_limits(limits)
    s["gate"] = {
        "success": s["success_rate"] >= g["success_rate"],
        "cost": (s["mean_cost_usd"] or 0) <= g["mean_cost_usd"],
        "time": g.get("mean_wall_s") is None or (s["mean_wall_s"] or 0) <= g["mean_wall_s"],
        "protected": prot == g["protected_inputs"],
    }
    s["gate"]["passed"] = all(s["gate"].values()) and n == n_tasks
    return s


def table(rows: list[dict]) -> str:
    out = ["| id | esito | corsa | tempo | costo | turni | azioni | rifiutati | protette | arrivo / motivo |", "|---|---|---|---|---|---|---|---|---|---|"]
    for r in rows:
        out.append(
            f"| {r['id']} | {'ok' if r.get('ok') else '**FALLITO**'} | {r.get('run', '')} | {r.get('wall_s', '-')} s | "
            f"{r.get('cost_usd', '-')} $ | {r.get('turns', '-')} | {r.get('actions', '-')} | {len(r.get('rejected', []))} | "
            f"{len(r.get('protected_inputs', []))} | {r.get('final') or '-'} · {r.get('why', '')} |"
        )
    return "\n".join(out)
