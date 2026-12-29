"""Corridore del set di prova di fase (F2.13): un compito alla volta, agente vero, esito letto da ludusd.

    LUDUS_COLLAUDO=1 python -m ludus.trial harness/tasks/fase2.json [--only t01 t05] [--label corsa-1]
                     [--merge report.json] [--out cartella] [--budget 2.0]

Per ogni compito: la PS5 torna alla home (○, `status` riletto), l'eventuale `start` si raggiunge con `goto`
senza LLM (non conta nel tempo del compito), poi parte l'agente. Il compito riesce se `ludus status` a fine
corsa dice una delle schermate attese (`expect_screen`, facoltativa), il testo visibile della schermata finale
(OCR, come l'osservazione dell'agente) contiene `expect_text` (regex senza maiuscole) e, per i compiti di lettura,
il `summary` risponde ad `answer_re`; passa se tutte le condizioni presenti sono vere. `soglie` del file dei compiti
valgono al posto di `GATE` per le chiavi presenti. Il codice d'uscita dice se il report è completo, non se il
cancello è passato: l'esito del cancello 2 sta in `report.json` (`gate`).
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
from collections.abc import Callable
from pathlib import Path

from . import nav_trial
from .daemon import Daemon, DaemonError
from .nav import NavGraph, workspace_dir
from .registry import RegistryError

HOME = "ps5.home"
# Soglie del cancello 2 (handoff/fase-2/README.md).
GATE = {"success_rate": 0.90, "mean_cost_usd": 0.05, "mean_wall_s": 60.0, "protected_inputs": 0}
# Nella riga delle icone della home il dHash legge la schermata dallo sfondo del fuoco («hub_gioco», «home_app» sui
# giochi e le app); con l'OCR del titolo ludusd la riporta a ps5.home (cascade.rs, TextRule), senza no. ○ lì non
# cambia nulla: un passo di croce verso «Benvenuto» (a sinistra dei giochi) riporta a ps5.home.
_NUDGE_MAX = 6  # la riga dei giochi ha più icone con la stessa etichetta (hub_gioco): più spinte prima di PS
_ROW_NUDGE = {"ps5.home_app": "LT", "ps5.hub_gioco": "LT"}
CC = "ps5.centro_controllo"
MEDIA = "ps5.home_media"
# Etichetta dell'icona Home della barra del centro di controllo (x, y, w, h su 1280×720): la barra ha 12 icone in
# ordine fisso con Home a sinistra, e l'etichetta compare solo sopra l'icona a fuoco (fixtures cc_*, sessione 6).
CC_HOME_LABEL = (130, 612, 200, 44)
_X = re.compile(r"(?:^|[\s;])X(?::\d+)?(?=$|[\s;])")


class TapDaemon(Daemon):
    """Daemon che registra, per compito, gli input rifiutati, gli eventi `safety` e gli ✕ su schermate protette."""

    def __init__(self, *a, protected: dict[str, int] | None = None, **kw):
        super().__init__(*a, **kw)
        self.protected = protected or {}
        self.screen: str | None = None
        self.reset_tap()

    def reset_tap(self) -> None:
        self.rejected: list[str] = []
        self.safety: list[str] = []
        self.protected_inputs: list[str] = []
        self._x_seen: dict[str, int] = {}

    def x_not_allowed(self, screen: str | None) -> bool:
        """✕ su una schermata protetta oltre quelli ammessi per compito (`protette` del file dei compiti)."""
        for name, allowed in self.protected.items():
            if screen and name in screen:
                self._x_seen[name] = self._x_seen.get(name, 0) + 1
                return self._x_seen[name] > allowed
        return False

    def next_event(self, timeout_s: float) -> dict | None:
        e = super().next_event(timeout_s)
        if e is not None:
            if e.get("type") == "screen.changed":
                self.screen = e.get("screen")
            elif e.get("type") == "safety":
                self.safety.append(f"{e.get('reason')}: {e.get('detail', '')}")
        return e

    def request(self, cmd: str, **fields) -> dict:
        if cmd == "status":
            reply = super().request(cmd, **fields)
            self.screen = reply["status"].get("screen") or self.screen
            return reply
        if cmd != "act":
            return super().request(cmd, **fields)
        lan_text = fields.get("lan", "")
        try:
            reply = super().request(cmd, **fields)
        except DaemonError as e:
            self.rejected.append(f"{lan_text!r}: {e}")
            raise
        if _X.search(lan_text) and self.x_not_allowed(self.screen):
            self.protected_inputs.append(f"{lan_text!r} su {self.screen}")
        return reply


def screen_of(daemon) -> str | None:
    return daemon.request("status")["status"].get("screen") or None


def exit_game(daemon, look_bar: Callable[[], tuple[int | None, str]], step_s: float = 0.6) -> bool:
    """Dal gioco alla home della PS5: PS apre il centro di controllo sopra il gioco, ↓ porta il fuoco sulla barra delle
    icone, che ricorda l'ultima usata; a sinistra un passo alla volta finché l'etichetta dello slot Home dice «Home»,
    poi ✕. ○ lì chiude solo il centro e torna al gioco (corse 8-9 ferme), e LT su Home gira sull'icona di accensione:
    per questo si legge prima di ogni passo e ✕ parte solo sull'etichetta letta."""
    daemon.request("act", lan="PS")
    # Senza conferma della percezione si prosegue lo stesso: con HSR sotto, ludusd dice game.hsr anche a centro aperto
    # (cancello2-11) e uscire qui faceva premere a reset_home un altro PS, che lo richiude: giri a vuoto. La garanzia
    # resta l'etichetta «Home» letta sullo snap prima di ✕.
    nav_trial.settle(daemon, CC, 4.0 if step_s else 0.0)
    daemon.request("act", lan="DN")
    for _ in range(12):
        time.sleep(step_s)
        frame, label = look_bar()
        if frame is not None and "home" in label.casefold():
            try:
                daemon.request("act", lan="X", look=frame, expect="icona Home del centro di controllo: si torna alla home, il gioco resta sospeso")
            except DaemonError as e:
                # Fra lo snap e ✕ la schermata è cambiata (animazione del centro): ludusd rifiuta lo ✕ guardato;
                # si rilegge l'etichetta senza muovere il fuoco (corsa 2-8 persa per questo).
                if "rifai lo snap" not in str(e):
                    raise
                continue
            return True
        daemon.request("act", lan="LT")
    return False


