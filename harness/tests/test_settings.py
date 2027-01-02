"""Le impostazioni dell'agente lette da ludusd: la risposta è quella vera, l'esempio di proto/ che le prove di Rust confrontano col demone."""

import json
from pathlib import Path

import pytest

from ludus import agent, dodge_service, dodge_store, settings
from ludus.daemon import DaemonError

LINES = (Path(__file__).resolve().parents[2] / "proto/examples/valid/command.jsonl").read_text().splitlines()
REAL = next(r for r in map(json.loads, LINES) if len(r.get("settings", {}).get("rows", [])) > 5)


class Ludusd:
    def __init__(self, **chosen):
        self.asked, self.chosen = [], chosen

    def request(self, cmd, **fields):
        self.asked.append((cmd, fields))
        rows = [{**r, "value": self.chosen.get(r["setting"], r["value"])} for r in REAL["settings"]["rows"]]
        return {"ok": True, "settings": {"rows": rows, "safeguards": []}}


def test_senza_modifiche_i_valori_sono_quelli_di_prima():
    d = Ludusd()
    v = settings.read(d, {})
    assert (v["agent.turns"], v["agent.cost"], v["agent.seconds"], v["agent.owner_wait"]) == (25, 0.05, 180, 300)
    assert (v["agent.thinking"], v["agent.walks"], v["agent.searches"]) == (False, False, agent.MAX_SEARCHES)
    assert (v["clips.archive_gb"] * 1e9, v["clips.free_gb"] * 1e9) == (dodge_store.CAP, dodge_store.KEEP_FREE)
    assert d.asked == [("settings_list", {"by": "agent"})]


def test_una_variabile_vince_e_ludusd_lo_viene_a_sapere():
    d = Ludusd(**{"agent.walks": True, "agent.owner_wait": 60})
    v = settings.read(d, {"LUDUS_WALK": "0", "LUDUS_OWNER_TIMEOUT_S": "20"})
    assert (v["agent.walks"], v["agent.owner_wait"]) == (False, 20)
    assert d.asked[0][1]["held"] == [{"setting": "agent.owner_wait", "var": "LUDUS_OWNER_TIMEOUT_S", "value": 20.0},
                                     {"setting": "agent.walks", "var": "LUDUS_WALK", "value": False}]


class Stop(Exception):
    pass


def run_main(monkeypatch, tmp_path, daemon, *args):
    seen = {}

    class Agent:
        log_path = tmp_path / "log"

        def __init__(self, _daemon, llm, **kw):
            seen.update(kw, thinking=llm.thinking)

        def run(self, _goal, **kw):
            seen.update(kw)
            raise Stop

    monkeypatch.setenv("LUDUS_WORKSPACE", str(tmp_path))
    monkeypatch.setenv("LUDUS_SEARCH_URL", "off")
    for var in ("LUDUS_WALK", "LUDUS_DEEPSEEK_THINKING", "LUDUS_OWNER_TIMEOUT_S"):
        monkeypatch.delenv(var, raising=False)
    monkeypatch.setattr(agent, "Agent", Agent)
    monkeypatch.setattr(agent, "Daemon", lambda: daemon)
    with pytest.raises((Stop, DaemonError)):
        agent.main(["obiettivo", "--workdir", str(tmp_path / "w"), *args])
    return seen


def test_l_agente_parte_coi_tetti_scelti_e_gli_argomenti_vincono(monkeypatch, tmp_path):
    chosen = {"agent.turns": 40, "agent.cost": 0.2, "agent.thinking": True, "agent.walks": True, "agent.searches": 9}
    seen = run_main(monkeypatch, tmp_path, Ludusd(**chosen), "--max-cost", "0.01")
    assert (seen["max_turns"], seen["max_cost"], seen["max_s"]) == (40, 0.01, 180)
    assert (seen["thinking"], seen["walk"], seen["max_searches"]) == (True, True, 9)


def test_senza_i_tetti_non_si_spende(monkeypatch, tmp_path):
    class Broken:
        def request(self, *_a, **_k):
            raise DaemonError("settings.json: illeggibile")

    assert run_main(monkeypatch, tmp_path, Broken()) == {}


def service(tmp_path, monkeypatch, daemon):
    inbox = tmp_path / "in"
    inbox.mkdir()
    (tmp_path / "clips.json").write_text(json.dumps({"dir": str(inbox)}))
    monkeypatch.setattr(dodge_service, "Daemon", daemon)
    seen = []
    monkeypatch.setattr(dodge_service, "ClipStore", lambda _root, cap, free: seen.append((cap, free)))
    monkeypatch.setattr(dodge_service, "Service", lambda *_a: (_ for _ in ()).throw(Stop))
    args = ["--config", str(tmp_path / "clips.json"), "--root", str(tmp_path / "r"), "--games", str(tmp_path)]
    try:
        return dodge_service.main(args), seen
    except Stop:
        return None, seen


def test_i_filmati_tengono_lo_spazio_scelto(tmp_path, monkeypatch):
    assert service(tmp_path, monkeypatch, lambda: Ludusd(**{"clips.archive_gb": 5})) == (None, [(5 * 10**9, 8 * 10**9)])


def test_senza_ludusd_nessun_filmato_si_cancella(tmp_path, monkeypatch):
    def gone():
        raise ConnectionRefusedError

    assert service(tmp_path, monkeypatch, gone) == (0, [])
