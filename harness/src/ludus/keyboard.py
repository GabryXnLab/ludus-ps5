"""Griglia della tastiera a schermo della PS5 letta dall'OCR (F2.10): funzioni pure.

Il layout cambia da solo (maiuscole/minuscole, colonne di destra): la griglia si legge a schermo
e il QWERTY italiano sotto serve solo come ripiego dichiarato per i tasti che l'OCR non ha letto.
"""

from __future__ import annotations

import statistics
from dataclasses import dataclass
from itertools import pairwise

# Ritaglio (x0, y0, x1, y1 a 1280×720) con i tasti a un carattere, misurato sulla ricerca PS5 (sessione 11).
# L'OCR a schermo intero non li vede; ingrandito 2× ne legge 26-38 su 48.
CROP = (175, 168, 755, 342)
SCALE = 2
# Campo di testo sopra la tastiera: a schermo intero l'OCR lo salta e legge i risultati (sessione 12: «FC25» per «fifa 25»).
FIELD = (175, 78, 1165, 128)

# Colonne 0..9 di ciascuna riga di caratteri (le colonne 10-11 cambiano con le maiuscole).
LAYOUT = ("1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm")


@dataclass(frozen=True)
class Key:
    char: str
    cx: float
    cy: float


def keys_from_ocr(lines: list[str], boxes: list[list[int]], crop: tuple[int, int, int, int] = CROP,
                  scale: float = SCALE) -> list[Key]:
    """Tasti (un solo carattere) con centro a 1280×720; i riquadri sono nel ritaglio ingrandito."""
    out = []
    for text, (x, y, w, h) in zip(lines, boxes, strict=False):
        t = text.strip()
        if len(t) == 1:
            out.append(Key(t, crop[0] + (x + w / 2) / scale, crop[1] + (y + h / 2) / scale))
    return out


def _pitch(values: list[float], fallback: float) -> float:
    """Passo fra valori ordinati con tasti mancanti: mediana delle distanze vicine al passo minimo."""
    diffs = sorted(b - a for a, b in pairwise(values) if b - a > fallback * 0.5)
    if not diffs:
        return fallback
    base = diffs[len(diffs) // 4]
    near = [d for d in diffs if 0.8 * base <= d <= 1.2 * base]
    return statistics.median(near)


class Grid:
    def __init__(self, keys: list[Key], x0: float, y0: float, px: float, py: float):
        self.x0, self.y0, self.px, self.py = x0, y0, px, py
        self.cells: dict[tuple[int, int], str] = {}
        for k in keys:
            self.cells.setdefault(self.cell_of(k.cx, k.cy), k.char)

    @classmethod
    def from_keys(cls, keys: list[Key]) -> Grid | None:
        if len(keys) < 6:
            return None
        ys = sorted(k.cy for k in keys)
        rows: list[list[float]] = [[ys[0]]]
        for y in ys[1:]:
            if y - rows[-1][-1] > 20:
                rows.append([])
            rows[-1].append(y)
        centers = [statistics.mean(r) for r in rows]
        py = _pitch(centers, 42.0)
        xs = sorted({round(k.cx) for k in keys})
        px = _pitch([float(x) for x in xs], 45.0)
        return cls(keys, float(xs[0]), centers[0], px, py)

    def cell_of(self, x: float, y: float) -> tuple[int, int]:
        return round((y - self.y0) / self.py), round((x - self.x0) / self.px)

    def contains(self, cell: tuple[int, int], below: int = 0) -> bool:
        """La cella sta nella griglia dei tasti letti: un fuoco fuori (risultati sotto la tastiera, tastiera chiusa)
        darebbe righe come 6 o -3 e mosse alla cieca (dal vivo: UP×7 fino alla home)."""
        rows = [r for r, _ in self.cells]
        cols = [c for _, c in self.cells]
        return min(rows) <= cell[0] <= max(rows) + below and min(cols) <= cell[1] <= max(cols)

    def find(self, ch: str) -> tuple[int, int] | None:
        """Cella del tasto letto con quel carattere (confronto esatto); None se non letto."""
        for cell, c in sorted(self.cells.items()):
            if c == ch:
                return cell
        return None

    def guess(self, ch: str) -> tuple[int, int] | None:
        """Ripiego: posizione nel QWERTY italiano allineata alle celle lette (voto sullo scarto di colonna)."""
        where = {c: (r, i) for r, row in enumerate(LAYOUT) for i, c in enumerate(row)}
        if ch.lower() not in where:
            return None
        votes = [col - where[c.lower()][1] for (r, col), c in self.cells.items()
                 if c.lower() in where and where[c.lower()][0] == r]
        if not votes:
            return None
        r, i = where[ch.lower()]
        return r, i + statistics.mode(votes)


def moves(cur: tuple[int, int], tgt: tuple[int, int]) -> str:
    """Pressioni di croce da `cur` a `tgt`, una per riga (LAN sequence): prima verticale, poi orizzontale."""
    dr, dc = tgt[0] - cur[0], tgt[1] - cur[1]
    steps = ["DN" if dr > 0 else "UP"] * abs(dr) + ["RT" if dc > 0 else "LT"] * abs(dc)
    return "\n".join(steps)
