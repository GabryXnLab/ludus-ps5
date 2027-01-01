"""Difetti provati: risposte di modello alterate, eccezioni ingoiate, scadenze assenti."""
# ruff: noqa: F811 — i test ricevono la fixture `env` importata col suo nome

import json

import pytest
from test_agent import FakeTransport, call, env  # noqa: F401 — `env` è la fixture del ludusd finto
from test_agent_registry import make
from test_trial import FakeDaemon

from ludus import trial
from ludus.nav import NavGraph
from ludus.registry import RegistryError, Workspace

DONE = [call("done", {"success": False, "summary": "-"}, 9)]


def raw_call(name: str, arguments, i: int = 1) -> dict:
    return {"id": f"r{i}", "type": "function", "function": {"name": name, "arguments": arguments}}


def records(agent, kind: str) -> list[dict]:
    lines = agent.log_path.read_text(encoding="utf-8").splitlines()
    return [r for r in map(json.loads, lines) if r["kind"] == kind]


@pytest.mark.parametrize("bad", [
    raw_call("observe", "[1]"),
    raw_call("done", '"fatto"'),
    raw_call("act", '{"lan": 5}'),
    raw_call("act", '{"lan": null}'),
    raw_call("act", '{"lan": "O", "expect": 5}'),
    raw_call("wait", '{"until": null, "timeout_s": 1}'),
    raw_call("web_search", '{"query": null}'),
    raw_call("act", {"lan": "UP"}),
])  # fmt: skip
def test_argomenti_alterati_tornano_al_modello_senza_fermare_la_corsa(env, bad):
    fake, tr, agent = env([[bad], DONE], search=lambda q: [])
    rep = agent.run("prova")
    assert (rep.reason, rep.turns, fake.acts) == ("done", 2, [])
    assert "argomenti" in tr.bodies[1]["messages"][-1]["content"]


@pytest.mark.parametrize("calls", [
    [{"id": "c", "type": "function"}],
    [{"type": "function", "function": {"name": "observe", "arguments": "{}"}}],
    [{"id": "c", "function": {"arguments": "{}"}}],
    ["observe"],
])  # fmt: skip
def test_tool_call_senza_forma_chiude_la_corsa_con_un_errore(env, calls):
    _, _, agent = env([calls])
    rep = agent.run("prova")
    assert (rep.success, rep.reason) == (False, "error") and "alterata" in rep.summary
    assert records(agent, "end")


@pytest.mark.parametrize("value, want", [(True, True), ("true", True), (False, False), ("false", False),
                                         ("no", False), (None, False)])  # fmt: skip
def test_done_riesce_solo_con_success_vero(env, value, want):
    _, _, agent = env([[call("done", {"success": value, "summary": "s"}, 1)]])
    assert agent.run("prova").success is want


def test_dopo_done_non_si_esegue_altro(env):
    fake, _, agent = env([[call("done", {"success": True, "summary": "ok"}, 1), call("act", {"lan": "UP"}, 2)]])
    assert agent.run("prova").success
    assert fake.acts == []


@pytest.mark.parametrize("calls", [[raw_call("done", "[1]")], [{"id": "x"}], [raw_call("done", {"a": 1})]])
def test_rapporto_parziale_alterato_non_fa_perdere_la_corsa(env, calls):
    _, _, agent = env([[call("observe", {}, 1)], calls])
    rep = agent.run("prova", max_turns=1)
    assert rep.reason == "turns" and rep.summary == "turni finiti"


def test_attesa_con_timeout_nan_ha_comunque_una_scadenza(env):
    _, tr, agent = env([[raw_call("wait", '{"until": "notif", "timeout_s": NaN}')], DONE])
    assert agent.run("prova").turns == 2
    assert tr.bodies[1]["messages"][-1]["content"].startswith("timeout dopo 0.1 s")


def test_tool_che_solleva_un_errore_di_sistema_non_ferma_la_corsa(env):
    class DeadSandbox:
        def run(self, code):
            raise BrokenPipeError("worker morto")

    _, tr, agent = env([[call("py", {"code": "1"}, 1)], DONE], sandbox=DeadSandbox())
    assert agent.run("prova").turns == 2
    assert "py fallito: worker morto" in tr.bodies[1]["messages"][-1]["content"]
    assert records(agent, "tool_error")


def test_ocr_che_fallisce_sul_fuoco_resta_nel_log(env):
    def ocr(png):
        raise RuntimeError("ocr_server terminato")

    fake, _, agent = env([[call("act", {"lan": "DN"}, 1)], DONE], ocr=ocr)
    fake.effects["DN"] = {"effect": "focus", "to": [100, 100, 300, 60]}
    agent.run("prova")
    assert records(agent, "ocr_error")[0]["error"] == "ocr_server terminato"


def test_macro_illeggibili_restano_nel_log(tmp_path, monkeypatch):
    fake, d, agent = make(tmp_path, Workspace(tmp_path / "ws"))

    def broken(*a, **k):
        raise RegistryError("registro rotto")

    monkeypatch.setattr(agent.workspace, "find", broken)
    try:
        agent.system_prompt()
    finally:
        d.close()
        fake.close()
    assert any(r["where"] == "macros" for r in records(agent, "map_error"))


def test_log_troncato_non_fa_perdere_gli_sbagli_della_corsa(tmp_path):
    (tmp_path / "c1").mkdir()
    good = {"kind": "tool", "name": "act", "args": {"lan": "UP"}, "out": "nessun effetto"}
    (tmp_path / "c1" / "agent.jsonl").write_text(json.dumps(good) + '\n{"kind": "to', encoding="utf-8")
    assert trial.errors_of(tmp_path) == {"c1": [("?", "UP")]}


@pytest.mark.parametrize("where", ["settle", "reset_home"])
def test_errore_di_ludusd_a_fine_compito_non_fa_perdere_l_esito(tmp_path, monkeypatch, where):
    ran = []

    class Agent:
        def run(self, goal, **kw):
            from ludus.agent import Report

            ran.append(goal)
            return Report(goal, True, "done", "ok", 1, 0, 1.0)

    def fail(*a, **k):
        if ran:
            raise trial.DaemonError("ludusd ha chiuso il socket")
        return True

    monkeypatch.setattr(trial, "focus_to_row", lambda *a, **k: True)
    monkeypatch.setattr(trial, "reset_home", fail if where == "reset_home" else lambda *a, **k: True)
    monkeypatch.setattr(trial.nav_trial, "settle", fail if where == "settle" else lambda *a, **k: "ps5.home")
    row = trial.run_task({"id": "a", "goal": "g"}, FakeDaemon(), NavGraph(), lambda *a: Agent(), None,
                         tmp_path, 1, 1.0, 1.0, "c")  # fmt: skip
    assert row["ok"] and "ludusd ha chiuso" in row["anomalies"][0]
