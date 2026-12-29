"""Strumenti dell'agente per macro e regole (F2.12): bozza → provato → promosso, riuso in sessione nuova."""

import json
from pathlib import Path

from jsonschema import Draft202012Validator
from test_agent import OFFPEAK, FakeLudusd, FakeTransport

from ludus.agent import PROMOTE_AFTER, TOOLS, Agent
from ludus.daemon import Daemon
from ludus.llm import DeepSeek
from ludus.map import Map
from ludus.registry import Workspace

SCHEMA = Path(__file__).resolve().parents[2] / "proto" / "schemas" / "registry.schema.json"
MAP_SCHEMA = SCHEMA.with_name("map.schema.json")


def make(tmp_path, ws, screen="ps5.home"):
    fake = FakeLudusd(tmp_path / "ludus.sock", screen)
    llm = DeepSeek("k", transport=FakeTransport([]), clock=lambda: OFFPEAK)
    d = Daemon(tmp_path / "ludus.sock", timeout_s=2)
    agent = Agent(d, llm, workdir=tmp_path / "w", settle_s=0.05, idle_s=0.1, workspace=ws)
    d.request("subscribe")
    agent._status()
    return fake, d, agent


def test_strumenti_esposti():
    names = {t["function"]["name"] for t in TOOLS}
    assert {"artifact_draft", "artifact_list", "macro_run", "ricorda", "leggi", "impara"} <= names
    assert not any("approve" in n for n in names)


def test_macro_con_x_rifiutata(tmp_path):
    ws = Workspace(tmp_path / "ws")
    fake, d, agent = make(tmp_path, ws)
    try:
        assert "X" in agent.tool_artifact_draft("macro", "ps5/macros/a", "UP\nX").split("rifiutata")[1]
        assert agent.tool_artifact_list() == "(nessuno)"
        assert "LAN non valida" in agent.tool_artifact_draft("macro", "ps5/macros/b", "ZZ")
    finally:
        d.close()
        fake.close()


def test_ciclo_bozza_provato_promosso_e_riuso(tmp_path):
    ws = Workspace(tmp_path / "ws")
    fake, d, agent = make(tmp_path, ws)
    try:
        assert agent.tool_artifact_draft("macro", "ps5/macros/destra", "RT") == "bozza ps5/macros/destra v1"
        assert "non esiste" in agent.tool_macro_run("nope")
        assert "provata" in agent.tool_macro_run("ps5/macros/destra")
        rec = ws.find("macro")[0]
        assert rec["state"] == "tested" and rec["tests"][0]["detail"] == "ps5.home→ps5.home"
        for _ in range(PROMOTE_AFTER - 2):
            assert "promossa" not in agent.tool_macro_run("ps5/macros/destra")
        assert "promossa" in agent.tool_macro_run("ps5/macros/destra")
        assert ws.get("ps5/macros/destra")["successes"] == PROMOTE_AFTER
        assert "ps5/macros/destra v1 macro promoted 3/0" == agent.tool_artifact_list("macro", "promoted")
        assert fake.acts == ["RT"] * PROMOTE_AFTER
    finally:
        d.close()
        fake.close()
    # sessione successiva sullo stesso workspace
    (tmp_path / "due").mkdir()
    fake2, d2, agent2 = make(tmp_path / "due", Workspace(tmp_path / "ws"))
    try:
        assert "ps5/macros/destra: RT" in agent2.system_prompt()
    finally:
        d2.close()
        fake2.close()
    lines = [json.loads(x) for x in (tmp_path / "ws" / "registry.jsonl").read_text().splitlines()]
    validator = Draft202012Validator(json.loads(SCHEMA.read_text()))
    for rec in lines:
        validator.validate(rec)


def test_uso_fallito_non_promuove(tmp_path):
    ws = Workspace(tmp_path / "ws")
    fake, d, agent = make(tmp_path, ws)
    try:
        assert "id non valido" in agent.tool_artifact_draft("macro", "m", "RT")
        agent.tool_artifact_draft("macro", "ps5/macros/m", "RT")
        assert "provata" in agent.tool_macro_run("ps5/macros/m")
        agent.workspace.record_use("ps5/macros/m", 1, False)
        for _ in range(5):
            agent.tool_macro_run("ps5/macros/m")
        assert ws.find("macro")[0]["state"] == "tested"
    finally:
        d.close()
        fake.close()


