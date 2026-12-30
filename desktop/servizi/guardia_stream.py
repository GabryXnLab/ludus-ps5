#!/usr/bin/env python3
"""Apre la finestra di Ludus quando compare una finestra di Chiaki (di Ludus o del proprietario) e la chiude con l'ultima.

Ascolta gli eventi di Hyprland, senza interrogazioni periodiche. Chi chiude la finestra di Ludus con la X la ritrova
allo stream seguente: qui si agisce solo quando Chiaki compare o sparisce.
"""

import json
import os
import socket
import subprocess
import time
from pathlib import Path

CLASSES = {"chiaki-ng", "io.github.streetpea.Chiaki4deck"}
UNIT = "ludus-finestra.service"


def has_stream(clients: list[dict]) -> bool:
    return any(c.get("class") in CLASSES for c in clients)


def order(before: bool | None, now: bool) -> str | None:
    """`before` assente = appena avviata: uno stream già aperto apre la finestra, uno assente non chiude nulla."""
    if now and not before:
        return "start"
    if before and not now:
        return "stop"
    return None


def instance(runtime: Path) -> Path | None:
    """La sessione di Hyprland più recente che risponde; None = nessuna, che non è «nessuno stream»."""
    try:
        found = sorted((runtime / "hypr").iterdir(), key=lambda p: p.stat().st_mtime, reverse=True)
    except OSError:
        return None
    return next((p for p in found if (p / ".socket2.sock").exists()), None)


def clients(folder: Path) -> list[dict]:
    with socket.socket(socket.AF_UNIX) as s:
        s.settimeout(5)
        s.connect(str(folder / ".socket.sock"))
        s.sendall(b"j/clients")
        answer = b""
        while part := s.recv(65536):
            answer += part
    return json.loads(answer)


def follow(folder: Path) -> None:
    with socket.socket(socket.AF_UNIX) as events:
        events.connect(str(folder / ".socket2.sock"))
        before = None
        with events.makefile("rb") as lines:
            while True:
                now = has_stream(clients(folder))
                if verb := order(before, now):
                    subprocess.run(["systemctl", "--user", verb, UNIT], check=False)
                before = now
                for line in lines:
                    if line.startswith((b"openwindow>>", b"closewindow>>")):
                        break
                else:
                    return


def main() -> None:
    runtime = Path(os.environ["XDG_RUNTIME_DIR"])
    while True:
        if folder := instance(runtime):
            try:
                follow(folder)
            except (OSError, ValueError) as error:
                print(f"Hyprland non risponde: {error}", flush=True)
        time.sleep(5)


if __name__ == "__main__":
    main()
