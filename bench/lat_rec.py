"""Latenza input→frame vista da ludusd, qualunque sia la sorgente dei frame (wf-recorder o chiaki-tap).

Registra con `ludus rec` (input e frame sullo stesso orologio di ludusd, frame 320×180 a 10 fps) mentre preme
D-pad destra/sinistra alternati sulla fila dei giochi della home: la posizione finale è quella iniziale. La
latenza di una pressione è il primo frame registrato dopo di essa che differisce dall'ultimo frame prima
(> 0,5 % dei punti con |Δ| > 30): risoluzione 100 ms, per eccesso. Solo stdlib; la lettura della sessione è quella di
av_skew.py, che va tenuto accanto.

  LUDUS_COLLAUDO=1 python3 lat_rec.py [-n 20] [--dir /tmp/lat-rec]
"""

import argparse
import os
import shutil
import subprocess
import time
from pathlib import Path

from av_skew import changed, chiusura, jsonl, leggi_frame

LUDUS = os.path.expanduser("~/.local/bin/ludus")


def ludus(*args):
    subprocess.run([LUDUS, *args], check=True, stdout=subprocess.DEVNULL)


def analizza(d):
    chiusura(d)
    frames = jsonl(d / "frames.jsonl")
    presses = []
    prev = 0
    for r in jsonl(d / "inputs.jsonl"):
        if r["buttons"] and not prev:
            presses.append(r["t_ms"])
        prev = r["buttons"]
    out = []
    for t in presses:
        before = [f for f in frames if f["t_ms"] <= t]
        after = [f for f in frames if f["t_ms"] > t]
        if not before or not after:
            continue
        base = leggi_frame(d / before[-1]["file"])
        lat = next((f["t_ms"] - t for f in after[:30] if changed(base, leggi_frame(d / f["file"]))), None)
        out.append(lat)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("-n", type=int, default=20)
    ap.add_argument("--dir", default="/tmp/lat-rec")
    ap.add_argument("--solo-analisi", action="store_true")
    a = ap.parse_args()
    d = Path(a.dir)
    if not a.solo_analisi:
        assert os.environ.get("LUDUS_COLLAUDO") == "1", "collaudo dichiarato: LUDUS_COLLAUDO=1"
        shutil.rmtree(d, ignore_errors=True)
        ludus("rec", str(d))
        time.sleep(1)
        for i in range(a.n):
            ludus("act", "RT:120" if i % 2 == 0 else "LT:120")
            time.sleep(1.5)
        ludus("rec-stop")
        time.sleep(0.5)
    lat = analizza(d)
    viste = sorted(x for x in lat if x is not None)
    print("latenze ms:", lat)
    if viste:
        print(f"viste {len(viste)}/{len(lat)} · p50 {viste[len(viste) // 2]} · min {viste[0]} · max {viste[-1]}")


if __name__ == "__main__":
    main()
