"""Il servizio che impara: dalla cartella di passaggio di `ludusd` ai piani, senza attribuire niente a un nemico ignoto."""
import json
from pathlib import Path

import pytest
from jsonschema import Draft202012Validator

from ludus import dodge_service as ds
from ludus.dodge_diary import parse
from ludus.dodge_enemy import Bosses
from ludus.dodge_learn import AFTER_PERFECT, CUE
from ludus.dodge_store import ClipStore
from ludus.dodge_versions import EnemyPlans

GAMES = ds.load_games(Path(__file__).resolve().parents[2] / "games")
EPOCH = 1_798_800_000_000
LATER = 4_000_000_000        # s: ben dopo la scrittura dei file di prova


def digit(t):
    """Una cifra del danno che nasce e si rimpicciolisce, come la scrive `ludusd`."""
    return [{"t": t, "spots": [[100, 300, 16, 8, 128, 1.0, 149, 14, 42]]}, {"t": t + 100, "spots": [[103, 301, 9, 7, 40, 0.6, 148, 16, 42]]}]


def attack(t, hit=560):
    return [{"t": t + 100, "rule": "zzz_hear_cue", "onset": t}, *digit(t + hit)]


def battle(t, n=8):
    return [x for i in range(n) for x in attack(t + 5000 * i)]


class Folder:
    def __init__(self, tmp: Path):
        self.inbox, self.root = tmp / "passaggio", tmp / "schivate"
        self.inbox.mkdir()

    def diary(self, rows, name=None, head=True):
        text = [json.dumps({"epoch_ms": EPOCH, "v": 1})] * head + [json.dumps(r) for r in rows]
        (self.inbox / (name or f"{EPOCH + rows[0]['t']}.facts")).write_text("\n".join(text) + "\n")

    def clip(self, t, why):
        head = {"v": 1, "width": 2, "height": 2, "epoch_ms": EPOCH, "lost": 0, "t": [t], "len": [3], "why": [[t, why]]}
        (self.inbox / f"{EPOCH + t}.clip").write_bytes(json.dumps(head).encode() + b"\nabc")

    def service(self, who=ds.nobody, free=10**12):
        return ds.Service(self.inbox, self.root, GAMES, who, ClipStore(self.root / "ritagli", free=lambda _: free))

    def files(self, pattern):
        return sorted(str(p.relative_to(self.root)) for p in self.root.glob(pattern))


@pytest.fixture
def f(tmp_path):
    return Folder(tmp_path)


def test_senza_nome_la_battaglia_aspetta_e_non_insegna(f):
    f.diary(battle(10_000))
    f.clip(10_500, "hit")
    f.clip(900_000, "owner:R1")      # fuori da ogni battaglia
    s = f.service()
    assert (s.collect_clips(), s.collect_battles(LATER), s.learn(), s.waiting()) == (2, 1, {}, 1)
    assert list(f.inbox.iterdir()) == [] and not (f.root / "piani").exists()
    assert f.files("ritagli/*/*/*.clip") == [f"ritagli/ignoto/ignoto/{EPOCH + 900_000}-tasto.clip", f"ritagli/zzz/ignoto/{EPOCH + 10_500}-colpo.clip"]


def test_col_nome_impara_e_sposta_battaglia_e_ritagli(f):
    for i in range(5):
        f.diary(battle(10_000 + 200_000 * i))
        f.clip(10_500 + 200_000 * i, "rule:zzz_hear_perfect")
    s = f.service(lambda *_: "lento")
    s.collect_clips()
    assert s.collect_battles(LATER) == 5
    assert "meglio del generale" in s.learn()["zzz/lento"]
    plans = EnemyPlans.load(GAMES["zzz"], "lento", f.root / "piani/zzz/lento.json")
    assert len(plans.examples) == 40 and 180 <= plans.plan[CUE][0] <= 400
    assert s.waiting() == 0 and len(f.files("battaglie/zzz/lento/*.facts.gz")) == len(f.files("ritagli/zzz/lento/*-segnale.clip")) == 5


def test_un_giro_interrotto_non_conta_due_volte(f):
    f.diary(battle(10_000))
    s = f.service(lambda *_: "lento")
    s.collect_battles(LATER)
    p = next(f.root.glob("battaglie/zzz/ignoto/*"))
    data = p.read_bytes()
    s.learn()
    p.write_bytes(data)              # come se ci si fosse fermati fra il piano salvato e lo spostamento
    s.learn()
    assert len(EnemyPlans.load(GAMES["zzz"], "lento", f.root / "piani/zzz/lento.json").examples) == 8


def test_mentre_si_gioca_escono_solo_i_ritagli(f):
    f.diary(battle(10_000))
    f.diary(attack(60_000), "aperto.facts.part")
    f.clip(10_500, "hit")
    s = f.service()
    assert (s.collect_clips(), s.collect_battles(LATER)) == (1, 0)
    (f.inbox / "aperto.facts.part").unlink()
    newest = max(p.stat().st_mtime for p in f.inbox.iterdir())
    assert (s.collect_battles(newest + 5), s.collect_battles(newest + 60)) == (0, 1)


def test_una_battaglia_a_cavallo_di_due_diari_resta_una(f):
    rows = battle(10_000)
    f.diary(rows[:12])
    f.diary(rows[12:])
    first = f.inbox / f"{EPOCH + rows[0]['t']}.facts"
    first.write_text(first.read_text() + '{"t":10')      # il demone è caduto a metà riga
    assert f.service().collect_battles(LATER) == 1