def test_percorso_riuscito_salvato_nella_mappa_e_riusato(tmp_path):
    from test_agent import call

    ws = Workspace(tmp_path / "ws")
    fake = FakeLudusd(tmp_path / "ludus.sock", "ps5.home")
    route = "home: barra in alto, ingranaggio «Impostazioni» → «Archiviazione» → riga «Spazio libero»"
    goal = "Quanto spazio libero c'è? Guardalo nelle Impostazioni"
    llm = DeepSeek("k", transport=FakeTransport([
        [call("done", {"success": True, "summary": "101 GB liberi", "route": route}, 1)]]), clock=lambda: OFFPEAK)
    d = Daemon(tmp_path / "ludus.sock", timeout_s=2)
    agent = Agent(d, llm, workdir=tmp_path / "w", settle_s=0.05, idle_s=0.1, workspace=ws)
    try:
        rep = agent.run(goal)
        assert rep.success
    finally:
        d.close()
        fake.close()
    rec = ws.find("route", "draft")[0]
    assert rec["id"] == "ps5/map/route/quanto_spazio_libero_c_e_guardalo_nelle_impostazioni"
    assert agent.saved_route == (rec["id"], rec["version"])
    mp = Map(ws)
    header, body = mp.read(rec["id"], draft=True)
    Draft202012Validator(json.loads(MAP_SCHEMA.read_text())).validate(header)
    assert header["steps"] == ["home: barra in alto, ingranaggio «Impostazioni»", "«Archiviazione»",
                               "riga «Spazio libero»"]
    assert header["from"] == "ps5/map/page/home" and header["title"] == "Quanto spazio libero c'è"
    assert "101 GB liberi" in body
    # Draft: né indice né richiamo finché il corridore non lo conferma.
    assert mp.index() == [] and mp.recall("spazio libero") == []
    ws.mark_tested(rec["id"], rec["version"], {"kind": "live", "result": "pass"})
    (tmp_path / "due").mkdir()
    fake2, d2, agent2 = make(tmp_path / "due", Workspace(tmp_path / "ws"))
    try:
        prompt = agent2.system_prompt()
        assert "Mappa (voci verificate" in prompt
        assert f"{rec['id']} — Quanto spazio libero c'è" in prompt and "Archiviazione" not in prompt
        assert "«Archiviazione» → riga «Spazio libero»" in agent2.tool_ricorda("spazio libero archiviazione")
    finally:
        d2.close()
        fake2.close()
    validator = Draft202012Validator(json.loads(SCHEMA.read_text()))
    for line in (tmp_path / "ws" / "registry.jsonl").read_text().splitlines():
        validator.validate(json.loads(line))


def test_ricorda_dell_obiettivo_nel_primo_messaggio(tmp_path):
    from test_agent import call

    ws = Workspace(tmp_path / "ws")
    mp = Map(ws)
    rec = mp.write({"id": "ps5/map/lesson/download_in_scaricamenti", "kind": "lesson",
                    "title": "Download interrotti nella pagina Scaricamenti",
                    "text": "Un download in errore si riprende da Scaricamenti, voce del centro di controllo"})
    mp.mark_tested(rec["id"], {"kind": "live", "result": "pass"})
    mp.write({"id": "ps5/map/lesson/barra_in_alto", "kind": "lesson", "title": "Barra in alto della home",
              "text": "UP dalla riga delle icone sale alle categorie"})  # draft: non deve uscire
    fake = FakeLudusd(tmp_path / "ludus.sock", "ps5.home")
    tr = FakeTransport([[call("done", {"success": False, "summary": "x"}, 1)]])
    d = Daemon(tmp_path / "ludus.sock", timeout_s=2)
    agent = Agent(d, DeepSeek("k", transport=tr, clock=lambda: OFFPEAK), workdir=tmp_path / "w", settle_s=0.05,
                  idle_s=0.1, workspace=ws)
    try:
        agent.run("riprendi il download di Wuthering Waves negli scaricamenti")
    finally:
        d.close()
        fake.close()
    system, first = (m["content"] for m in tr.bodies[0]["messages"][:2])
    assert "ps5/map/lesson/download_in_scaricamenti — Download interrotti" in system
    assert "barra_in_alto" not in system
    assert "[dalla mappa" in first and "si riprende da Scaricamenti" in first and "barra_in_alto" not in first


def test_impara_scrive_bozze_e_leggi_le_apre(tmp_path):
    ws = Workspace(tmp_path / "ws")
    fake, d, agent = make(tmp_path, ws)
    try:
        out = agent.tool_impara("lesson", "Il fuoco della barra in alto", "UP sale alla barra, DN torna alle icone")
        assert "ps5/map/lesson/il_fuoco_della_barra_in_alto v1 (draft" in out
        out = agent.tool_impara("fact", "Versione software PS5", "26.01-12.00.00")
        assert "ps5/map/fact/versione_software_ps5 v1" in out
        hsr = agent.tool_impara("lesson", "Squadre nel menu Formazione", "Formazione si apre con ESC",
                                scope="games/hsr")
        assert "games/hsr/map/lesson/squadre_nel_menu_formazione" in hsr
        assert "rifiutata" in agent.tool_impara("lesson", "x", "regola", scope="altro")
        assert "rifiutata" in agent.tool_impara("fact", "Senza valore", "")
        # Bozze: fuori dall'indice; le lezioni escono in ricorda marcate come bozza (cancello2-6).
        assert "[bozza, non verificata" in agent.tool_ricorda("barra in alto")
        assert "UP sale alla barra" in agent.tool_leggi("ps5/map/lesson/il_fuoco_della_barra_in_alto")
        assert "non letta" in agent.tool_leggi("ps5/map/lesson/inesistente")
        fact, _ = Map(ws).read("ps5/map/fact/versione_software_ps5", draft=True)
        assert fact["value"] == "26.01-12.00.00" and fact["read_at"].startswith("20")
        Map(ws).mark_tested("ps5/map/lesson/il_fuoco_della_barra_in_alto", {"kind": "live", "result": "pass"})
        assert "UP sale alla barra" in agent.tool_ricorda("barra in alto")
        # Regola 1: una mappa illeggibile non risponde «vuota».
        (ws.root / "registry.jsonl").write_text("non json\n")
        assert "illeggibile" in agent.tool_ricorda("barra in alto")
    finally:
        d.close()
        fake.close()


