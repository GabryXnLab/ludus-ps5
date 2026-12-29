"""Client del socket di `ludusd` (ARCHITETTURA §2, `proto/schemas/command.schema.json`).

Una sola connessione: dopo `subscribe` porta sia le risposte (hanno `id`) sia gli eventi (hanno
`type`). Un thread lettore smista le righe: risposte al chiamante in attesa, eventi in una coda.
"""

from __future__ import annotations

import itertools
import json
import os
import queue
import socket
import threading
from pathlib import Path


def socket_path() -> Path:
    """Stessa regola di `ludus_proto::socket_path`."""
    if p := os.environ.get("LUDUS_SOCK"):
        return Path(p)
    return Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp")) / "ludus.sock"


class DaemonError(RuntimeError):
    """ludusd ha risposto ok=false, o il socket si è chiuso."""


class Daemon:
    def __init__(self, path: Path | None = None, timeout_s: float = 10.0):
        self.timeout_s = timeout_s
        self._sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self._sock.connect(str(path or socket_path()))
        self._wfile = self._sock.makefile("w", encoding="utf-8")
        self._ids = itertools.count(1)
        self._pending: dict[int, queue.Queue] = {}
        self._lock = threading.Lock()
        self.events: queue.Queue = queue.Queue()
        self.closed = threading.Event()
        threading.Thread(target=self._reader, daemon=True).start()

    def _reader(self) -> None:
        try:
            for line in self._sock.makefile("r", encoding="utf-8"):
                if not line.strip():
                    continue
                msg = json.loads(line)
                if "type" in msg and "id" not in msg:
                    self.events.put(msg)
                    continue
                with self._lock:
                    waiter = self._pending.pop(msg.get("id"), None)
                if waiter is not None:
                    waiter.put(msg)
        except (OSError, ValueError):
            pass
        finally:
            self.closed.set()
            with self._lock:
                for waiter in self._pending.values():
                    waiter.put(None)
                self._pending.clear()

    def request(self, cmd: str, **fields) -> dict:
        """Manda un comando e attende la sua risposta; `DaemonError` se ok=false."""
        if "path" in fields:
            # Il file lo scrive ludusd: un percorso relativo andrebbe letto rispetto alla sua cartella.
            fields["path"] = os.path.abspath(fields["path"])
        rid = next(self._ids)
        waiter: queue.Queue = queue.Queue(1)
        with self._lock:
            if self.closed.is_set():
                raise DaemonError("ludusd ha chiuso il socket")
            self._pending[rid] = waiter
        self._wfile.write(json.dumps({"id": rid, "cmd": cmd, **fields}, ensure_ascii=False) + "\n")
        self._wfile.flush()
        try:
            reply = waiter.get(timeout=self.timeout_s)
        except queue.Empty:
            with self._lock:
                self._pending.pop(rid, None)
            raise DaemonError(f"{cmd}: nessuna risposta in {self.timeout_s} s") from None
        if reply is None:
            raise DaemonError("ludusd ha chiuso il socket")
        if not reply.get("ok"):
            raise DaemonError(reply.get("error", "errore senza testo"))
        return reply

    def next_event(self, timeout_s: float) -> dict | None:
        try:
            return self.events.get(timeout=max(timeout_s, 0.0))
        except queue.Empty:
            return None

    def close(self) -> None:
        try:
            self._sock.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        self._sock.close()
