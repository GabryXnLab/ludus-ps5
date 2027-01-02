"""Casi presi dalla registrazione schivata-1798810477 (1/1/2027): istanti veri, nessun contenuto del gioco."""
from ludus.verdict import (
    ASSIST,
    HIT,
    NOT_PERFECT,
    PARRY,
    PERFECT,
    SIMPLE,
    UNDETERMINED,
    Signals,
    judge,
    real_hits,
)


def one(presses, **k):
    return [v.outcome for v in judge(presses, Signals(**{"chimes": [], **k}))]


def test_perfetta_col_suono():
    assert one([(307888, "R1")], chimes=[(308061, 0.53)], perfect_labels=[308053]) == [PERFECT]


def test_scritta_residua_senza_suono_non_conta():
    # 364,5 s: il personaggio rientra con la sua scritta vecchia; 136,3 s: la scritta era già lì.
    assert one([(136259, "R1")], perfect_labels=[136417]) == [NOT_PERFECT]


def test_due_pressioni_un_suono_solo():
    assert one([(356300, "R1"), (356932, "R1")], chimes=[(357124, 0.61)], hits=[356333]) == [HIT, PERFECT]


def test_due_perfette_di_fila():
    assert one([(113073, "R1"), (113364, "R1")], chimes=[(113304, 0.5), (113671, 0.36)]) == [PERFECT, PERFECT]


def test_suono_debole_non_e_riuscita():
    assert one([(1000, "R1")], chimes=[(1180, 0.24)]) == [UNDETERMINED]
    assert one([(1000, "R1")], chimes=[(1180, 0.24)], perfect_labels=[1300]) == [PERFECT]


def test_semplice_assist_e_schermo_cieco():
    assert one([(5000, "R1")], attacks=[4600]) == [SIMPLE]
    assert one([(311527, "L1")], assist_labels=[311668]) == [ASSIST]
    assert one([(5000, "R1")], attacks=[4600], blind=[(5200, 6000)]) == [UNDETERMINED]


def test_tasto_a_colpo_gia_arrivato():
    assert one([(270180, "R1")], hits=[270165]) == [HIT]


def test_stesso_ingresso_stesso_esito():
    s = Signals(chimes=[(1180, 0.5), (3180, 0.24)], hits=[5100])
    p = [(1000, "R1"), (3000, "R1"), (5000, "R1")]
    assert judge(p, s) == judge(list(reversed(p)), s)


def test_parata_con_lo_scontro_viola():
    s = Signals([], clashes=[1525], hits=[1600], attacks=[900])
    assert [v.outcome for v in judge([(1000, "L1")], s)] == [PARRY]
    assert [v.outcome for v in judge([(1000, "R1")], s)] == [HIT]   # lo scontro non premia una schivata


def test_l1_ripetuto_conta_una_parata_sola():
    v = judge([(1000, "L1"), (1150, "L1")], Signals([], clashes=[1525]))
    assert [x.outcome for x in v] == [PARRY, NOT_PERFECT]


def test_cambio_di_personaggio_non_e_un_colpo():
    assert real_hits([1100, 1600, 2400], [1525]) == [2400]
