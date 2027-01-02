"""Impara dai colpi subiti e dalle schivate perfette quando premere, nemico per nemico (handoff/traccia-d/IMPARA.md, livello 1).

Una battaglia si divide in passi. Un passo comincia da un'ancora, cioè un segnale che il ciclo veloce sente già (il
segnale d'attacco, `cue`, o il suono della perfetta: `perfect` la prima della serie, `again` le seguenti), e finisce all'ancora seguente. Un piano dice, per
ogni tipo di ancora, a quanti ms premere. Niente modelli e niente rete: gira dopo la battaglia.

Una registrazione dice solo ciò che è successo coi tasti di allora. Un tasto nuovo si giudica così: se quel giorno fu
premuto lo stesso tasto vale il suo esito vero; altrimenti si stima dall'anticipo sul colpo; altrimenti non si sa.
"""
from __future__ import annotations

import json
from collections import Counter
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass, field
from importlib import import_module
from itertools import combinations, pairwise
from math import comb
from pathlib import Path
from typing import Any

CUE, AFTER_PERFECT, AGAIN = "cue", "perfect", "again"
KINDS = (CUE, AFTER_PERFECT, AGAIN)
FREE = "free"            # tratto senza ancora: il livello 1 lì non può premere, il livello 2 sì
SAME_PRESS = 60          # due tasti più vicini di così sono lo stesso tasto
HORIZON = 1700           # oltre, l'ancora non dice più niente di preciso
GRID = 20
LATEST = 920             # un riflesso dura al più 1 s (ARCHITETTURA §6) e un tasto 80 ms: più tardi `ludusd` rifiuta il piano
EMPTY_COST = 0.2         # uno scatto a vuoto consuma una schivata: pesa un quinto di una riuscita

Plan = Mapping[str, tuple[int, ...]]


@dataclass(frozen=True)
class Evidence:
    """Ciò che il giudice di un gioco sa di una battaglia, in ms. `perfect`: tasto → istante della prova."""
    perfect: Mapping[int, int]
    sounds: Sequence[int]                                # suoni sicuri della perfetta: aprono un passo
    hits: Sequence[int] = ()
    blind: Sequence[tuple[int, int]] = ()                # tratti in cui non si vede: non insegnano


@dataclass(frozen=True)
class Game:
    """Le costanti di un gioco, non del nemico: `games/<gioco>/dodge.json`, misurate in docs/MISURE.md."""
    judge: Callable[[Sequence[int], Any], Evidence]      # tasti e segnali del gioco → prove
    button: str
    lead: tuple[int, int]                                # anticipo del tasto sul colpo che dà la perfetta
    deaf_after_hit: int                                  # dopo un colpo subito i tasti sono ignorati
    min_gap: int                                         # un secondo tasto prima è ignorato
    charges: int
    recharge: int
    waited: int                                          # suono più tardi di così dal tasto: il tasto era presto e il suono segna il colpo
    floor: Mapping[str, int]                             # ritardo del riconoscimento: prima non si può premere
    general: Plan                                        # la strategia di oggi, le regole vive
    listened: Callable[[Any], tuple[list[int], Any]]     # diario d'ascolto → segnali d'attacco e segnali per `judge`
    hears: frozenset[str]                                # le regole d'ascolto del gioco: dicono di quale gioco è una battaglia

    @property
    def aim(self) -> int:
        return sum(self.lead) // 2

    @classmethod
    def load(cls, path: str | Path) -> Game:
        d = json.loads(Path(path).read_text())
        m = import_module(d.pop("judge"))
        plan = {k: tuple(d["general"][k]) for k in KINDS}
        return cls(**{**d, "judge": m.evidence, "listened": m.listened, "hears": m.HEARS, "lead": tuple(d["lead"]), "floor": {k: d["floor"][k] for k in KINDS}, "general": plan})


