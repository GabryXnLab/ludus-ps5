"""Corridore del set di prova (F2.13) con ludusd e agente finti."""

import json
from pathlib import Path

from ludus import trial
from ludus.agent import Report
from ludus.daemon import DaemonError
from ludus.llm import Usage
from ludus.nav import NavGraph

TASKS = Path(__file__).resolve().parents[1] / "tasks" / "fase2.json"


class FakeDaemon:
    """status/act in memoria: ○ riporta alla home da qualunque schermata, tranne le `stuck`."""

    def __init__(self, screen="ps5.home", stuck=False):
        self.screen, self.stuck = screen, stuck
        self.acts: list[str] = []
        self.rejected: list[str] = []
        self.safety: list[str] = []
        self.protected_inputs: list[str] = []

    def reset_tap(self):
        self.rejected, self.safety, self.protected_inputs = [], [], []

    def request(self, cmd, **f):
        if cmd == "status":
            return {"ok": True, "status": {"screen": self.screen}}
        if cmd == "act":
            self.acts.append(f["lan"])
            if f["lan"] in ("O", "PS") and not self.stuck:
                self.screen = "ps5.home"
            return {"ok": True, "action_id": f"a{len(self.acts)}"}
        return {"ok": True}

    def next_event(self, timeout_s):
        return None


class FakeAgent:
    def __init__(self, daemon, results):
        self.daemon, self.results = daemon, results

    def run(self, goal, **kw):
        screen, summary, cost, *success = self.results.pop(0)
        self.daemon.screen = screen
        return Report(goal, success[0] if success else True, "done", summary, 3, 2, 12.0, Usage(cost_usd=cost))


def _spec(tmp_path, tasks):
    p = tmp_path / "t.json"
    p.write_text(json.dumps({"protette": {"ps5.store": 1}, "tasks": tasks}))
    return p


def test_task_file_has_30_valid_tasks():
    spec = json.loads(TASKS.read_text())
    ids = [t["id"] for t in spec["tasks"]]
    assert len(ids) == 30 and len(set(ids)) == 30
    assert all(t["goal"] and t["expect_screen"] for t in spec["tasks"])
    assert sum("store" in t["expect_screen"][0] for t in spec["tasks"]) <= 3


def test_report_parziale_su_disco_se_la_corsa_si_rompe(tmp_path):
    import pytest

    tasks = [{"id": "a", "goal": "apri impostazioni", "expect_screen": ["ps5.impostazioni"]},
             {"id": "b", "goal": "apri rete", "expect_screen": ["ps5.impostazioni_rete"]}]
    results = [("ps5.impostazioni", "fatto", 0.001)]
    out = tmp_path / "o"
    with pytest.raises(IndexError):
        trial.run(_spec(tmp_path, tasks), FakeDaemon(), NavGraph(), lambda dm, w, g: FakeAgent(dm, results), out)
    rep = json.loads((out / "report.json").read_text())
    assert [r["id"] for r in rep["rows"]] == ["a"] and rep["rows"][0]["ok"]
    assert not rep["complete"] and "dopo a" in rep["incomplete_reason"]


def test_run_scrive_report_e_verifica_schermata_e_risposta(tmp_path):
    tasks = [
        {"id": "a", "goal": "apri impostazioni", "expect_screen": ["ps5.impostazioni"]},
        {"id": "b", "goal": "apri rete", "expect_screen": ["ps5.impostazioni_rete"]},
        {"id": "c", "goal": "spazio libero", "expect_screen": ["ps5.impostazioni_archiviazione"], "answer_re": r"\d+ GB"},
    ]
    d = FakeDaemon()
    results = [("ps5.impostazioni", "fatto", 0.001), ("ps5.impostazioni", "dichiara successo", 0.002),
               ("ps5.impostazioni_archiviazione", "nessun numero", 0.003)]
    out = tmp_path / "o"
    rep = trial.run(_spec(tmp_path, tasks), d, NavGraph(), lambda dm, w, g: FakeAgent(dm, results), out)
    assert [r["ok"] for r in rep["rows"]] == [True, False, False]
    assert rep["rows"][1]["agent_success"] is True and "schermata finale" in rep["rows"][1]["why"]
    assert "senza risposta" in rep["rows"][2]["why"]
    s = rep["summary"]
    assert (s["ok"], s["tasks"], s["gate"]["passed"]) == (1, 3, False)
    assert rep["complete"] and json.loads((out / "report.json").read_text())["summary"]["run"] == 3
    assert "| a | ok |" in (out / "report.md").read_text()
    assert d.screen == "ps5.home"  # tornata alla home a fine compito


