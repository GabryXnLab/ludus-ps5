"""Il controllo che ogni scelta passi dalla finestra, su un repo finto."""

import json
import subprocess
import sys
from pathlib import Path

import pytest

SCRIPT = Path(__file__).resolve().parents[2] / "scripts/agent/impostazioni.py"
FILES = {
    "crates/ludus-gear/src/score.rs": "const WRONG: f64 = 0.4;\nconst NAME: &str = \"x\";\n",
    "crates/ludus-gear/src/several.rs": "impl Default for Care {\n    fn default() -> Self {\n        Self { luck: 0.25 }\n    }\n}\n",
    "crates/ludus-gear/src/upgrade.rs": "pub struct Limits {\n    pub budget: u8,\n}\n",
    "crates/ludus-tour/src/main.rs": 'match word { "--tetto" => read("limits.json"), _ => env("LUDUS_X") }\n',
    "games/uno/profile.json": '{"labels": {"lock": true}}',
}
COVERS = ["crates/ludus-gear/src/score.rs#WRONG", "crates/ludus-gear/src/several.rs#default.luck", "crates/ludus-gear/src/upgrade.rs#Limits.budget",
          "cli:--tetto", "file:limits.json", "env:LUDUS_X", "games/*/profile.json#labels.lock"]


def run(root, covers=COVERS, files=(), exceptions=(), todo=()):
    settings = {
        "crates/ludus-settings/catalog.json": json.dumps([{"id": "a", "covers": list(covers)}]),
        "crates/ludus-settings/uncovered.json": json.dumps({"exceptions": list(exceptions), "todo": list(todo)}),
    }
    for name, text in {**FILES, **settings, **dict(files)}.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    out = subprocess.run([sys.executable, SCRIPT, root], check=False, capture_output=True, text=True)
    return out.returncode, out.stdout


def test_all_declared_is_green(tmp_path):
    assert run(tmp_path)[0] == 0


@pytest.mark.parametrize("missing", COVERS)
def test_each_undeclared_choice_is_red(tmp_path, missing):
    code, out = run(tmp_path, [c for c in COVERS if c != missing])
    assert code == 1 and missing.split("#")[-1] in out


def test_a_new_choice_is_red(tmp_path):
    code, out = run(tmp_path, files={"crates/ludus-gear/src/score.rs": "const WRONG: f64 = 0.4;\npub(crate) const NEW: [f64; 2] = [1.0, 2.0];\n"})
    assert code == 1 and "score.rs#NEW" in out


def test_exceptions_need_a_reason_and_something_alive(tmp_path):
    assert "why" in run(tmp_path, exceptions=[{"id": "e", "covers": []}])[1]
    gone = {"id": "e", "why": "motivo", "covers": ["cli:--sparita"]}
    assert "non esiste più" in run(tmp_path, exceptions=[gone])[1]
    assert run(tmp_path, exceptions=[{**gone, "branch": "altro-ramo"}])[0] == 0


def test_a_setting_in_the_window_leaves_the_todo(tmp_path):
    assert "va tolta" in run(tmp_path, todo=[{"id": "a", "item": "O27", "covers": []}])[1]
