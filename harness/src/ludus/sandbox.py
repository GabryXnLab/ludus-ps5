"""REPL Python persistente in sandbox bubblewrap (tool `py(code)`, ARCHITETTURA §8.2).

Niente rete (`--unshare-all`), filesystem in sola lettura, solo `workdir` scrivibile in `/work`.
Se `bwrap` manca `start()` fallisce: non esiste un ripiego senza sandbox.
"""

import json
import os
import select
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Self

_SRC = Path(__file__).resolve().parent.parent
_RO_DIRS = ("/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/nix", "/etc/alternatives", "/run/current-system")


# Avvio di bwrap e Python: 0,3-0,4 s a macchina carica, a volte più del `timeout_s` di chi chiama.
START_TIMEOUT_S = 30.0


@dataclass
class RunResult:
    stdout: str = ""
    stderr: str = ""
    error: str | None = None
    timed_out: bool = False


class SandboxError(RuntimeError):
    pass


class Sandbox:
    def __init__(
        self, workdir: Path, *, mem_mb: int = 512, cpu_s: int = 30, timeout_s: float = 10.0
    ):
        self.workdir = Path(workdir)
        self.mem_mb = mem_mb
        self.cpu_s = cpu_s
        self.timeout_s = timeout_s
        self._proc: subprocess.Popen | None = None
        self._buf = b""
        self._ready = False
        self._errf = None

    def _argv(self) -> list[str]:
        bwrap = shutil.which("bwrap")
        if bwrap is None:
            raise SandboxError("bwrap non trovato nel PATH: il REPL non parte senza sandbox")
        python = Path(sys.executable).resolve()
        ro = list(_RO_DIRS)
        # L'interprete (uv, nix) può stare fuori dai percorsi di sistema.
        prefix = Path(sys.base_prefix).resolve()
        for p in (prefix, python.parent.parent):
            if not any(str(p).startswith(d) for d in ro):
                ro.append(str(p))
        argv = [bwrap, "--unshare-all", "--die-with-parent", "--new-session", "--clearenv"]
        for d in dict.fromkeys(ro):
            argv += ["--ro-bind-try", d, d]
        # NixOS: il Python di uv è un binario generico che parte solo tramite nix-ld.
        for var in ("NIX_LD", "NIX_LD_LIBRARY_PATH"):
            if var in os.environ:
                argv += ["--setenv", var, os.environ[var]]
        argv += [
            "--ro-bind", str(_SRC), "/ludus_src",
            "--bind", str(self.workdir.resolve()), "/work",
            "--tmpfs", "/tmp", "--proc", "/proc", "--dev", "/dev",
            "--chdir", "/work",
            "--setenv", "PYTHONPATH", "/ludus_src",
            "--setenv", "HOME", "/work",
            "--setenv", "PATH", "/usr/bin:/bin",
            "--setenv", "PYTHONDONTWRITEBYTECODE", "1",
            str(python), "-P", "-u", "/ludus_src/ludus/repl_worker.py",
            str(self.mem_mb), str(self.cpu_s),
        ]  # fmt: skip
        return argv

    def start(self) -> None:
        if self._proc is not None:
            return
        self.workdir.mkdir(parents=True, exist_ok=True)
        self._buf = b""
        self._ready = False
        self._errf = tempfile.TemporaryFile()  # noqa: SIM115 - vive quanto il processo
        self._proc = subprocess.Popen(
            self._argv(),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=self._errf,
            start_new_session=True,
        )

    def _stderr_tail(self) -> str:
        if self._errf is None:
            return ""
        self._errf.seek(0)
        return self._errf.read()[-2000:].decode(errors="replace")

    def _kill(self) -> None:
        proc, self._proc = self._proc, None
        if proc is None:
            return
        with _suppress():
            os.killpg(proc.pid, signal.SIGKILL)
        proc.kill()
        proc.wait()
        for f in (proc.stdin, proc.stdout):
            if f:
                with _suppress():
                    f.close()

    def _readline(self, deadline: float) -> bytes | None:
        assert self._proc and self._proc.stdout
        fd = self._proc.stdout.fileno()
        while b"\n" not in self._buf:
            left = deadline - time.monotonic()
            if left <= 0 or not select.select([fd], [], [], left)[0]:
                return None
            chunk = os.read(fd, 65536)
            if not chunk:
                raise EOFError
            self._buf += chunk
        line, _, self._buf = self._buf.partition(b"\n")
        return line

    def run(self, code: str) -> RunResult:
        self.start()
        assert self._proc and self._proc.stdin
        try:
            # `timeout_s` conta solo il codice: l'avvio del worker ha una scadenza sua.
            if not self._ready:
                if self._readline(time.monotonic() + START_TIMEOUT_S) is None:
                    self._kill()
                    return RunResult(error=f"il worker non è partito in {START_TIMEOUT_S} s: codice non eseguito", timed_out=True)
                self._ready = True
            self._proc.stdin.write((json.dumps({"code": code}) + "\n").encode())
            self._proc.stdin.flush()
            line = self._readline(time.monotonic() + self.timeout_s)
        except (EOFError, BrokenPipeError):
            detail = self._stderr_tail()
            self._kill()
            return RunResult(error=f"il worker è terminato (limiti superati?): stato perso\n{detail}")
        if line is None:
            self._kill()
            return RunResult(error=f"timeout oltre {self.timeout_s} s: stato perso", timed_out=True)
        return RunResult(**json.loads(line))

    def close(self) -> None:
        self._kill()

    def __enter__(self) -> Self:
        self.start()
        return self

    def __exit__(self, *exc) -> None:
        self.close()


class _suppress:
    def __enter__(self):
        return self

    def __exit__(self, et, ev, tb):
        return et is not None and issubclass(et, (OSError, ValueError))