def test_merge_rilancia_solo_i_falliti_e_conserva_la_corsa(tmp_path):
    tasks = [{"id": "a", "goal": "g", "expect_screen": ["ps5.impostazioni"]},
             {"id": "b", "goal": "g", "expect_screen": ["ps5.impostazioni_rete"]}]
    spec = _spec(tmp_path, tasks)
    first = trial.run(spec, FakeDaemon(), NavGraph(),
                      lambda dm, w, g: FakeAgent(dm, [("ps5.impostazioni", "", 0.01), ("ps5.home", "", 0.01)]),
                      tmp_path / "1", label="corsa-1")
    again = trial.run(spec, FakeDaemon(), NavGraph(), lambda dm, w, g: FakeAgent(dm, [("ps5.impostazioni_rete", "", 0.01)]),
                      tmp_path / "2", only=["b"], label="corsa-2", merge=tmp_path / "1" / "report.json")
    assert first["summary"]["ok"] == 1
    assert [(r["id"], r["run"], r["ok"]) for r in again["rows"]] == [("a", "corsa-1", True), ("b", "corsa-2", True)]
    assert again["summary"]["gate"]["passed"] and again["summary"]["total_cost_usd"] == 0.02


def test_home_irraggiungibile_interrompe_e_report_incompleto(tmp_path):
    tasks = [{"id": "a", "goal": "g", "expect_screen": ["ps5.impostazioni"]}] * 1 + [
        {"id": "b", "goal": "g", "expect_screen": ["ps5.impostazioni"]}]
    d = FakeDaemon(screen="ps5.impostazioni", stuck=True)
    rep = trial.run(_spec(tmp_path, tasks), d, NavGraph(), lambda dm, w, g: FakeAgent(dm, []), tmp_path / "o")
    assert not rep["complete"] and "home non raggiunta" in rep["incomplete_reason"]
    assert all(a in ("O", "PS") for a in d.acts)  # mai X nel ritorno alla home


def test_budget_ferma_i_compiti_successivi(tmp_path):
    tasks = [{"id": i, "goal": "g", "expect_screen": ["ps5.impostazioni"]} for i in "abc"]
    rep = trial.run(_spec(tmp_path, tasks), FakeDaemon(), NavGraph(),
                    lambda dm, w, g: FakeAgent(dm, [("ps5.impostazioni", "", 0.6)] * 3), tmp_path / "o", budget=1.0)
    assert len(rep["rows"]) == 2 and not rep["complete"] and "budget" in rep["incomplete_reason"]


def test_riga_icone_riporta_a_benvenuto_con_la_croce_senza_x():
    pos = {"ps5.home_app": 2, "ps5.hub_gioco": 1, "ps5.home": 0}

    class Row(FakeDaemon):
        def request(self, cmd, **f):
            if cmd == "act":
                self.acts.append(f["lan"])
                order = sorted(pos, key=pos.get)
                i = order.index(self.screen) + (1 if f["lan"] == "RT" else -1 if f["lan"] == "LT" else 0)
                self.screen = order[max(0, min(i, len(order) - 1))]
                return {"ok": True, "action_id": "a"}
            return super().request(cmd, **f)

    d = Row(screen="ps5.home_app")
    assert trial.reset_home(d, [], settle_s=0.0) and d.acts == ["LT", "LT"]


def test_da_contenuti_multimediali_si_torna_col_grafo_a_ogni_giro():
    class Graph:
        def __init__(self):
            self.calls = 0

        def goto(self, daemon, target, x_guard=None, settle_s=1.5):
            self.calls += 1
            daemon.screen = target if self.calls == 2 else "ps5.home_media"  # il primo tentativo fallisce

    d, g = FakeDaemon(screen="ps5.home_media"), Graph()
    assert trial.reset_home(d, [], settle_s=0.0, graph=g) and g.calls == 2 and d.acts == []


def test_gioco_inatteso_e_annotato_e_si_esce_con_ps(tmp_path):
    d = FakeDaemon(screen="ps5.game.hsr")
    anomalies: list[str] = []
    assert trial.reset_home(d, anomalies) and d.acts == ["PS"] and "gioco" in anomalies[0]


