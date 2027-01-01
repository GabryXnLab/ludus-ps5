import shutil
import subprocess

import pytest

from ludus.sandbox import Sandbox, SandboxError


def _bwrap_motivo_skip() -> str | None:
    bwrap = shutil.which("bwrap")
    if bwrap is None:
        return "bwrap assente"
    r = subprocess.run(
        [bwrap, "--unshare-all", "--ro-bind", "/", "/", "true"], check=False, capture_output=True, text=True
    )
    if r.returncode != 0:
        return f"bwrap non può isolare la rete su questa macchina: {r.stderr.strip()}"
    return None


_SKIP = _bwrap_motivo_skip()
pytestmark = pytest.mark.skipif(_SKIP is not None, reason=_SKIP or "")


@pytest.fixture
def sb(tmp_path):
    with Sandbox(tmp_path / "work", timeout_s=5.0) as s:
        yield s


def test_stato_persistente_ed_espressione(sb):
    assert sb.run("x = 41\ndef f(n): return n + 1").error is None
    r = sb.run("f(x)")
    assert r.stdout.strip() == "42" and r.error is None
    assert sb.run("print('ciao')").stdout == "ciao\n"


def test_errore_non_uccide_il_worker(sb):
    sb.run("y = 1")
    r = sb.run("1/0")
    assert "ZeroDivisionError" in r.error
    assert sb.run("y").stdout.strip() == "1"


def test_import_ludus(sb):
    r = sb.run("import ludus; print(ludus.__name__)")
    assert r.error is None and r.stdout.strip() == "ludus"


def test_niente_rete(sb):
    r = sb.run(
        "import socket\n"
        "try:\n socket.create_connection(('1.1.1.1', 53), timeout=2); print('RAGGIUNTO')\n"
        "except OSError as e: print('KO')\n"
        "try:\n socket.getaddrinfo('example.com', 80); print('DNS')\n"
        "except OSError: print('KO')\n"
    )
    assert r.stdout.split() == ["KO", "KO"], r


def test_scrittura_solo_in_work(sb, tmp_path):
    r = sb.run(
        "try:\n open('/usr/x', 'w'); print('SCRITTO')\n"
        "except OSError: print('KO')\n"
        "open('/work/a.txt', 'w').write('ok')\nimport os; print(os.getcwd())"
    )
    assert r.stdout.split() == ["KO", "/work"], r
    assert (tmp_path / "work" / "a.txt").read_text() == "ok"


def test_memoria_oltre_il_limite(tmp_path):
    with Sandbox(tmp_path, mem_mb=256, timeout_s=5.0) as s:
        r = s.run("b = bytearray(1024 * 1024 * 1024)")
        assert r.error and "MemoryError" in r.error
        assert s.run("1 + 1").stdout.strip() == "2"


def test_timeout_e_riuso(sb):
    sb.timeout_s = 1.0
    sb.run("z = 5")
    r = sb.run("while True: pass")
    assert r.timed_out
    r = sb.run("print(1 + 1)")
    assert r.stdout.strip() == "2" and not r.timed_out
    assert "NameError" in sb.run("z").error


def test_un_avvio_lento_non_consuma_la_scadenza_del_codice(tmp_path, monkeypatch):
    argv = Sandbox._argv
    monkeypatch.setattr(Sandbox, "_argv", lambda self: ["sh", "-c", 'sleep 1.5; exec "$@"', "sh", *argv(self)])
    with Sandbox(tmp_path / "work", timeout_s=1.0) as s:
        r = s.run("1 + 1")
        assert r.stdout.strip() == "2" and not r.timed_out, r


def test_bwrap_assente(tmp_path, monkeypatch):
    monkeypatch.setattr(shutil, "which", lambda _: None)
    with pytest.raises(SandboxError):
        Sandbox(tmp_path).start()
