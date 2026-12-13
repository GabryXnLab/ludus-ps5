import json
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer

import pytest

from ludus.decide import classify_screen, decide, gate, verify

Q = {"home": {"type": "noul", "instructions": "Is this the console home screen?"}}


def _server(answer: dict | None, delay: float = 0.0):
    seen = []

    class H(BaseHTTPRequestHandler):
        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            seen.append((body, self.headers.get("Authorization"), self.headers.get("TypeSafe-Danger-Zone-Images")))
            time.sleep(delay)
            if answer is None:
                self.send_response(502)
                self.end_headers()
                return
            data = json.dumps({"model": body["model"], "answers": answer}).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(data)

        def log_message(self, *a):
            pass

    srv = HTTPServer(("127.0.0.1", 0), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv, f"http://127.0.0.1:{srv.server_port}", seen


@pytest.fixture
def env(monkeypatch):
    for k in ("LUDUS_SYSTEMONE_KEY", "TYPESAFE_API_KEY"):
        monkeypatch.delenv(k, raising=False)
    return monkeypatch


def test_systemone_answers(env):
    srv, url, seen = _server({"home": {"type": "noul", "noul": 0.96}})
    env.setenv("LUDUS_SYSTEMONE_URL", url)
    d = decide({"screen": "home"}, Q)
    srv.shutdown()
    assert d.backend == "systemone" and d.answers["home"]["noul"] == 0.96
    assert seen[0][0]["model"] == "decider-2b" and seen[0][1] is None


def test_falls_back_to_jev_on_timeout(env):
    slow, slow_url, _ = _server({"home": {"noul": 0.1}}, delay=0.5)
    jev, jev_url, seen = _server({"home": {"type": "noul", "noul": 0.9}})
    env.setenv("LUDUS_SYSTEMONE_URL", slow_url)
    env.setenv("LUDUS_SYSTEMONE_TIMEOUT_S", "0.1")
    env.setenv("LUDUS_JEV_URL", jev_url)
    env.setenv("TYPESAFE_API_KEY", "k-test")
    d = decide("home", Q)
    slow.shutdown()
    jev.shutdown()
    assert d.backend == "jev" and d.answers["home"]["noul"] == 0.9
    assert seen[0][0]["model"] == "jev-latest" and seen[0][1] == "Bearer k-test"


def test_none_when_both_fail(env):
    bad, bad_url, _ = _server(None)
    env.setenv("LUDUS_SYSTEMONE_URL", bad_url)
    env.setenv("LUDUS_JEV_URL", bad_url)
    env.setenv("TYPESAFE_API_KEY", "k-test")
    assert decide("home", Q) is None
    bad.shutdown()


def test_none_without_jev_key(env):
    env.setenv("LUDUS_SYSTEMONE_URL", "http://127.0.0.1:9")
    assert decide("home", Q) is None


def _jev(env, answers):
    srv, url, seen = _server(answers)
    env.setenv("LUDUS_SYSTEMONE_URL", "http://127.0.0.1:9")
    env.setenv("LUDUS_JEV_URL", url)
    env.setenv("TYPESAFE_API_KEY", "k-test")
    return srv, seen


@pytest.mark.parametrize("p,exp", [(0.9, True), (0.1, False), (0.5, None), (0.69, None)])
def test_gate_soglie(env, p, exp):
    srv, seen = _jev(env, {"q": {"type": "noul", "noul": p}})
    assert gate("go home", "t=1 scr=ps5.home") is exp
    srv.shutdown()
    q = seen[0][0]["questions"]["q"]
    assert q["type"] == "noul" and "go home" in seen[0][0]["state"]


def test_verify_corpo_e_soglia(env):
    srv, seen = _jev(env, {"q": {"type": "noul", "noul": 0.8}})
    assert verify("settings open", "scr=home", "scr=settings") is True
    assert verify("settings open", "a", "b", threshold=0.9) is None
    srv.shutdown()
    st = seen[0][0]["state"]
    assert "scr=home" in st and "scr=settings" in st


def test_gate_verify_none_se_irraggiungibile(env):
    env.setenv("LUDUS_SYSTEMONE_URL", "http://127.0.0.1:9")
    env.setenv("LUDUS_JEV_URL", "http://127.0.0.1:9")
    env.setenv("TYPESAFE_API_KEY", "k-test")
    t = time.monotonic()
    assert gate("g", "o") is None
    assert verify("e", "a", "b") is None
    assert classify_screen(b"\x89PNG", {"a": "x"}) is None
    assert time.monotonic() - t < 1.0


CAND = {"home": "Home screen", "store": "Store"}


def test_classify_screen_forma_e_parsing(env):
    srv, url, seen = _server({"screen": {"type": "choice", "choice": "store", "confidence": 0.8}})
    env.setenv("LUDUS_JEV_URL", url)
    env.setenv("TYPESAFE_API_KEY", "k-test")
    assert classify_screen(b"\x89PNGxx", CAND) == ("store", 0.8)
    assert classify_screen(b"\x89PNGxx", CAND, threshold=0.9) is None
    srv.shutdown()
    body = seen[0][0]
    assert seen[0][2] == "true"
    q = body["questions"]["screen"]
    ref = body["state"]["screen"]
    assert q["type"] == "choice" and q["criteria"] == CAND
    assert body["assets"][ref]["type"] == "image" and body["assets"][ref]["format"] == "png"
    assert body["assets"][ref]["data_base64"]


def test_classify_screen_scelta_fuori_elenco_o_senza_chiave(env):
    srv, url, _ = _server({"screen": {"choice": "boh", "confidence": 0.99}})
    env.setenv("LUDUS_JEV_URL", url)
    assert classify_screen(b"x", CAND) is None  # senza chiave
    env.setenv("TYPESAFE_API_KEY", "k-test")
    assert classify_screen(b"x", CAND) is None
    srv.shutdown()
