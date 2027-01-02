from ludus.damage_number import Spot, hits


def digit(y, x, h, dark=0.7, g=16):
    return Spot(y, x, h, h * 5 // 9, h * 4, dark, 150, g, 36)


def film(*numbers, until=1500, g=16):
    """Un'immagine ogni 50 ms; ogni numero nasce alto 16 e dopo 100 ms è alto 9, per 800 ms."""
    return [(t, [digit(y, x, 16 if t - b < 100 else 9, g=g) for b, y, x in numbers if 0 <= t - b < 800]) for t in range(0, until, 50)]


def test_each_number_counts_once():
    assert hits(film((200, 150, 320), (550, 145, 335))) == [200, 550]


def test_digits_that_come_out_one_by_one_are_one_hit():
    assert hits(film((200, 150, 320), (300, 150, 330))) == [200]


def test_inflicted_fire_damage_is_orange():
    assert hits(film((200, 150, 320), g=85)) == []


def test_red_things_that_do_not_shrink_or_have_no_black_edge():
    assert hits([(t, [digit(150, 320, 16)]) for t in range(0, 1000, 50)]) == []
    assert hits([(t, [s._replace(dark=0.1) for s in q]) for t, q in film((200, 150, 320))]) == []


def test_number_already_born_before_the_recording_is_not_a_hit():
    assert hits([(t, [digit(150, 320, 9)]) for t in range(0, 500, 50)]) == []


def test_overlapping_orange_writing_in_the_real_battle_is_not_a_hit():
    """Macchie vere di falsi colpi (battaglia dell'1/1/2027): più basse o con più verde di una cifra appena nata."""
    for s in (Spot(160, 271, 14, 24, 100, 0.48, 167, 26, 45), Spot(113, 239, 13, 16, 100, 0.54, 129, 24, 47), Spot(145, 248, 15, 20, 100, 0.51, 155, 20, 29)):
        assert hits([(0, []), (50, [s]), (100, [s._replace(h=9)]), (150, [s._replace(h=8)])]) == []
