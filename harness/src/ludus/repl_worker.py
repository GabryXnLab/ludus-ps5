"""Worker del REPL in sandbox: protocollo JSON a righe su stdin/stdout.

All'avvio una riga `{"ready": true}`. Richiesta `{"code": "..."}`, risposta `{"stdout", "stderr", "error"}`. Lo stato vive nel
namespace `ns` per tutta la vita del processo.
"""

import ast
import contextlib
import io
import json
import os
import resource
import sys
import traceback


def _limits(mem_mb: int, cpu_s: int) -> None:
    resource.setrlimit(resource.RLIMIT_AS, (mem_mb << 20, mem_mb << 20))
    resource.setrlimit(resource.RLIMIT_CPU, (cpu_s, cpu_s))
    resource.setrlimit(resource.RLIMIT_NPROC, (0, 0))


def _exec(code: str, ns: dict) -> None:
    tree = ast.parse(code, "<py>", "exec")
    last = None
    if tree.body and isinstance(tree.body[-1], ast.Expr):
        last = ast.Expression(tree.body.pop().value)
    exec(compile(tree, "<py>", "exec"), ns)  # noqa: S102 - scopo del worker
    if last is not None:
        value = eval(compile(last, "<py>", "eval"), ns)
        if value is not None:
            ns["_"] = value
            print(repr(value))


def main() -> None:
    _limits(int(sys.argv[1]), int(sys.argv[2]))
    # Il canale del protocollo è un duplicato di fd 1: il codice utente che scrive su
    # sys.stdout non lo sporca.
    chan = os.fdopen(os.dup(1), "w", buffering=1)
    # Come sopra per chi scrive su fd 1 o `sys.__stdout__` (finisce su stderr) e per chi legge stdin (vuoto).
    os.dup2(2, 1)
    requests = os.fdopen(os.dup(0))
    with open(os.devnull) as null:
        os.dup2(null.fileno(), 0)
    ns: dict = {"__name__": "__main__"}
    chan.write(json.dumps({"ready": True}) + "\n")
    for line in requests:
        out, err = io.StringIO(), io.StringIO()
        error = None
        try:
            code = json.loads(line)["code"]
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                _exec(code, ns)
        except BaseException:  # noqa: BLE001 - il worker non deve cadere per il codice utente
            error = traceback.format_exc(limit=-3)
        chan.write(
            json.dumps({"stdout": out.getvalue(), "stderr": err.getvalue(), "error": error}) + "\n"
        )


if __name__ == "__main__":
    main()