def test_ricorda_senza_ricerche_suggerisce_web_search(tmp_path):
    # cancello2-6 c05: «ricorda» senza la voce giusta, poi 25 turni a esplorare la home senza cercare.
    ws = Workspace(tmp_path / "ws")
    fake, d, agent = make(tmp_path, ws)
    try:
        agent.tool_impara("lesson", "Barra in alto", "UP sale alla barra")
        assert "web_search" not in agent.tool_ricorda("game base")  # senza ricerca configurata
        agent.search = object()
        assert "web_search" in agent.tool_ricorda("game base")
        agent.searches = 1
        assert "web_search" not in agent.tool_ricorda("game base")
    finally:
        d.close()
        fake.close()


def test_lezione_dal_fallimento_torna_come_bozza_e_si_conferma(tmp_path):
    # cancello2-4…6: c05 e c08 falliti 3 volte su 3 nello stesso modo, nessuna lezione dai fallimenti.
    from test_agent import call

    ws = Workspace(tmp_path / "ws")
    lesson = "Nella home la Game Base non è fra le icone: sta nel centro di controllo"
    goal = "Apri la Game Base (amici e party)."
    fake = FakeLudusd(tmp_path / "ludus.sock", "ps5.home")
    tr = FakeTransport([[call("act", {"lan": "RT"}, 1)],
                        [call("done", {"success": False, "summary": "non trovata", "lesson": lesson}, 2)]])
    d = Daemon(tmp_path / "ludus.sock", timeout_s=2)
    agent = Agent(d, DeepSeek("k", transport=tr, clock=lambda: OFFPEAK), workdir=tmp_path / "w", settle_s=0.05,
                  idle_s=0.1, workspace=ws)
    try:
        rep = agent.run(goal, max_turns=1)  # limite scaduto: la lezione arriva dal rapporto parziale
    finally:
        d.close()
        fake.close()
    assert rep.reason == "turns" and agent.failure_lesson is not None
    lid = agent.failure_lesson[0]
    assert lid.startswith("ps5/map/lesson/evita_apri_la_game_base") and Map(ws).state(lid) == "draft"

    (tmp_path / "due").mkdir()
    fake2 = FakeLudusd(tmp_path / "due" / "ludus.sock", "ps5.home")
    tr2 = FakeTransport([[call("done", {"success": True, "summary": "aperta"}, 1)]])
    d2 = Daemon(tmp_path / "due" / "ludus.sock", timeout_s=2)
    agent2 = Agent(d2, DeepSeek("k", transport=tr2, clock=lambda: OFFPEAK), workdir=tmp_path / "w2", settle_s=0.05,
                   idle_s=0.1, workspace=ws)
    try:
        agent2.run("Apri la Game Base e guarda la lista degli amici")
    finally:
        d2.close()
        fake2.close()
    first = tr2.bodies[0]["messages"][1]["content"]
    assert "[bozza, non verificata" in first and "centro di controllo" in first
    assert agent2.recalled_drafts == {lid}
    Map(ws).outcome(lid, True, draft=True)  # quello che fa il corridore dopo un compito riuscito
    assert Map(ws).state(lid) == "tested"


def test_bozze_di_route_restano_fuori_dal_richiamo(tmp_path):
    ws = Workspace(tmp_path / "ws")
    mp = Map(ws)
    mp.write({"id": "ps5/map/route/apri_game_base", "kind": "route", "title": "Apri la Game Base",
              "from": "ps5/map/page/home", "to": "ps5/map/page/game_base", "steps": ["centro di controllo", "Game Base"]})
    mp.write({"id": "ps5/map/lesson/game_base", "kind": "lesson", "title": "Game Base", "text": "sta nel centro"})
    assert [i for i, _, _ in mp.recall("game base", include_draft=("lesson",))] == ["ps5/map/lesson/game_base"]


def test_una_pagina_letta_vuota_non_fa_perdere_le_altre(tmp_path):
    ws = Workspace(tmp_path / "ws")
    fake, d, agent = make(tmp_path, ws)
    try:
        header = {"id": "games/hsr/map/route/build"}
        ids = agent._walk_facts(header, {"vuota": [], "relic": ["SPD 25"]})
        assert ids == ["games/hsr/map/fact/build_relic"]
    finally:
        d.close()
        fake.close()
