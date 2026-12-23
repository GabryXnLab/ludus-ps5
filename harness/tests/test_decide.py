import json
import re
import socket
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, HTTPServer, ThreadingHTTPServer

import pytest

from ludus import decide_bench
from ludus.decide import classify_screen, decide, gate, verify

Q = {"home": {"type": "noul", "instructions": "Is this the console home screen?"}}


def _server(
    answer: dict | None, delay: float = 0.0, *, status: int | None = None, usage: dict | None = None
):
    seen = []

    class H(BaseHTTPRequestHandler):
        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            seen.append((body, self.headers.get("Authorization"), self.headers.get("TypeSafe-Danger-Zone-Images"),
                         self.headers.get("X-Service-Tier")))
            time.sleep(delay)
            if answer is None or status:
                self.send_response(status or 502)
                self.end_headers()
                return
            reply = {"model": body["model"], "answers": answer}
            if usage is not None:
                reply["usage"] = usage
            data = json.dumps(reply).encode()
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


A = {"home": {"type": "noul", "noul": 0.96}}


def _pair(env, **systemone):
    """System One finto (parametri di `_server`) e Jev finto, entrambi configurati."""
    s1, s1_url, s1_seen = _server(**{"answer": A, **systemone})
    jev, jev_url, jev_seen = _server({"home": {"type": "noul", "noul": 0.2}})
    env.setenv("LUDUS_SYSTEMONE_URL", s1_url)
    env.setenv("LUDUS_JEV_URL", jev_url)
    env.setenv("TYPESAFE_API_KEY", "k-test")
    return (s1, jev), s1_seen, jev_seen


def _stop(servers):
    for srv in servers:
        srv.shutdown()


def test_urgente_intestazione_corpo_e_chiave_invariati(env):
    servers, s1, jev = _pair(env)
    env.setenv("LUDUS_SYSTEMONE_KEY", "sk-test")
    decide("home", Q)
    _stop(servers)
    body, auth, _, tier = s1[0]
    assert tier == "urgent" and auth == "Bearer sk-test"
    assert body == {"model": "decider-2b", "state": "home", "questions": Q}
    assert not jev


@pytest.mark.parametrize(
    "usage",
    [
        {"backend": "gemini", "service_tier": "urgent", "downgrade": None},
        # Servita in locale: vale lo stesso, senza ripiego.
        {"backend": "llama-swap", "service_tier": "normal", "downgrade": "budget"},
    ],
)
def test_usage_nella_decisione_senza_ripiego(env, usage):
    servers, _, jev = _pair(env, usage=usage)
    d = decide("home", Q)
    _stop(servers)
    assert d.answers == A and not jev
    assert (d.backend, d.service_tier, d.downgrade) == tuple(usage.values())


@pytest.mark.parametrize(
    "guasto", [{"status": 500}, {"status": 502}, {"status": 503}, {"delay": 0.5}, "rete"]
)
def test_ripiego_su_jev_senza_urgente(env, guasto):
    servers, _, jev = _pair(env, **({} if guasto == "rete" else guasto))
    env.setenv("LUDUS_SYSTEMONE_TIMEOUT_S", "0.1")
    if guasto == "rete":
        env.setenv("LUDUS_SYSTEMONE_URL", "http://127.0.0.1:9")
    d = decide("home", Q)
    _stop(servers)
    assert (d.backend, d.service_tier) == ("jev", None) and len(jev) == 1
    assert jev[0][3] is None


@pytest.mark.parametrize(
    "risposta", [{"status": 400}, {"status": 401}, {"status": 429}, {"status": 200}]
)
def test_nessun_ripiego_se_system_one_risponde(env, risposta):
    servers, s1, jev = _pair(env, **risposta)
    d = decide("home", Q)
    _stop(servers)
    assert d is None and len(s1) == 1 and not jev


def test_classify_screen_non_usa_urgente(env):
    srv, url, seen = _server({"screen": {"choice": "home", "confidence": 0.9}})
    env.setenv("LUDUS_JEV_URL", url)
    env.setenv("TYPESAFE_API_KEY", "k-test")
    assert classify_screen(b"x", CAND) == ("home", 0.9)
    srv.shutdown()
    assert seen[0][3] is None


def test_misura_prima_e_dopo(env, capsys):
    servers, s1, jev = _pair(env, usage={"backend": "gemini", "service_tier": "urgent"})
    decide_bench.main(["-n", "3"])
    _stop(servers)
    assert [call[3] for call in s1] == [None] * 3 + ["urgent"] * 3 and not jev
    out = capsys.readouterr().out
    assert "urgent: n 3, fallite 0" in out and "backend=gemini service_tier=urgent" in out


