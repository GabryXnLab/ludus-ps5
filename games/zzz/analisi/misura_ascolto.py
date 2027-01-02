# misura_ascolto.py cartella : costo della raccolta in ludusd, con e senza, da misura-ascolto.sh (misura.log, eventi-<blocco>.jsonl).
# Soglie scritte prima di misurare: sono scelte, non misure. Il ritardo è `lat_ms`, dal segnale allo scatto in ombra: non comprende il passaggio al controller, uguale nei due bracci.
import json
import sys
from pathlib import Path

HZ = 100                    # /proc conta la CPU in centesimi
FPS_LOSS = 0.02             # quota di immagini al secondo che si può perdere
LAG_MORE = 10               # ms in più di p95
CORES = 0.5                 # CPU in più, su 4 core
MIN_FIRES = 20              # scatti per braccio: sotto, il p95 non dice niente
RULES = {"zzz_ambusher_live_cue": "suono", "zzz_cross_seen": "croce"}


def p95(xs):
    return sorted(xs)[min(len(xs) - 1, int(len(xs) * 0.95))]


def blocks(folder):
    """I blocchi del registro, ognuno coi suoi totali; ValueError se la misura non è finita o non vale."""
    out, lines = [], (Path(folder) / "misura.log").read_text().splitlines()
    for line in lines:
        w = line.split()
        if line.startswith("errore"):
            raise ValueError(line)
        if line.startswith("blocco "):
            out.append({"n": int(w[1]), "arm": w[2], "samples": [], "clips": 0, "diaries": 0, "lost": 0})
        elif line.startswith("campione "):
            out[-1]["samples"].append((int(w[1]), *(int(w[i]) for i in (3, 5, 7, 9))))
        elif line.startswith("raccolti "):
            out[-1].update(clips=int(w[1]), diaries=int(w[3]), lost=int(w[7]) if len(w) > 7 else 0)
    if "finita" not in lines or [b["arm"] for b in out] != ["senza", "con", "con", "senza"]:
        raise ValueError("misura non finita")
    for b in out:
        a, z = b["samples"][0], b["samples"][-1]
        b["s"] = (z[0] - a[0]) / 1e9
        b["frames"], b["cpu"], b["pc"] = z[1] - a[1], (z[2] - a[2]) / HZ, (z[4] - a[4]) / HZ
        b["rss"] = max(x[3] for x in b["samples"]) / 1024
        b["lags"] = {r: [] for r in RULES}
        for line in (Path(folder) / f"eventi-{b['n']}.jsonl").read_text().splitlines():
            if line.endswith("}") and (e := json.loads(line)["event"]).get("type") == "reflex.fired" and e["rule"] in RULES:
                b["lags"][e["rule"]].append(e["lat_ms"])
        if b["arm"] == "con" and not (b["clips"] and b["diaries"]):
            raise ValueError(f"blocco {b['n']}: la raccolta era accesa ma non ha scritto niente")
        if b["arm"] == "senza" and b["clips"] + b["diaries"]:
            raise ValueError(f"blocco {b['n']}: la raccolta doveva essere spenta")
    return out


def arm(bs, name):
    q = [b for b in bs if b["arm"] == name]
    s = sum(b["s"] for b in q)
    return {"fps": sum(b["frames"] for b in q) / s, "cpu": sum(b["cpu"] for b in q) / s, "pc": sum(b["pc"] for b in q) / s, "rss": max(b["rss"] for b in q),
            "lags": {r: [x for b in q for x in b["lags"][r]] for r in RULES}, "lost": sum(b["lost"] for b in q)}


def verdict(off, on):
    """Ciò che non va, e ciò che non si può dire. Due liste vuote = la raccolta non rallenta."""
    bad, unknown = [], []
    if on["fps"] < off["fps"] * (1 - FPS_LOSS):
        bad.append(f"immagini al secondo da {off['fps']:.1f} a {on['fps']:.1f}")
    if on["cpu"] - off["cpu"] > CORES:
        bad.append(f"{on['cpu'] - off['cpu']:.2f} core in più")
    for r, name in RULES.items():
        a, b = off["lags"][r], on["lags"][r]
        if min(len(a), len(b)) < MIN_FIRES:
            unknown.append(f"ritardo dal {name}: {len(a)} e {len(b)} scatti, ne servono {MIN_FIRES} per braccio")
        elif p95(b) - p95(a) > LAG_MORE:
            bad.append(f"p95 dal {name} da {p95(a):.0f} a {p95(b):.0f} ms")
    return bad, unknown


def main(folder):
    bs = blocks(folder)
    for b in bs:
        print(f"blocco {b['n']} {b['arm']:5} {b['s']:.0f} s | {b['frames'] / b['s']:.1f} img/s | ludusd {b['cpu'] / b['s']:.2f} core | ritagli {b['clips']}")
    off, on = arm(bs, "senza"), arm(bs, "con")
    for name, a in (("senza", off), ("con", on)):
        lag = " | ".join(f"{RULES[r]} p50 {sorted(x)[len(x) // 2]:.0f} p95 {p95(x):.0f} ms ({len(x)})" if x else f"{RULES[r]} nessuno scatto" for r, x in a["lags"].items())
        print(f"{name:5} | {a['fps']:.1f} img/s | ludusd {a['cpu']:.2f} core | tutto il PC {a['pc']:.2f} core | memoria {a['rss']:.0f} MB | {lag} | dati persi {a['lost']}")
    bad, unknown = verdict(off, on)
    print("RALLENTA: " + "; ".join(bad) if bad else "non rallenta" + (" per quanto si è potuto misurare" if unknown else ""))
    for u in unknown:
        print("NON MISURATO:", u)
    return 1 if bad or unknown else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
