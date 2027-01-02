"""Le versioni del piano di un nemico: chi sfida, chi è in uso, a chi si torna (handoff/traccia-d/IMPARA.md, voce I4).

Ogni battaglia giudica prima lo sfidante, imparato solo dalle precedenti, contro il piano in uso (all'inizio la strategia
generale), e solo dopo diventa esempio. Chi vince passa in uso e il vecchio resta sotto; se dal vivo delude si torna a quello.
"""
from __future__ import annotations

import json
from collections.abc import Iterable, Sequence
from dataclasses import asdict, dataclass, field
from pathlib import Path

from ludus.dodge_learn import KINDS, RETIRED, SHADOW, Game, Plan, Step, Trial, learn


@dataclass
class Version:
    plan: Plan
    trial: Trial      # la prova che l'ha promossa, e come va dal vivo


@dataclass
class EnemyPlans:
    game: Game
    enemy: str
    examples: list[Step] = field(default_factory=list)
    used: list[Version] = field(default_factory=list)       # l'ultima è in uso; vuota: strategia generale
    retired: list[Version] = field(default_factory=list)
    challenge: Trial | None = None
    battles: list[str] = field(default_factory=list)       # già contate, anche quelle che non hanno insegnato niente

    @property
    def plan(self) -> Plan:
        return self.used[-1].plan if self.used else self.game.general

    @property
    def n(self) -> int:
        """Cresce a ogni cambio del piano in uso: una promozione ne aggiunge uno, un ritiro lo sposta."""
        return len(self.used) + 2 * len(self.retired)

    def after_battle(self, battle: Sequence[Step], real: Iterable[bool] = ()) -> None:
        """`real`: com'è andato ogni attacco a cui ha risposto davvero il piano in uso, nessuno se era in ombra."""
        # I tratti senza ancora al livello 1 non servono: nessun piano vi preme.
        battle, real = [s for s in battle if s.kind in KINDS], list(real)
        if self.used:
            now = self.used[-1]
            now.trial.real(real)
            if now.trial.state == RETIRED:
                self.retired.append(self.used.pop())
                if self.used:
                    self.used[-1].trial.live.clear()
                self.challenge = None
        t = self.challenge = self.challenge or Trial(self.enemy)
        t.shadow(learn(self.examples, fallback=self.game.general), self.plan, battle)
        self.examples += battle
        if t.state != SHADOW:
            self.used.append(Version(learn(self.examples, fallback=self.game.general), t))
            self.challenge = None

    def save(self, path: Path) -> None:
        steps = [{k: v for k, v in vars(s).items() if k != "game"} for s in self.examples]
        versions = {k: [{"plan": dict(v.plan), "trial": asdict(v.trial)} for v in getattr(self, k)] for k in ("used", "retired")}
        part = path.with_suffix(".part")
        part.write_text(json.dumps({"enemy": self.enemy, **versions, "challenge": self.challenge and asdict(self.challenge), "battles": self.battles, "examples": steps}))
        part.replace(path)

    @classmethod
    def load(cls, game: Game, enemy: str, path: Path) -> EnemyPlans:
        """Il file che manca è un nemico nuovo; uno illeggibile è un errore, non un nemico nuovo."""
        if not path.exists():
            return cls(game, enemy)
        d = json.loads(path.read_text())
        step = lambda s: Step(game, **{k: _tuples(v) for k, v in s.items()})
        version = lambda v: Version({k: tuple(p) for k, p in v["plan"].items()}, Trial(**v["trial"]))
        return cls(game, d["enemy"], [step(s) for s in d["examples"]], [version(v) for v in d["used"]],
                   [version(v) for v in d["retired"]], d["challenge"] and Trial(**d["challenge"]), d["battles"])


def _tuples(v):
    return tuple(map(_tuples, v)) if isinstance(v, list) else v
