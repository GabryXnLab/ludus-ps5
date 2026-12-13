"""Occhi veri del camminatore (`walk.Eyes`): snap di ludusd + OCR. Stessi percorsi dell'agente (`trial.make_read_text`,
`trial.header_crop`, `agent.focused`)."""

from __future__ import annotations

from pathlib import Path


class ZoneDaemon:
    """Passa al demone vero e ricorda la zona del fuoco dell'ultimo `action.effect` (il camminatore consuma gli eventi)."""

    def __init__(self, daemon):
        self._d = daemon
        self.zone: list[int] | None = None

    def request(self, cmd, **fields):
        return self._d.request(cmd, **fields)

    def next_event(self, timeout_s):
        e = self._d.next_event(timeout_s)
        if e and e.get("type") == "action.effect" and e.get("effect") == "focus":
            self.zone = e.get("to") or self.zone
        return e


class OcrEyes:
    def __init__(self, daemon: ZoneDaemon, ocr, snap_dir: Path):
        from .trial import make_read_text

        self.daemon, self.ocr, self.snap_dir = daemon, ocr, Path(snap_dir)
        self._read = make_read_text(daemon, ocr, self.snap_dir)
        self._n = 0

    def _snap(self) -> str:
        self._n += 1
        self.snap_dir.mkdir(parents=True, exist_ok=True)
        path = self.snap_dir / f"walk-{self._n:04d}.png"
        self.daemon.request("snap", path=str(path))
        return str(path)

    def title(self) -> str:
        from .trial import header_crop

        return " ".join(self.ocr(header_crop(Path(self._snap()).read_bytes())))

    def page(self) -> list[str]:
        return self._read()

    def focused(self) -> str | None:
        from .agent import focused

        read = getattr(self.ocr, "read", None)
        if read is None or not self.daemon.zone:
            return None
        lines, boxes = read(Path(self._snap()).read_bytes())
        i = focused(boxes, self.daemon.zone)
        return lines[i - 1] if i else None

    def snap(self) -> str:
        return self._snap()
