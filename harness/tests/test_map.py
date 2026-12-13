"""Mappa: scrittura/dedup/versioni, indice, ricerca FTS5, affidabilità e recheck (ARCHITETTURA §9.1)."""

import json
import subprocess
from pathlib import Path

import pytest
from jsonschema import Draft202012Validator

from ludus import map as lmap
from ludus.map import Map, MapError
from ludus.registry import Workspace

SCHEMA = json.loads(
    (Path(__file__).resolve().parents[2] / "proto" / "schemas" / "map.schema.json").read_text()
)
PASS = {"kind": "sandbox", "result": "pass"}


def page(name, title, screen, items, **kw):
    return {"id": f"ps5/map/page/{name}", "kind": "page", "title": title, "screen_title": screen,
            "items": items, **kw}


def route(name, title, steps):
    return {"id": f"ps5/map/route/{name}", "kind": "route", "title": title, "from": "any",
            "to": "ps5/map/page/home", "steps": steps}


@pytest.fixture
def mp(tmp_path):
    w = Workspace(tmp_path / "ws")
    w.init()
    return Map(w)


def promote_ok(mp, id):
    rec = mp._current()[id]
    return mp.ws.mark_tested(id, rec["version"], PASS)


def test_headers_conform_to_schema(mp):
    h = page("home", "Schermata iniziale", "Home", ["Giochi", "Media"])
    mp.write(h, "testo")
    Draft202012Validator(SCHEMA).validate(mp.read(h["id"])[0])


def test_write_dedup_and_versions(mp):
    h = page("home", "Schermata iniziale", "Home", ["Giochi", "Media"])
    r1 = mp.write(h, "nota")
    assert r1["state"] == "draft" and r1["version"] == 1
    assert mp.write(h, "nota") == r1
    assert len(mp.ws.find()) == 1
    r2 = mp.write({**h, "items": ["Giochi", "Media", "Libreria"]}, "nota")
    assert r2["version"] == 2 and r2["supersedes"] == 1
    assert mp.read(h["id"])[0]["items"][-1] == "Libreria"
    assert mp.ws.find(state="retired")[0]["version"] == 1


def test_tested_version_stays_active_while_new_is_draft(mp):
    h = page("home", "Schermata iniziale", "Home", ["Giochi", "Media"])
    id = h["id"]
    mp.write(h, "nota")
    promote_ok(mp, id)
    mp.outcome(id, True)
    r2 = mp.write({**h, "items": ["Giochi", "Media", "Libreria"]}, "nota")
    assert r2["version"] == 2 and r2["state"] == "draft"
    assert mp.read(id)[0]["items"] == ["Giochi", "Media"]
    assert mp.read(id, draft=True)[0]["items"][-1] == "Libreria"
    assert mp.index() == [f"{id} — Schermata iniziale"]
    assert mp.recall("giochi")[0][0] == id
    assert mp.ws.find(state="retired") == []
    assert mp.outcome(id, True)["version"] == 1  # contatori sulla versione attiva
    # riscrivere la stessa draft non crea versioni
    assert mp.write({**h, "items": ["Giochi", "Media", "Libreria"]}, "nota") == r2
    mp.mark_tested(id, PASS)
    assert mp.read(id)[0]["items"][-1] == "Libreria"
    assert [(r["version"], r["retired_reason"]) for r in mp.ws.find(state="retired")] == [(1, "superseded")]


def test_first_ok_outcome_promotes_draft_and_retires_previous(mp):
    h = page("home", "Schermata iniziale", "Home", ["Giochi"])
    id = h["id"]
    mp.write(h)
    promote_ok(mp, id)
    mp.write({**h, "items": ["Giochi", "Media"]})
    mp.outcome(id, True, draft=True)
    rec = mp._current()[id]
    assert rec["version"] == 2 and rec["state"] == "tested" and rec["successes"] == 1
    assert [r["version"] for r in mp.ws.find(state="retired")] == [1]
    # una draft che ne sostituisce un'altra draft ritira la vecchia
    mp.write({**h, "items": ["Giochi", "Media", "Rete"]})
    mp.write({**h, "items": ["Giochi", "Media", "Rete", "Audio"]})
    assert sorted(r["version"] for r in mp.ws.find(state="retired")) == [1, 3]
    assert mp.read(id)[0]["items"] == ["Giochi", "Media"]