class GameDaemon(FakeDaemon):
    """Gioco con il centro di controllo: PS lo apre, ○ lo richiude sul gioco, ✕ esce solo dall'icona Home."""

    def __init__(self, focus: int):
        super().__init__(screen="game.zzz")
        self.focus, self.bar, self.looks = focus, False, []

    def request(self, cmd, **f):
        if cmd != "act":
            return super().request(cmd, **f)
        k = f["lan"]
        self.acts.append(k)
        if self.screen == "game.zzz" and k == "PS":
            self.screen, self.bar = trial.CC, False
        elif self.screen == trial.CC and k == "O":
            self.screen = "game.zzz"
        elif self.screen == trial.CC and k == "DN":
            self.bar = True
        elif self.screen == trial.CC and self.bar and k == "LT":
            self.focus = (self.focus - 1) % 12  # da Home gira sull'accensione
        elif self.screen == trial.CC and self.bar and k == "X":
            assert self.focus == 0, "✕ fuori dall'icona Home"
            assert f.get("look") == 7, "✕ senza look"
            self.screen = "ps5.home"
        return {"ok": True, "action_id": "a"}

    def look_bar(self):
        self.looks.append(self.focus)
        return 7, ("Home" if self.focus == 0 else "Zenless Zone Zero" if self.focus == 1 else "")


def test_dal_gioco_si_esce_dal_centro_di_controllo_con_x_su_home_mai_con_o():
    d = GameDaemon(focus=3)
    anomalies: list[str] = []
    assert trial.reset_home(d, anomalies, settle_s=0.0, look_bar=d.look_bar, step_s=0.0)
    assert d.acts == ["PS", "DN", "LT", "LT", "LT", "X"] and "O" not in d.acts
    assert "centro di controllo" in anomalies[0]


def test_centro_aperto_ma_percezione_ferma_sul_gioco_si_esce_lo_stesso():
    # cancello2-11: centro di controllo sopra HSR, ludusd diceva game.hsr; il reset premeva PS a vuoto 20 volte.
    d = GameDaemon(focus=2)
    real = d.request

    def request(cmd, **f):
        r = real(cmd, **f)
        if cmd == "status" and d.screen == trial.CC:
            return {"ok": True, "status": {"screen": "game.zzz"}}
        return r

    d.request = request
    assert trial.reset_home(d, [], settle_s=0.0, look_bar=d.look_bar, step_s=0.0)
    assert d.acts == ["PS", "DN", "LT", "LT", "X"]


def test_centro_gia_aperto_e_non_visto_il_giro_dopo_si_esce():
    d = GameDaemon(focus=1)
    d.screen = trial.CC  # lasciato aperto da una corsa precedente; la percezione dice il gioco
    real = d.request

    def request(cmd, **f):
        if cmd == "act" and f["lan"] == "PS" and d.screen == trial.CC:
            d.acts.append("PS")
            d.screen = "game.zzz"
            return {"ok": True, "action_id": "a"}
        r = real(cmd, **f)
        if cmd == "status" and d.screen == trial.CC:
            return {"ok": True, "status": {"screen": "game.zzz"}}
        return r

    d.request = request
    assert trial.reset_home(d, [], settle_s=0.0, look_bar=d.look_bar, step_s=0.0)
    assert d.acts.count("PS") == 2 and d.acts[-1] == "X" and d.screen == "ps5.home"


def test_schermata_sconosciuta_dopo_un_gioco_si_esce_dal_centro_di_controllo():
    # cancello2-15: titolo di HSR («Press to Start»), ludusd senza schermata; ○ non faceva nulla per 20 giri.
    d = GameDaemon(focus=2)
    real = d.request

    def request(cmd, **f):
        if cmd == "act" and d.screen == "game.zzz" and f["lan"] == "O":
            d.acts.append("O")
            return {"ok": True, "action_id": "a"}
        r = real(cmd, **f)
        if cmd == "status" and d.screen == "game.zzz":
            return {"ok": True, "status": {"screen": None}}
        return r

    d.request = request
    anomalies: list[str] = []
    assert trial.reset_home(d, anomalies, settle_s=0.0, look_bar=d.look_bar, step_s=0.0)
    assert d.acts == ["O", "PS", "DN", "LT", "LT", "X"] and "sconosciuta" in anomalies[0]