@dataclass(frozen=True)
class Step:
    """Istanti in ms dall'ancora. `ready`: da quando è pronta ciascuna schivata."""
    game: Game = field(repr=False)
    battle: str
    kind: str
    hits: tuple[int, ...] = ()
    presses: tuple[tuple[int, bool | None], ...] = ()   # (istante, perfetta?); None = l'esito non insegna
    ready: tuple[int, ...] = (0, 0)
    good: tuple[int, int] | None = None                  # fra quali istanti un tasto avrebbe dato la perfetta vista
    at: int = 0                                          # inizio e fine sull'orologio della battaglia
    end: int = 0


@dataclass
class Score:
    """`won`, `lost`, `unknown`: attacchi. `deaf`: colpi che nessun tasto poteva evitare. `empty`: tasti senza attacco."""
    won: int = 0
    lost: int = 0
    unknown: int = 0
    deaf: int = 0
    empty: int = 0
    direct: int = 0      # quanti dei `won` e `lost` vengono da un tasto vero e non dalla stima

    @property
    def rate(self) -> float | None:
        return self.won / (self.won + self.lost) if self.won + self.lost else None

    def __add__(self, o: Score) -> Score:
        return Score(*(a + b for a, b in zip(vars(self).values(), vars(o).values())))


def steps(game: Game, battle: str, cues: Iterable[int], signals: Any, presses: Iterable[int], until: int | None = None) -> list[Step]:
    """Divide una battaglia in passi. `signals`: ciò che capisce `game.judge`. `presses`: solo le schivate. Con `until` (fine della battaglia) anche i tratti senza ancora."""
    presses = sorted(presses)
    s = game.judge(presses, signals)
    perfect, chimes = s.perfect, sorted(s.sounds)
    again = {b for a, b in pairwise(chimes) if b - a < game.recharge}
    anchors = sorted([(c, CUE) for c in cues] + [(c, AGAIN if c in again else AFTER_PERFECT) for c in chimes])
    spans, free = [], 0
    for i, (at, kind) in enumerate(anchors):
        end = min(at + HORIZON, anchors[i + 1][0] if i + 1 < len(anchors) else at + HORIZON)
        spans += [(free, at, FREE)] * (until is not None and at > free) + [(at, end, kind)]
        free = end
    if until is not None and until > free:
        spans.append((free, until, FREE))
    out = []
    for at, end, kind in spans:
        if any(a < end and at < b for a, b in s.blind):
            continue
        pr = []
        for v in presses:
            # La perfetta appartiene al passo in cui si è premuto anche se il suo suono apre il seguente.
            if not at <= v < end:
                continue
            busy = sum(v - game.recharge < p < v for p in presses) >= game.charges
            near = any(0 < v - w < game.min_gap for w in presses) or any(0 <= v - h < game.deaf_after_hit for h in s.hits)
            ok = v in perfect
            pr.append((v - at, ok if ok or not (busy or near) else None))
        used = sorted(p for p in perfect if at - game.recharge < p < at)[-game.charges:]
        ready = tuple(p + game.recharge - at for p in used) + (0,) * (game.charges - len(used))
        good = None
        if (won := next((p for p in sorted(perfect) if at <= p < end), None)) is not None:
            good = (won - SAME_PRESS - at, won + SAME_PRESS - at)
            if (strike := perfect[won]) - won > game.waited:
                good = (min(good[0], strike - game.lead[1] - at), max(good[1], strike - game.lead[0] - at))
        out.append(Step(game, battle, kind, tuple(h - at for h in s.hits if at < h <= end), tuple(pr), tuple(sorted(ready)), good, at, end))
    return out


def playable(plan: Sequence[int], step: Step) -> list[int]:
    """I tasti del piano che il gioco accetterebbe: cariche e distanza minima."""
    g, ready, out = step.game, sorted(step.ready), []
    for p in plan:
        if (out and p - out[-1] < g.min_gap) or p < ready[0]:
            continue
        ready = sorted([*ready[1:], p + g.recharge])
        out.append(p)
    return out


