"""NavGraph e goto (F2.7) contro una PS5 simulata dietro un socket Unix finto."""

import json
import socket
import threading
from pathlib import Path

import pytest

from ludus.daemon import Daemon
from ludus.nav import NavGraph, default_path

# Grafo nascosto: (schermata, azione) → schermata. Gli archi in FLAKY riescono una volta su due.
HIDDEN = {
    ("home", "RT"): "libreria", ("libreria", "LT"): "home",
    ("home", "DN"): "impostazioni", ("impostazioni", "O"): "home",
    ("impostazioni", "DN"): "rete", ("rete", "O"): "impostazioni",
    ("home", "PS"): "centro_controllo", ("centro_controllo", "O"): "home",
    ("libreria", "RT"): "store", ("store", "LT"): "libreria",
    ("store", "DN"): "ricerca", ("ricerca", "O"): "store",
    ("centro_controllo", "RT"): "audio", ("audio", "O"): "centro_controllo",
    ("rete", "DN"): "test_rete", ("test_rete", "O"): "rete",
    ("store", "X"): "acquisto", ("acquisto", "O"): "store",
}
FLAKY = {("home", "RT"), ("impostazioni", "DN"), ("store", "DN")}
SCREENS = sorted({s for s, _ in HIDDEN} | set(HIDDEN.values()))


class FakePs5:
    def __init__(self, path: Path, screen: str = "home"):
        self.screen = screen
        self.acts: list[dict] = []
        self.tries: dict[tuple[str, str], int] = {}
        self.srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.srv.bind(str(path))
        self.srv.listen(1)
        self.conn = None
        threading.Thread(target=self._serve, daemon=True).start()

    def send(self, obj: dict) -> None:
        self.conn.sendall((json.dumps(obj) + "\n").encode())

    def _serve(self) -> None:
        self.conn, _ = self.srv.accept()
        for line in self.conn.makefile("r"):
            req = json.loads(line)
            rid, cmd = req["id"], req["cmd"]
            if cmd == "status":
                self.send({"id": rid, "ok": True, "status": {"screen": self.screen}})
            elif cmd == "act":
                self.act(rid, req)
            else:
                self.send({"id": rid, "ok": True})

    def act(self, rid: int, req: dict) -> None:
        text = req["lan"]
        self.acts.append(req)
        if text == "X" and not (req.get("look") and req.get("expect")):
            self.send({"id": rid, "ok": False, "error": "X senza look/expect"})
            return
        key = (self.screen, text)
        aid = f"a{len(self.acts)}"
        self.send({"id": rid, "ok": True, "action_id": aid})
        self.send({"type": "action.done", "action_id": aid, "t": 1.0})
        nxt = HIDDEN.get(key)
        if key in FLAKY:
            self.tries[key] = self.tries.get(key, 0) + 1
            if self.tries[key] % 2:
                nxt = None
        # Come ludusd (F2.2): ogni azione finita ha il suo action.effect.
        self.send({"type": "action.effect", "action_id": aid, "effect": "screen" if nxt else "none", "frac": 0.0, "settled": True})
        if nxt:
            self.send({"type": "screen.changed", "screen": nxt, "conf": 0.9, "prev": self.screen, "t": 1.1})
            self.screen = nxt

    def close(self):
        if self.conn:
            self.conn.close()
        self.srv.close()


@pytest.fixture
def ps5(tmp_path):
    made = []

    def make(screen="home"):
        sock = tmp_path / f"s{len(made)}.sock"
        fake = FakePs5(sock, screen)
        d = Daemon(sock, timeout_s=2)
        made.append((fake, d))
        return fake, d

    yield make
    for fake, d in made:
        d.close()
        fake.close()


def explored() -> NavGraph:
    """Esplorazioni registrate: ogni arco nascosto visto due volte, quelli flaky anche col fallimento."""
    g = NavGraph()
    for (src, act), dst in HIDDEN.items():
        g.record(src, act, dst)
        g.record(src, act, dst)
        if (src, act) in FLAKY:
            g.record(src, act, src)  # nessun effetto
    return g


def test_record_e_percorso_piu_corto():
    g = NavGraph()
    g.record("a", "RT", "b")
    g.record("b", "RT", "c")
    g.record("a", "DN", "c")
    g.record("a", "UP", "a")  # nessun effetto: non è un arco
    assert g.path("a", "c") == ["DN"]
    assert g.path("a", "a") == []
    assert g.path("c", "a") is None
    assert g.path("a", "a") == [] and g.path("a", "zz") is None


def test_schermata_sconosciuta_non_entra_nel_grafo():
    g = NavGraph()
    for src, dst in [("?", "a"), ("a", "?"), (None, "a"), ("a", None), ("unknown", "a"), ("a", "unknown")]:
        g.record(src, "RT", dst)
    assert g.edges == {}


def test_arco_poco_affidabile_escluso():
    g = NavGraph()
    g.record("a", "DN", "c")
    for _ in range(4):
        g.record("a", "DN", "a")  # 1 successo su 5
    g.record("a", "RT", "b")
    g.record("b", "RT", "c")
    assert g.path("a", "c") == ["RT", "RT"]


def test_arco_con_x_fuori_da_path():
    g = NavGraph()
    g.record("store", "X", "acquisto")
    assert g.path("store", "acquisto") is None
    assert g.path("store", "acquisto", allow_x=True) == ["X"]