def test_numeri_rossi_di_un_gioco_sconosciuto_non_sono_battaglie(f):
    f.diary(digit(10_000) + digit(20_000))
    s = f.service()
    assert (s.collect_battles(LATER), s.waiting(), s.problems) == (0, 0, [])


def test_disco_quasi_pieno_i_ritagli_restano_a_ludusd(f):
    f.clip(10_500, "hit")
    assert f.service(free=10**9).collect_clips() == 0 and len(list(f.inbox.iterdir())) == 1


def test_un_file_illeggibile_resta_e_si_dice(f):
    (f.inbox / f"{EPOCH}.clip").write_bytes(b'{"v":2}\n')
    (f.inbox / f"{EPOCH}.facts").write_text('{"v":2,"epoch_ms":0}\n')
    f.diary(battle(10_000))
    s = f.service()
    assert (s.collect_clips(), s.collect_battles(LATER), len(s.problems)) == (0, 1, 2)
    assert len(list(f.inbox.iterdir())) == 2


def test_regola_sospesa_vale_anche_per_le_battaglie_dopo(f):
    f.diary([*battle(10_000), {"t": 60_000, "suspended": "zzz_hear_cue"}, *battle(200_000)])
    s = f.service(lambda *_: "lento")
    assert s.collect_battles(LATER) == 2
    s.learn()
    plans = EnemyPlans.load(GAMES["zzz"], "lento", f.root / "piani/zzz/lento.json")
    assert len(plans.examples) == 8 and len(plans.battles) == 2


def test_passi_con_tasti_perfette_croce_e_perdite():
    rows = [*attack(1000, 2600), {"t": 1120, "rule": "zzz_hear_cross"}, {"t": 1150, "fact": "daemon:R1"}, {"t": 1151, "fact": "owner:L1"},
            {"t": 1500, "rule": "zzz_hear_perfect", "onset": 1330}, {"t": 9000, "rule": "zzz_hear_cross"}, {"t": 9500, "fact": "owner:R1"}]
    rows.sort(key=lambda r: r["t"])
    steps = ds.battle_steps(GAMES["zzz"], "b", parse([json.dumps(r) for r in rows]))
    assert [(s.kind, s.presses, s.at) for s in steps] == [(CUE, ((150, True),), 1000), (AFTER_PERFECT, (), 1330), (CUE, ((500, False),), 9000)]
    lost = [*rows, {"t": 9501, "lost": 2}, {"t": 9600, "fact": "owner:R1"}]
    assert len(ds.battle_steps(GAMES["zzz"], "b", parse([json.dumps(r) for r in lost]))) == 2


def test_raccolta_spenta_non_fa_niente(tmp_path):
    assert ds.main(["--config", str(tmp_path / "manca.json"), "--root", str(tmp_path / "r"), "--games", str(tmp_path)]) == 0
    assert list(tmp_path.iterdir()) == []


def test_il_capo_si_riconosce_e_i_nemici_senza_barra_aspettano(f):
    face = bytes(range(165)).hex()
    f.diary(sorted([*battle(10_000), {"t": 12_000, "face": face}, {"t": 17_000, "face": face}], key=lambda r: r["t"]))
    f.diary(battle(200_000))
    bosses = Bosses(f.root / "capi/zzz.json")
    s = f.service(lambda _g, d, _c: bosses.who(d))
    assert s.collect_battles(LATER) == 2
    assert list(s.learn()) == ["zzz/capo-1"] and s.waiting() == 1


FACE = bytes(range(165))
USE = Draft202012Validator(json.loads((Path(__file__).resolve().parents[2] / "proto/schemas/dodge_use.schema.json").read_text()))


def taught(f, battles=5):
    for i in range(battles):
        f.diary(battle(10_000 + 200_000 * i))
    s = f.service(lambda *_: "capo-1")
    s.collect_battles(LATER)
    s.learn()
    return s


def test_il_file_d_uso_ha_solo_i_piani_promossi(f):
    s = taught(f)
    s.publish("zzz", {"capo-1": FACE, "capo-2": FACE})
    use = json.loads((f.root / "uso/zzz.json").read_text())
    USE.validate(use)
    assert use["enemies"]["capo-1"]["n"] == 1 and 180 <= use["enemies"]["capo-1"]["plan"]["cue"][0] <= 400
    assert use["enemies"]["capo-2"] == {"face": FACE.hex(), "n": 0}


def test_senza_capi_nessun_file_d_uso(f):
    f.service().publish("zzz", {})
    assert not (f.root / "uso").exists()


def under_plan(t, n=1, live=True, press=None, who="daemon"):
    """Una battaglia sotto il piano, entrato ben prima del primo segnale. Senza `press` non preme nessuno."""
    rows = [{"t": t - 20_000, "plan": "capo-1", "n": n, "live": live}, *battle(t, 12)]
    rows += [{"t": t + 5000 * i + press, "fact": f"{who}:R1"} for i in range(12) if press]
    return sorted(rows, key=lambda r: r["t"])


@pytest.mark.parametrize("row, back", [
    ({"press": 900}, True),                         # il piano preme tardi: si ritira
    ({"press": 900, "live": False}, False),         # in ombra
    ({"press": 900, "n": 7}, False),                # un'altra versione
    ({"press": 900, "who": "owner"}, False),        # ha premuto il proprietario
])
def test_dal_vivo_solo_gli_attacchi_del_piano_lo_ritirano(f, row, back):
    s = taught(f)
    f.diary(under_plan(2_000_000, **row))
    s.collect_battles(LATER)
    s.learn()
    plans = EnemyPlans.load(GAMES["zzz"], "capo-1", f.root / "piani/zzz/capo-1.json")
    assert (len(plans.retired), plans.n) == ((1, 2) if back else (0, 1))