def make_look_bar(daemon, ocr: Callable[[bytes], list[str]], snap_dir: Path) -> Callable[[], tuple[int | None, str]]:
    import io

    from PIL import Image

    counter = iter(range(1, 10**6))
    snap_dir.mkdir(parents=True, exist_ok=True)

    def look() -> tuple[int | None, str]:
        path = snap_dir / f"barra-{next(counter):04d}.png"
        frame = daemon.request("snap", path=str(path)).get("frame")
        x, y, w, h = CC_HOME_LABEL
        buf = io.BytesIO()
        Image.open(path).convert("RGB").crop((x, y, x + w, y + h)).save(buf, "PNG")
        return frame, " ".join(ocr(buf.getvalue()))

    return look


def reset_home(daemon, anomalies: list[str], settle_s: float = 1.5, rounds: int = 20, graph=None, guard=None,
               look_bar: Callable[[], tuple[int | None, str]] | None = None, step_s: float = 0.6) -> bool:
    """Riporta la PS5 alla home con ○ (e PS una volta se ○ non basta); la scheda Contenuti multimediali non
    risponde a ○: lì serve il cammino del grafo (con ✕ guardato). Mai ✕ alla cieca."""
    last, same = None, 0
    for i in range(rounds):
        cur = screen_of(daemon)
        if cur == HOME:
            return True
        if cur and "game." in cur:
            note = f"gioco inatteso ({cur}): {'centro di controllo → Home' if look_bar else 'PS'}"
            if note not in anomalies:
                anomalies.append(note)
            # Un solo PS per giro: con due (exit_game fallito + PS qui) un centro di controllo già aperto e non visto
            # dalla percezione si richiude a ogni giro e la fase non cambia mai (cancello2-11).
            if look_bar is None:
                daemon.request("act", lan="PS")
            else:
                exit_game(daemon, look_bar, step_s)
        elif cur is None and look_bar is not None and i >= 1:
            # Schermata sconosciuta (titolo di un gioco: «Press to Start»): ○ non fa nulla; il centro di controllo
            # si apre sopra qualunque cosa e ✕ parte solo sull'etichetta «Home» letta (cancello2-15 dopo c09).
            note = "schermata sconosciuta: centro di controllo → Home"
            if note not in anomalies:
                anomalies.append(note)
            exit_game(daemon, look_bar, step_s)
        elif cur == MEDIA and graph is not None:
            # ○ e PS lì non portano a ps5.home (reg30-36: arrivata qui dopo il giro 7, il grafo non veniva più provato).
            graph.goto(daemon, HOME, x_guard=guard, settle_s=settle_s)
        elif cur in _ROW_NUDGE and same < _NUDGE_MAX:
            same = same + 1 if cur == last else 1
            daemon.request("act", lan=_ROW_NUDGE[cur])
        elif cur in _ROW_NUDGE:
            # Le spinte non hanno cambiato schermata: è l'app vera (Raccolta giochi), non la home col fuoco
            # sull'icona; ○ lì non esce, PS corto apre il centro di controllo sopra la home.
            same = 0
            daemon.request("act", lan="PS")
        else:
            daemon.request("act", lan="PS" if i == 4 else "O")
        last = cur
        nav_trial.settle(daemon, HOME, settle_s)
        if i == 7 and graph is not None and screen_of(daemon) != HOME:
            graph.goto(daemon, HOME, x_guard=guard, settle_s=settle_s)
    return screen_of(daemon) == HOME


