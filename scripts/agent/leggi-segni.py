#!/usr/bin/env python3
"""Blocco e segno di scarto dalle foto dell'inventario già fatte, sola lettura, senza dipendenze (gira sul PC di casa).

uso: nice -n 19 python3 leggi-segni.py <games/gioco/shelf.json> <pagina> <cartella delle foto>
Una riga per foto: numero, bloccato | scarto | - | incerto, e le due medie. Le zone e le soglie sono quelle del gioco."""
import json
import struct
import sys
import zlib
from pathlib import Path


def rows(path, count):
    """Le prime `count` righe di un PNG a 8 bit senza interlacciamento: (canali, righe)."""
    data, at, idat = path.read_bytes(), 8, b""
    while at < len(data):
        size, kind = struct.unpack(">I4s", data[at : at + 8])
        body = data[at + 8 : at + 8 + size]
        if kind == b"IHDR":
            width, _, depth, color, _, _, lace = struct.unpack(">IIBBBBB", body)
            if depth != 8 or lace or color not in (0, 2, 6):
                raise ValueError("PNG di un tipo inatteso")
            n = {0: 1, 2: 3, 6: 4}[color]
        elif kind == b"IDAT":
            idat += body
        at += size + 12
    line = width * n
    raw = zlib.decompressobj().decompress(idat, (line + 1) * count)
    if len(raw) < (line + 1) * count:
        raise ValueError("foto troncata")
    out, up = [], bytearray(line)
    for y in range(count):
        kind, cur = raw[y * (line + 1)], bytearray(raw[y * (line + 1) + 1 : (y + 1) * (line + 1)])
        for i in range(line if kind else 0):
            a, b = cur[i - n] if i >= n else 0, up[i]
            if kind == 1:
                add = a
            elif kind == 2:
                add = b
            elif kind == 3:
                add = (a + b) // 2
            else:
                c = up[i - n] if i >= n else 0
                pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                add = a if pa <= pb and pa <= pc else b if pb <= pc else c
            cur[i] = (cur[i] + add) & 255
        out.append(cur)
        up = cur
    return n, out


def mean(n, lines, x, y, w, h):
    """Come `lamp` in `tour.rs`: luminanza Rec. 709 media."""
    total = 0.0
    for line in lines[y : y + h]:
        for px in range(x, x + w):
            p = line[px * n : px * n + 3]
            total += p[0] if n == 1 else 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
    return total / (w * h)


def main():
    shelf, page, folder = sys.argv[1:]
    panel = next(p for p in json.loads(Path(shelf).read_text())["pages"] if p["id"] == page)["panel"]
    lamps = [panel["locked"], panel["discarded"]]
    ox = min(z[0] for z in panel["head"])
    oy = min(z[1] for z in panel["head"])
    zones = [[l["zone"][0] - ox, l["zone"][1] - oy, *l["zone"][2:]] for l in lamps]
    last = max(z[1] + z[3] for z in zones)
    for path in sorted(Path(folder).glob("[0-9]*.png")):
        try:
            n, lines = rows(path, last)
            seen = [mean(n, lines, *z) for z in zones]
        except (OSError, ValueError, zlib.error, struct.error) as err:
            print(path.stem, "incerto", err, sep="\t", flush=True)
            continue
        on = [l["on"][0] <= v <= l["on"][1] for l, v in zip(lamps, seen)]
        off = [l["off"][0] <= v <= l["off"][1] for l, v in zip(lamps, seen)]
        known = all(a or b for a, b in zip(on, off)) and not all(on)
        said = "incerto" if not known else "bloccato" if on[0] else "scarto" if on[1] else "-"
        print(path.stem, said, *(f"{v:.0f}" for v in seen), sep="\t", flush=True)


if __name__ == "__main__":
    main()