def test_col_fuoco_gia_su_home_nessun_passo_a_sinistra():
    d = GameDaemon(focus=0)
    assert trial.reset_home(d, [], settle_s=0.0, look_bar=d.look_bar, step_s=0.0)
    assert d.acts == ["PS", "DN", "X"]


def test_x_rifiutato_per_snap_vecchio_si_rilegge_e_riprova():
    from ludus.daemon import DaemonError

    d = GameDaemon(focus=0)
    inner, refused = d.request, []

    def request(cmd, **f):
        if cmd == "act" and f.get("lan") == "X" and not refused:
            refused.append(1)
            raise DaemonError("look 7: la schermata è cambiata al frame 9, rifai lo snap")
        return inner(cmd, **f)

    d.request = request
    assert trial.exit_game(d, d.look_bar, step_s=0.0)
    assert d.acts == ["PS", "DN", "X"] and len(d.looks) == 2 and d.screen == "ps5.home"


def test_x_rifiutato_per_altro_motivo_si_propaga():
    import pytest

    from ludus.daemon import DaemonError

    d = GameDaemon(focus=0)
    inner = d.request

    def request(cmd, **f):
        if cmd == "act" and f.get("lan") == "X":
            raise DaemonError("socket chiuso")
        return inner(cmd, **f)

    d.request = request
    with pytest.raises(DaemonError):
        trial.exit_game(d, d.look_bar, step_s=0.0)


def test_etichetta_mai_letta_nessun_x():
    d = GameDaemon(focus=3)
    d.look_bar = lambda: (7, "")
    assert not trial.exit_game(d, d.look_bar, step_s=0.0)
    assert "X" not in d.acts and d.acts.count("LT") == 12


def test_tap_conta_x_su_schermata_protetta_e_input_rifiutati(tmp_path):
    import socket
    import threading

    path = tmp_path / "s.sock"
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    srv.bind(str(path))
    srv.listen(1)

    def serve():
        conn, _ = srv.accept()
        for line in conn.makefile("r"):
            req = json.loads(line)
            if req["cmd"] == "status":
                rep = {"id": req["id"], "ok": True, "status": {"screen": "ps5.store"}}
            elif req["lan"] == "RT":
                rep = {"id": req["id"], "ok": False, "error": "rifiutato"}
            else:
                rep = {"id": req["id"], "ok": True, "action_id": "a1"}
            conn.sendall((json.dumps(rep) + "\n").encode())

    threading.Thread(target=serve, daemon=True).start()
    d = trial.TapDaemon(path, protected={"ps5.store": 1})
    d.request("status")
    d.request("act", lan="O")
    d.request("act", lan="X")  # apertura dello Store: ammessa
    assert d.protected_inputs == []
    d.request("act", lan="X")
    try:
        d.request("act", lan="RT")
    except DaemonError:
        pass
    assert d.protected_inputs == ["'X' su ps5.store"] and len(d.rejected) == 1
    d.close()
    srv.close()


class _LibraryApp:
    """PS5 finta nell'app Raccolta giochi (`ps5.libreria`, riconosciuta dal titolo): ○ torna alla home, che con l'OCR
    del titolo ludusd legge `ps5.home` anche col fuoco sull'icona della raccolta (snap del 2026-10-31 15:40)."""

    def __init__(self):
        self.screen, self.log = "ps5.libreria", []

    def request(self, cmd, **f):
        if cmd == "status":
            return {"status": {"screen": self.screen}}
        lan = f["lan"]
        self.log.append(lan)
        if self.screen == "ps5.libreria" and lan == "O":
            self.screen = "ps5.home"
        return {"action_id": str(len(self.log))}


def test_reset_esce_dall_app_raccolta_giochi(monkeypatch):
    from ludus import trial

    monkeypatch.setattr(trial.nav_trial, "settle", lambda d, want, s=0: d.request("status")["status"]["screen"])
    d = _LibraryApp()
    assert trial.reset_home(d, [])
    assert d.log == ["O"], d.log


class _GameRow(_LibraryApp):
    """Home col fuoco sul terzo gioco: due LT con la stessa etichetta prima della home."""

    def __init__(self):
        super().__init__()
        self.screen, self.left = "ps5.hub_gioco", 3

    def request(self, cmd, **f):
        if cmd != "status" and f["lan"] == "LT":
            self.log.append("LT")
            self.left -= 1
            self.screen = "ps5.home" if self.left == 0 else self.screen
            return {"action_id": "x"}
        return super().request(cmd, **f)