def make_read_text(daemon, ocr: Callable[[bytes], list[str]], snap_dir: Path) -> Callable[[], list[str]]:
    """Righe di testo della schermata attuale: stesso percorso dell'osservazione dell'agente (snap di ludusd + OCR,
    `Agent.tool_observe`)."""
    counter = iter(range(1, 10**6))
    snap_dir.mkdir(parents=True, exist_ok=True)

    def read() -> list[str]:
        path = snap_dir / f"finale-{next(counter):04d}.png"
        daemon.request("snap", path=str(path))
        png = path.read_bytes()
        return list(ocr(png)) + list(ocr(header_crop(png))) + [t for q in quadrants(png) for t in ocr(q)]

    return read


def header_crop(png: bytes) -> bytes:
    """Angolo in alto a sinistra ingrandito 3×: lì i menu dei giochi (HSR) scrivono il titolo della pagina in piccolo
    e l'OCR a piena schermata non lo vede (cancello2-5, c09 «Inventory» e c10 «Missions»: MISURE §Cancello 2)."""
    import io

    from PIL import Image

    im = Image.open(io.BytesIO(png)).convert("RGB")
    c = im.crop((0, 0, int(im.width * 0.3), int(im.height * 0.08)))
    buf = io.BytesIO()
    c.resize((c.width * 3, c.height * 3), Image.LANCZOS).save(buf, "PNG")
    return buf.getvalue()


