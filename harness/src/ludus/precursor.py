"""Dal colpo a ritroso: cerca che cosa lo precede sempre (handoff/traccia-d/IMPARA.md, voce I-D).

Un canale (suono, ritaglio del nemico) è una fila di vettori di norma 1, uno per istante: dice cosa si sente o si vede fino
a quell'istante. Ogni istante prima di un colpo è un candidato segnale. Vale se, riascoltato in tutte le battaglie, ricompare
prima di altri colpi alla stessa distanza e di rado senza colpo. Solo prodotti e conteggi: niente modelli, gira dopo la battaglia.
"""
from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

import numpy as np

from ludus.dodge_learn import EMPTY_COST, Game, binom_below

DELAY = 80                       # dal segnale al tasto: cattura, confronto, invio. [stima]
LATEST = 1500
REFRACTORY = 400                 # due riconoscimenti più vicini sono lo stesso
MIN_SUPPORT, MIN_BATTLES = 3, 2  # sotto, è una coincidenza


MAX_CHANCE = 0.05


def binom_above(k: int, n: int, p: float) -> float:
    return 1 - binom_below(k - 1, n, p)


@dataclass(frozen=True)
class Track:
    """Una battaglia su un canale. `strikes`: quando arrivano i colpi, presi o schivati; `dead`: tratti che non insegnano."""
    battle: str
    t: np.ndarray
    x: np.ndarray
    strikes: np.ndarray
    dead: tuple[tuple[int, int], ...] = ()


@dataclass(frozen=True)
class Signal:
    template: np.ndarray
    threshold: float
    lag: int                     # dal segnale al colpo
    covers: int
    false: int
    battles: int
    wait: int                    # dal segnale al tasto

    def presses(self, t: np.ndarray, x: np.ndarray) -> list[int]:
        s = x @ self.template
        return [int(t[i]) + self.wait for i in onsets(t, s, self.threshold)]


def onsets(t: np.ndarray, s: np.ndarray, threshold: float) -> list[int]:
    """Dove la somiglianza passa la soglia, come la vedrebbe il ciclo veloce: il primo istante, poi silenzio per un po'."""
    out: list[int] = []
    for i in np.nonzero(s >= threshold)[0]:
        if not out or t[i] - t[out[-1]] >= REFRACTORY:
            out.append(int(i))
    return out


class Miner:
    """Le ricomparse si calcolano una volta sola; poi si cerca quante volte si vuole lasciando fuori una battaglia."""

    def __init__(self, tracks: Sequence[Track], game: Game, step: int = 60):
        self.tracks, self.game = list(tracks), game
        self.slack = (game.lead[1] - game.lead[0]) // 2
        earliest = game.lead[0] + DELAY      # più vicino al colpo di così non serve
        self.cands = [(k, int(np.searchsorted(tr.t, s - lag, "right")) - 1, lag) for k, tr in enumerate(self.tracks)
                      for s in tr.strikes for lag in range(earliest, LATEST, step) if s - lag > tr.t[0]]
        self.table: list[list[tuple[float, int, int | None]]] = [[] for _ in self.cands]
        templates = np.stack([self.tracks[k].x[i] for k, i, _ in self.cands]) if self.cands else np.zeros((0, 1))
        for j, tr in enumerate(self.tracks):
            ok = np.ones(len(tr.t), bool)
            for a, b in tr.dead:
                ok &= (tr.t < a) | (tr.t > b)
            for lo in range(0, len(self.cands), 256):
                block = np.where(ok, templates[lo:lo + 256] @ tr.x.T, -1.0)
                for n, sims in enumerate(block, lo):
                    self.table[n] += _profile(tr, j, sims, self.cands[n][2], self.slack)
        for row in self.table:
            row.sort(key=lambda z: -z[0])

    def mine(self, without: int | None = None, most: int = 6, min_gain: float = 2.0) -> list[Signal]:
        """I segnali che insieme spiegano più colpi, dal più utile. Ogni segnale apre un gruppo; chi resta fuori non ha segnale."""
        left = {(j, int(s)) for j, tr in enumerate(self.tracks) for s in tr.strikes if j != without}
        alive = [n for n, c in enumerate(self.cands) if c[0] != without]
        span = sum(int(tr.t[-1] - tr.t[0]) for j, tr in enumerate(self.tracks) if j != without)
        luck, tried = min(1.0, 2 * self.slack * len(left) / max(span, 1)), len(alive)     # quota di tempo in cui un riconoscimento a caso «annuncia» un colpo
        found: list[Signal] = []
        while len(found) < most and alive:
            rated = [(v, n) for n in alive if (v := _value(self.table[n], left, without)) is not None and v[0] >= min_gain]
            if not rated:
                break
            alive = [n for _, n in rated]        # il valore può solo scendere quando i colpi sono già spiegati
            # Fra migliaia di candidati qualcuno indovina per caso: si tiene solo chi resta improbabile contando tutti i tentativi.
            sure = [z for z in rated if binom_above(len(z[0][2]) - 1, len(z[0][2]) - 1 + z[0][3], luck) * tried * (len(z[0][2]) + z[0][3]) <= MAX_CHANCE]
            if not sure:
                break
            (_, threshold, got, false), n = max(sure, key=lambda z: z[0][0])
            k, i, lag = self.cands[n]
            found.append(Signal(self.tracks[k].x[i], threshold, lag, len(got), false, len({j for j, _ in got}), max(DELAY, lag - self.game.aim)))
            left -= got
        return found


def _profile(tr: Track, j: int, sims: np.ndarray, lag: int, slack: int, floor: float = 0.3, most: int = 40) -> list[tuple[float, int, int | None]]:
    """Le ricomparse in una battaglia, dalla più somigliante: (somiglianza, battaglia, colpo annunciato o None)."""
    top = np.argpartition(-sims, min(150, len(sims) - 1))[:150]
    peaks: list[int] = []
    for i in top[np.argsort(-sims[top])]:
        if sims[i] < floor or len(peaks) >= most:
            break
        if all(abs(tr.t[i] - tr.t[p]) >= REFRACTORY for p in peaks):
            peaks.append(int(i))
    out = []
    for p in peaks:
        near = tr.strikes[np.abs(tr.strikes - tr.t[p] - lag) <= slack]
        out.append((float(sims[p]), j, int(near[0]) if len(near) else None))
    return out


def _value(row, left, without) -> tuple[float, float, frozenset[tuple[int, int]], int] | None:
    best, got, false = None, set(), 0
    for sim, j, strike in row:
        if j == without:
            continue
        if strike is None:
            false += 1
        elif (j, strike) in left:
            got.add((j, strike))
        else:
            continue
        v = len(got) - EMPTY_COST * false
        if len(got) >= MIN_SUPPORT and (best is None or v > best[0]) and len({b for b, _ in got}) >= MIN_BATTLES:
            best = (v, sim - 1e-6, frozenset(got), false)
    return best
