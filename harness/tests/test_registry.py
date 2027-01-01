"""Workspace degli artefatti: ciclo di vita, registro conforme allo schema, git (ARCHITETTURA §9)."""

import json
import subprocess
from pathlib import Path

import pytest
from jsonschema import Draft202012Validator

from ludus.registry import RegistryError, Workspace

SCHEMA = json.loads(
    (Path(__file__).resolve().parents[2] / "proto" / "schemas" / "registry.schema.json").read_text()
)
VALIDATOR = Draft202012Validator(SCHEMA, format_checker=Draft202012Validator.FORMAT_CHECKER)
PASS = {"kind": "sandbox", "result": "pass", "ref": "test", "detail": "ok"}
RULE = {
    "id": "skip_dialog", "owner": "agent", "scope": "game.astrobot", "ttl_s": 600, "max_fires": 5,
    "when": {"template": "skip_icon", "roi": [1180, 20, 90, 60], "threshold": 0.85},
    "do": "T",
}


def _check_registry(ws: Workspace) -> list[dict]:
    lines = [json.loads(x) for x in ws.registry_path.read_text().splitlines() if x.strip()]
    for rec in lines:
        VALIDATOR.validate(rec)
    return lines


def _git(ws: Workspace, *args: str) -> str:
    return subprocess.run(
        ["git", "-C", str(ws.root), *args], capture_output=True, text=True, check=True
    ).stdout.strip()


@pytest.fixture
def ws(tmp_path):
    w = Workspace(tmp_path / "workspace")
    w.init()
    return w


def test_full_cycle_five_artifacts_and_reuse(ws):
    ids = []
    for i in range(3):
        ids.append(("macro", f"ps5/macros/m{i}", "X"))
    for i in range(2):
        rule = {**RULE, "id": f"r{i}"}
        ids.append(("trigger", f"games/astrobot/triggers/r{i}", rule))
    for kind, id, body in ids:
        rec = ws.draft(kind, id, body)
        assert rec["state"] == "draft" and rec["version"] == 1
        ws.mark_tested(id, 1, PASS)
        assert ws.promote(id, 1)["state"] == "promoted"
    _check_registry(ws)

    nxt = Workspace(ws.root)
    for _, id, _ in ids:
        got = nxt.get(id)
        assert got and got["version"] == 1 and got["commit"]
        assert nxt.read_body(got)
        nxt.record_use(id, 1, ok=True)
    nxt.record_use(ids[0][1], 1, ok=False)
    rec = Workspace(ws.root).get(ids[0][1])
    assert (rec["successes"], rec["failures"]) == (1, 1)
    assert len(nxt.find(state="promoted")) == 5 and len(nxt.find(kind="macro")) == 3
    _check_registry(ws)


def test_promote_rejected_from_draft_and_after_failed_test(ws):
    ws.draft("macro", "shared/macros/a", "X")
    with pytest.raises(RegistryError):
        ws.promote("shared/macros/a", 1)
    ws.mark_tested("shared/macros/a", 1, {"kind": "sandbox", "result": "fail"})
    assert ws.find(state="draft")
    with pytest.raises(RegistryError):
        ws.promote("shared/macros/a", 1)
    _check_registry(ws)


def test_new_version_instead_of_overwrite(ws):
    ws.draft("macro", "shared/macros/a", "X")
    ws.mark_tested("shared/macros/a", 1, PASS)
    ws.promote("shared/macros/a", 1)
    v2 = ws.draft("macro", "shared/macros/a", "O")
    assert v2["version"] == 2 and v2["supersedes"] == 1
    assert (ws.root / "shared/macros/a.v1.lan").read_text().startswith("X")
    assert ws.get("shared/macros/a")["version"] == 1
    ws.mark_tested("shared/macros/a", 2, PASS)
    ws.promote("shared/macros/a", 2)
    ws.retire("shared/macros/a", 1, "superseded")
    assert ws.get("shared/macros/a")["version"] == 2
    _check_registry(ws)


def test_promotion_is_git_commit_by_ludus_agent(ws):
    ws.draft("macro", "shared/macros/a", "X")
    ws.mark_tested("shared/macros/a", 1, PASS)
    rec = ws.promote("shared/macros/a", 1)
    log = _git(ws, "log", "--format=%an|%cn|%h|%s")
    assert all(line.startswith("ludus-agent|ludus-agent|") for line in log.splitlines())
    assert f"|{rec['commit']}|promosso shared/macros/a v1" in log
    assert "shared/macros/a.v1.lan" in _git(ws, "show", "--name-only", "--format=", rec["commit"])
    assert _git(ws, "status", "--porcelain") == ""