def _raw(payload: bytes, *, step: float = 0.0, headers: bytes = b"HTTP/1.0 200 OK\r\n\r\n"):
    """Server grezzo: `payload` così com'è, un byte ogni `step` secondi se dato."""
    srv = socket.create_server(("127.0.0.1", 0))

    def serve():
        while True:
            try:
                c, _ = srv.accept()
            except OSError:
                return
            with c:
                try:
                    # Tutta la richiesta: chiudere con byte non letti manda un RST, e la prova passerebbe a vuoto.
                    req = b""
                    while b"\r\n\r\n" not in req:
                        req += c.recv(65536)
                    head, _, rest = req.partition(b"\r\n\r\n")
                    left = int(re.search(rb"content-length: (\d+)", head.lower())[1]) - len(rest)
                    while left > 0:
                        left -= len(c.recv(65536))
                    c.sendall(headers)
                    for i in range(0, len(payload), 1 if step else len(payload)):
                        c.sendall(payload[i : i + 1] if step else payload)
                        time.sleep(step)
                except OSError:
                    pass

    threading.Thread(target=serve, daemon=True).start()
    return srv, f"http://127.0.0.1:{srv.getsockname()[1]}"


@pytest.mark.parametrize("dove", ["corpo", "intestazioni"])
def test_risposta_a_gocce_non_supera_il_timeout(env, dove):
    # Ogni byte arriva entro il timeout del socket: il limite deve valere per la chiamata intera.
    body = json.dumps({"answers": A}).encode()
    if dove == "corpo":
        slow, url = _raw(body, step=0.05)
    else:
        slow, url = _raw(b"HTTP/1.0 200 OK\r\nX-Lento: " + b"a" * 40 + b"\r\n\r\n" + body, step=0.05, headers=b"")
    jev, jev_url, _ = _server({"home": {"noul": 0.9}})
    env.setenv("LUDUS_SYSTEMONE_URL", url)
    env.setenv("LUDUS_SYSTEMONE_TIMEOUT_S", "0.2")
    env.setenv("LUDUS_JEV_URL", jev_url)
    env.setenv("TYPESAFE_API_KEY", "k-test")
    t = time.monotonic()
    d = decide("home", Q)
    dt = time.monotonic() - t
    slow.close()
    jev.shutdown()
    assert d.backend == "jev"
    assert dt < 1.0, f"{dt:.2f} s con un timeout di 0,2 s"


@pytest.mark.parametrize("answers", [None, [], "home", 3])
def test_answers_non_oggetto_non_e_una_decisione(env, answers):
    srv, url = _raw(json.dumps({"answers": answers}).encode())
    env.setenv("LUDUS_SYSTEMONE_URL", url)
    assert decide("home", Q) is None
    srv.close()


def test_json_annidato_oltre_misura_non_solleva(env):
    srv, url = _raw(b"[" * 200_000 + b"]" * 200_000)
    env.setenv("LUDUS_SYSTEMONE_URL", url)
    assert decide("home", Q) is None
    srv.close()


@pytest.mark.parametrize("noul", [float("nan"), 10**400, "boh", None, [1]])
def test_gate_probabilita_malformata(env, noul):
    srv, _ = _jev(env, {"q": {"noul": noul}})
    assert gate("g", "o") is None
    srv.shutdown()


@pytest.mark.parametrize(
    "a",
    [
        {"choice": "home", "confidence": float("nan")},
        {"choice": "home", "confidence": 10**400},
        {"choice": ["home"], "confidence": 0.9},
        {"choice": {"id": "home"}, "confidence": 0.9},
    ],
)
def test_classify_screen_risposta_malformata(env, a):
    srv, url, _ = _server({"screen": a})
    env.setenv("LUDUS_JEV_URL", url)
    env.setenv("TYPESAFE_API_KEY", "k-test")
    assert classify_screen(b"x", CAND) is None
    srv.shutdown()


def test_due_decisioni_insieme_non_si_scambiano_le_risposte(env):
    class H(BaseHTTPRequestHandler):
        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            time.sleep(0.05 if body["state"] == "0" else 0)
            self.send_response(200)
            self.end_headers()
            self.wfile.write(json.dumps({"answers": {"q": {"noul": int(body["state"])}}}).encode())

        def log_message(self, *a):
            pass

    srv = ThreadingHTTPServer(("127.0.0.1", 0), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    env.setenv("LUDUS_SYSTEMONE_URL", f"http://127.0.0.1:{srv.server_port}")
    with ThreadPoolExecutor(8) as ex:
        out = list(ex.map(lambda i: decide(str(i), Q), range(16)))
    srv.shutdown()
    assert [d.answers["q"]["noul"] for d in out] == list(range(16))
