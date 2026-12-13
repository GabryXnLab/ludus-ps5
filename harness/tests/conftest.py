import pytest


@pytest.fixture(autouse=True)
def _workspace_isolato(tmp_path, monkeypatch):
    # L'atlante scrive nella mappa a ogni observe con OCR: i test non devono toccare ~/ludus-workspace.
    monkeypatch.setenv("LUDUS_WORKSPACE", str(tmp_path / "ws-default"))