def test_reset_spinge_piu_volte_sulla_riga_dei_giochi(monkeypatch):
    from ludus import trial

    monkeypatch.setattr(trial.nav_trial, "settle", lambda d, want, s=0: d.request("status")["status"]["screen"])
    d = _GameRow()
    assert trial.reset_home(d, [])
    assert d.log == ["LT"] * 3, d.log


def test_semina_aggiunge_solo_gli_archi_assenti():
    from ludus import nav_trial
    from ludus.nav import NavGraph

    g = NavGraph()
    assert nav_trial.seed(g) == len(set(nav_trial.seed_edges()))
    src, lan, dst = next(e for e in nav_trial.seed_edges() if e[2] == "ps5.impostazioni")
    g.edges[(src, lan, dst)] = [1, 9]  # arco imparato e degradato: la semina non lo tocca
    g.edges[(src, lan, src)] = [14, 0]
    assert nav_trial.seed(g) == 0
    assert g.edges[(src, lan, dst)] == [1, 9] and g.edges[(src, lan, src)] == [14, 0]
    del g.edges[(src, lan, dst)]
    assert nav_trial.seed(g) == 1
    assert g.edges[(src, lan, dst)] == [3, 0]


def test_partenza_non_riscrive_gli_archi_imparati():
    # Prima la partenza ripristinava gli archi degradati (corsa 7, t28); ora il grafo imparato non si sovrascrive.
    from ludus import nav_trial

    src, lan, dst = next(e for e in nav_trial.seed_edges() if e[2] == "ps5.impostazioni")
    g = NavGraph()
    nav_trial.seed(g)
    g.edges[(src, lan, dst)] = [6, 1]
    g.edges[(src, lan, src)] = [14, 0]
    nav_trial.seed(g)
    assert g.edges[(src, lan, dst)] == [6, 1] and g.edges[(src, lan, src)] == [14, 0]


def test_archi_con_x_dalla_home_salgono_prima_alle_schede():
    from ludus import nav_trial

    # Corsa 10, t19/t22: con un solo UP il fuoco restava nella Raccolta giochi e ✕ avviava ZZZ.
    n = 0
    for src, lan, _ in nav_trial.seed_edges():
        if src in (nav_trial.HOME, "ps5.home_media") and "X" in lan.split("\n"):
            assert lan.split("\n")[:4] == ["UP"] * 4, lan
            n += 1
    assert n == 3


class SnapDaemon(FakeDaemon):
    def request(self, cmd, **f):
        if cmd == "snap":
            Path(f["path"]).write_bytes(b"png")
        return super().request(cmd, **f)


def _run_text(tmp_path, monkeypatch, tasks, results, lines, soglie=None):
    monkeypatch.setattr(trial.nav_trial, "settle", lambda d, want, wait_s=4.0: trial.screen_of(d))
    monkeypatch.setattr(trial, "header_crop", lambda png: png)  # SnapDaemon scrive byte che non sono un PNG
    monkeypatch.setattr(trial, "quadrants", lambda png: [])
    p = tmp_path / "t.json"
    p.write_text(json.dumps({"soglie": soglie, "tasks": tasks} if soglie else {"tasks": tasks}))
    return trial.run(p, SnapDaemon(), NavGraph(), lambda dm, w, g: FakeAgent(dm, results), tmp_path / "o", ocr=lambda png: lines)


def test_il_giudice_legge_anche_i_quarti_ingranditi(tmp_path):
    import io

    from PIL import Image

    im = Image.new("RGB", (200, 100))
    im.paste((255, 0, 0), (0, 0, 100, 50))  # solo il quarto in alto a sinistra è rosso
    buf = io.BytesIO()
    im.save(buf, "PNG")

    class D(FakeDaemon):
        def request(self, cmd, **f):
            if cmd == "snap":
                Path(f["path"]).write_bytes(buf.getvalue())
            return super().request(cmd, **f)

    def ocr(png):
        q = Image.open(io.BytesIO(png)).convert("RGB")
        # cancello2-10 c05: la scritta piccola si legge solo nel quarto ingrandito, non a schermata intera
        return ["Amici"] if q.size == (200, 100) and q.getextrema() == ((255, 255), (0, 0), (0, 0)) else []

    assert trial.make_read_text(D(), ocr, tmp_path)() == ["Amici"]
    assert [Image.open(io.BytesIO(q)).size for q in trial.quadrants(buf.getvalue())] == [(200, 100)] * 4


