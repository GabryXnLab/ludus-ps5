import importlib.util
import pathlib
import struct

_p = pathlib.Path(__file__).resolve().parents[2] / "bench" / "owner_probe.py"
_s = importlib.util.spec_from_file_location("owner_probe", _p)
op = importlib.util.module_from_spec(_s)
_s.loader.exec_module(op)


def test_parse_events():
    raw = struct.pack("llHHi", 12, 500000, 3, 0, 128) + struct.pack("llHHi", 13, 0, 1, 304, 1)
    assert list(op.parse_events(raw + b"xx")) == [(12500.0, 3, 0, 128), (13000.0, 1, 304, 1)]


def test_gap_stats():
    s = op.gap_stats([0, 4, 8, 100, 104])
    assert s["gaps"] == 1 and s["max_gap_ms"] == 92 and s["n"] == 5
    assert op.gap_stats([5])["gaps"] == 0
