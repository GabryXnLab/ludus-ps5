"""F0.4: gamepad uinput con identità Xbox 360 che invia una sequenza nota di valori.

Solo libreria standard (ioctl grezzi): gira sull'host di ludus-pc fuori dal devShell. Uso:
  python3 bench/pad_probe.py [--attesa S] [--passo S] [--tieni S]   # crea il pad e invia SEQUENZA
  python3 bench/pad_probe.py --confronta lettura.jsonl                # esito dalla lettura di sdl_reader.py
Il giro completo su ludus-pc è bench/pad_probe.sh.
"""

import argparse
import json
import fcntl
import os
import struct
import time

UI_SET_EVBIT = 0x40045564
UI_SET_KEYBIT = 0x40045565
UI_SET_ABSBIT = 0x40045567
UI_DEV_SETUP = 0x405C5503
UI_ABS_SETUP = 0x401C5504
UI_DEV_CREATE = 0x5501
UI_DEV_DESTROY = 0x5502

EV_SYN, EV_KEY, EV_ABS = 0x00, 0x01, 0x03
BTN_SOUTH, BTN_EAST, BTN_NORTH, BTN_WEST = 0x130, 0x131, 0x133, 0x134
BTN_TL, BTN_TR, BTN_SELECT, BTN_START, BTN_MODE, BTN_THUMBL, BTN_THUMBR = (
    0x136, 0x137, 0x13A, 0x13B, 0x13C, 0x13D, 0x13E)
ABS_X, ABS_Y, ABS_Z, ABS_RX, ABS_RY, ABS_RZ, ABS_HAT0X, ABS_HAT0Y = 0, 1, 2, 3, 4, 5, 0x10, 0x11

# fuzz e flat a 0: il kernel altrimenti scarta le variazioni piccole e SDL vedrebbe una dead-zone
# che ARCHITETTURA §4 esclude.
ASSI = {
    ABS_X: (-32768, 32767), ABS_Y: (-32768, 32767),
    ABS_RX: (-32768, 32767), ABS_RY: (-32768, 32767),
    ABS_Z: (0, 255), ABS_RZ: (0, 255),
    ABS_HAT0X: (-1, 1), ABS_HAT0Y: (-1, 1),
}
TASTI = [BTN_SOUTH, BTN_EAST, BTN_NORTH, BTN_WEST, BTN_TL, BTN_TR, BTN_SELECT, BTN_START,
         BTN_MODE, BTN_THUMBL, BTN_THUMBR]

VALORI_LEVETTA = [-32768, -16384, -1000, -1, 0, 1, 7, 1000, 12345, 32767, 0]
SEQUENZA = (
    [("abs", ABS_X, v) for v in VALORI_LEVETTA]
    + [("abs", ABS_Y, v) for v in VALORI_LEVETTA]
    + [("abs", ABS_RX, v) for v in VALORI_LEVETTA]
    + [("abs", ABS_RY, v) for v in VALORI_LEVETTA]
    + [("abs", ABS_Z, v) for v in (0, 1, 128, 255, 0)]
    + [("abs", ABS_RZ, v) for v in (0, 1, 128, 255, 0)]
    + [("key", BTN_SOUTH, 1), ("key", BTN_SOUTH, 0)]
)


def evento(fd, tipo, codice, valore):
    os.write(fd, struct.pack("llHHi", 0, 0, tipo, codice, valore))


def crea(fd):
    fcntl.ioctl(fd, UI_SET_EVBIT, EV_KEY)
    for t in TASTI:
        fcntl.ioctl(fd, UI_SET_KEYBIT, t)
    fcntl.ioctl(fd, UI_SET_EVBIT, EV_ABS)
    for codice, (mn, mx) in ASSI.items():
        fcntl.ioctl(fd, UI_SET_ABSBIT, codice)
        fcntl.ioctl(fd, UI_ABS_SETUP, struct.pack("HH6i", codice, 0, 0, mn, mx, 0, 0, 0))
    nome = b"Microsoft X-Box 360 pad"
    fcntl.ioctl(fd, UI_DEV_SETUP, struct.pack("4H80sI", 0x03, 0x045E, 0x028E, 0x0110, nome, 0))
    fcntl.ioctl(fd, UI_DEV_CREATE)