def test_similar_text_under_other_id_becomes_new_version(mp):
    steps = ["aprire Impostazioni", "scegliere Risparmio energetico", "scegliere Modalità riposo"]
    mp.write(route("riposo", "Entrare in modalità riposo", steps))
    r = mp.write(route("metti_a_riposo", "Entrare in modalità riposo", [*steps[:2], "scegliere Modalità riposo ora"]))
    assert r["id"] == "ps5/map/route/riposo" and r["version"] == 2
    # voce diversa nello stesso ambito: id nuovo
    mp.write(route("rete", "Controllare la connessione", ["aprire Rete", "scegliere Stato della connessione"]))
    assert {x["id"] for x in mp._current().values()} == {"ps5/map/route/riposo", "ps5/map/route/rete"}
    # stesso testo in un altro ambito: non si fonde
    other = {**route("riposo2", "Entrare in modalità riposo", steps), "id": "shared/map/route/riposo2"}
    assert mp.write(other)["id"] == "shared/map/route/riposo2"


def test_invalid_header_rejected(mp):
    with pytest.raises(MapError):
        mp.write({"id": "ps5/map/page/x", "kind": "page", "title": "Senza campi"})
    with pytest.raises(MapError):
        mp.write({**page("x", "Titolo", "T", ["a"]), "id": "ps5/map/route/x"})
    with pytest.raises(MapError):
        mp.write({**page("x", "Titolo", "T", ["a"]), "colore": "blu"})


def test_route_exec_checked(mp):
    """K2 (DA.1): exec solo su una route; ✕ con expect; risk none|confirm; focus con via."""
    exec_ = [{"focus": "Relic", "via": "DN", "max": 12, "n": 3}, {"do": "X", "expect": {"title": "Relic"}},
             {"do": "X", "expect": {"effect": "screen"}, "risk": "confirm"}, {"read": "statistiche"}]
    ok = {**route("relic", "Aprire i relic", ["«Relic», X"]), "exec": exec_, "params": ["personaggio"],
          "source": "demo:hsr_build-2026-11-28"}
    assert mp.write(ok)["id"] == "ps5/map/route/relic"
    for bad in ([{"do": "X"}], [{"do": "DN X:200"}], [{"do": "O", "risk": "forse"}], [{"focus": "Relic"}], [{"vai": 1}]):
        with pytest.raises(MapError):
            mp.write({**route("x", "Rotta sbagliata", ["X"]), "exec": bad})
    with pytest.raises(MapError):
        mp.write({**page("x", "Titolo", "T", ["a"]), "exec": exec_})


def test_index_sorted_stable_and_only_tested(mp):
    mp.write(page("zeta", "Pagina zeta", "Zeta", ["a"]))
    mp.write(page("alfa", "Pagina alfa", "Alfa", ["b"]))
    assert mp.index() == []
    promote_ok(mp, "ps5/map/page/zeta")
    promote_ok(mp, "ps5/map/page/alfa")
    first = mp.index()
    assert first == ["ps5/map/page/alfa — Pagina alfa", "ps5/map/page/zeta — Pagina zeta"]
    assert mp.index() == first
    assert mp.index("games/x") == []


def test_recall_italian_accents(mp):
    mp.write(route("riposo", "Mettere la console a riposo", ["aprire Impostazioni", "scegliere riposo"]) | {"tags": ["modalità riposo"]})
    mp.write(page("rete", "Impostazioni di rete", "Rete", ["Stato della connessione"]))
    mp.write(page("audio", "Impostazioni audio", "Audio", ["Volume", "Uscita"]))
    for i in list(mp._current()):
        promote_ok(mp, i)
    hits = mp.recall("modalita riposo")
    assert hits[0][0] == "ps5/map/route/riposo"
    assert mp.recall("qualcosaCheNonC") == []
    assert mp.recall("   ") == []
    assert [h[0] for h in mp.recall("impostazioni", scope="ps5")] and mp.recall("riposo", scope="games/x") == []


def test_recall_draft_only_when_requested(mp):
    mp.write(page("home", "Schermata iniziale", "Home", ["Giochi"]))
    mp.write(page("altra", "Altra cosa", "Altra", ["x"]))
    assert mp.recall("giochi") == []
    assert mp.recall("giochi", include_draft=True)[0][0] == "ps5/map/page/home"