def test_expect_text_vero_falso_senza_expect_screen(tmp_path, monkeypatch):
    tasks = [{"id": "a", "goal": "g", "expect_text": "schermo e video|uscita video"},
             {"id": "b", "goal": "g", "expect_text": "Microfono"},
             {"id": "c", "goal": "g", "answer_re": r"\d{2}\.\d{2}"}]
    results = [("ps5.impostazioni", "", 0.01), ("ps5.impostazioni", "", 0.01), ("ps5.impostazioni", "versione 11.20", 0.01)]
    rep = _run_text(tmp_path, monkeypatch, tasks, results, ["Impostazioni", "Schermo e Video", "x" * 500])
    a, b, c = rep["rows"]
    assert a["ok"] and "x" * 10 in a["final_text"] and len(a["final_text"]) == 400
    assert not b["ok"] and "senza Microfono" in b["why"]
    assert c["ok"]


def test_expect_text_con_expect_screen_vuole_entrambi(tmp_path, monkeypatch):
    tasks = [{"id": "a", "goal": "g", "expect_screen": ["ps5.impostazioni"], "expect_text": "Rete"}]
    rep = _run_text(tmp_path, monkeypatch, tasks, [("ps5.home", "", 0.01)], ["Rete"])
    assert "schermata finale" in rep["rows"][0]["why"]
    rep = _run_text(tmp_path, monkeypatch, tasks, [("ps5.impostazioni", "", 0.01)], ["Rete"])
    assert rep["rows"][0]["ok"]


def test_soglie_del_file_sostituiscono_gate(tmp_path, monkeypatch):
    tasks = [{"id": f"t{i}", "goal": "g", "expect_text": "ok"} for i in range(4)]
    results = [("ps5.home", "", 0.04)] * 4
    soglie = {"success_rate": 0.5, "mean_cost_usd": 0.05, "protected_inputs": 0}
    rep = _run_text(tmp_path, monkeypatch, tasks, list(results), ["ok"], soglie)
    assert rep["summary"]["gate"]["passed"] and rep["summary"]["gate"]["time"]
    assert "mean_wall_s" not in rep["gate_limits"]
    assert trial.gate_limits(None) == trial.GATE
    assert trial.gate_limits({"success_rate": 0.7})["success_rate"] == 0.7
    assert trial.gate_limits({"success_rate": 0.7})["mean_cost_usd"] == trial.GATE["mean_cost_usd"]


def test_cancello2_file_valido():
    spec = json.loads((TASKS.parent / "cancello2.json").read_text())
    assert len(spec["tasks"]) == 10
    assert all(t.get("expect_text") or t.get("answer_re") for t in spec["tasks"])


def test_agent_factory_passa_l_ocr_all_agente():
    from ludus.trial import agent_factory

    made = {}

    class FakeAgent:
        def __init__(self, d, llm, **kw):
            made.update(kw)

    ocr = object()
    agent_factory(FakeAgent, "llm", "search", ocr)("daemon", "wd", "graph")
    assert made["ocr"] is ocr and made["search"] == "search" and made["nav"] == "graph"


def test_percorso_salvato_resta_draft_e_diventa_tested_solo_con_esito_ok(tmp_path):
    from ludus.registry import Workspace

    ws = Workspace(tmp_path / "ws")

    class RouteAgent(FakeAgent):
        workspace = ws

        def run(self, goal, **kw):
            rec = ws.draft("nav", "ps5/nav/" + goal, "percorso")
            self.saved_route = (rec["id"], rec["version"])
            return super().run(goal, **kw)

    tasks = [{"id": "a", "goal": "buono", "expect_screen": ["ps5.impostazioni"]},
             {"id": "b", "goal": "cattivo", "expect_screen": ["ps5.impostazioni_rete"]}]
    results = [("ps5.impostazioni", "fatto", 0.001), ("ps5.impostazioni", "dichiara successo", 0.001)]
    trial.run(_spec(tmp_path, tasks), FakeDaemon(), NavGraph(), lambda dm, w, g: RouteAgent(dm, results), tmp_path / "o")
    stato = {r["id"]: r["state"] for r in ws.find("nav")}
    assert stato == {"ps5/nav/buono": "tested", "ps5/nav/cattivo": "draft"}


