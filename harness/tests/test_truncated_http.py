"""Risposte HTTP troncate o non JSON: la rete che cade a metà è un errore di rete, non un'eccezione che
chiude la corsa (`http.client.HTTPException` non è un `OSError`)."""

import socket
import threading

import pytest

from ludus.agent import Agent
from ludus.llm import LlmError, _http
from ludus.owner import gateway_owner
from ludus.searx import searx_search

# Content-Length promette 100 byte e ne arrivano 9: `IncompleteRead`.
SHORT = b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n{\"answer\""
# Senza Content-Length il taglio si vede solo dal JSON rotto.
CUT = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"choices\": ["


@pytest.fixture
def server():
    srv = socket.create_server(("127.0.0.1", 0))
    reply = [SHORT]

    def serve():
        while True:
            try:
                conn, _ = srv.accept()
            except OSError:
                return
            with conn:
                data = b""
                while b"\r\n\r\n" not in data:
                    data += conn.recv(4096)
                head, _, body = data.partition(b"\r\n\r\n")
                want = next((int(x.split(b":")[1]) for x in head.split(b"\r\n")
                             if x.lower().startswith(b"content-length")), 0)  # fmt: skip
                while len(body) < want:
                    body += conn.recv(4096)
                conn.sendall(reply[0])

    threading.Thread(target=serve, daemon=True).start()
    yield f"http://127.0.0.1:{srv.getsockname()[1]}", reply
    srv.close()


@pytest.mark.parametrize("response", [SHORT, CUT], ids=["corto", "tagliato"])
def test_llm_truncated_body_is_a_network_error(server, response):
    url, reply = server
    reply[0] = response
    # «rete:» è il prefisso che `DeepSeek.chat` ritenta.
    with pytest.raises(LlmError, match="^rete:"):
        _http(url, {}, {}, 5.0)


def test_owner_truncated_reply_means_no_answer(server):
    url, _ = server
    assert gateway_owner(url, "t0k", timeout_s=1)("ci sei?") is None


def test_search_truncated_reply_does_not_stop_the_run(server, tmp_path):
    url, _ = server
    agent = Agent.__new__(Agent)
    agent.search = searx_search(url, cache=tmp_path / "s.json")
    logged = []
    agent.log = lambda kind, **kw: logged.append(kind)
    assert "non disponibile" in agent._search_text("PS5 store")
    assert logged == ["search_error"]
