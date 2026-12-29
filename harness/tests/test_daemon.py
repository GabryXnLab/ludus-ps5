"""Client del socket di ludusd."""

import json
import socket
import threading

from ludus.daemon import Daemon


def test_i_percorsi_partono_assoluti(tmp_path, monkeypatch):
    # ludusd scrive il file dalla sua cartella di lavoro, non da quella di chi lo chiede.
    server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    server.bind(str(tmp_path / "s"))
    server.listen(1)
    got = []

    def serve():
        conn = server.accept()[0]
        with conn, conn.makefile("rw") as f:
            for line in f:
                got.append(json.loads(line))
                f.write(json.dumps({"id": got[-1]["id"], "ok": True}) + "\n")
                f.flush()

    threading.Thread(target=serve, daemon=True).start()
    monkeypatch.chdir(tmp_path)
    d = Daemon(tmp_path / "s")
    d.request("snap", path="corsa/a.png")
    d.close()
    server.close()
    assert got[0]["path"] == str(tmp_path / "corsa/a.png")
