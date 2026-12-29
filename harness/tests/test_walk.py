"""Camminatore (DA.5) su un demone finto in memoria: schermate per titolo, un elenco col fuoco."""

import pytest

from ludus import walk as walk_mod
from ludus.walk import sweep, walk


class FakePs5:
    """`request`/`next_event` come `ludus.daemon.Daemon`; ogni act finisce subito con un effetto."""

    def __init__(self, title="Mondo", items=("Missioni", "Personaggi", "Relic"), moves=None):
        self.title, self.items, self.cursor = title, list(items), 0
        self.moves = moves or {}  # (titolo, lan) → titolo d'arrivo
        self.acts, self.approvals, self.events, self.n = [], [], [], 0
        self.readable = True

    def request(self, cmd, **f):
        if cmd == "approve":
            self.approvals.append(f["ttl_ms"])
            return {"ok": True}
        assert cmd == "act"
        self.n += 1
        aid = f"a{self.n}"
        self.acts.append((f["lan"], f.get("look"), f.get("expect")))
        lan, effect = f["lan"], "none"
        if lan == "DN" and self.cursor < len(self.items) - 1:
            self.cursor, effect = self.cursor + 1, "focus"
        elif (self.title, lan) in self.moves:
            self.title, effect = self.moves[(self.title, lan)], "screen"
        self.events += [{"type": "action.done", "action_id": aid}, {"type": "action.effect", "action_id": aid, "effect": effect}]
        return {"ok": True, "action_id": aid}

    def next_event(self, timeout_s):
        return self.events.pop(0) if self.events else None


class Eyes:
    def __init__(self, ps5):
        self.ps5 = ps5

    def title(self):
        return self.ps5.title

    def page(self):
        return [self.ps5.title, *self.ps5.items]

    def focused(self):
        return self.ps5.items[self.ps5.cursor] if self.ps5.readable else None

    def snap(self):
        return "/tmp/frame.png"


ROUTE = {
    "id": "games/hsr/map/route/build", "kind": "route", "title": "Aprire la build di un personaggio",
    "exec": [
        {"do": "OPT", "expect": {"title": "Telefono", "effect": "screen"}},
        {"focus": "<chi>", "via": "DN", "max": 5, "n": 1},
        {"do": "X", "expect": {"title": "Dettagli"}},
        {"read": "statistiche"},
    ],
}
MOVES = {("Mondo", "OPT"): "Telefono", ("Telefono", "X"): "Dettagli"}


class Outcomes:
    def __init__(self):
        self.calls = []

    def outcome(self, id, ok):
        self.calls.append((id, ok))


@pytest.fixture(autouse=True)
def _no_wait(monkeypatch):
    monkeypatch.setattr(walk_mod, "EFFECT_WAIT_S", 0.0)


def test_walk_succeeds_reads_and_records():
    ps5, m = FakePs5(moves=MOVES), Outcomes()
    r = walk(ps5, ROUTE, Eyes(ps5), params={"chi": "Personaggi"}, map_=m, pause=lambda s: None)
    assert r.ok and r.done == 4, r.stop
    assert r.reads["statistiche"][0] == "Dettagli"
    # ✕ sempre con look ed expect; le frecce senza
    assert ps5.acts == [("OPT", None, None), ("DN", None, None), ("X", "/tmp/frame.png", "Dettagli")]
    assert m.calls == [(ROUTE["id"], True)]


def test_wrong_title_retries_once_then_stops():
    ps5, m, pauses = FakePs5(moves={("Mondo", "OPT"): "Mappa"}), Outcomes(), []
    r = walk(ps5, ROUTE, Eyes(ps5), params={"chi": "Personaggi"}, map_=m, pause=pauses.append)
    assert not r.ok and r.stop["step"] == 0 and r.stop["reason"] == "expect"
    assert r.stop["observed"] == "titolo «Mappa»"
    assert pauses == [walk_mod.RETRY_S] and len(ps5.acts) == 1
    assert m.calls == [(ROUTE["id"], False)]


def test_focus_not_found_within_max_stops():
    ps5 = FakePs5(moves=MOVES)
    r = walk(ps5, ROUTE, Eyes(ps5), params={"chi": "Inventario"}, pause=lambda s: None)
    assert not r.ok and r.stop["step"] == 1 and r.stop["reason"] == "focus non trovato"
    assert [a[0] for a in ps5.acts].count("X") == 0


def test_unreadable_focus_falls_back_to_recorded_count():
    ps5 = FakePs5(moves=MOVES)
    ps5.readable = False
    r = walk(ps5, ROUTE, Eyes(ps5), params={"chi": "Personaggi"}, pause=lambda s: None)
    assert r.ok and [a[0] for a in ps5.acts] == ["OPT", "DN", "X"]


CONFIRM = {"id": "games/hsr/map/route/potenzia", "kind": "route", "title": "Potenziare il relic",
           "exec": [{"do": "X", "expect": {"title": "Potenzia"}, "risk": "confirm"}]}


@pytest.mark.parametrize("owner", [None, lambda q: None, lambda q: "rifiutato: no"])
def test_confirm_without_approval_stops_before_x(owner):
    ps5 = FakePs5(title="Relic", moves={("Relic", "X"): "Potenzia"})
    r = walk(ps5, CONFIRM, Eyes(ps5), owner=owner, pause=lambda s: None)
    assert not r.ok and r.stop["reason"] == "non approvato"
    assert ps5.acts == [] and ps5.approvals == []


def test_confirm_with_approval_approves_then_presses():
    ps5, asked = FakePs5(title="Relic", moves={("Relic", "X"): "Potenzia"}), []
    r = walk(ps5, CONFIRM, Eyes(ps5), owner=lambda q: asked.append(q) or "approvato", pause=lambda s: None)
    assert r.ok and len(asked) == 1 and ps5.approvals and ps5.acts[0][0] == "X"


def test_blind_presses_recorded_counts_without_checks():
    ps5 = FakePs5(moves={})  # nessuna schermata cambia: in cieco non se ne accorge
    r = walk(ps5, ROUTE, Eyes(ps5), params={"chi": "Personaggi"}, blind=True)
    assert r.ok and [a[0] for a in ps5.acts] == ["OPT", "DN", "X"]


def test_sweep_stops_on_repeated_key_or_no_effect():
    names, i = ["Kafka", "Blade", "Kafka"], [0]

    def nxt():
        i[0] += 1
        return True

    out = sweep(lambda: "letto", nxt, lambda: names[i[0] % 3], max_=10)
    assert [k for k, _ in out] == ["Kafka", "Blade"]

    j = [0]
    out = sweep(lambda: j[0], lambda: False, lambda: "solo", max_=10)
    assert out == [("solo", 0)]
    assert len(sweep(lambda: 0, lambda: True, iter(range(100)).__next__, max_=4)) == 4


def test_un_parametro_con_parentesi_vale_alla_lettera():
    nome = "Dan Heng (IL"
    ps5 = FakePs5(items=("Missioni", nome))
    route = {"id": "games/hsr/map/route/p", "kind": "route", "title": "Scegliere un personaggio",
             "exec": [{"focus": "<chi>", "via": "DN", "max": 3}]}
    res = walk(ps5, route, Eyes(ps5), {"chi": nome}, pause=lambda s: None)
    assert res.ok, res.stop
    assert ps5.cursor == 1
