"""F2.13: quando si ferma il fuoco nella lista delle Impostazioni dopo una raffica? (ipotesi: input in ritardo)

Dalla `ps5.impostazioni` (lista) manda via ludusd una raffica `UP:<hold>` ×14, poi un `DN:<hold>`, e dopo la
fine di ciascuna azione (`action.done`) fa snap a intervalli fissi. La differenza media della colonna sinistra
fra snap consecutivi dice quando il fuoco smette di muoversi; l'ultimo snap si confronta col primo per sapere
se il DN ha avuto effetto. Un solo foglio di miniature per corsa. Nessun ✕: la lista non cambia schermata.

    LUDUS_COLLAUDO=1 PYTHONPATH=harness/src uv run --no-project --with pillow --with numpy \
        python bench/lag_impostazioni.py --prove 3 --out ~/lag-impostazioni
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

from ludus.daemon import Daemon

OFFSETS = [0.0, 0.15, 0.3, 0.5, 0.8, 1.2, 1.7, 2.5, 3.5, 5.0]
COL = (0.15, 0.1, 0.85, 0.98)  # lista delle voci, in frazioni di larghezza/altezza


def wait_done(d: Daemon, aid: str, timeout: float = 30.0) -> float:
    end = time.monotonic() + timeout
    while (e := d.next_event(end - time.monotonic())) is not None:
        if e.get("type", "").startswith("action.") and e.get("action_id") == aid and e["type"] != "action.started":
            if e["type"] != "action.done":
                raise SystemExit(f"azione {aid}: {e['type']}")
            return time.monotonic()
    raise SystemExit(f"azione {aid}: nessuna fine in {timeout} s")


def col(path: Path) -> np.ndarray:
    im = Image.open(path).convert("L")
    w, h = im.size
    box = (int(COL[0] * w), int(COL[1] * h), int(COL[2] * w), int(COL[3] * h))
    return np.asarray(im.crop(box), dtype=np.float32)


def burst(d: Daemon, lan: str, tag: str, out: Path) -> dict:
    t_send = time.monotonic()
    aid = d.request("act", lan=lan)["action_id"]
    t_done = wait_done(d, aid)
    shots = []
    for off in OFFSETS:
        now = time.monotonic() - t_done
        if off > now:
            time.sleep(off - now)
        p = out / f"{tag}-{off:.2f}.png"
        d.request("snap", path=str(p))
        shots.append((round(time.monotonic() - t_done, 2), p))
    arrs = [col(p) for _, p in shots]
    diffs = [round(float(np.abs(a - b).mean()), 2) for a, b in zip(arrs, arrs[1:])]
    moved = [shots[i + 1][0] for i, x in enumerate(diffs) if x > 1.0]
    return {
        "tag": tag, "durata_azione_s": round(t_done - t_send, 2), "t_snap": [t for t, _ in shots],
        "diff_consecutive": diffs, "ultimo_cambio_s": moved[-1] if moved else None,
        "diff_primo_ultimo": round(float(np.abs(arrs[0] - arrs[-1]).mean()), 2),
        "screen": d.request("status")["status"].get("screen"), "shots": [str(p) for _, p in shots],
    }


VOCI = ["guida", "accessibilita", "rete", "utenti", "famiglia", "sistema", "archiviazione", "audio",
        None, "accessori", "dati_salvati", "notifiche", "catture"]  # None: Schermo e video (popup)


def settle(d: Daemon, want: str, wait_s: float) -> str | None:
    end = time.monotonic() + wait_s
    while (cur := d.request("status")["status"].get("screen")) != want and time.monotonic() < end:
        time.sleep(0.25)
    return cur


def pages(d: Daemon, up: str, hold: int, out: Path) -> list[dict]:
    """Ogni pagina dalla lista: ✕ solo se status dice la lista; status dopo l'apertura e snap."""
    rows = []
    for k, voce in enumerate(VOCI):
        if voce is None:
            continue
        want = f"ps5.impostazioni_{voce}"
        if settle(d, "ps5.impostazioni", 5.0) != "ps5.impostazioni":
            raise SystemExit("non sono sulla lista delle Impostazioni: mi fermo")
        wait_done(d, d.request("act", lan="\n".join([f"UP:{hold}"] * 14 + [f"DN:{hold}"] * k))["action_id"])
        time.sleep(1.0)
        if d.request("status")["status"].get("screen") != "ps5.impostazioni":
            raise SystemExit("schermata cambiata prima di ✕: mi fermo")
        look = d.request("snap", path=str(out / f"look-{voce}.png"))["frame"]
        t0 = time.monotonic()
        wait_done(d, d.request("act", lan="X", look=look, expect=f"si apre la pagina {voce} delle Impostazioni")["action_id"])
        got = settle(d, want, 5.0)
        dt = round(time.monotonic() - t0, 2)
        p = out / f"pagina-{voce}.png"
        d.request("snap", path=str(p))
        rows.append({"tag": f"{voce}: {got}", "t_snap": [dt], "shots": [str(p)], "want": want, "got": got, "s": dt})
        print(voce, "→", got, f"{dt} s", "ok" if got == want else "DIVERSA", flush=True)
        wait_done(d, d.request("act", lan="O")["action_id"])
    print("pagine:", sum(r["got"] == r["want"] for r in rows), "/", len(rows))
    return rows


