import json

from ludus.focus_accuracy import measure, verdict


def test_verdict_confronta_la_direzione_premuta():
    assert verdict("DN", 'last: act"DN" → fuoco spostato giù (zona 1,2 3×4)') == "giusto"
    assert verdict("DN\nDN", 'last: act"DN · DN" → fuoco spostato a sinistra (zona 1,2 3×4)') == "sbagliato"
    assert verdict("UP", 'last: act"UP" → la lista è scorsa sotto il fuoco (riquadro fermo)') == "giusto"
    assert verdict("RT", 'last: act"RT" → la lista è scorsa sotto il fuoco') == "sbagliato"
    assert verdict("DN", 'last: act"DN" → fuoco spostato (zona 1,2 3×4)') == "direzione_ignota"
    assert verdict("DN", 'last: act"DN" → il fuoco non si è mosso: è al bordo') == "bordo"
    assert verdict("DN UP", 'last: act"DN" → fuoco spostato giù (zona 1,2 3×4)') == "non_freccia"
    assert verdict("X", 'last: act"X" → schermata cambiata') == "non_freccia"
    assert verdict("DN DN", "LAN non valida: riga 1") == "rifiutato"


def test_measure_conta_solo_gli_act(tmp_path):
    d = tmp_path / "corsa" / "c01"
    d.mkdir(parents=True)
    rows = [
        {"kind": "tool", "name": "look", "args": {"why": "x"}, "out": "img"},
        {"kind": "tool", "name": "act", "args": None, "out": None},  # log vecchi su ludus-pc: act con args nullo
        {"kind": "tool", "name": "act", "args": {"lan": "DN"}, "out": 'last: act"DN" → fuoco spostato giù (zona 1,2 3×4)'},
        {"kind": "tool", "name": "act", "args": {"lan": "LT"}, "out": 'last: act"LT" → fuoco spostato su (zona 1,2 3×4)'},
    ]
    (d / "agent.jsonl").write_text("\n".join(json.dumps(r) for r in rows) + "\n", encoding="utf-8")
    count, wrong = measure([tmp_path])
    assert count == {"giusto": 1, "sbagliato": 1}
    assert wrong[0][1] == "LT"


def test_measure_dopo_salta_i_log_vecchi(tmp_path):
    d = tmp_path / "c01"
    d.mkdir()
    row = {"kind": "tool", "name": "act", "args": {"lan": "DN"}, "out": 'last: act"DN" → fuoco spostato giù (zona 1,2 3×4)'}
    (d / "agent.jsonl").write_text(json.dumps(row) + "\n", encoding="utf-8")
    assert measure([tmp_path], since=(d / "agent.jsonl").stat().st_mtime + 1)[0] == {}


def test_main_esce_0_solo_sopra_le_soglie_della_prova(tmp_path):
    from ludus.focus_accuracy import main

    def log(n_ok, n_ko):
        d = tmp_path / f"r{n_ok}-{n_ko}"
        d.mkdir()
        ok = {"kind": "tool", "name": "act", "args": {"lan": "DN"}, "out": 'last: act"DN" → fuoco spostato giù (zona 1,2 3×4)'}
        ko = {**ok, "out": 'last: act"DN" → fuoco spostato su (zona 1,2 3×4)'}
        (d / "agent.jsonl").write_text("".join(json.dumps(r) + "\n" for r in [ok] * n_ok + [ko] * n_ko), encoding="utf-8")
        return str(d)

    assert main([log(95, 5)]) == 0
    assert main([log(94, 6)]) == 1  # 94 % < 95 %
    assert main([log(99, 0)]) == 1  # 99 input < 100
