import http.server
import json
import threading

import pytest

from ludus.searx import searx_search


def _server(reply: dict, seen: list):

    class H(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            seen.append(self.path)
            body = json.dumps(reply).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *a):
            pass

    srv = http.server.HTTPServer(("127.0.0.1", 0), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv


def test_cerca_su_searxng_e_normalizza_i_risultati(tmp_path):
    seen = []
    srv = _server({"results": [{"title": "T", "url": "http://x", "content": "C", "extra": 1}]}, seen)
    try:
        search = searx_search(f"http://127.0.0.1:{srv.server_port}", cache=tmp_path / "s.json")
        hits = search("ps5 riprendi download")
        again = search("PS5  riprendi download")
    finally:
        srv.shutdown()
    assert hits == again == [{"title": "T", "url": "http://x", "snippet": "C"}]
    assert len(seen) == 1 and "format=json" in seen[0] and "q=ps5+riprendi+download" in seen[0]


def test_motori_sospesi_sono_un_errore_non_zero_risultati(tmp_path):
    seen = []
    srv = _server({"results": [], "unresponsive_engines": [["brave", "Suspended: too many requests"]]}, seen)
    try:
        search = searx_search(f"http://127.0.0.1:{srv.server_port}", cache=tmp_path / "s.json")
        with pytest.raises(RuntimeError, match="brave"):
            search("q")
    finally:
        srv.shutdown()
    assert not (tmp_path / "s.json").exists()


def test_off_spegne_lo_strumento(monkeypatch):
    assert searx_search("off") is None
    monkeypatch.setenv("LUDUS_SEARCH_URL", "")
    assert searx_search() is None