def sheet(rows: list[dict], path: Path) -> None:
    tw, th = 200, 180
    n = max(len(r["shots"]) for r in rows)
    img = Image.new("RGB", (tw * n, (th + 14) * len(rows)), "white")
    dr = ImageDraw.Draw(img)
    for j, r in enumerate(rows):
        for i, p in enumerate(r["shots"]):
            im = Image.open(p).convert("RGB")
            w, h = im.size
            im = im.crop((int(0.15 * w), int(0.1 * h), int(0.6 * w), int(0.98 * h))).resize((tw, th))
            img.paste(im, (i * tw, j * (th + 14) + 14))
            dr.text((i * tw + 2, j * (th + 14)), f"{r['tag']} +{r['t_snap'][i]}s", fill="black")
    img.save(path)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--prove", type=int, default=3)
    ap.add_argument("--hold", type=int, default=150)
    ap.add_argument("--dn", default="", help="es. 3,5,7: raffiche DN×k dalla cima, snap finale (pressioni perse?)")
    ap.add_argument("--pagine", action="store_true", help="apre ogni pagina e confronta status col titolo (foglio)")
    ap.add_argument("--out", type=Path, default=Path.home() / "lag-impostazioni")
    a = ap.parse_args()
    if os.environ.get("LUDUS_COLLAUDO") != "1":
        raise SystemExit("collaudo non dichiarato: serve LUDUS_COLLAUDO=1")
    a.out.mkdir(parents=True, exist_ok=True)
    d = Daemon()
    d.request("subscribe")
    if d.request("status")["status"].get("screen") == "ps5.home":
        wait_done(d, d.request("act", lan="\n".join(["UP"] + ["LT"] * 5 + ["RT"] * 3))["action_id"])
        time.sleep(1.0)
        if d.request("status")["status"].get("screen") == "ps5.home":
            look = d.request("snap", path=str(a.out / "look-home.png"))["frame"]
            wait_done(d, d.request("act", lan="X", look=look, expect="si aprono le Impostazioni (ingranaggio)")["action_id"])
            settle(d, "ps5.impostazioni", 5.0)
    if (s := d.request("status")["status"].get("screen")) != "ps5.impostazioni":
        raise SystemExit(f"parto solo dalla lista delle Impostazioni, ora: {s}")
    rows = []
    up = "\n".join([f"UP:{a.hold}"] * 14)
    if a.pagine:
        rows += pages(d, up, a.hold, a.out)
    for k in [int(x) for x in a.dn.split(",") if x]:
        wait_done(d, d.request("act", lan=up)["action_id"])
        time.sleep(1.0)
        wait_done(d, d.request("act", lan="\n".join([f"DN:{a.hold}"] * k))["action_id"])
        time.sleep(2.0)
        p = a.out / f"dn{k}.png"
        d.request("snap", path=str(p))
        rows.append({"tag": f"dn{k}", "t_snap": [2.0], "shots": [str(p)]})
    for k in range(a.prove):
        rows.append(burst(d, up, f"p{k}-up14", a.out))
        rows.append(burst(d, f"DN:{a.hold}", f"p{k}-dn1", a.out))
        rows.append(burst(d, f"DN:{a.hold}", f"p{k}-dn2", a.out))
    for r in (r for r in rows if "diff_consecutive" in r):
        print(r["tag"], "azione", r["durata_azione_s"], "s; ultimo cambio", r["ultimo_cambio_s"], "s; diff", r["diff_consecutive"],
              "; primo-ultimo", r["diff_primo_ultimo"], r["screen"], flush=True)
    sheet(rows, a.out / "foglio.png")
    (a.out / "report.json").write_text(json.dumps(rows, indent=1), encoding="utf-8")
    print("foglio:", a.out / "foglio.png")
    return 0


if __name__ == "__main__":
    sys.exit(main())
