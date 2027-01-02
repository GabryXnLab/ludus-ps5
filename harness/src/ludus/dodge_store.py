"""I ritagli da cui si impara a schivare, su disco con un tetto (handoff/traccia-d/IMPARA.md, voce I2).

Una cartella tutta sua, `radice/<gioco>/<nemico>/<ms>-<motivo>.clip`. Pieno il tetto se ne vanno i più vecchi del nemico che
ne ha di più, così un nemico raro non perde i suoi. Si cancella solo ciò che questa classe ha scritto: mai le registrazioni.
"""
from __future__ import annotations

import re
import shutil
from collections.abc import Callable
from pathlib import Path

CAP = 2 * 10**9
KEEP_FREE = 8 * 10**9
MARK = ".ritagli-schivata"
_NAME = re.compile(r"\d{13}-[a-z]+\.clip")
_PART = re.compile(r"[a-z0-9][a-z0-9_-]*")


class ClipStore:
    def __init__(self, root: Path, cap: int = CAP, keep_free: int = KEEP_FREE, free: Callable[[Path], int] = lambda p: shutil.disk_usage(p).free):
        self.root, self.cap, self.keep_free, self._free = root, cap, keep_free, free
        if root.is_symlink() or (root.exists() and any(root.iterdir()) and not (root / MARK).is_file()):
            raise ValueError(f"{root} contiene già altro: i ritagli vogliono una cartella loro")
        root.mkdir(parents=True, exist_ok=True)
        (root / MARK).touch()

    def clips(self) -> dict[tuple[str, str], list[Path]]:
        """Per (gioco, nemico) i ritagli dal più vecchio. Collegamenti e file con altri nomi non sono nostri."""
        out: dict[tuple[str, str], list[Path]] = {}
        for p in sorted(self.root.glob("*/*/*.clip"), key=lambda p: p.name):
            if _NAME.fullmatch(p.name) and not any(x.is_symlink() for x in (p, p.parent, p.parent.parent)):
                out.setdefault((p.parent.parent.name, p.parent.name), []).append(p)
        return out

    def save(self, game: str, enemy: str, at_ms: int, why: str, data: bytes) -> Path | None:
        """Scrive un ritaglio facendogli posto. None: il disco è quasi pieno, oppure non ci sta nemmeno da solo."""
        name = f"{at_ms:013d}-{why}.clip"
        if not (_PART.fullmatch(game) and _PART.fullmatch(enemy) and _NAME.fullmatch(name)):
            raise ValueError(f"nome non valido: {game}/{enemy}/{name}")
        if len(data) > self.cap or self._free(self.root) - len(data) < self.keep_free:
            return None
        self._trim(self.cap - len(data))
        path = self.root / game / enemy / name
        path.parent.mkdir(parents=True, exist_ok=True)
        part = path.with_suffix(".part")      # mai un ritaglio a metà se il PC si spegne
        part.write_bytes(data)
        part.replace(path)
        return path

    def give(self, clip: Path, game: str, enemy: str) -> None:
        """Passa un ritaglio a un nemico quando si sa di chi è."""
        if not (_PART.fullmatch(game) and _PART.fullmatch(enemy)):
            raise ValueError(f"nome non valido: {game}/{enemy}")
        to = self.root / game / enemy
        to.mkdir(parents=True, exist_ok=True)
        clip.replace(to / clip.name)

    def _trim(self, room: int) -> None:
        clips = self.clips()
        size = {k: [p.stat().st_size for p in v] for k, v in clips.items()}
        total = sum(map(sum, size.values()))
        while total > room:
            most = max(clips, key=lambda k: (sum(size[k]), k))
            clips[most].pop(0).unlink()
            total -= size[most].pop(0)
