"""I profili dei giochi escono dai generatori: una modifica fatta solo nel JSON sparirebbe alla prima rigenerazione."""
import shutil
import subprocess
import sys
from pathlib import Path

import pytest

GAMES = Path(__file__).resolve().parents[2] / "games"


@pytest.mark.parametrize("game", sorted(p.stem.removeprefix("genera_") for p in GAMES.glob("genera_*.py")))
def test_the_profile_is_the_generated_one(game, tmp_path):
    script = tmp_path / f"genera_{game}.py"
    shutil.copy(GAMES / script.name, script)
    (tmp_path / game).mkdir()
    for data in (GAMES / game).glob("*.json"):
        shutil.copy(data, tmp_path / game)
    subprocess.run([sys.executable, str(script)], check=True, timeout=30, cwd=tmp_path)
    assert (tmp_path / game / "profile.json").read_text() == (GAMES / game / "profile.json").read_text()
