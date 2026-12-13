"""Migrazione nav → mappa (M3) su un workspace finto con i percorsi reali di ludus-pc."""

import io

import pytest

from ludus.map import Map
from ludus.map_migrate import extract_facts, main, migrate
from ludus.registry import Workspace

SPAZIO = (
    "obiettivo: Leggi quanto spazio libero resta nella memoria della PS5 (Impostazioni → Archiviazione) e "
    "riportalo. Solo lettura.\nDalla home PS5: barra in alto → icona ingranaggio (Impostazioni) → X → nella "
    'lista Impostazioni scorrere in basso fino a "Memoria di archiviazione" → X → la pagina mostra in alto a '
    'destra "Dimensione: 667,2 GB" e "Spazio libero: 84,31 GB" per la Memoria di archiviazione della console.'
)
VERSIONE = (
    "obiettivo: Che versione del software di sistema ha la console? Trovala nelle Impostazioni.\n"
    'Home PS5 → Impostazioni → (elenco principale) voce "Sistema" → colonna di destra "Informazioni sulla '
    'console" → riga "Software di sistema" mostra la versione'
)
GAMEBASE = (
    "obiettivo: Apri la Game Base (amici e party).\nHome PS5 → PS (centro di controllo) → scendi alla barra "
    'icone in basso → spostati sull\'icona "Game Base" → X → si apre la Game Base sulla sezione "Amici"'
)
HONKAI = (
    "obiettivo: Honkai: Star Rail è aperto nella schermata Characters. Completa l'elenco.\n"
    "Character Details (già aperto) → strip ritratti in alto: R1 scorre al personaggio successivo."
)


@pytest.fixture
def ws(tmp_path):
    w = Workspace(tmp_path / "ws")
    w.init()
    for name, text, tested in [
        ("spazio_libero", SPAZIO, True), ("versione_sistema", VERSIONE, True),
        ("game_base", GAMEBASE, True), ("honkai", HONKAI, False),
    ]:
        rec = w.draft("nav", f"ps5/nav/{name}", text)
        if tested:
            w.mark_tested(rec["id"], rec["version"], {"kind": "live", "result": "pass"})
    return w


def live(w, kind):
    return {r["id"]: r for r in w.find(kind) if r["state"] != "retired"}


def test_migrates_four_paths(ws):
    out = io.StringIO()
    created = {r["id"].rsplit("/", 1)[-1]: r["created"] for r in ws.find("nav")}
    res = migrate(ws, out=out)
    assert res == {"routes": 4, "facts": 2, "skipped": 0, "notes": 0}
    assert live(ws, "nav") == {}
    assert all(r["state"] == "draft" for r in ws.find() if r["kind"] in ("route", "fact"))
    mp = Map(ws)
    h, _ = mp.read("ps5/map/route/spazio_libero", draft=True)
    assert h["from"] == "ps5/map/page/home" and h["to"] == "unknown"
    assert h["title"].startswith("Leggi quanto spazio libero")
    assert h["steps"][0] == "Dalla home PS5: barra in alto" and h["steps"][-1].startswith("la pagina mostra")
    assert "667" not in " ".join(h["steps"]) and "84,31" not in " ".join(h["steps"])
    f, _ = mp.read("ps5/map/fact/spazio_libero", draft=True)
    assert f["value"] == "84,31 GB" and f["read_at"] == created["spazio_libero"]
    assert mp.read("ps5/map/fact/dimensione", draft=True)[0]["value"] == "667,2 GB"
    assert mp.read("ps5/map/route/honkai", draft=True)[0]["from"] == "any"
    assert "nav letti: 4 (con un test pass: 3" in out.getvalue()
    assert "prima: nav/draft=1, nav/tested=3" in out.getvalue()
    assert "dopo:  fact/draft=2, nav/retired=4, route/draft=4" in out.getvalue()


def test_idempotent_and_dry_run(ws):
    out = io.StringIO()
    migrate(ws, dry_run=True, out=out)
    assert len(live(ws, "nav")) == 4 and not ws.find("route")
    migrate(ws, out=io.StringIO())
    snapshot = ws.registry_path.read_text()
    res = migrate(ws, out=io.StringIO())
    assert res["routes"] == 0 and ws.registry_path.read_text() == snapshot


def test_resumes_after_interruption(ws):
    # route già scritta, nav non ancora ritirato: la rilettura non duplica
    migrate(ws, out=io.StringIO())
    rec = ws.draft("nav", "ps5/nav/game_base", GAMEBASE)
    migrate(ws, out=io.StringIO())
    assert len([r for r in live(ws, "route")]) == 4
    assert live(ws, "nav") == {} and rec["version"] == 2


def test_notes_lessons_only_reported(ws):
    run = ws.root / "games" / "x"
    run.mkdir(parents=True, exist_ok=True)
    (run / "notes.md").write_text("## lezioni\n- premere X conferma\n")
    out = io.StringIO()
    assert migrate(ws, out=out)["notes"] == 1
    assert not ws.find("lesson")


def test_extract_facts_version_and_units():
    clean, facts = extract_facts('mostra la versione 11.00 e "Spazio libero: 84,31 GB"')
    assert ("Versione", "11.00") in facts and ("Spazio libero", "84,31 GB") in facts
    assert "84,31" not in clean and "11.00" not in clean


def test_main_uses_env_workspace(ws, monkeypatch, capsys):
    monkeypatch.setenv("LUDUS_WORKSPACE", str(ws.root))
    assert main(["--dry-run"]) == 0
    assert "DRY-RUN" in capsys.readouterr().out
