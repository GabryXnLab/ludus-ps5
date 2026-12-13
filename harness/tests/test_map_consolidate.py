"""Consolidamento (M7) con trasporto finto: nessuna rete."""

import json
from datetime import UTC, datetime

import pytest

from ludus.llm import DeepSeek, cost_usd
from ludus.map import Map
from ludus.map_consolidate import MAX_COST_USD, consolidate, main
from ludus.registry import Workspace

OFFPEAK = datetime(2026, 10, 31, 12, 0, tzinfo=UTC)
L1, L2, L3 = (f"ps5/map/lesson/{n}" for n in ("attendi_caricamento", "aspetta_spinner", "usa_ps"))
R1, R2 = "ps5/map/route/apri_gioco_astro", "ps5/map/route/apri_gioco_honkai"


class Fake:
    def __init__(self, content: str, miss: int = 300, out: int = 100):
        self.content, self.bodies = content, []
        self.usage = {"prompt_cache_hit_tokens": 0, "prompt_cache_miss_tokens": miss,
                      "prompt_tokens": miss, "completion_tokens": out}

    def __call__(self, url, body, headers, timeout):
        self.bodies.append(body)
        return {"choices": [{"message": {"role": "assistant", "content": self.content},
                             "finish_reason": "stop"}], "usage": self.usage}


def llm_for(fake):
    return DeepSeek("k", transport=fake, clock=lambda: OFFPEAK)


@pytest.fixture
def mp(tmp_path):
    w = Workspace(tmp_path / "ws")
    w.init()
    m = Map(w)
    m.write({"id": L1, "kind": "lesson", "title": "Dopo X attendi il caricamento",
             "text": "Dopo aver premuto X su un gioco aspetta che lo spinner sparisca prima di muoverti"})
    m.write({"id": L2, "kind": "lesson", "title": "Aspetta lo spinner",
             "text": "Con la rotellina di caricamento visibile ogni input viene perso, attendi"})
    m.write({"id": L3, "kind": "lesson", "title": "Il tasto PS apre il centro di controllo",
             "text": "Premendo PS compaiono le icone in basso"})
    for id, game, more in ((R1, "Astro Bot", "libreria giochi acquistati"), (R2, "Honkai", "Game Base amici party")):
        m.write({"id": id, "kind": "route", "title": f"Lancia {game}", "from": "ps5/map/page/home",
                 "to": "unknown", "steps": ["Home PS5", more, f'scorri fino a "{game}"', "X", "attendi"]})
    return m


GOOD = {
    "lessons": [{"merge": [L1, L2], "title": "Con lo spinner nessun input conta",
                 "text": "Quando compare lo spinner di caricamento gli input si perdono: attendi che sparisca."}],
    "routes": [{"merge": [R1, R2], "title": "Apri un gioco dalla home",
                "steps": ["Home PS5", 'scorri fino a "<gioco>"', "X"]}],
}


def ids(m, kind):
    return sorted(i for i in m._current() if f"/map/{kind}/" in i)


def test_unisce_lezioni_e_generalizza_route(mp):
    fake = Fake(json.dumps(GOOD))
    rep = consolidate(mp, llm_for(fake))
    assert rep.before == {"lesson": 3, "route": 2} and rep.after == {"lesson": 4, "route": 3}
    assert len(rep.written) == 2 and rep.discarded == 0 and rep.cost_usd > 0
    assert len(fake.bodies) == 1
    h, body = mp.read("ps5/map/lesson/con_lo_spinner_nessun_input_conta", draft=True)
    assert L1 in h["evidence"] and L2 in h["evidence"] and L2 in body
    rid = "ps5/map/route/apri_un_gioco_dalla_home"
    h, _ = mp.read(rid, draft=True)
    assert "<gioco>" in h["steps"][1] and R1 in h["evidence"]
    cur = mp._current()
    assert cur[rid]["state"] == "draft" and cur[L1]["state"] != "retired" and cur[R1]["state"] != "retired"


def test_json_malformato_scartato(mp):
    rep = consolidate(mp, llm_for(Fake("non è json")))
    assert rep.discarded == 1 and rep.written == []
    assert len(ids(mp, "lesson")) == 3


def test_voci_invalide_scartate_senza_scrivere(mp):
    bad = {"lessons": [
        {"merge": [L1], "title": "Una sola origine", "text": "testo abbastanza lungo"},
        {"merge": [L1, "ps5/map/lesson/inventata"], "title": "Id inventato", "text": "testo abbastanza lungo"},
        {"merge": [L1, L2], "title": "x", "text": "titolo troppo corto"},
        {"merge": [L1, L3], "title": "Testo mancante"},
    ], "routes": [
        {"merge": [R1, R2], "title": "Senza segnaposto", "steps": ["Home PS5", "X"]},
        "stringa",
    ]}
    rep = consolidate(mp, llm_for(Fake(json.dumps(bad))))
    assert rep.discarded == 6 and rep.written == []
    assert len(ids(mp, "lesson")) == 3 and len(ids(mp, "route")) == 2


def test_tetto_di_costo_taglia_l_input(mp):
    fake = Fake(json.dumps({"lessons": [], "routes": []}))
    for i in range(80):
        mp.write({"id": f"ps5/map/lesson/lunga_{i}", "kind": "lesson", "title": f"Lezione lunga {i}",
                  "text": f"parola{i} " * 200})
    rep = consolidate(mp, llm_for(fake))
    sent = fake.bodies[0]["messages"][1]["content"].splitlines()
    assert 0 < len(sent) < 85
    assert fake.bodies[0]["max_tokens"] <= 600 and rep.called
    chars = sum(len(m["content"]) for m in fake.bodies[0]["messages"])
    assert cost_usd(0, chars // 3, 600, False) <= MAX_COST_USD


def test_dry_run_non_scrive(mp):
    before = list(mp.ws.registry_path.read_text().splitlines())
    rep = consolidate(mp, llm_for(Fake(json.dumps(GOOD))), dry_run=True)
    assert len(rep.written) == 2 and rep.after == {"lesson": 4, "route": 3}
    assert mp.ws.registry_path.read_text().splitlines() == before


def test_voce_troppo_simile_a_un_originale_scartata(mp):
    same = {"lessons": [{"merge": [L1, L2], "title": "Dopo X attendi il caricamento",
                         "text": mp.read(L1)[0]["text"]}], "routes": []}
    rep = consolidate(mp, llm_for(Fake(json.dumps(same))))
    assert rep.discarded == 1 and mp.read(L1, draft=True)[0]["text"] == same["lessons"][0]["text"]
    assert len(mp.ws.find("lesson")) == 3


def test_niente_da_unire_niente_chiamata(tmp_path):
    w = Workspace(tmp_path / "ws")
    w.init()
    fake = Fake("{}")
    rep = consolidate(Map(w), llm_for(fake))
    assert not rep.called and fake.bodies == []


def test_cli_senza_chiave(tmp_path, monkeypatch, capsys):
    monkeypatch.setenv("LUDUS_WORKSPACE", str(tmp_path / "ws"))
    Workspace(tmp_path / "ws").init()
    m = Map(Workspace(tmp_path / "ws"))
    for n in ("a", "b"):
        m.write({"id": f"ps5/map/lesson/l{n}", "kind": "lesson", "title": f"Lezione {n}", "text": f"testo {n} uno due"})
    monkeypatch.delenv("DEEPSEEK_API_KEY", raising=False)
    monkeypatch.setattr("ludus.llm.load_key", lambda: None)
    assert main(["--dry-run"]) == 1
    assert "DEEPSEEK_API_KEY" in capsys.readouterr().err
