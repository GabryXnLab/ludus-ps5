"""Distillatore delle demo (DA.4) sulla demo sintetica fixtures/demo/hsr_build (OCR finto da ocr.json)."""

import json
from pathlib import Path

import pytest
from jsonschema import Draft202012Validator

from ludus import demo
from ludus.map import Map
from ludus.nav import NavGraph
from ludus.registry import Workspace
from ludus.walk import walk

ROOT = Path(__file__).resolve().parents[2]
DEMO = ROOT / "fixtures" / "demo" / "hsr_build"
SCHEMA = Draft202012Validator(json.loads((ROOT / "proto" / "schemas" / "map.schema.json").read_text()))
P = "games/hsr/map/page/"


@pytest.fixture
def out(tmp_path):
    ws = Workspace(tmp_path / "ws")
    ws.init()
    m, g = Map(ws), NavGraph()
    rep = demo.distill(DEMO, "games/hsr", m, g, demo.json_ocr(DEMO))
    return ws, m, g, rep


def test_pages_and_edges(out):
    _, m, g, rep = out
    assert set(rep.pages) == {P + t for t in ("characters", "details", "relics", "equip", "enhance", "salvage")}
    header, _ = m.read(P + "relics", draft=True)
    SCHEMA.validate(header)
    assert header["screen_title"] == "Relics" and header["items"][:2] == ["Head", "Hands"]
    assert g.edges[(P + "characters", "X", P + "details")] == [1, 0]
    assert g.edges[(P + "details", "R1", P + "relics")] == [1, 0]
    assert g.edges[(P + "enhance", "O", P + "relics")] == [1, 0]
    assert rep.edges == 7


def test_route_exec(out):
    _, m, _, rep = out
    assert len(rep.routes) == 1
    header, _ = m.read(rep.routes[0], draft=True)
    SCHEMA.validate(header)
    assert header["from"] == P + "characters" and header["to"] == P + "relics"
    assert header["source"] == "demo:hsr_build"
    exe = header["exec"]
    assert exe[0] == {"focus": "^Firefly$", "via": "DN", "max": 12, "n": 2}
    assert exe[1] == {"do": "X", "expect": {"title": "Details"}}
    assert exe[2] == {"read": "details"}
    assert exe[3] == {"do": "R1", "expect": {"title": "Relics"}}
    assert exe[4]["focus"] == "^Body$" and exe[4]["n"] == 2
    assert exe[5] == {"read": "relics"}
    assert not any(st.get("do") == "T" for st in exe)  # passo senza effetto scartato
    assert any("senza effetto" in n for n in rep.notes)


def test_risk_and_cut(out):
    _, m, _, rep = out
    exe = m.read(rep.routes[0], draft=True)[0]["exec"]
    by_title = {st["expect"].get("title"): st for st in exe if "do" in st}
    assert by_title["Enhance"]["risk"] == "confirm"
    # Equip è libero (decisione del proprietario del 2026-11-27, FASE-A §Distillazione punto 5)
    assert by_title["Equip"].get("risk", "none") == "none"
    assert "Salvage" not in by_title and exe[-1] == {"focus": "^Salvage$", "via": "RT", "max": 12, "n": 1}
    assert any("troncata" in n for n in rep.notes)


def test_draft_owner_never_tested(out):
    recs = out[0].find()
    assert recs and all(r["state"] == "draft" and r["author"] == "owner" for r in recs)


class AllDone:
    """Demone finto: ogni act finisce subito; il camminatore cieco esegue tutto exec."""

    def __init__(self):
        self.lans, self.events = [], []

    def request(self, cmd, **f):
        assert cmd == "act"
        self.lans.append(f["lan"])
        aid = f"a{len(self.lans)}"
        self.events += [{"type": "action.done", "action_id": aid}, {"type": "action.effect", "action_id": aid, "effect": "focus"}]
        return {"action_id": aid}

    def next_event(self, timeout_s):
        return self.events.pop(0) if self.events else None


class NoEyes:
    def snap(self):
        return "frame.png"

    def page(self):
        return []


def test_route_runs_in_walker(out):
    _, m, _, rep = out
    route = m.read(rep.routes[0], draft=True)[0]
    d = AllDone()
    res = walk(d, route, NoEyes(), blind=True)
    assert res.ok and res.done == len(route["exec"])
    assert d.lans == ["DN", "DN", "X", "R1", "DN", "DN", "RT", "X", "O", "RT", "X", "O", "RT"]


def test_cli(tmp_path, capsys):
    nav = tmp_path / "nav.json"
    assert demo.main(["distill", str(DEMO), "--scope", "games/hsr", "--workspace", str(tmp_path / "ws"), "--nav", str(nav)]) == 0
    rep = json.loads(capsys.readouterr().out)
    assert len(rep["routes"]) == 1
    assert len(NavGraph.load(nav).edges) == 7
