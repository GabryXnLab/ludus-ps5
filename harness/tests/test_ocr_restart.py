"""`RestartingOcr` sopra il vero `OcrProcess.read`, con un server finto in un processo vero."""

from __future__ import annotations

import subprocess
import sys
import threading

import pytest

from ludus.agent import OcrProcess
from ludus.ocr_process import RestartingOcr

OK = 'for l in sys.stdin: print(\'{"lines": ["ciao"], "boxes": []}\', flush=True)'
DIES = "sys.stdin.readline()"
HALF = 'sys.stdin.readline(); sys.stdout.write(\'{"lin\')'
ERROR = 'for l in sys.stdin: print(\'{"error": "png rotto"}\', flush=True)'


def servers(*scripts: str):
    """`spawn` che lancia in ordine i server dati; l'ultimo si ripete."""
    spawned: list[OcrProcess] = []

    def spawn() -> OcrProcess:
        script = scripts[min(len(spawned), len(scripts) - 1)]
        proc = OcrProcess.__new__(OcrProcess)
        proc._p = subprocess.Popen([sys.executable, "-c", f"import sys\n{script}"], stdin=subprocess.PIPE,
                                   stdout=subprocess.PIPE, text=True)  # fmt: skip
        spawned.append(proc)
        return proc

    return spawn, spawned


@pytest.mark.parametrize("first", [DIES, HALF])
def test_server_morto_si_rilancia_e_si_vede(first):
    spawn, spawned = servers(first, OK)
    ocr = RestartingOcr(spawn)
    assert ocr(b"x") == ["ciao"]
    assert ocr.restarts == 1 and len(spawned) == 2
    assert any("rilancio di ocr_server 1/3" in e for e in ocr.events)


def test_server_morto_fra_due_letture():
    spawn, spawned = servers(OK)
    ocr = RestartingOcr(spawn)
    assert ocr(b"x") == ["ciao"]
    spawned[0]._p.kill()
    spawned[0]._p.wait()
    assert ocr(b"x") == ["ciao"]
    assert ocr.restarts == 1


def test_rilanci_limitati_poi_errore():
    spawn, spawned = servers(DIES)
    said: list[str] = []
    ocr = RestartingOcr(spawn, max_restarts=2, on_event=said.append)
    for _ in range(2):
        with pytest.raises(RuntimeError, match="OCR non disponibile"):
            ocr(b"x")
    assert len(spawned) == 3
    assert sum("OCR non disponibile" in e for e in said) == 1


def test_errore_di_un_server_vivo_non_rilancia():
    spawn, spawned = servers(ERROR)
    ocr = RestartingOcr(spawn)
    with pytest.raises(RuntimeError, match="png rotto"):
        ocr(b"x")
    assert len(spawned) == 1 and not ocr.events
    spawned[0]._p.kill()


def test_rilancio_che_non_parte_conta_come_tentativo():
    spawn, spawned = servers(DIES)

    def once():
        if spawned:
            raise OSError("niente processi")
        return spawn()

    ocr = RestartingOcr(once, max_restarts=2)
    with pytest.raises(RuntimeError, match="OCR non disponibile"):
        ocr(b"x")
    assert sum("rilancio fallito" in e for e in ocr.events) == 2


STUCK = "import time; time.sleep(3600)"  # vivo, non legge e non risponde
ONCE = 'sys.stdin.readline(); print(\'{"lines": ["ciao"], "boxes": []}\', flush=True); import time; time.sleep(3600)'


def error_of(ocr, proc: OcrProcess, png: bytes = b"x") -> BaseException | None:
    """L'errore di `ocr(png)`; senza scadenza la lettura non torna: si uccide il server e la prova fallisce."""
    caught: list[BaseException | None] = []

    def call() -> None:
        try:
            ocr(png)
            caught.append(None)
        except BaseException as e:  # noqa: BLE001 — si riporta al thread della prova
            caught.append(e)

    t = threading.Thread(target=call, daemon=True)
    t.start()
    t.join(30)
    if t.is_alive():
        proc._p.kill()
        pytest.fail("lettura appesa a un server vivo ma fermo")
    return caught[0]


@pytest.mark.parametrize("png", [b"x", b"x" * 8_000_000])  # la grande blocca già la scrittura
def test_server_fermo_scade(png):
    spawn, _ = servers(STUCK)
    proc = spawn()
    proc.START_TIMEOUT_S = 0.5
    e = error_of(proc, proc, png)
    assert isinstance(e, RuntimeError) and "bloccato" in str(e)
    assert proc._p.poll() is not None


def test_server_fermo_dopo_la_prima_risposta_si_rilancia():
    spawn, spawned = servers(ONCE, OK)

    def quick() -> OcrProcess:
        proc = spawn()
        proc.READ_TIMEOUT_S = 0.5
        return proc

    ocr = RestartingOcr(quick)
    assert ocr(b"x") == ["ciao"]
    assert error_of(ocr, spawned[0]) is None
    assert ocr.restarts == 1 and any("bloccato" in e for e in ocr.events)