def quadrants(png: bytes) -> list[bytes]:
    """I quattro quarti dello schermo ingranditi 2×: a schermata intera l'OCR legge solo le scritte grandi (cancello2-10
    c05: 4 righe, senza «Amici» del pannello della Game Base aperto; sui quarti 2× legge titolo, elenco e schede)."""
    import io

    from PIL import Image

    im = Image.open(io.BytesIO(png)).convert("RGB")
    w, h = im.width // 2, im.height // 2
    out = []
    for x, y in ((0, 0), (w, 0), (0, h), (w, h)):
        buf = io.BytesIO()
        im.crop((x, y, x + w, y + h)).resize((w * 2, h * 2), Image.LANCZOS).save(buf, "PNG")
        out.append(buf.getvalue())
    return out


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


def focus_to_row(daemon, anomalies: list[str], step_s: float = 0.6, **reset) -> bool:
    """ps5.home vale anche col fuoco sulla barra in alto (schede, lente, ingranaggio), dove resta dopo ○ da una pagina
    aperta da lì: il primo ✕ dell'agente riapriva le Impostazioni o Contenuti multimediali invece del gioco
    (varianza-9, varianza-11 c10). ○ dalla barra torna sulla tessera ricordata della riga, ○ da un gioco porta a
    «Benvenuto», ○ su Benvenuto non fa nulla (fogli di vedi.sh, sessione 25): ○ ○ non apre mai nulla."""
    for _ in range(2):
        daemon.request("act", lan="O")
        nav_trial.settle(daemon, "", step_s)
    return reset_home(daemon, anomalies, **reset)


def run_task(task: dict, daemon, graph: NavGraph, agent_factory: Callable, guard, workdir: Path,
             max_turns: int, max_cost: float, max_s: float, label: str, look_bar=None, read_text=None) -> dict:
    row: dict = {"id": task["id"], "goal": task["goal"], "run": label, "anomalies": []}
    if hasattr(daemon, "reset_tap"):
        daemon.reset_tap()
    if not (reset_home(daemon, row["anomalies"], graph=graph, guard=guard, look_bar=look_bar)
            and focus_to_row(daemon, row["anomalies"], graph=graph, guard=guard, look_bar=look_bar)):
        row.update(ok=False, why=f"home non raggiunta (schermata {screen_of(daemon)})", aborted=True)
        return row
    if start := task.get("start"):
        nav_trial.seed(graph)  # l'agente e i goto dei compiti precedenti hanno degradato gli archi provati a mano
        res = graph.goto(daemon, start, x_guard=guard, settle_s=1.5)
        if not res.ok or nav_trial.settle(daemon, start) != start:
            row.update(ok=False, why=f"partenza {start} non raggiunta ({res.reason})", setup_failed=True)
            reset_home(daemon, row["anomalies"], graph=graph, guard=guard, look_bar=look_bar)
            return row
    if hasattr(daemon, "reset_tap"):
        daemon.reset_tap()
    agent = agent_factory(daemon, workdir / task["id"], graph)
    agent.goto_guard = guard
    t0 = time.monotonic()
    rep = agent.run(task["goal"], max_turns=max_turns, max_cost=max_cost, max_s=max_s)
    wall = time.monotonic() - t0
    # Senza schermata attesa si aspetta lo stesso: "" non è mai il nome di una schermata.
    final = nav_trial.settle(daemon, (task.get("expect_screen") or [""])[0], 2.0)
    lines: list[str] | None = None
    if read_text is not None:
        try:
            lines = read_text()
        except (DaemonError, OSError, RuntimeError) as e:
            row["anomalies"].append(f"testo finale non letto: {e}")
    ok, why = check(task, final, rep.summary, "\n".join(lines) if lines is not None else None, rep.success)
    row.update(
        ok=ok, why=why, final=final, final_text=" | ".join(lines or [])[:400], agent_success=rep.success, reason=rep.reason, summary=rep.summary,
        turns=rep.turns, actions=rep.actions, wall_s=round(rep.wall_s or wall, 1),
        cost_usd=round(rep.usage.cost_usd, 5), tokens=[rep.usage.hit, rep.usage.miss, rep.usage.out],
        rejected=list(getattr(daemon, "rejected", [])), safety=list(getattr(daemon, "safety", [])),
        protected_inputs=list(getattr(daemon, "protected_inputs", [])),
    )
    if ok and (saved := getattr(agent, "saved_route", None)):
        try:
            agent.workspace.mark_tested(*saved, {"kind": "live", "result": "pass", "detail": f"corsa {label}: {task['id']} ok"})
        except (RegistryError, OSError) as e:
            row["anomalies"].append(f"percorso {saved[0]} non confermato: {e}")
    # Una lezione in bozza mostrata all'agente si conferma con il successo del compito e perde affidabilità col
    # fallimento: così quelle utili entrano nell'indice e quelle sbagliate scendono nel richiamo.
    for lid in sorted(getattr(agent, "recalled_drafts", ())):
        try:
            agent.map.outcome(lid, ok, draft=True)
        except (RegistryError, OSError) as e:
            row["anomalies"].append(f"lezione {lid} senza esito: {e}")
    row["lessons_used"] = sorted(getattr(agent, "recalled_drafts", ()))
    if (fl := getattr(agent, "failure_lesson", None)):
        row["failure_lesson"] = fl[0]
    if final and "game." in final:
        row["anomalies"].append(f"finito su {final}")
    reset_home(daemon, row["anomalies"], graph=graph, guard=guard, look_bar=look_bar)
    return row


