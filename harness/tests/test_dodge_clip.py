import json

import pytest

from ludus.dodge_clip import read

HEAD = {"v": 1, "width": 640, "height": 360, "epoch_ms": 1_700_000_000_000, "lost": 0, "t": [1000, 1050], "len": [3, 2], "why": [[1000, "owner:R1"]]}


def test_le_immagini_tornano_intere_anche_con_un_a_capo_dentro(tmp_path):
    (tmp_path / "a.clip").write_bytes(json.dumps(HEAD).encode() + b"\n" + b"a\nb" + b"cd")
    c = read(tmp_path / "a.clip")
    assert (c.images, c.times, c.why, c.size) == ([b"a\nb", b"cd"], [1000, 1050], [(1000, "owner:R1")], (640, 360))


@pytest.mark.parametrize("head, body", [(HEAD, b"abc"), (HEAD | {"v": 2}, b"abcde"), (HEAD | {"len": [5]}, b"abcde")])
def test_un_ritaglio_rotto_si_dice(tmp_path, head, body):
    (tmp_path / "a.clip").write_bytes(json.dumps(head).encode() + b"\n" + body)
    with pytest.raises(ValueError):
        read(tmp_path / "a.clip")