# codice uinput → asse del GameController di SDL (LEFTX, LEFTY, RIGHTX, RIGHTY, TRIGGERLEFT, TRIGGERRIGHT)
ASSE_SDL = {ABS_X: 0, ABS_Y: 1, ABS_RX: 2, ABS_RY: 3, ABS_Z: 4, ABS_RZ: 5}


def confronta(righe, creato_ms=None):
    """Esito del giro: hotplug, latenza, valori per asse letti da SDL contro quelli inviati."""
    eventi = [json.loads(r) for r in righe if r.strip()]
    pad = next((e for e in eventi if e["e"] == "joy_aggiunto" and "360" in e["nome"]), None)
    esito = {"hotplug": pad is not None}
    if pad is None:
        return esito
    esito["nome_sdl"], esito["gamecontroller"] = pad["nome"], pad["controller"]
    if creato_ms is not None:
        esito["hotplug_ms"] = round(pad["t_ms"] - creato_ms, 1)
    letti = {}
    for e in eventi:
        if e["e"] == "asse" and e["id"] == pad["indice"]:
            serie = letti.setdefault(e["asse"], [])
            if not serie or serie[-1] != e["valore"]:
                serie.append(e["valore"])
    attesi = {}
    for tipo, codice, valore in SEQUENZA:
        if tipo == "abs":
            if codice in (ABS_Z, ABS_RZ):
                # SDL porta i grilletti 0..255 su 0..32767
                valore = valore * 32767 // 255
            attesi.setdefault(ASSE_SDL[codice], []).append(valore)
    assi = {}
    for asse, valori in attesi.items():
        # il primo 0 di ogni serie è lo stato iniziale che SDL riporta all'apertura
        serie = [v for i, v in enumerate(letti.get(asse, [])) if not (i == 0 and v == 0)]
        assi[asse] = {"attesi": valori, "letti": serie, "identici": serie == valori,
                      "persi": [v for v in valori if v not in serie]}
    esito["assi"] = assi
    tasti = [(e["tasto"], e["stato"]) for e in eventi if e["e"] == "tasto" and e["id"] == pad["indice"]]
    esito["tasto_a"] = tasti == [(0, 1), (0, 0)]
    esito["rimosso"] = any(e["e"] == "rimosso" and e["id"] == pad["indice"] for e in eventi)
    return esito


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--confronta", metavar="JSONL", help="lettura di sdl_reader.py da confrontare")
    ap.add_argument("--creato", metavar="JSONL", help="output di questo script (per la latenza di hotplug)")
    ap.add_argument("--attesa", type=float, default=2.0, help="secondi fra creazione e sequenza")
    ap.add_argument("--passo", type=float, default=0.1, help="secondi fra un valore e il successivo")
    ap.add_argument("--tieni", type=float, default=1.0, help="secondi prima di distruggere il pad")
    a = ap.parse_args()
    if a.confronta:
        creato_ms = None
        if a.creato:
            creato_ms = next(json.loads(r)["t_ms"] for r in open(a.creato) if '"creato"' in r)
        print(json.dumps(confronta(open(a.confronta), creato_ms), indent=1))
        return
    fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
    try:
        t0 = time.monotonic()
        crea(fd)
        # Stesso CLOCK_MONOTONIC del lettore nel Flatpak: dà la latenza di hotplug.
        print(json.dumps({"e": "creato", "t_ms": round(time.monotonic() * 1000, 1),
                          "ioctl_ms": round((time.monotonic() - t0) * 1000, 2)}), flush=True)
        time.sleep(a.attesa)
        for tipo, codice, valore in SEQUENZA:
            evento(fd, EV_KEY if tipo == "key" else EV_ABS, codice, valore)
            evento(fd, EV_SYN, 0, 0)
            time.sleep(a.passo)
        print(json.dumps({"e": "inviati", "n": len(SEQUENZA)}), flush=True)
        time.sleep(a.tieni)
        fcntl.ioctl(fd, UI_DEV_DESTROY)
    finally:
        os.close(fd)


if __name__ == "__main__":
    main()