def test_reliability_reorders(mp):
    mp.write(page("a1", "Menu impostazioni vecchio", "Impostazioni", ["Rete"]))
    mp.write(page("a2", "Menu impostazioni nuovo", "Impostazioni", ["Audio", "Video", "Schermo"]))
    mp.write(page("z", "Altro", "Altro", ["x"]))
    for i in list(mp._current()):
        promote_ok(mp, i)
    before = [h[0] for h in mp.recall("menu impostazioni")]
    assert set(before) == {"ps5/map/page/a1", "ps5/map/page/a2"}
    loser = before[0]
    winner = before[1]
    mp.outcome(winner, True)
    mp.outcome(winner, True)
    mp.outcome(loser, False)
    assert mp.recall("menu impostazioni")[0][0] == winner


def test_recheck_after_two_failures_and_recovery(mp):
    mp.write(page("home", "Schermata iniziale", "Home", ["Giochi"]))
    promote_ok(mp, "ps5/map/page/home")
    id = "ps5/map/page/home"
    mp.outcome(id, False)
    assert mp.index() != []
    rec = mp.outcome(id, False)
    assert rec["fail_streak"] == 2 and rec["recheck"] is True
    assert mp.index() == [] and mp.recall("giochi") == []
    assert mp.read(id)[0]["id"] == id  # esce dall'indice ma resta leggibile
    rec = mp.outcome(id, True, ps5_version="25.06-11.00")
    assert rec["recheck"] is False and rec["fail_streak"] == 0 and rec["ps5_version"] == "25.06-11.00"
    assert "last_ok" in rec and mp.index() != []


def test_mark_all_recheck(mp):
    mp.write(page("home", "Schermata iniziale", "Home", ["Giochi"]))
    promote_ok(mp, "ps5/map/page/home")
    assert mp.mark_all_recheck() == 1
    assert mp.index() == []


def test_new_ps5_version_rechecks_all_and_ok_use_recovers(mp):
    ids = ["ps5/map/page/home", "ps5/map/page/impostazioni"]
    mp.write(page("home", "Schermata iniziale", "Home", ["Giochi"]))
    mp.write(page("impostazioni", "Menu impostazioni", "Impostazioni", ["Rete"]))
    for i in ids:
        promote_ok(mp, i)
    mp.outcome(ids[0], True, ps5_version="25.06-11.00")  # prima versione vista: nessuna invalidazione
    assert len(mp.index()) == 2
    mp.outcome(ids[0], False, ps5_version="25.08-11.20")
    assert mp.index() == [] and all(mp.read(i)[0]["id"] == i for i in ids)
    mp.outcome(ids[0], False, ps5_version="25.08-11.20")  # stessa versione: non rimarca di nuovo
    rec = mp.outcome(ids[0], True, ps5_version="25.08-11.20")
    assert rec["recheck"] is False and len(mp.index()) == 1
    mp.outcome(ids[1], True, ps5_version="25.08-11.20")
    assert len(mp.index()) == 2


def test_unreadable_file_is_error_not_empty(mp):
    h = page("home", "Schermata iniziale", "Home", ["Giochi"])
    rec = mp.write(h)
    (mp.ws.root / rec["path"]).write_text("non json\n")
    with pytest.raises(MapError):
        mp.read(h["id"])
    promote_ok(mp, h["id"])
    with pytest.raises(MapError):
        mp.index()
    (mp.ws.root / rec["path"]).unlink()
    with pytest.raises(MapError):
        mp.read(h["id"])


def test_index_rebuilt_when_missing_or_stale(mp):
    mp.write(page("home", "Schermata iniziale", "Home", ["Giochi"]))
    mp.write(page("altra", "Altra cosa", "Altra", ["x"]))
    promote_ok(mp, "ps5/map/page/home")
    mp.db_path.unlink()
    assert mp.recall("giochi")[0][0] == "ps5/map/page/home"
    # stato cambiato fuori da Map: il registry è più nuovo dell'indice
    promote_ok(mp, "ps5/map/page/altra")
    assert mp.recall("altra")[0][0] == "ps5/map/page/altra"


def test_sqlite_ignored_by_git(mp):
    mp.write(page("home", "Schermata iniziale", "Home", ["Giochi"]))
    out = subprocess.run(["git", "-C", str(mp.ws.root), "check-ignore", "map.sqlite"],
                         check=False, capture_output=True, text=True)
    assert out.returncode == 0


def test_similarity_threshold_value():
    assert 0.5 < lmap.SIMILARITY < 0.9
