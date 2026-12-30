"""La guardia che apre la finestra insieme allo stream (desktop/servizi/guardia_stream.py)."""

import importlib.util
from pathlib import Path

SOURCE = Path(__file__).parents[2] / "desktop/servizi/guardia_stream.py"
spec = importlib.util.spec_from_file_location("guardia_stream", SOURCE)
guardia = importlib.util.module_from_spec(spec)
spec.loader.exec_module(guardia)


def test_apre_e_chiude_solo_quando_lo_stream_cambia():
    # (prima, adesso) -> ordine: chi ha chiuso la finestra con la X non se la vede riaprire a ogni evento.
    casi = {(None, True): "start", (False, True): "start", (True, True): None, (True, False): "stop", (None, False): None}
    assert {k: guardia.order(*k) for k in casi} == casi


def test_riconosce_i_due_chiaki_e_nient_altro():
    assert guardia.has_stream([{"class": "firefox"}, {"class": "chiaki-ng"}])
    assert guardia.has_stream([{"class": "io.github.streetpea.Chiaki4deck"}])
    assert not guardia.has_stream([{"class": "firefox"}, {}])
