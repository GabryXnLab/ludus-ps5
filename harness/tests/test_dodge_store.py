"""Il tetto dei ritagli: su cartelle finte, le registrazioni non si toccano mai."""
import pytest

from ludus.dodge_store import ClipStore

T0 = 1798800000000


def store(path, cap=1000, free=10**12, **k):
    return ClipStore(path, cap=cap, free=lambda _: free, **k)


def names(s):
    return {k: [int(p.name[:13]) - T0 for p in v] for k, v in s.clips().items()}


def test_pieno_il_tetto_perde_i_vecchi_chi_ne_ha_di_piu(tmp_path):
    s = store(tmp_path / "ritagli")
    s.save("zzz", "raro", T0, "colpo", b"x" * 100)
    for i in range(1, 12):
        s.save("zzz", "comune", T0 + i, "perfetta", b"x" * 100)
    assert names(s) == {("zzz", "raro"): [0], ("zzz", "comune"): [3, 4, 5, 6, 7, 8, 9, 10, 11]}


def test_disco_quasi_pieno_non_scrive_e_non_cancella(tmp_path):
    store(tmp_path / "r").save("zzz", "a", T0, "colpo", b"x" * 900)
    assert store(tmp_path / "r", free=8 * 10**9).save("zzz", "a", T0 + 1, "colpo", b"x" * 900) is None
    assert names(store(tmp_path / "r")) == {("zzz", "a"): [0]}


def test_le_registrazioni_e_i_file_altrui_restano(tmp_path):
    rec = tmp_path / "registrazioni/zzz/vera"
    rec.mkdir(parents=True)
    (rec / f"{T0}-colpo.clip").write_bytes(b"x" * 5000)
    with pytest.raises(ValueError, match="contiene già altro"):
        store(tmp_path / "registrazioni")
    s = store(tmp_path / "r")
    (s.root / "zzz").mkdir()
    (s.root / "zzz/legata").symlink_to(rec)
    (s.root / "zzz/a").mkdir()
    (s.root / "zzz/a/note.clip").write_bytes(b"x" * 5000)
    for i in range(5):
        s.save("zzz", "a", T0 + i, "colpo", b"x" * 900)
    assert names(s) == {("zzz", "a"): [4]}
    assert (rec / f"{T0}-colpo.clip").stat().st_size == 5000 and (s.root / "zzz/a/note.clip").exists()


@pytest.mark.parametrize("enemy", ["../fuori", "", "A B"])
def test_nomi_che_uscirebbero_dalla_cartella(tmp_path, enemy):
    with pytest.raises(ValueError, match="nome non valido"):
        store(tmp_path / "r").save("zzz", enemy, T0, "colpo", b"x")