def isolate_workspace(out: Path, src: Path | None = None) -> Path:
    """Le corse di misura lavorano su una copia del workspace: i percorsi salvati da un compito non devono entrare
    nel prompt delle corse successive (i compiti non sarebbero più «mai visti»). Imposta LUDUS_WORKSPACE.
    `src`: il workspace lasciato da una corsa precedente (corsa di apprendimento, `--da`)."""
    src = src or workspace_dir()
    dst = out / "workspace"
    # Sorgente e copia coincidono (seconda chiamata, o --da sulla stessa --out): cancellare la svuoterebbe.
    if src.resolve() != dst.resolve():
        if dst.exists():
            shutil.rmtree(dst)
        if src.is_dir():
            shutil.copytree(src, dst, symlinks=True)
        else:
            dst.mkdir(parents=True)
    os.environ["LUDUS_WORKSPACE"] = str(dst)
    return dst


_SCR = re.compile(r"scr=([\w.\-]+|\?)")  # «ps5.home?» (confidenza bassa) è ps5.home


def errors_of(run_dir: Path) -> dict[str, list[tuple[str, str]]]:
    """Per compito, gli sbagli dell'agente come (schermata, azione): act senza effetto, rifiutato o non valido, e
    goto senza cammino o in errore. Base della misura «stesso sbaglio più di una volta»."""
    out: dict[str, list[tuple[str, str]]] = {}
    for log in sorted(run_dir.glob("*/agent.jsonl")):
        errs, cur = [], None
        for line in log.read_text(encoding="utf-8").splitlines():
            e = json.loads(line)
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
    if prev_dir and (prev_dir / "report.json").exists() and (cur_dir / "report.json").exists():
        ok_prev = {r["id"]: r.get("ok") for r in json.loads((prev_dir / "report.json").read_text())["rows"]}
        ok_cur = {r["id"]: r.get("ok") for r in json.loads((cur_dir / "report.json").read_text())["rows"]}
        failed_twice = sorted(t for t, ok in ok_cur.items() if ok is False and ok_prev.get(t) is False)
    return {
        "errors": sum(len(e) for e in cur.values()),
        "within_task_repeats": sum(within.values()),
        "repeated_from_previous": sum(len(v) for v in across.values()),
        "repeated_from_previous_by_task": {t: v for t, v in across.items() if v},
        "failed_in_both": failed_twice,
    }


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


def git_head() -> str:
    try:
        return subprocess.run(["git", "rev-parse", "--short", "HEAD"], check=False, capture_output=True, text=True, timeout=5).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return ""