def test_invalid_bodies_rejected(ws):
    with pytest.raises(RegistryError):
        ws.draft("macro", "shared/macros/bad", "dance wildly")
    with pytest.raises(RegistryError):
        ws.draft("trigger", "shared/triggers/bad", {"id": "x"})
    with pytest.raises(RegistryError):
        ws.draft("trigger", "shared/triggers/bad", "non json")
    assert ws.find() == []


def test_init_does_not_destroy_existing(ws):
    ws.draft("macro", "shared/macros/a", "X")
    ws.mark_tested("shared/macros/a", 1, PASS)
    ws.promote("shared/macros/a", 1)
    head, reg = _git(ws, "rev-parse", "HEAD"), ws.registry_path.read_text()
    (ws.root / "notes.txt").write_text("mio")
    Workspace(ws.root).init()
    assert _git(ws, "rev-parse", "HEAD") == head
    assert ws.registry_path.read_text() == reg and (ws.root / "notes.txt").read_text() == "mio"


def test_unreadable_registry_is_not_empty(ws):
    ws.registry_path.write_text("{non json\n")
    with pytest.raises(RegistryError):
        ws.find()
    with pytest.raises(RegistryError):
        ws.draft("macro", "shared/macros/a", "X")


SOUND = {"id": "zzz_attack_cue", "duration_ms": 600, "prefix_ms": 120, "threshold": 0.8, "bands": [300, 8000]}


def _assist(do):
    return {"id": "zzz_dodge", "owner": "owner", "assist": True, "scope": "game.zzz",
            "when": {"audio": "zzz_attack_cue"}, "do": do, "cooldown_ms": 400, "max_fires": 2000}


def test_sound_kind_is_a_validated_sidecar(ws):
    rec = ws.draft("sound", "games/zzz/sounds/zzz_attack_cue", SOUND)
    assert rec["path"] == "games/zzz/sounds/zzz_attack_cue.v1.json"
    VALIDATOR.validate(rec)
    with pytest.raises(RegistryError):
        ws.draft("sound", "games/zzz/sounds/bad", {k: v for k, v in SOUND.items() if k != "prefix_ms"})


def test_assist_rule_presses_only_buttons_and_triggers_within_a_second(ws):
    for do in ["R1", "[R1 ; +100 R2 1 200]", "R1:900", "R1:500\nR1:460"]:
        ws.draft("trigger", "games/zzz/triggers/dodge", _assist(do))
    for do in ["PS", "L 90 1 300", "R1:1200", "R1\nwait screen=x 500", "[R1 ; +900 X:200]",
               "R1:500\nR1:480"]:  # 980 ms di tasti più la pausa di 40 ms che il mixer mette fra i passi
        with pytest.raises(RegistryError):
            ws.draft("trigger", "games/zzz/triggers/bad", _assist(do))
    with pytest.raises(RegistryError):
        ws.draft("trigger", "games/zzz/triggers/bad", {**_assist("R1"), "owner": "agent", "ttl_s": 60})


def test_un_file_orfano_non_blocca_l_id(tmp_path):
    # Processo morto (o disco pieno) fra la scrittura del file e la riga del registro.
    ws = Workspace(tmp_path)
    ws.init()
    orphan = tmp_path / "ps5/macros/apri.v1.lan"
    orphan.write_text("UP\n")
    rec = ws.draft("macro", "ps5/macros/apri", "DN")
    assert rec["version"] == 2 and "supersedes" not in rec
    assert orphan.read_text() == "UP\n", "l'orfano non si sovrascrive"
    assert ws.read_body(rec) == "DN\n"


def test_una_riga_senza_a_capo_non_ingoia_la_successiva(ws):
    first = ws.draft("macro", "shared/macros/a", "X")
    ws.registry_path.write_text(ws.registry_path.read_text().removesuffix("\n"))
    second = ws.draft("macro", "shared/macros/b", "O")
    assert [r["id"] for r in _check_registry(ws)] == [first["id"], second["id"]]
    assert len(ws.find()) == 2
