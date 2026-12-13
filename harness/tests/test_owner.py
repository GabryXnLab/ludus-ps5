"""Client di `ask_owner` verso il gateway (C5): contratto `POST /v1/ask` → `{"ask_id", "answer"}`."""

import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import pytest

from ludus.owner import format_answer, gateway_owner


@pytest.fixture
def gateway():
    seen: list[dict] = []
    answers: list[dict | None] = []
    released = threading.Event()

    class H(BaseHTTPRequestHandler):
        def do_POST(self):
            assert self.path.startswith("/v1/ask?token=t0k")
            seen.append(json.loads(self.rfile.read(int(self.headers["Content-Length"]))))
            released.wait(5)
            out = json.dumps({"ask_id": len(seen), "answer": answers.pop(0)}).encode()
            self.send_response(200)
            self.send_header("Content-Length", str(len(out)))
            self.end_headers()
            self.wfile.write(out)

        def log_message(self, *a):
            pass

    srv = ThreadingHTTPServer(("127.0.0.1", 0), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    yield f"http://127.0.0.1:{srv.server_port}", seen, answers, released
    srv.shutdown()


def test_risposta_dal_telefono_sblocca_la_domanda(gateway):
    url, seen, answers, released = gateway
    ask = gateway_owner(url, "t0k", timeout_s=3)
    result = []
    t = threading.Thread(target=lambda: result.append(ask("posso riprendere il download?")))
    t.start()
    t.join(0.3)
    assert t.is_alive(), "la domanda deve restare in attesa della risposta"
    answers.append({"text": "vai pure"})
    released.set()
    t.join(5)
    assert result == ["vai pure"]
    assert seen == [{"question": "posso riprendere il download?", "kind": "question", "timeout_s": 3}]


def test_timeout_e_rete_giu_danno_none(gateway):
    url, _seen, answers, released = gateway
    answers.append(None)
    released.set()
    assert gateway_owner(url, "t0k", timeout_s=1)("ci sei?") is None
    assert gateway_owner("http://127.0.0.1:9", "t0k", timeout_s=1)("ci sei?") is None


def test_senza_url_o_token_nessun_proprietario(monkeypatch):
    monkeypatch.delenv("LUDUS_GATEWAY_URL", raising=False)
    monkeypatch.setenv("LUDUS_GATEWAY_TOKEN", "x")
    assert gateway_owner() is None
    assert gateway_owner("http://h", "") is None


def test_formato_delle_approvazioni():
    assert format_answer({"approve": True}) == "approvato"
    assert format_answer({"approve": False, "text": "no, è uno store"}) == "rifiutato: no, è uno store"
    assert format_answer({"text": " ok "}) == "ok"