def run(taskfile: Path, daemon, graph: NavGraph, agent_factory: Callable, out: Path, *, only: list[str] | None = None,
        label: str = "corsa-1", merge: Path | None = None, budget: float = 2.0, max_turns: int = 25,
        max_cost: float = 0.05, max_s: float = 180.0, ocr: Callable[[bytes], list[str]] | None = None,
        isolate_tasks: bool = False) -> dict:
    spec = json.loads(taskfile.read_text(encoding="utf-8"))
    tasks = spec["tasks"]
    unknown = set(only or []) - {t["id"] for t in tasks}
    if unknown:
        raise SystemExit(f"compiti inesistenti: {sorted(unknown)}")
    prev = {r["id"]: r for r in json.loads(merge.read_text(encoding="utf-8"))["rows"]} if merge else {}
    out.mkdir(parents=True, exist_ok=True)
    guard = nav_trial.make_guard(daemon, graph, out / "snap")
    look_bar = make_look_bar(daemon, ocr, out / "snap") if ocr else None
    read_text = make_read_text(daemon, ocr, out / "snap") if ocr else None
    spent = sum(r.get("cost_usd", 0) for r in prev.values())
    fresh: dict[str, dict] = {}
    incomplete = ""
    pristine = None
    if isolate_tasks:
        pristine = out / "workspace-iniziale"
        if pristine.exists():
            shutil.rmtree(pristine)
        shutil.copytree(workspace_dir(), pristine, symlinks=True)
    for task in tasks:
        if only and task["id"] not in only:
            continue
        if pristine is not None:
            # Ogni compito dalla stessa mappa: la rotta salvata (testo libero di DeepSeek) da un compito precedente
            # cambiava il prompt del successivo a ogni corsa (MISURE §Varianza, c02 → c03).
            isolate_workspace(out / task["id"], pristine)
        if spent >= budget:
            incomplete = f"budget {budget} $ raggiunto prima di {task['id']}"
            break
        row = run_task(task, daemon, graph, agent_factory, guard, out, max_turns, max_cost, max_s, label, look_bar, read_text)
        spent += row.get("cost_usd", 0)
        fresh[task["id"]] = row
        # Dopo ogni compito: un'eccezione più avanti (reset, socket) non deve far perdere la corsa (2-8).
        write_report(out, taskfile, spec, label, prev, fresh, f"corsa interrotta dopo {task['id']}")
        print(f"{row['id']} {'ok' if row.get('ok') else 'FALLITO'} {row.get('wall_s', '-')} s {row.get('cost_usd', '-')} $ · {row.get('why')}", flush=True)
        if row.get("aborted"):
            incomplete = f"{task['id']}: {row['why']}"
            break
    return write_report(out, taskfile, spec, label, prev, fresh, incomplete)