def test_load_save_andata_e_ritorno(tmp_path):
    g = explored()
    g.record("home", "RT", "libreria", ok=False)
    p = tmp_path / "ps5" / "nav.json"
    g.save(p)
    h = NavGraph.load(p)
    assert h.edges == g.edges
    assert NavGraph.load(tmp_path / "manca.json").edges == {}
    p.write_text("{rotto")
    with pytest.raises(ValueError):
        NavGraph.load(p)


def test_percorso_predefinito_da_workspace(monkeypatch, tmp_path):
    monkeypatch.setenv("LUDUS_WORKSPACE", str(tmp_path))
    assert default_path() == tmp_path / "ps5" / "nav.json"


def test_goto_dieci_destinazioni(ps5):
    g = explored()
    ok = []
    for i, target in enumerate(SCREENS):
        fake, d = ps5("test_rete" if i % 2 else "home")
        res = g.goto(d, target, settle_s=0.05, timeout_s=10)
        if res.ok and fake.screen == target:
            ok.append(target)
    assert len(SCREENS) == 10
    assert len(ok) >= 9, ok
    assert "acquisto" not in ok  # raggiungibile solo con X


def test_goto_ripianifica_dopo_arco_fallito(ps5):
    fake, d = ps5("home")
    g = explored()
    res = g.goto(d, "libreria", settle_s=0.05)  # home RT è flaky: il primo tentativo non fa nulla
    assert res.ok and res.steps == 2 and fake.screen == "libreria"
    assert g.edges[("home", "RT", "libreria")][0] == 3  # successi aumentati
    assert g.edges[("home", "RT", "home")][0] == 2  # il nessun effetto è registrato


def test_goto_non_preme_x_senza_guardia(ps5):
    fake, d = ps5("store")
    g = explored()
    res = g.goto(d, "acquisto", settle_s=0.05)
    assert not res.ok and res.reason == "nessun cammino" and fake.acts == []


def test_goto_x_con_guardia_porta_look_ed_expect(ps5):
    fake, d = ps5("store")
    g = explored()
    res = g.goto(d, "acquisto", settle_s=0.05, x_guard=lambda: (42, "si apre la scheda"))
    assert res.ok and fake.acts[0]["look"] == 42 and fake.acts[0]["expect"] == "si apre la scheda"


def test_goto_salta_gli_archi_x_che_la_guardia_rifiuta(ps5):
    # cancello2-6 c10: home PS → centro X → game.hsr imparato, ma la guardia accetta ✕ solo dalle sorgenti note:
    # goto premeva PS e poi falliva al ✕, lasciando la PS5 nel centro di controllo.
    fake, d = ps5("home")
    g = NavGraph()
    g.record("home", "PS", "centro")
    g.record("centro", "X", "gioco")

    def guard():
        raise AssertionError("guardia chiamata su una sorgente che rifiuta")

    guard.sources = frozenset({"store"})
    res = g.goto(d, "gioco", settle_s=0.05, x_guard=guard)
    assert not res.ok and res.reason == "nessun cammino" and fake.acts == []
    assert g.path("home", "gioco", allow_x={"centro"}) == ["PS", "X"]


def test_goto_schermata_sconosciuta_e_passi(ps5):
    fake, d = ps5("home")
    fake.screen = None
    assert NavGraph().goto(d, "rete").reason == "schermata sconosciuta"
    fake.screen = "home"
    res = explored().goto(d, "test_rete", max_steps=1, settle_s=0.05)
    assert not res.ok and res.reason == "passi"


class TimedEvents:
    """Eventi che arrivano ai tempi dati (s dall'inizio), come da ludusd."""

    def __init__(self, timed: list[tuple[float, dict]]):
        import time

        self.t0, self.timed = time.monotonic(), sorted(timed, key=lambda x: x[0])

    def next_event(self, timeout_s: float) -> dict | None:
        import time

        if not self.timed:
            time.sleep(max(timeout_s, 0.0))
            return None
        at, e = self.timed[0]
        wait = at - (time.monotonic() - self.t0)
        if wait > timeout_s:
            time.sleep(max(timeout_s, 0.0))
            return None
        time.sleep(max(wait, 0.0))
        self.timed.pop(0)
        return e


def test_observe_aspetta_la_schermata_dopo_un_effetto_screen():
    # Tempi misurati dal vivo (home → Impostazioni): done 1,52 s, effect 2,85 s, screen.changed 3,59 s; qui scalati.
    from ludus import nav

    d = TimedEvents([(0.1, {"type": "action.done", "action_id": "a1"}),
                     (0.9, {"type": "action.effect", "action_id": "a1", "effect": "screen"}),
                     (1.6, {"type": "screen.changed", "screen": "ps5.impostazioni"})])
    assert nav._observe(d, "a1", "ps5.home", 0.3, 5.0) == "ps5.impostazioni"


def test_observe_senza_effetto_screen_non_aspetta_oltre():
    import time

    from ludus import nav

    d = TimedEvents([(0.0, {"type": "action.done", "action_id": "a1"}),
                     (0.2, {"type": "action.effect", "action_id": "a1", "effect": "focus"}),
                     (3.0, {"type": "screen.changed", "screen": "ps5.impostazioni"})])
    t0 = time.monotonic()
    assert nav._observe(d, "a1", "ps5.home", 0.3, 5.0) == "ps5.home"
    assert time.monotonic() - t0 < 1.0