def score(plan: Sequence[int], step: Step) -> Score:
    """Esito del piano su un passo. Ci si ferma alla prima riuscita: da lì la battaglia vera sarebbe stata un'altra."""
    r, keys, (late, early), deaf = Score(), playable(plan, step), step.game.lead, step.game.deaf_after_hit
    real = {p: next((ok for q, ok in step.presses if abs(q - p) <= SAME_PRESS and ok is not None), None) for p in keys}
    won = next((q for q, ok in step.presses if ok), None)
    used: set[int] = set()
    last_hit = None
    for h in step.hits:
        if won is not None and h > won:
            break
        useful = [p for p in range(h - early, h - late + 1, 10) if last_hit is None or p >= last_hit + deaf]
        mine = [p for p in keys if h - early <= p <= h - late and (last_hit is None or p >= last_hit + deaf)]
        used.update(mine)
        last_hit = h
        if not useful:
            r.deaf += 1
        elif any(real[p] is not False for p in mine):
            r.won += 1
            return _empties(r, keys, used, h)
        else:
            r.lost += 1
            r.direct += any(real[p] is False for p in mine)
    if won is not None:
        lo, hi = step.good or (won - SAME_PRESS, won + SAME_PRESS)
        if mine := [p for p in keys if lo <= p <= hi and real[p] is not False]:
            r.won += 1
            r.direct += any(real[p] for p in mine)
            used.update(mine)
            return _empties(r, keys, used, won)
        if all(real[p] is False for p in keys):
            r.lost += 1
            r.direct += bool(keys)
        else:
            r.unknown += 1
            used.update(p for p in keys if real[p] is None)   # non si sa nemmeno se era a vuoto
    return _empties(r, keys, used, None)


def _empties(r: Score, keys: list[int], used: set[int], until: int | None) -> Score:
    r.empty = sum(p not in used and (until is None or p < until) for p in keys)
    return r


def evaluate(plan: Plan, data: Iterable[Step]) -> Score:
    return sum((score(plan.get(s.kind, ()), s) for s in data), Score())


def learn(data: Sequence[Step], max_presses: int = 2, fallback: Plan | None = None, min_steps: int = 5) -> Plan:
    """Il piano che sui passi dati rende di più. Con meno di `min_steps` passi utili si tiene `fallback`, di solito la strategia generale del gioco."""
    fallback = fallback or data[0].game.general
    return {k: _learn_kind([s for s in data if s.kind == k], k, max_presses, fallback[k], min_steps) for k in KINDS}


def _learn_kind(data: list[Step], kind: str, max_presses: int, fallback: tuple[int, ...], min_steps: int) -> tuple[int, ...]:
    if sum(bool(s.hits) or any(ok for _, ok in s.presses) for s in data) < min_steps:
        return fallback
    game = data[0].game
    grid = range(game.floor[kind], min(HORIZON - game.lead[0], LATEST + 1), GRID)

    def value(plan: tuple[int, ...]) -> float:
        r = sum((score(plan, s) for s in data), Score())
        return r.won - EMPTY_COST * r.empty

    singles = {p: value((p,)) for p in grid}
    # Il centro di un tratto buono regge meglio di un suo bordo: conta anche come vanno i vicini.
    solid: Callable[[int], float] = lambda p: sum(singles.get(p + d, 0.0) for d in (-2 * GRID, -GRID, 0, GRID, 2 * GRID)) / 5
    best, top = (), value(())
    one = max(grid, key=lambda p: (singles[p] + solid(p), -p))
    if singles[one] > top:
        best, top = (one,), singles[one]
    if max_presses > 1:
        few = sorted(grid, key=lambda p: -solid(p))[:20]
        for pair in combinations(sorted(few), 2):
            if pair[1] - pair[0] >= game.min_gap and (v := value(pair)) >= top + 1:   # un tasto in più deve rendere almeno un colpo
                best, top = pair, v
    return best


# --- dall'ombra all'uso vero e ritorno ---

SHADOW, LIVE, RETIRED = "ombra", "in uso", "ritirata"
MIN_ATTACKS, MIN_BATTLES, MAX_P, MAX_EMPTY = 20, 3, 0.05, 1.0
RETIRE_WINDOW, RETIRE_MIN = 30, 10


