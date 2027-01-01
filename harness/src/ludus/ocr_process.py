"""`ludus.ocr_server` che si rilancia se muore (`trial`, `demo`, `agent`): senza, la corsa proseguiva senza testo e in silenzio.

Si rilancia solo un processo morto; `{"error": …}` di un server vivo passa al chiamante com'è. I rilanci sono al più
`max_restarts` in tutta la vita dell'oggetto: finiti, ogni lettura dà `RuntimeError`, che i chiamanti già gestiscono.
"""

from __future__ import annotations

import subprocess
import sys
from collections.abc import Callable

MAX_RESTARTS = 3
DEAD = "ocr_server terminato"  # il messaggio di `agent.OcrProcess.read` a stdout chiuso


def _spawn():
    from .agent import OcrProcess

    return OcrProcess()


def _announce(text: str) -> None:
    print(f"[ocr] {text}", file=sys.stderr, flush=True)


def _stop(proc) -> None:
    p = getattr(proc, "_p", None)
    if p is None:
        return
    p.kill()
    try:
        p.wait(timeout=5)
    except subprocess.TimeoutExpired:
        pass
    for pipe in (p.stdin, p.stdout):
        try:
            if pipe:
                pipe.close()
        except OSError:  # byte rimasti nel buffer verso un processo morto
            pass


class RestartingOcr:
    """Stessa interfaccia di `agent.OcrProcess` (`__call__` e `read`); gli eventi restano in `events`."""

    def __init__(self, spawn: Callable = _spawn, *, max_restarts: int = MAX_RESTARTS,
                 on_event: Callable[[str], None] = _announce):
        self._spawn, self._max, self._on_event = spawn, max_restarts, on_event
        self.restarts = 0
        self.events: list[str] = []
        self._proc = spawn()

    def __call__(self, png: bytes) -> list[str]:
        return self.read(png)[0]

    def _event(self, text: str) -> None:
        self.events.append(text)
        self._on_event(text)

    def read(self, png: bytes) -> tuple[list[str], list[list[int]]]:
        while True:
            if self._proc is not None:
                try:
                    return self._proc.read(png)
                except (OSError, RuntimeError, ValueError) as e:  # ValueError: riga di risposta a metà
                    p = getattr(self._proc, "_p", None)
                    if isinstance(e, RuntimeError) and str(e) != DEAD and (p is None or p.poll() is None):
                        raise
                    _stop(self._proc)
                    self._proc = None
                    self._event(f"{DEAD} ({type(e).__name__}: {e})")
            if self.restarts >= self._max:
                gone = f"OCR non disponibile: {self.restarts} rilanci di ocr_server esauriti"
                if gone not in self.events:
                    self._event(gone)
                raise RuntimeError(gone)
            self.restarts += 1
            self._event(f"rilancio di ocr_server {self.restarts}/{self._max}")
            try:
                self._proc = self._spawn()
            except OSError as e:
                self._event(f"rilancio fallito: {e}")
