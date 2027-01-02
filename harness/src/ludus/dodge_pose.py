"""Livello 2 della schivata imparata: la posa del nemico dice che il colpo sta arrivando (handoff/traccia-d/IMPARA.md).

Nessun addestramento: ogni immagine si confronta con quelle delle altre battaglie dello stesso nemico, e conta quante
delle più simili erano «da premere adesso». Le battaglie da giudicare non entrano mai fra gli esempi.
"""
from __future__ import annotations

from collections.abc import Callable, Sequence

import numpy as np

from ludus.dodge_learn import EMPTY_COST, KINDS, Score, Step, score

BACK = (0, 2, 4)        # l'immagine di adesso e quelle di ~100 e ~200 ms prima: serve il movimento
NEIGHBOURS = 15
THRESHOLDS = (0.05, 0.1, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 1.1)   # 1,1 = mai: se la posa non rende, non si usa
DELAY = 80              # dall'immagine al tasto: cattura, confronto, invio. [stima]


def features(crops: np.ndarray) -> np.ndarray:
    """Vettori di norma 1, senza la luminosità media: il prodotto fra due è la loro somiglianza."""
    i = np.arange(len(crops))
    x = np.concatenate([crops[np.maximum(i - k, 0)].reshape(len(crops), -1) for k in BACK], 1).astype(np.float32)
    x -= x.mean(1, keepdims=True)
    return x / (np.linalg.norm(x, axis=1, keepdims=True) + 1e-6)


def press_now(t: np.ndarray, battle: Sequence[Step]) -> np.ndarray:
    """Per ogni immagine: un tasto deciso adesso prenderebbe un colpo o rifarebbe una perfetta vista?"""
    p, y = t + DELAY, np.zeros(len(t), bool)
    for s in battle:
        for h in s.hits:
            y |= (p >= s.at + h - s.game.lead[1]) & (p <= s.at + h - s.game.lead[0])
        if s.good:
            y |= (p >= s.at + s.good[0]) & (p <= s.at + s.good[1])
    return y


def since_anchor(t: np.ndarray, battle: Sequence[Step]) -> tuple[np.ndarray, np.ndarray]:
    """Per ogni immagine il tipo di passo (posizione in `KINDS`, -1 fuori) e i ms dall'ancora."""
    kind, tau = np.full(len(t), -1), np.zeros(len(t), np.float32)
    for s in battle:
        if s.kind in KINDS:
            m = (t >= s.at) & (t < s.end)
            kind[m], tau[m] = KINDS.index(s.kind), t[m] - s.at
    return kind, tau


def closeness(a: tuple[np.ndarray, np.ndarray], b: tuple[np.ndarray, np.ndarray]) -> np.ndarray:
    """Da togliere alla somiglianza: 0 alla stessa distanza dallo stesso segnale, 0,5 a 500 ms, 1 con un segnale diverso."""
    return np.where(a[0][:, None] == b[0][None], np.minimum(np.abs(a[1][:, None] - b[1][None]) / 1000, 1), 1).astype(np.float32)


def presses(t: np.ndarray, p: np.ndarray, threshold: float, step: Step) -> tuple[int, ...]:
    """I tasti che la posa darebbe in un passo: due immagini di fila sopra soglia, poi la distanza minima."""
    on = (p >= threshold) & np.roll(p >= threshold, 1)
    out: list[int] = []
    for x in t[on] + DELAY - step.at:
        if 0 <= x < step.end - step.at and (not out or x - out[-1] >= step.game.min_gap):
            out.append(int(x))
    return tuple(out)


def best_threshold(run: Callable[[float], Score]) -> float:
    def value(th: float) -> float:
        r = run(th)
        return r.won - EMPTY_COST * r.empty
    return max(THRESHOLDS, key=lambda th: (value(th), th))


def judge_pose(t: np.ndarray, p: np.ndarray, threshold: float, battle: Sequence[Step], first: dict[str, tuple[int, ...]] | None = None) -> Score:
    """`first`: tasti fissi per certe ancore (la regola viva); dove ci sono, la posa non si usa."""
    first = first or {}
    return sum((score(first[s.kind] if s.kind in first else presses(t, p, threshold, s), s) for s in battle), Score())