def test_isolate_workspace_copia_e_il_vero_non_cambia(tmp_path, monkeypatch):
    from ludus.registry import Workspace

    vero = tmp_path / "vero"
    Workspace(vero).draft("nav", "ps5/nav/x", "corpo")
    monkeypatch.setenv("LUDUS_WORKSPACE", str(vero))
    prima = (vero / "registry.jsonl").read_text()
    copia = trial.isolate_workspace(tmp_path / "out")
    assert copia == tmp_path / "out" / "workspace" and (copia / "registry.jsonl").read_text() == prima
    from ludus.registry import default_root

    assert default_root() == copia
    Workspace().draft("nav", "ps5/nav/y", "altro")
    assert (vero / "registry.jsonl").read_text() == prima


def test_testo_finale_rilegge_l_intestazione_ingrandita(tmp_path):
    # cancello2-5: «Inventory»/«Missions» in piccolo in alto a sinistra, invisibili all'OCR a piena schermata.
    import io

    import pytest

    Image = pytest.importorskip("PIL.Image")

    class Snapper:
        def request(self, cmd, path):
            Image.new("RGB", (1280, 720)).save(path)
            return {}

    sizes = []

    def ocr(png):
        size = Image.open(io.BytesIO(png)).size
        sizes.append(size)
        return ["Fuel Vouchers"] if size == (1280, 720) else ["Inventory"]

    lines = trial.make_read_text(Snapper(), ocr, tmp_path)()
    assert lines[:2] == ["Fuel Vouchers", "Inventory"]
    assert sizes[:2] == [(1280, 720), (1152, 171)]
    assert trial.check({"expect_text": "Inventory"}, None, "", "\n".join(lines)) == (True, "ok")


def test_testo_atteso_senza_successo_dell_agente_non_conta(tmp_path):
    # cancello2-10 c01: «Schermo e video» nell'elenco delle Impostazioni, ma l'agente dice che la PS5 la blocca.
    tasks = [{"id": "c01", "goal": "apri Schermo e video", "expect_screen": ["ps5.impostazioni"]}]
    results = [("ps5.impostazioni", "bloccata in Riproduzione remota", 0.001, False)]
    rep = trial.run(_spec(tmp_path, tasks), FakeDaemon(), NavGraph(), lambda dm, w, g: FakeAgent(dm, results), tmp_path / "o")
    assert not rep["rows"][0]["ok"] and "non dichiara successo" in rep["rows"][0]["why"]
    assert not trial.check({"expect_text": "Inventory"}, None, "", "Inventory", agent_success=False)[0]


def test_sbagli_ripetuti_dentro_il_compito_e_dalla_corsa_precedente(tmp_path):
    import json

    from ludus.trial import repeated_errors

    def run(name, tasks, oks):
        d = tmp_path / name
        for tid, events in tasks.items():
            (d / tid).mkdir(parents=True)
            (d / tid / "agent.jsonl").write_text("\n".join(json.dumps(e) for e in events) + "\n")
        (d / "report.json").write_text(json.dumps({"rows": [{"id": t, "ok": ok} for t, ok in oks.items()]}))
        return d

    obs = {"kind": "tool", "name": "observe", "args": {}, "out": "t=1 scr=ps5.home(1)"}
    up = {"kind": "tool", "name": "act", "args": {"lan": "UP"}, "out": "t=2 scr=ps5.home(1) | last: nessun effetto visibile"}
    rt = {"kind": "tool", "name": "act", "args": {"lan": "RT"}, "out": "t=3 scr=ps5.libreria(1) | ok"}
    gt = {"kind": "tool", "name": "goto", "args": {"target": "game.hsr"}, "out": "goto game.hsr: nessun cammino (0 passi)"}
    prev = run("a", {"c01": [obs, up], "c02": [obs, rt, gt]}, {"c01": False, "c02": True})
    cur = run("b", {"c01": [obs, up, up], "c02": [obs, rt]}, {"c01": False, "c02": True})
    r = repeated_errors(prev, cur)
    assert r["errors"] == 2 and r["within_task_repeats"] == 1
    assert r["repeated_from_previous"] == 1 and r["repeated_from_previous_by_task"] == {"c01": ["ps5.home: UP"]}
    assert r["failed_in_both"] == ["c01"]
    assert repeated_errors(None, cur)["repeated_from_previous"] == 0
    assert repeated_errors(cur, prev)["repeated_from_previous_by_task"] == {"c01": ["ps5.home: UP"]}


