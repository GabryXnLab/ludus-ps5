"""Sfasamento audio-video visto da ludusd (DB.9): per ogni pressione, latenza input→suono e input→frame cambiato.

Lavora su una sessione di `ludus rec` (input, frame 320×180 a 10 fps e blocchi audio da 10 ms sullo stesso orologio
di ludusd): il tick dei menu della PS5 e il cambio di fuoco nascono dalla stessa pressione, quindi
sfasamento = latenza audio − latenza video. Suono: primo blocco entro 800 ms con rms > 4 × la mediana dei 300 ms
prima della pressione (e > 200). Video: come bench/lat_rec.py (primo frame che differisce, risoluzione 100 ms, per
eccesso). Confronto «prima/dopo» (PipeWire contro chiaki-tap): conta la latenza audio, il video è lo stesso. Solo stdlib.

  python3 av_skew.py <sessione>                                # analisi di una sessione esistente
  LUDUS_COLLAUDO=1 python3 av_skew.py --registra -n 20 [--tono t.wav] <dir>   # tasti alternati, poi analisi
"""

import argparse
import array
import bisect
import json
import math
import os
import shutil
import subprocess
import sys
import time
import wave
from pathlib import Path

LUDUS = os.path.expanduser("~/.local/bin/ludus")
W, H = 320, 180


def jsonl(p):
    return [json.loads(x) for x in p.read_text().splitlines() if x.strip()]


def changed(a, b):
    diff = sum(1 for i in range(0, len(a), 3) if abs(a[i + 1] - b[i + 1]) > 30)
    return diff * 200 > W * H


class Audio:
    def __init__(self, d):
        self.chunks = jsonl(d / "audio.jsonl")
        self.ts = [c["t_ms"] for c in self.chunks]
        self.wav = wave.open(str(d / "audio.wav"))
        self.ch = self.wav.getnchannels()
        self.cache = {}

    def rms(self, i):
        if i not in self.cache:
            c = self.chunks[i]
            self.wav.setpos(c["offset"] // self.ch)
            s = array.array("h", self.wav.readframes(c["len"] // self.ch))
            if sys.byteorder == "big":
                s.byteswap()
            self.cache[i] = math.sqrt(sum(x * x for x in s) / max(len(s), 1))
        return self.cache[i]

    def onset(self, t):
        lo, mid, hi = (bisect.bisect_left(self.ts, x) for x in (t - 300, t, t + 800))
        base = sorted(self.rms(i) for i in range(lo, mid))
        if not base:
            return None
        thr = max(4 * base[len(base) // 2], 200)
        return next((self.ts[i] - t for i in range(mid, hi) if self.rms(i) > thr), None)


def presses(d):
    out, prev = [], 0
    for r in jsonl(d / "inputs.jsonl"):
        if r["buttons"] and not prev:
            out.append(r["t_ms"])
        prev = r["buttons"]
    return out


def video_lat(d, frames, ft, t):
    k = bisect.bisect_right(ft, t)
    if k == 0 or k >= len(frames) or not (d / frames[k - 1]["file"]).exists():
        return None  # le corse del cancello tengono i jsonl e cancellano i frame
    base = (d / frames[k - 1]["file"]).read_bytes()
    return next((f["t_ms"] - t for f in frames[k : k + 10] if (d / f["file"]).exists() and changed(base, (d / f["file"]).read_bytes())), None)


def pct(xs, p):
    return xs[min(len(xs) - 1, int(p * len(xs)))]


def analizza(d):
    frames = jsonl(d / "frames.jsonl")
    ft = [f["t_ms"] for f in frames]
    audio = Audio(d)
    righe = []
    for t in presses(d):
        a = audio.onset(t)
        v = video_lat(d, frames, ft, t)
        righe.append((t, a, v))
    au = sorted(a for _, a, _ in righe if a is not None)
    vi = sorted(v for _, _, v in righe if v is not None)
    both = sorted(a - v for _, a, v in righe if a is not None and v is not None)
    print(f"pressioni {len(righe)} · con suono {len(au)} · con frame cambiato {len(vi)} · entrambi {len(both)}")
    for nome, xs in (("input→suono", au), ("input→frame", vi), ("suono−frame", both)):
        if xs:
            print(f"{nome:12} ms: p10 {pct(xs, .1)} · p50 {pct(xs, .5)} · p90 {pct(xs, .9)} · media {sum(xs) / len(xs):.0f}")
    return righe


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dir")
    ap.add_argument("--registra", action="store_true")
    ap.add_argument("-n", type=int, default=20)
    ap.add_argument("--tasti", default="RT:120,LT:120", help="due tasti alternati (sulla home: RT/LT della fila)")
    ap.add_argument("--tono", help="wav da suonare su ludus-pc (pw-play) a metà, in una pausa senza pressioni")
    a = ap.parse_args()
    d = Path(a.dir)
    if a.registra:
        assert os.environ.get("LUDUS_COLLAUDO") == "1", "collaudo dichiarato: LUDUS_COLLAUDO=1"
        shutil.rmtree(d, ignore_errors=True)
        subprocess.run([LUDUS, "rec", str(d)], check=True, stdout=subprocess.DEVNULL)
        time.sleep(1)
        tasti = a.tasti.split(",")
        for i in range(a.n):
            subprocess.run([LUDUS, "act", tasti[i % 2]], check=True, stdout=subprocess.DEVNULL)
            time.sleep(1.5)
            if a.tono and i == a.n // 2:
                subprocess.run(["pw-play", a.tono], check=False)
                time.sleep(1.5)
        subprocess.run([LUDUS, "rec-stop"], check=True, stdout=subprocess.DEVNULL)
        time.sleep(0.5)
    analizza(d)


if __name__ == "__main__":
    main()
