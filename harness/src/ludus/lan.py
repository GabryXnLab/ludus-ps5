"""Parser LAN (Ludus Action Notation): gemello Python di crates/ludus-proto/src/lan.rs.

Grammatica in proto/lan.md, albero in proto/schemas/lan.schema.json. Stessi messaggi d'errore
e stessi casi limite del parser Rust.
"""

import math
import re

DEFAULT_HOLD_MS = 80
MAX_MS = 600_000
MAX_DEPTH = 64  # parentesi annidate

BUTTONS = ("X", "O", "Q", "T", "L1", "R1", "L3", "R3", "UP", "DN", "LT", "RT", "OPT", "PS", "TP")

# Come Rust: u32::from_str accetta solo cifre ASCII con un «+» opzionale; f64::from_str non
# accetta separatori «_» e Python sì, quindi si filtra con una regex prima di convertire.
_INT = re.compile(r"\+?[0-9]+")
_FLOAT = re.compile(r"[+-]?(?:[0-9]+\.?[0-9]*|\.[0-9]+)(?:[eE][+-]?[0-9]+)?")
_COND_KEY = re.compile(r"[a-z_]+")
_COND_VALUE = re.compile(r"[A-Za-z0-9_.*:-]+")

Tree = dict


class LanError(ValueError):
    """Testo LAN non valido."""


def parse(text: str) -> Tree:
    """Testo LAN → albero. Più righe non vuote diventano una `sequence`."""
    steps = []
    for n, line in enumerate(text.split("\n")):
        line = line.removesuffix("\r")
        if not line.strip():
            continue
        spaced = line.replace("[", " [ ").replace("]", " ] ").replace(";", " ; ")
        parser = _Parser(spaced.split())
        try:
            action = parser.action()
            extra = parser.peek()
            if extra is not None:
                raise LanError(f"testo in più da «{extra}»")
        except LanError as e:
            raise LanError(f"riga {n + 1}: {e}") from None
        steps.append(action)
    if not steps:
        raise LanError("testo LAN vuoto")
    return steps[0] if len(steps) == 1 else {"kind": "sequence", "steps": steps}


class _Parser:
    def __init__(self, tokens: list[str]):
        self.tokens = tokens
        self.pos = 0
        self.depth = 0

    def peek(self) -> str | None:
        return self.tokens[self.pos] if self.pos < len(self.tokens) else None

    def next(self, what: str) -> str:
        t = self.peek()
        if t is None:
            raise LanError(f"manca {what}")
        self.pos += 1
        return t

    def action(self) -> Tree:
        head = self.next("un'azione")
        if head == "[":
            return self.parallel()
        if head == "wait":
            until = self.next("la condizione di wait")
            if not _valid_cond(until):
                raise LanError(f"condizione di wait non valida: «{until}»")
            return {"kind": "wait", "until": until, "timeout_ms": _ms(self.next("il timeout di wait"), 1)}
        if head in ("L2", "R2"):
            value = _unit(self.next("il valore del grilletto"))
            return {"kind": "trigger", "side": head, "value": value, "ms": _ms(self.next("la durata"), 1)}
        if head in ("L", "R"):
            return {"kind": "stick", "stick": head, "motion": self.motion()}
        name, sep, hold = head.partition(":")
        hold_ms = _ms(hold, 1) if sep else DEFAULT_HOLD_MS
        if name not in BUTTONS:
            raise LanError(f"azione sconosciuta: «{head}»")
        return {"kind": "press", "button": name, "hold_ms": hold_ms}

    def motion(self) -> Tree:
        first = self.next("il movimento della levetta")
        if first == "circle":
            intensity = _unit(self.next("l'intensità"))
            ms = _ms(self.next("la durata"), 1)
            direction = self.next("il verso (cw|ccw)")
            if direction not in ("cw", "ccw"):
                raise LanError(f"verso non valido: «{direction}»")
            return {"type": "circle", "intensity": intensity, "ms": ms, "dir": direction}
        if first == "flick":
            return {"type": "flick", "angle": _angle(self.next("l'angolo"))}
        if ">" in first:
            # Arco: il «>» è fra due angoli, seguono intensità e durata.
            start, _, end = first.partition(">")
            intensity = _unit(self.next("l'intensità"))
            return {
                "type": "arc",
                "from_angle": _angle(start),
                "to_angle": _angle(end),
                "intensity": intensity,
                "ms": _ms(self.next("la durata"), 1),
            }
        angle = _angle(first)
        second = self.next("l'intensità")
        if ">" in second:
            # Rampa: il «>» è fra due intensità, segue solo la durata.
            start, _, end = second.partition(">")
            return {
                "type": "ramp",
                "angle": angle,
                "from_intensity": _unit(start),
                "to_intensity": _unit(end),
                "ms": _ms(self.next("la durata"), 1),
            }
        return {"type": "hold", "angle": angle, "intensity": _unit(second), "ms": _ms(self.next("la durata"), 1)}

    def parallel(self) -> Tree:
        self.depth += 1
        if self.depth > MAX_DEPTH:
            raise LanError(f"più di {MAX_DEPTH} parentesi annidate")
        tracks = []
        while True:
            at_ms = 0
            t = self.peek()
            if t is not None and t.startswith("+"):
                self.pos += 1
                at_ms = _ms(t[1:], 0)
            tracks.append({"at_ms": at_ms, "action": self.action()})
            sep = self.next("«]»")
            if sep == ";":
                continue
            if sep == "]":
                self.depth -= 1
                return {"kind": "parallel", "tracks": tracks}
            raise LanError(f"atteso «;» o «]», trovato «{sep}»")


def _number(s: str) -> float:
    if _FLOAT.fullmatch(s):
        v = float(s)
        if math.isfinite(v):
            return v
    raise LanError(f"numero non valido: «{s}»")


def _angle(s: str) -> float:
    v = _number(s)
    if 0.0 <= v < 360.0:
        return v
    raise LanError(f"angolo fuori da [0, 360): {s}")


def _unit(s: str) -> float:
    v = _number(s)
    if 0.0 <= v <= 1.0:
        return v
    raise LanError(f"intensità fuori da [0, 1]: {s}")


def _ms(s: str, minimum: int) -> int:
    if _INT.fullmatch(s) and minimum <= int(s) <= MAX_MS:
        return int(s)
    raise LanError(f"durata non valida (intero in [{minimum}, {MAX_MS}] ms): «{s}»")


def _valid_cond(s: str) -> bool:
    for op in ("!=", "="):
        if op in s:
            key, _, value = s.partition(op)
            return bool(_COND_KEY.fullmatch(key) and _COND_VALUE.fullmatch(value))
    return False
