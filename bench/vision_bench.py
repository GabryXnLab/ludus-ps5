"""F0.3: misure di percezione su ludus-pc (ARCHITETTURA §5.2). Stampa una tabella markdown.

  scripts/agent/remoto.sh -- uv run --directory bench python vision_bench.py [--n 200] [--modelli DIR]

Modelli (fuori da git) in --modelli (default ~/.cache/ludus-modelli): yolov8n.onnx, mobileclip_s0_vision.onnx.
CPU% = tempo CPU del processo / tempo di parete nel ciclo di misura (100% = un core).
"""

import argparse
import os
import time
from pathlib import Path

import cv2
import numpy as np

cv2.setNumThreads(1)


def stats(fn, n, warm=10):
    for _ in range(warm):
        fn()
    lat = []
    c0, w0 = time.process_time(), time.perf_counter()
    for _ in range(n):
        t = time.perf_counter()
        fn()
        lat.append((time.perf_counter() - t) * 1000)
    cpu = (time.process_time() - c0) / (time.perf_counter() - w0) * 100
    return np.percentile(lat, 50), np.percentile(lat, 95), cpu


def row(name, s, note=""):
    print(f"| {name} | {s[0]:.2f} | {s[1]:.2f} | {s[2]:.0f} | {note} |", flush=True)


def dhash(img):
    g = cv2.resize(cv2.cvtColor(img, cv2.COLOR_BGR2GRAY), (9, 8), interpolation=cv2.INTER_AREA)
    return np.packbits(g[:, 1:] > g[:, :-1]).tobytes()


def bench_livello0(n):
    rng = np.random.default_rng(0)
    a = rng.integers(0, 255, (720, 1280, 3), dtype=np.uint8)
    b = a.copy()
    b[300:420, 500:700] //= 2
    ga, gb = (cv2.resize(cv2.cvtColor(x, cv2.COLOR_BGR2GRAY), (640, 360), interpolation=cv2.INTER_AREA)
              for x in (a, b))
    roi = a[300:420, 500:700]
    row("0 differenza di frame 640x360 grigio (absdiff + soglia + countNonZero)",
        stats(lambda: cv2.countNonZero(cv2.threshold(cv2.absdiff(ga, gb), 24, 255, cv2.THRESH_BINARY)[1]), n),
        "piano Y ridotto, come da chiaki-tap")
    row("0 differenza di frame 1280x720 BGR, idem",
        stats(lambda: cv2.countNonZero(cv2.threshold(cv2.cvtColor(cv2.absdiff(a, b), cv2.COLOR_BGR2GRAY),
                                                     24, 255, cv2.THRESH_BINARY)[1]), n),
        "frame pieno dalla cattura PipeWire")
    row("0 riduzione 1280x720 BGR -> 640x360 grigio", stats(
        lambda: cv2.resize(cv2.cvtColor(a, cv2.COLOR_BGR2GRAY), (640, 360), interpolation=cv2.INTER_AREA), n),
        "solo per la via PipeWire")
    row("0 colore medio su ROI 200x120", stats(lambda: cv2.mean(roi), n))
    row("0 dHash 64 bit su ROI 200x120", stats(lambda: dhash(roi), n))


def bench_template(n):
    rng = np.random.default_rng(0)
    frame = rng.integers(0, 255, (720, 1280, 3), dtype=np.uint8)
    roi = frame[300:420, 500:700]
    tpl = frame[330:394, 540:604].copy()
    g = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
    gt = cv2.cvtColor(tpl, cv2.COLOR_BGR2GRAY)
    row("1 matchTemplate TM_CCOEFF_NORMED ROI 200x120, tpl 64x64 (grigio)",
        stats(lambda: cv2.matchTemplate(g, gt, cv2.TM_CCOEFF_NORMED), n), "1 thread")
    row("1 matchTemplate come sopra, BGR a 3 canali",
        stats(lambda: cv2.matchTemplate(roi, tpl, cv2.TM_CCOEFF_NORMED), n), "1 thread")


def bench_ocr(n):
    from rapidocr_onnxruntime import RapidOCR

    img = np.full((60, 400, 3), 30, np.uint8)
    cv2.putText(img, "Giochi  Libreria  Store", (8, 40), cv2.FONT_HERSHEY_SIMPLEX, 1.0, (240, 240, 240), 2, cv2.LINE_AA)
    one = dict(intra_op_num_threads=1, inter_op_num_threads=1)
    # Default di RapidOCR: limit_type=min, limit_side_len=736 => una ROI 400x60 viene ingrandita ~12x.
    # La variante "ROI" non ingrandisce (limit_type=max, lato <= 400) e salta il classificatore d'angolo.
    for nome, kw, reps, extra in (
        ("default RapidOCR", {}, min(n, 15), " (poche ripetizioni: lento)"),
        ("ROI senza ingrandimento, senza cls", dict(det_limit_type="max", det_limit_side_len=400), n, ""),
    ):
        ocr = RapidOCR(**one, **kw)
        use_cls = bool(not kw)
        res, _ = ocr(img, use_cls=use_cls)
        testo = " ".join(r[1] for r in res) if res else "(nessun testo)"
        row(f"2 RapidOCR ROI 400x60, {nome}", stats(lambda: ocr(img, use_cls=use_cls), reps, warm=3),
            f"1 thread ORT; n={reps}{extra}; letto: {testo!r}")


def ort_session(path, threads):
    import onnxruntime as ort

    o = ort.SessionOptions()
    o.intra_op_num_threads = threads
    o.inter_op_num_threads = 1
    return ort.InferenceSession(str(path), o, providers=["CPUExecutionProvider"])


def bench_model(label, path, size, n):
    if not path.exists():
        print(f"| {label} | - | - | - | non misurato: {path.name} assente |")
        return
    for th in (1, 2):
        s = ort_session(path, th)
        inp = s.get_inputs()[0]
        shape = [d if isinstance(d, int) else 1 for d in inp.shape]
        sz = size
        if shape[2] != sz or shape[3] != sz:
            if all(isinstance(d, int) for d in inp.shape):
                sz = shape[2]
        shape = [1, 3, sz, sz]
        dt = np.float16 if "float16" in inp.type else np.float32
        x = np.random.default_rng(0).random(shape, dtype=np.float32).astype(dt)
        out = s.run(None, {inp.name: x})[0]
        row(f"{label} @{sz}", stats(lambda: s.run(None, {inp.name: x}), n, warm=5),
            f"{th} thread ORT; {inp.type}; uscita {list(out.shape)}")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--n", type=int, default=200)
    ap.add_argument("--solo", choices=["livello0", "template", "ocr", "modelli"], help="una sola parte")
    ap.add_argument("--modelli", default=os.path.expanduser("~/.cache/ludus-modelli"))
    a = ap.parse_args()
    m = Path(a.modelli)
    print(f"carico medio all'avvio: {os.getloadavg()}")
    print("| misura | p50 ms | p95 ms | CPU% | note |\n|---|---|---|---|---|")
    if a.solo in (None, "livello0"):
        bench_livello0(a.n)
    if a.solo in (None, "template"):
        bench_template(a.n)
    if a.solo in (None, "ocr"):
        bench_ocr(a.n)
    if a.solo in (None, "modelli"):
      bench_model("3 YOLOv8n ONNX", m / "yolov8n-320.onnx", 320, a.n)
      bench_model("4 MobileCLIP-S0 image encoder ONNX", m / "mobileclip_s0_vision.onnx", 256, a.n)
    print(f"carico medio alla fine: {os.getloadavg()}")
