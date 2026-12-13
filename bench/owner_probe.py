#!/usr/bin/env python3
"""Sonda D0.1: legge il DualSense da evdev SENZA sudo e SENZA EVIOCGRAB (solo lettura).

Uso: owner_probe.py nodi | permessi | fd | doppioni | cattura <secondi> <file.tsv> | tutto <secondi> <file.tsv>
Solo stdlib. TSV: t_mono_ms, node, type, code, value (SYN esclusi; i sensori di movimento sono tenuti tutti,
servono per i buchi). Statistiche per nodo: eventi/s, buchi > 50 ms, buco massimo; scarto orologio =
time.monotonic() alla lettura - tempo dell'evento (EVIOCSCLOCKID = CLOCK_MONOTONIC).
"""
import fcntl
import glob
import os
import select
import statistics
import struct
import subprocess
import sys
import time

EV = struct.Struct("llHHi")  # input_event a 64 bit: timeval (2×long), type, code, value
EVIOCSCLOCKID = 0x400445A0  # _IOW('E', 0xa0, int)
BUS = {3: "USB", 5: "BT", 6: "VIRTUAL"}
GAP_MS = 50.0


def parse_events(data: bytes):
    """Rende (t_ms, type, code, value) per ogni input_event completo in `data`."""
    for i in range(0, len(data) - EV.size + 1, EV.size):
        sec, usec, typ, code, val = EV.unpack_from(data, i)
        yield sec * 1000.0 + usec / 1000.0, typ, code, val


def gap_stats(times_ms: list[float], gap_ms: float = GAP_MS) -> dict:
    """Eventi/s, numero di buchi > gap_ms e buco massimo su una serie di tempi (ms, ordinati)."""
    if len(times_ms) < 2:
        return {"n": len(times_ms), "hz": 0.0, "gaps": 0, "max_gap_ms": 0.0}
    d = [b - a for a, b in zip(times_ms, times_ms[1:])]
    span = (times_ms[-1] - times_ms[0]) / 1000.0
    return {"n": len(times_ms), "hz": len(times_ms) / span if span else 0.0,
            "gaps": sum(1 for x in d if x > gap_ms), "max_gap_ms": max(d)}


def percentile(xs: list[float], p: float) -> float:
    s = sorted(xs)
    return s[min(len(s) - 1, int(p / 100 * len(s)))]


def _sys(base: str, rel: str) -> str:
    try:
        return open(f"/sys/class/input/{base}/device/{rel}").read().strip()
    except OSError:
        return ""


def list_nodes() -> list[dict]:
    out = []
    for p in sorted(glob.glob("/dev/input/event*"), key=lambda s: int(s.split("event")[1])):
        b = os.path.basename(p)
        bus = _sys(b, "id/bustype")
        out.append({"path": p, "name": _sys(b, "name"), "vid": _sys(b, "id/vendor"), "pid": _sys(b, "id/product"),
                    "bus": BUS.get(int(bus, 16), bus) if bus else "?"})
    return out


def dualsense_nodes() -> list[dict]:
    return [n for n in list_nodes() if n["vid"] == "054c" and "DualSense" in n["name"]]


def short(n: dict) -> str:
    k = "moto" if "Motion" in n["name"] else "touch" if "Touchpad" in n["name"] else "pad"
    return f"{k}:{os.path.basename(n['path'])}"


def cmd_nodi() -> None:
    for n in list_nodes():
        print(f"{n['path']}\t{n['vid']}:{n['pid']}\t{n['bus']}\t{n['name']}")


def cmd_permessi() -> None:
    for n in dualsense_nodes():
        try:
            fd = os.open(n["path"], os.O_RDONLY | os.O_NONBLOCK)
            os.close(fd)
            esito = "apertura OK"
        except OSError as e:
            esito = f"apertura NEGATA ({e.strerror})"
        print(f"== {n['path']} ({n['name']}): {esito}")
        r = subprocess.run(["getfacl", "-c", n["path"]], capture_output=True, text=True)
        print(r.stdout.strip() or r.stderr.strip())


def cmd_fd() -> None:
    r = subprocess.run(["pgrep", "-f", "chiaki"], capture_output=True, text=True)
    for pid in r.stdout.split():
        try:
            exe = os.readlink(f"/proc/{pid}/exe")
        except OSError:
            exe = "?"
        try:
            fds = [os.readlink(f) for f in glob.glob(f"/proc/{pid}/fd/*") if os.path.islink(f)]
        except OSError as e:
            print(f"pid {pid} {exe}: fd NON leggibili ({e.strerror})")
            continue
        sel = [f for f in fds if "hidraw" in f or "/dev/input" in f]
        print(f"pid {pid} {exe}: {len(fds)} fd; hidraw/input: {sel or 'nessuno'}")
        if not fds:
            print("  (nessun fd visibile: probabile permesso negato o sandbox)")


def cmd_doppioni() -> None:
    for n in list_nodes():
        if n["bus"] == "VIRTUAL" or n["vid"] in ("28de", "045e") or "Steam" in n["name"] or "X-Box" in n["name"]:
            print(f"{n['path']}\t{n['vid']}:{n['pid']}\t{n['bus']}\t{n['name']}")


def cmd_cattura(secondi: float, out_path: str) -> None:
    nodes = dualsense_nodes()
    fds, times, skew = {}, {}, []
    for n in nodes:
        try:
            fd = os.open(n["path"], os.O_RDONLY | os.O_NONBLOCK)
        except OSError as e:
            print(f"{n['path']}: apertura negata ({e.strerror})", file=sys.stderr)
            continue
        fcntl.ioctl(fd, EVIOCSCLOCKID, struct.pack("i", time.CLOCK_MONOTONIC))
        fds[fd] = short(n)
        times[short(n)] = []
    if not fds:
        sys.exit("nessun nodo DualSense aperto")
    t_end = time.monotonic() + secondi
    with open(out_path, "w") as out:
        out.write("t_mono_ms\tnode\ttype\tcode\tvalue\n")
        while (rest := t_end - time.monotonic()) > 0:
            for fd in select.select(list(fds), [], [], min(rest, 1.0))[0]:
                now = time.monotonic() * 1000.0
                try:
                    data = os.read(fd, EV.size * 256)
                except BlockingIOError:
                    continue
                for t, typ, code, val in parse_events(data):
                    if typ == 0:
                        continue
                    skew.append(now - t)
                    times[fds[fd]].append(t)
                    out.write(f"{t:.3f}\t{fds[fd]}\t{typ}\t{code}\t{val}\n")
    for node, ts in sorted(times.items()):
        s = gap_stats(ts)
        print(f"{node}: n={s['n']} {s['hz']:.1f} ev/s buchi>{GAP_MS:.0f}ms={s['gaps']} max={s['max_gap_ms']:.1f} ms")
    if skew:
        print(f"scarto orologio ms: mediana={statistics.median(skew):.3f} p95={percentile(skew, 95):.3f} max={max(skew):.3f}")


def main(argv: list[str]) -> None:
    c = argv[1] if len(argv) > 1 else ""
    if c == "nodi":
        cmd_nodi()
    elif c == "permessi":
        cmd_permessi()
    elif c == "fd":
        cmd_fd()
    elif c == "doppioni":
        cmd_doppioni()
    elif c == "cattura":
        cmd_cattura(float(argv[2]), argv[3])
    elif c == "tutto":
        for f in (cmd_nodi, cmd_permessi, cmd_fd, cmd_doppioni):
            print(f"--- {f.__name__[4:]}")
            f()
        print("--- cattura")
        cmd_cattura(float(argv[2]), argv[3])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv)
