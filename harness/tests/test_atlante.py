"""Atlante automatico (M5): la page della schermata nasce dalle letture OCR dell'agente, senza LLM."""

from test_agent import BoxOcr, call, env  # noqa: F401  (env è una fixture)

from ludus.registry import Workspace

PID = "ps5/map/page/home"
LINES = ["Home", "Giochi", "Rete", "Media 12:30", "Batteria 80%"]
BOXES = [[64, 56, 180, 30], [262, 206, 110, 28], [262, 272, 60, 28], [262, 300, 60, 28], [262, 330, 60, 28]]


def test_cambio_schermata_scrive_la_page(env, tmp_path):  # noqa: F811
    _, _tr, agent = env([
        [call("observe", {"detail": 1}, 1)],
        [call("done", {"success": True, "summary": "-"}, 2)],
    ], ocr=BoxOcr(LINES, BOXES), workspace=Workspace(tmp_path / "ws"))
    agent.run("guarda")
    h, _ = agent.map.read(PID, draft=True)
    assert h["title"] == "Schermata Home" and h["screen_title"] == "Home"
    assert h["items"] == ["Giochi", "Rete"]  # orario e percentuale esclusi


def test_stessa_schermata_non_crea_versioni(env, tmp_path):  # noqa: F811
    _, _tr, agent = env([
        [call("observe", {"detail": 1}, 1)],
        [call("observe", {"detail": 1}, 2)],
        [call("done", {"success": True, "summary": "-"}, 3)],
    ], ocr=BoxOcr(LINES, BOXES), workspace=Workspace(tmp_path / "ws"))
    agent.run("guarda")
    assert agent.map._newest()[PID]["version"] == 1


def test_uscita_registrata_dopo_x(env, tmp_path):  # noqa: F811
    fake, _tr, agent = env([
        [call("act", {"lan": "DN"}, 1)],
        [call("observe", {"detail": 1}, 2)],
        [call("look", {"why": "a"}, 3)],
        [call("act", {"lan": "X", "expect": "si apre Rete"}, 4)],
        [call("done", {"success": True, "summary": "-"}, 5)],
    ], ocr=BoxOcr(LINES, BOXES), workspace=Workspace(tmp_path / "ws"))
    fake.effects = {"DN": {"effect": "focus", "frac": 0.006, "to": [198, 252, 884, 70], "from": [198, 186, 884, 68],
                           "settled": True}}
    agent.run("apri rete")
    h, _ = agent.map.read(PID, draft=True)
    assert h["exits"] == [{"item": "Rete", "to": "ps5/map/page/impostazioni"}]


def test_senza_ocr_nessuna_page_e_nessun_errore(env, tmp_path):  # noqa: F811
    _, _tr, agent = env([
        [call("observe", {"detail": 1}, 1)],
        [call("done", {"success": True, "summary": "-"}, 2)],
    ], workspace=Workspace(tmp_path / "ws"))
    agent.run("guarda")
    assert not [i for i in agent.map._newest() if "/page/" in i]
    assert "atlante" not in agent.log_path.read_text()
