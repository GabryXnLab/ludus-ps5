"""Sequenza di tasti col pad uinput e screenshot dell'uscita di chiaki-ng (collaudi di fase 0).

  LUDUS_COLLAUDO=1 python3 pad_seq.py --dir DIR destra destra giu shot:hub_zzz cerchio ...
Token: destra sinistra su giu croce cerchio quadrato triangolo ps options l1 r1, shot:<nome>,
attesa:<secondi>. Dopo ogni tasto aspetta --quiete secondi perché l'animazione della PS5 finisca.
"""

import argparse
import fcntl
import os
import subprocess
import time

from pad_probe import (ABS_HAT0X, ABS_HAT0Y, BTN_EAST, BTN_MODE, BTN_NORTH, BTN_SOUTH, BTN_START,
                       BTN_TL, BTN_TR, BTN_WEST, EV_ABS, EV_KEY, EV_SYN, UI_DEV_DESTROY, crea, evento)

CROCE = {"destra": (ABS_HAT0X, 1), "sinistra": (ABS_HAT0X, -1), "giu": (ABS_HAT0Y, 1), "su": (ABS_HAT0Y, -1)}
TASTI = {"croce": BTN_SOUTH, "cerchio": BTN_EAST, "triangolo": BTN_WEST, "quadrato": BTN_NORTH,
         "ps": BTN_MODE, "options": BTN_START, "l1": BTN_TL, "r1": BTN_TR}


def main():
    if os.environ.get("LUDUS_COLLAUDO") != "1":
        raise SystemExit("input alla PS5 vera: serve LUDUS_COLLAUDO=1 (collaudo dichiarato)")
    ap = argparse.ArgumentParser()
    ap.add_argument("--dir", default="/tmp/ludus-collaudo")
    ap.add_argument("--uscita", default="LUDUS")
    ap.add_argument("--quiete", type=float, default=1.5)
    ap.add_argument("passi", nargs="+")
    a = ap.parse_args()
    for p in a.passi:
        if not (p in CROCE or p in TASTI or p.startswith(("shot:", "attesa:"))):
            raise SystemExit(f"token sconosciuto: {p}")
    os.makedirs(a.dir, exist_ok=True)
    fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
    try:
        crea(fd)
        time.sleep(1.5)
        for p in a.passi:
            if p.startswith("shot:"):
                out = os.path.join(a.dir, p[5:] + ".png")
                subprocess.run(["grim", "-o", a.uscita, out], check=True)
                print(out, flush=True)
                continue
            if p.startswith("attesa:"):
                time.sleep(float(p[7:]))
                continue
            if p in CROCE:
                codice, v = CROCE[p]
                evento(fd, EV_ABS, codice, v), evento(fd, EV_SYN, 0, 0)
                time.sleep(0.08)
                evento(fd, EV_ABS, codice, 0), evento(fd, EV_SYN, 0, 0)
            else:
                evento(fd, EV_KEY, TASTI[p], 1), evento(fd, EV_SYN, 0, 0)
                time.sleep(0.08)
                evento(fd, EV_KEY, TASTI[p], 0), evento(fd, EV_SYN, 0, 0)
            time.sleep(a.quiete)
    finally:
        fcntl.ioctl(fd, UI_DEV_DESTROY)
        os.close(fd)


if __name__ == "__main__":
    main()
