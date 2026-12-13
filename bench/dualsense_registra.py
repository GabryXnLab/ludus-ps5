#!/usr/bin/env python3
"""Registra gli eventi evdev di un DualSense (USB o Bluetooth) per verificare la mappatura dei tasti.

Uso: sudo python3 dualsense_registra.py <file.tsv>   (Ctrl-C o SIGTERM per fermare)
Righe: t (s) · dispositivo (pad|touch|moto) · tipo · codice · valore. Aspetta che i dispositivi compaiano:
si lancia prima di collegare il controller. I sensori di movimento (~250 Hz) si scrivono solo quando un asse
si sposta di più di MOTO_PASSO dall'ultimo valore scritto, altrimenti riempiono il file.
"""
import glob
import os
import select
import struct
import sys
import time

EV = struct.Struct("llHHi")
MOTO_PASSO = 1500


def kind(name: str) -> str | None:
    if "DualSense" not in name:
        return None
    if "Motion" in name:
        return "moto"
    if "Touchpad" in name:
        return "touch"
    return "pad"


def main(out_path: str) -> None:
    devs: dict[int, str] = {}
    seen: set[str] = set()
    last: dict[tuple[str, int], int] = {}
    t0 = time.monotonic()
    out = open(out_path, "w", buffering=1)
    print("# t\tdev\ttype\tcode\tvalue", file=out)
    while True:
        for path in glob.glob("/dev/input/event*"):
            if path in seen:
                continue
            base = os.path.basename(path)
            try:
                name = open(f"/sys/class/input/{base}/device/name").read().strip()
            except OSError:
                continue
            seen.add(path)
            k = kind(name)
            if k:
                devs[os.open(path, os.O_RDONLY | os.O_NONBLOCK)] = k
                print(f"# {time.monotonic() - t0:.3f}\t{k}\t{path}\t{name}", file=out)
                print(f"aperto {path} ({k}): {name}", file=sys.stderr, flush=True)
        ready, _, _ = select.select(list(devs), [], [], 1.0)
        for fd in ready:
            try:
                data = os.read(fd, EV.size * 64)
            except OSError:
                k = devs.pop(fd)
                os.close(fd)
                print(f"# {time.monotonic() - t0:.3f}\t{k}\tscollegato", file=out)
                seen.clear()
                continue
            for i in range(0, len(data) - EV.size + 1, EV.size):
                _, _, typ, code, val = EV.unpack_from(data, i)
                if typ == 0:
                    continue
                k = devs[fd]
                if k == "moto" and typ == 3:
                    prev = last.get((k, code))
                    if prev is not None and abs(val - prev) < MOTO_PASSO:
                        continue
                    last[(k, code)] = val
                print(f"{time.monotonic() - t0:.3f}\t{k}\t{typ}\t{code}\t{val}", file=out)


if __name__ == "__main__":
    try:
        main(sys.argv[1])
    except KeyboardInterrupt:
        pass
