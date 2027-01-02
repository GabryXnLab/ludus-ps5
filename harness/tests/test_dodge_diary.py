"""Il diario d'ascolto: le righe sono quelle che `crates/ludusd/src/listen.rs` scrive nei suoi test."""
import json
from pathlib import Path

import pytest

from ludus import damage_number as dn
from ludus.dodge_diary import read

LINES = [
    '{"epoch_ms":7,"v":1}',
    '{"t":40,"spots":[[100,300,16,8,128,1.0,149,14,42]]}',
    '{"t":73,"spots":[[101,300,15,8,120,0.9,149,14,42]]}',
    '{"t":140,"spots":[[103,301,9,7,40,0.6,148,16,42]]}',
    '{"t":300,"rule":"zzz_hear_perfect","onset":170}',
    '{"t":310,"rule":"zzz_hear_cross"}',
    '{"t":1000,"fact":"owner:R1"}',
    '{"t":1001,"suspended":"zzz_hear_cue"}',
    '{"t":1002,"lost":3}',
    '{"t":1003,"face":"5a00"}',
]


def test_every_line_of_the_daemon_is_read(tmp_path):
    p = tmp_path / "1.facts"
    p.write_text("\n".join(LINES) + '\n{"t":10')
    d = read(p)
    assert d.epoch_ms == 7 and d.hits() == [40]
    assert d.heard("zzz_hear_perfect") == [170] and d.heard("zzz_hear_cross") == [310]
    assert (d.facts, d.suspended, d.lost, d.faces) == ([(1000, "owner:R1")], [(1001, "zzz_hear_cue")], [(1002, 3)], [(1003, b"\x5a\0")])


@pytest.mark.parametrize("bad", ['{"t":1,"altro":2}', '{"t":1'])
def test_a_line_it_does_not_know_is_an_error(tmp_path, bad):
    p = tmp_path / "1.facts"
    p.write_text("\n".join([LINES[0], bad, LINES[1]]))
    with pytest.raises(ValueError):
        read(p)


def test_the_daemon_and_the_judge_agree_on_a_newborn_digit():
    born = json.loads((Path(__file__).parents[2] / "games/zzz/damage_number.json").read_text())["born"]
    assert tuple(born["height"]) == dn.BORN and born["settle_ms"] == dn.SETTLE and born["min_dark"] == dn.DARK_BORN
    assert tuple(born["red"]) == dn.RED and tuple(born["blue"]) == dn.BLUE
    assert tuple(born["green"]) == (dn.GREEN[0], min(dn.GREEN[1], dn.BORN_GREEN))
