"""I lettori di sessione di `bench/` (av_skew, lat_rec) davanti a file corrotti o troncati: errore, non un numero."""

import importlib.util
import json
import pathlib
import sys
import wave

import pytest

BENCH = pathlib.Path(__file__).resolve().parents[2] / "bench"


def _load(name: str):
    spec = importlib.util.spec_from_file_location(name, BENCH / f"{name}.py")
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod  # lat_rec importa av_skew
    spec.loader.exec_module(mod)
    return mod


av = _load("av_skew")
lat = _load("lat_rec")
SIZE = av.W * av.H * 3


def _jsonl(path: pathlib.Path, rows: list[dict]) -> None:
    path.write_text("".join(json.dumps(r) + "\n" for r in rows))


@pytest.fixture
def session(tmp_path: pathlib.Path) -> pathlib.Path:
    """Una pressione a 1000 ms; il frame cambia a 1100 e il suono parte a 1050."""
    d = tmp_path / "s"
    (d / "frames").mkdir(parents=True)
    (d / "frames/0.rgb").write_bytes(bytes(SIZE))
    (d / "frames/1.rgb").write_bytes(bytes([200]) * SIZE)
    _jsonl(d / "frames.jsonl", [{"t_ms": 900, "file": "frames/0.rgb"}, {"t_ms": 1100, "file": "frames/1.rgb"}])
    _jsonl(d / "inputs.jsonl", [{"t_ms": 1000, "buttons": 1}])
    blocks = [{"t_ms": 700 + 10 * i, "offset": 480 * i, "len": 480} for i in range(50)]
    _jsonl(d / "audio.jsonl", blocks)
    with wave.open(str(d / "audio.wav"), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(48000)
        w.writeframes(b"".join((b"\x10\x27" if b["t_ms"] >= 1050 else b"\0\0") * 480 for b in blocks))
    return d


def test_sana(session):
    assert av.analizza(session) == [(1000, 50, 100)]
    assert lat.analizza(session) == [100]


@pytest.mark.parametrize("name", ["frames.jsonl", "inputs.jsonl"])
@pytest.mark.parametrize("riga", ['{"t_ms":1', "[1]", "{}", '{"t_ms":-1,"file":"a","buttons":0}', '{"t_ms":"1","file":"a","buttons":0}'])
def test_indice_corrotto(session, name, riga):
    with (session / name).open("a") as f:
        f.write(riga + "\n")
    for analizza in (av.analizza, lat.analizza):
        with pytest.raises(av.SessioneCorrotta, match=name):
            analizza(session)


@pytest.mark.parametrize("size", [0, 100, SIZE - 1])
def test_frame_troncato(session, size):
    (session / "frames/1.rgb").write_bytes(bytes([200]) * size)
    for analizza in (av.analizza, lat.analizza):
        with pytest.raises(av.SessioneCorrotta, match="1.rgb"):
            analizza(session)


@pytest.mark.parametrize("assoluto", [True, False])
def test_frame_fuori_dalla_sessione(session, assoluto):
    fuori = session.parent / "fuori.rgb"
    fuori.write_bytes(bytes([200]) * SIZE)
    _jsonl(session / "frames.jsonl", [{"t_ms": 900, "file": "frames/0.rgb"},
                                      {"t_ms": 1100, "file": str(fuori) if assoluto else "../fuori.rgb"}])  # fmt: skip
    for analizza in (av.analizza, lat.analizza):
        with pytest.raises(av.SessioneCorrotta, match="esce dalla sessione"):
            analizza(session)


@pytest.mark.parametrize("keep", [0, 20, 44, 1001])
def test_wav_troncato(session, keep):
    wav = session / "audio.wav"
    wav.write_bytes(wav.read_bytes()[:keep])
    with pytest.raises(av.SessioneCorrotta, match="audio.wav"):
        av.analizza(session)


def test_indice_audio_oltre_il_wav(session):
    _jsonl(session / "audio.jsonl", [{"t_ms": 900, "offset": 10**9, "len": 480}])
    with pytest.raises(av.SessioneCorrotta, match="audio.jsonl"):
        av.analizza(session)


def test_tempi_in_disordine_si_riordinano(session):
    rows = [json.loads(x) for x in (session / "frames.jsonl").read_text().splitlines()]
    _jsonl(session / "frames.jsonl", rows[::-1])
    assert lat.analizza(session) == [100]


@pytest.mark.parametrize("end", [None, '{"inputs":1', {"frames": 3}])
def test_sessione_non_chiusa(session, end):
    (session / "meta.json").write_text('{"declares_end": true}')
    want = {"inputs": 1, "owner": 0, "events": 0, "frames": 2, "audio": 50}
    (session / "end.json").write_text(json.dumps(want))
    assert lat.analizza(session) == [100]
    if end is None:
        (session / "end.json").unlink()
    else:
        (session / "end.json").write_text(end if isinstance(end, str) else json.dumps(want | end))
    for analizza in (av.analizza, lat.analizza):
        with pytest.raises(av.SessioneCorrotta, match="end.json"):
            analizza(session)
