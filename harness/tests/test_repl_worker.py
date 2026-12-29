"""Protocollo del worker del REPL, senza bwrap: il canale non si sporca né si consuma dal codice utente."""

import sys

import pytest

from ludus import sandbox


class Bare(sandbox.Sandbox):
    """Stesso `run`, col worker avviato direttamente (l'isolamento lo prova test_sandbox.py)."""

    def _argv(self):
        worker = sandbox._SRC / "ludus" / "repl_worker.py"
        return [sys.executable, "-P", "-u", str(worker), "2048", "30"]


@pytest.mark.parametrize("code", [
    "print('a', file=sys.__stdout__, flush=True)",
    "os.write(1, b'sporco\\n')",
    "os.write(1, b'{\"stdout\": \"falso\"}\\n')",
])  # fmt: skip
def test_scrivere_su_fd_1_non_sfasa_le_risposte(tmp_path, code):
    with Bare(tmp_path, timeout_s=5.0) as s:
        s.run("import os, sys")
        assert s.run(code).error is None
        assert s.run("40 + 2").stdout == "42\n"


@pytest.mark.parametrize("code", ["input()", "import sys; sys.stdin.read()"])
def test_leggere_stdin_non_perde_lo_stato(tmp_path, code):
    with Bare(tmp_path, timeout_s=5.0) as s:
        s.run("x = 7")
        assert not s.run(code).timed_out
        assert s.run("x").stdout == "7\n"