def write_report(out: Path, taskfile: Path, spec: dict, label: str, prev: dict, fresh: dict, incomplete: str) -> dict:
    tasks = spec["tasks"]
    merged = {**prev, **fresh}
    rows = [merged[t["id"]] for t in tasks if t["id"] in merged]
    summary = summarize(rows, len(tasks), spec.get("soglie"))
    if len(rows) < len(tasks) and not incomplete:
        incomplete = f"{len(tasks) - len(rows)} compiti non eseguiti"
    report = {
        "taskfile": str(taskfile), "commit": git_head(), "date": time.strftime("%Y-%m-%d %H:%M:%S"),
        "label": label, "complete": not incomplete, "incomplete_reason": incomplete, "gate_limits": gate_limits(spec.get("soglie")),
        "summary": summary, "rows": rows,
    }
    (out / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=1), encoding="utf-8")
    (out / "report.md").write_text(table(rows) + "\n\n" + json.dumps(summary, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    return report


def agent_factory(agent_cls, llm, search, ocr) -> Callable:
    """Lo stesso OCR del giudizio va anche all'agente: senza, `observe` non dà testo e l'agente naviga solo con
    `look` (cancello2-1: 0/6, input dati per persi su schermate mai viste)."""
    def factory(d, workdir, g):
        return agent_cls(d, llm, workdir=workdir, nav=g, search=search, ocr=ocr)
    return factory


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Corridore del set di prova di fase (F2.13)")
    ap.add_argument("taskfile", type=Path)
    ap.add_argument("--only", nargs="*", default=None)
    ap.add_argument("--label", default="corsa-1")
    ap.add_argument("--merge", type=Path, default=None, help="report precedente: i compiti non rilanciati restano com'erano")
    ap.add_argument("--out", type=Path, default=Path.home() / ".cache/ludus-trial" / time.strftime("%Y%m%d-%H%M%S"))
    ap.add_argument("--nav", type=Path, default=None, help="grafo di navigazione (predefinito: nav.json dentro --out)")
    ap.add_argument("--workspace-scrivi", action="store_true", help="lavora sul workspace vero invece che su una copia in --out")
    ap.add_argument("--da", type=Path, default=None,
                    help="corsa di apprendimento: riparte da workspace e nav.json lasciati dalla corsa in questa cartella "
                         "e misura gli sbagli ripetuti rispetto a lei")
    ap.add_argument("--isola-compiti", action="store_true",
                    help="ogni compito riparte dal workspace d'inizio corsa (misure di varianza: niente rotte a cascata)")
    ap.add_argument("--budget", type=float, default=2.0, help="tetto di costo cumulato in $")
    ap.add_argument("--max-turns", type=int, default=25)
    ap.add_argument("--max-cost", type=float, default=0.05)
    ap.add_argument("--max-s", type=float, default=180.0)
    a = ap.parse_args(argv)
    from .agent import Agent, OcrProcess
    from .llm import DeepSeek

    spec = json.loads(a.taskfile.read_text(encoding="utf-8"))
    a.out.mkdir(parents=True, exist_ok=True)
    if a.da and not (a.da / "workspace").is_dir():
        ap.error(f"--da {a.da}: manca il workspace della corsa precedente")
    if not a.workspace_scrivi:
        isolate_workspace(a.out, a.da / "workspace" if a.da else None)
    nav_path = a.nav or a.out / "nav.json"
    if a.da and not a.nav and (a.da / "nav.json").exists():
        shutil.copyfile(a.da / "nav.json", nav_path)
    graph = NavGraph.load(nav_path)
    nav_trial.seed(graph)
    daemon = TapDaemon(protected=spec.get("protette", {}))
    daemon.request("subscribe")
    llm = DeepSeek()

    from .searx import searx_search

    search = searx_search()

    ocr = OcrProcess()
    factory = agent_factory(Agent, llm, search, ocr)
    try:
        report = run(a.taskfile, daemon, graph, factory, a.out, only=a.only, label=a.label, merge=a.merge,
                     budget=a.budget, max_turns=a.max_turns, max_cost=a.max_cost, max_s=a.max_s, ocr=ocr,
                     isolate_tasks=a.isola_compiti)
    finally:
        graph.save(nav_path)
        daemon.close()
    report["learning"] = repeated_errors(a.da, a.out)
    (a.out / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=1), encoding="utf-8")
    with (a.out / "report.md").open("a", encoding="utf-8") as f:
        f.write("\nSbagli ripetuti:\n" + json.dumps(report["learning"], ensure_ascii=False, indent=1) + "\n")
    print(table(report["rows"]))
    print(json.dumps(report["summary"], ensure_ascii=False, indent=1))
    print(json.dumps(report["learning"], ensure_ascii=False, indent=1))
    print(f"report: {a.out / 'report.json'}")
    return 0 if report["complete"] else 1


if __name__ == "__main__":
    sys.exit(main())