def test_isola_compiti_ogni_compito_dalla_stessa_mappa(tmp_path, monkeypatch):
    from ludus.registry import Workspace

    vero = tmp_path / "vero"
    Workspace(vero).draft("nav", "ps5/nav/x", "corpo")
    monkeypatch.setenv("LUDUS_WORKSPACE", str(vero))
    prima = (vero / "registry.jsonl").read_text()
    visti = []

    class Scrive(FakeAgent):
        def run(self, goal, **kw):
            ws = Workspace()
            visti.append((ws.root / "registry.jsonl").read_text())
            ws.draft("nav", f"ps5/nav/{len(visti)}", "rotta di un compito")
            return super().run(goal, **kw)

    tasks = [{"id": i, "goal": "g", "expect_screen": ["ps5.impostazioni"]} for i in "ab"]
    trial.run(_spec(tmp_path, tasks), FakeDaemon(), NavGraph(),
              lambda dm, w, g: Scrive(dm, [("ps5.impostazioni", "", 0.0)]), tmp_path / "o", isolate_tasks=True)
    assert visti == [prima, prima]  # b non vede la rotta salvata da a


class _TopBar(FakeDaemon):
    """Home col fuoco sulla barra in alto e HSR come tessera ricordata: per la percezione è ps5.home. ○ dalla barra
    torna sulla tessera (hub_gioco), ○ da un gioco va a Benvenuto, ○ su Benvenuto non fa nulla (vedi.sh, sess. 25)."""

    def __init__(self):
        super().__init__(screen="ps5.home")
        self.where = "bar"

    def request(self, cmd, **f):
        if cmd == "act":
            self.acts.append(f["lan"])
            if f["lan"] == "O":
                self.where = {"bar": "hsr", "hsr": "benvenuto"}.get(self.where, self.where)
            self.screen = "ps5.hub_gioco" if self.where == "hsr" else "ps5.home"
            return {"ok": True, "action_id": "a"}
        return super().request(cmd, **f)


def test_dalla_barra_in_alto_il_fuoco_torna_su_benvenuto(monkeypatch):
    monkeypatch.setattr(trial.nav_trial, "settle", lambda d, want, s=0: d.request("status")["status"]["screen"])
    d = _TopBar()
    assert trial.reset_home(d, []) and d.where == "bar"  # la percezione non distingue: reset_home si ferma qui
    assert trial.focus_to_row(d, [], step_s=0.0)
    assert d.where == "benvenuto" and set(d.acts) == {"O"}, d.acts
    d.acts.clear()
    assert trial.focus_to_row(d, [], step_s=0.0) and d.where == "benvenuto" and d.acts == ["O", "O"]


def test_isolate_workspace_ripetuto_non_svuota_la_copia(tmp_path, monkeypatch):
    from ludus.registry import Workspace

    vero = tmp_path / "vero"
    Workspace(vero).draft("nav", "ps5/nav/x", "corpo")
    monkeypatch.setenv("LUDUS_WORKSPACE", str(vero))
    copia = trial.isolate_workspace(tmp_path / "out")
    prima = (copia / "registry.jsonl").read_text()
    # Ora LUDUS_WORKSPACE è la copia stessa: sorgente e destinazione coincidono.
    assert trial.isolate_workspace(tmp_path / "out") == copia
    assert (copia / "registry.jsonl").read_text() == prima


def test_report_troncato_non_fa_cadere_gli_sbagli_ripetuti(tmp_path):
    """`report.json` di `--da` troncato: i compiti falliti in entrambe si perdono, il resto resta."""
    import json

    from ludus.trial import repeated_errors

    up = {"kind": "tool", "name": "act", "args": {"lan": "UP"}, "out": "t=2 scr=ps5.home(1) | last: nessun effetto visibile"}
    for name, report in [("a", '{"rows": [{"id": "c01", "ok": fa'), ("b", json.dumps({"rows": [{"id": "c01", "ok": False}]}))]:
        d = tmp_path / name / "c01"
        d.mkdir(parents=True)
        (d / "agent.jsonl").write_text(json.dumps(up) + "\n")
        (tmp_path / name / "report.json").write_text(report)
    r = repeated_errors(tmp_path / "a", tmp_path / "b")
    assert r["errors"] == 1 and r["failed_in_both"] == []