@dataclass
class Trial:
    """Prova in ombra: ogni battaglia giudica il piano imparato dalle precedenti, poi entra fra gli esempi."""
    enemy: str
    state: str = SHADOW
    attacks: int = 0
    battles: int = 0
    better: int = 0      # attacchi presi dal piano e persi dal generale
    worse: int = 0
    empty: int = 0
    live: list[bool] = field(default_factory=list)
    expected: float = 0.0
    why: str = ""

    def shadow(self, plan: Plan, general: Plan, battle: Sequence[Step]) -> None:
        if self.state != SHADOW:
            return
        seen = 0
        for s in battle:
            a, b = score(plan[s.kind], s), score(general[s.kind], s)
            self.empty += a.empty
            # A coppie, e solo dove di entrambi si sa l'esito.
            if a.unknown or b.unknown or not (a.won + a.lost):
                continue
            seen += 1
            self.better += a.won > b.won
            self.worse += a.won < b.won
            self.expected += a.won > 0
        self.attacks += seen
        self.battles += seen > 0
        if why := self.missing():
            self.why = why
        else:
            self.state, self.why = LIVE, f"{self.better} attacchi meglio del generale e {self.worse} peggio su {self.attacks}"

    def missing(self) -> str:
        if self.attacks < MIN_ATTACKS or self.battles < MIN_BATTLES:
            return f"servono ancora {max(0, MIN_ATTACKS - self.attacks)} attacchi e {max(0, MIN_BATTLES - self.battles)} battaglie"
        if self.empty > MAX_EMPTY * self.attacks:
            return f"troppi scatti a vuoto: {self.empty} su {self.attacks} attacchi"
        if sign_p(self.better, self.worse) > MAX_P:
            return f"non è provato che sia meglio del generale: {self.better} a {self.worse}"
        return ""

    def real(self, outcomes: Iterable[bool]) -> None:
        """Esiti veri dei suoi tasti. Si ritira se va chiaramente peggio di quanto prometteva l'ombra."""
        if self.state != LIVE:
            return
        self.live = (self.live + list(outcomes))[-RETIRE_WINDOW:]
        # +1 e +2: 24 su 24 in ombra non promette il 100 %, altrimenti basterebbe un errore per ritirarla.
        n, promised = len(self.live), (self.expected + 1) / (self.attacks + 2)
        if n >= RETIRE_MIN and binom_below(sum(self.live), n, promised) <= MAX_P:
            self.state, self.why = RETIRED, f"{sum(self.live)} riuscite su {n}, ne prometteva {promised:.0%}"


def sign_p(better: int, worse: int) -> float:
    """Probabilità di un vantaggio almeno così grande per puro caso (test dei segni, una coda)."""
    n = better + worse
    return sum(comb(n, k) for k in range(better, n + 1)) / 2**n


def binom_below(k: int, n: int, p: float) -> float:
    return sum(comb(n, i) * p**i * (1 - p) ** (n - i) for i in range(k + 1))


def by_battle(data: Iterable[Step]) -> dict[str, list[Step]]:
    out: dict[str, list[Step]] = {}
    for s in data:
        out.setdefault(s.battle, []).append(s)
    return out


def held_out(data: Sequence[Step], others: Sequence[Step] = (), **k) -> tuple[Score, Counter]:
    """Ogni battaglia giudicata da un piano imparato solo dalle altre. Rende anche i piani usciti."""
    total, plans = Score(), Counter()
    for name, mine in by_battle(data).items():
        plan = learn([s for s in [*data, *others] if s.battle != name], **{"fallback": mine[0].game.general, **k})
        plans[tuple(plan.items())] += 1
        total += evaluate(plan, mine)
    return total, plans


def calibration(data: Sequence[Step], min_steps: int = 5) -> list[tuple[float, bool]]:
    """La stima contro la verità: per ogni tasto vero, la quota prevista dalle altre battaglie e com'è andata."""
    out = []
    for s in data:
        known = [(p, ok) for p, ok in s.presses if ok is not None][:1]   # i seguenti dipendono dal primo
        for p, ok in known:
            r = sum((score((p,), o) for o in data if o.battle != s.battle and o.kind == s.kind), Score())
            if r.won + r.lost >= min_steps:
                out.append((r.won / (r.won + r.lost), ok))
    return out
