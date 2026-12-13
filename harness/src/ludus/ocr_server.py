"""Server OCR per `ludusd` (ARCHITETTURA §5.2 livello 2): un processo persistente, JSON a righe.

Richiesta: {"png": "<base64>"} — risposta: {"lines": ["…"], "boxes": [[x, y, w, h], …], "size": [w, h]}
(riquadri in pixel dell'immagine, uno per riga) oppure {"error": "…"}.
Configurazione misurata in docs/MISURE.md §F0.3: senza ingrandire la ROI e senza classificatore
d'angolo (78 ms p50 su ROI 400×60 contro 3 s del default). Uso: python -m ludus.ocr_server
"""

from __future__ import annotations

import base64
import io
import json
import sys
import time


def main() -> None:
    import numpy as np
    from PIL import Image
    from rapidocr import RapidOCR

    # Con tutti i core e lo spin-wait di onnxruntime il server prendeva ~400 % di CPU a 4 richieste/s
    # (docs/MISURE.md §F2.13). RapidOCR non espone lo spin: si aggiunge alle SessionOptions che costruisce.
    from rapidocr.inference_engine.onnxruntime import main as ort_main

    orig = ort_main.OrtInferSession._init_sess_opts

    def no_spin(cfg):
        opts = orig(cfg)
        opts.add_session_config_entry("session.intra_op.allow_spinning", "0")
        return opts

    ort_main.OrtInferSession._init_sess_opts = staticmethod(no_spin)

    # rapidocr 3.x: dipende da opencv-python-headless (il pacchetto 1.x tirava dentro opencv-python,
    # che su ludus-pc vuole libxcb).
    ocr = RapidOCR(
        params={
            "Det.limit_type": "max",
            "Det.limit_side_len": 400,
            "Global.use_cls": False,
            "EngineConfig.onnxruntime.intra_op_num_threads": 2,
            "EngineConfig.onnxruntime.inter_op_num_threads": 1,
        }
    )
    for line in sys.stdin:
        t0 = time.perf_counter()
        try:
            png = base64.b64decode(json.loads(line)["png"])
            img = np.array(Image.open(io.BytesIO(png)).convert("RGB"))
            res = ocr(img)
            boxes = []
            for quad in (res.boxes if res.boxes is not None else []):
                xs, ys = [float(p[0]) for p in quad], [float(p[1]) for p in quad]
                boxes.append([round(min(xs)), round(min(ys)), round(max(xs) - min(xs)), round(max(ys) - min(ys))])
            out = {"lines": list(res.txts or []), "boxes": boxes, "size": [img.shape[1], img.shape[0]]}
        except Exception as e:  # noqa: BLE001 — una ROI illeggibile non deve far cadere il server
            out = {"error": f"{type(e).__name__}: {e}"}
        # Nel journal utente di ludusd: serve a misurare richieste/s e latenza (MISURE F2.13).
        print(f"[ocr] {(time.perf_counter() - t0) * 1000:.0f} ms", file=sys.stderr, flush=True)
        sys.stdout.write(json.dumps(out, ensure_ascii=False) + "\n")
        sys.stdout.flush()


if __name__ == "__main__":
    main()
