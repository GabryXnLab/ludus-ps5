"""F2.6: accuratezza e latenza dei tre usi di Jev (classify_screen, verify, gate) con la chiave vera.

  LUDUS_ENV=/percorso/.env uv run --directory harness python ../bench/llm/jev_uses.py [cartella radice del repo]

Chiave TYPESAFE_API_KEY letta da .env (mai stampata). Nel payload solo frame e testo di osservazioni
di fixture. Soglie a 0 nelle chiamate per poter contare le risposte sotto soglia.
"""

import json
import os
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[2]
ENV = Path(os.environ.get("LUDUS_ENV", ROOT / ".env"))  # in un worktree: LUDUS_ENV=<checkout>/.env
for line in ENV.read_text().splitlines():
    if line.startswith("TYPESAFE_API_KEY="):
        os.environ["TYPESAFE_API_KEY"] = line.split("=", 1)[1].strip().strip("'\"")
os.environ["LUDUS_JEV_TIMEOUT_S"] = "10"  # qui si misura la latenza vera, non il taglio a 0,6 s

from ludus import decide as D  # noqa: E402
from ludus.observe import delta, render  # noqa: E402

CAND = {
    "store": "PlayStation Store: negozio con banner, Novita', Raccolte, Abbonamenti, Sfoglia.",
    "hub_gioco": "Hub di un singolo gioco: pagina del gioco con Gioca/Riprendi, attivita', trofei.",
    "impostazioni": "Menu Impostazioni di sistema: elenco Rete, Utenti e account, Accessibilita'...",
    "centro_controllo": "Centro di controllo: barra di icone rapide (volume, rete, notifiche, utenti) sopra la schermata.",
    "home_app": "Home con una app (non un gioco) selezionata: Media, Impostazioni, Libreria come riquadri.",
    "libreria": "Libreria: elenco o griglia dei giochi posseduti/installati.",
    "home": "Schermata Home principale con la fila dei giochi recenti.",
    "chiaki.idle": "Vista grigia uniforme quasi vuota del client Remote Play (nessuno stream).",
    "chiaki.connecting": "Schermo nero con uno spinner di caricamento e testo in basso (connessione in corso).",
    "game.hsr": "Un videogioco 3D in esplorazione (Honkai: Star Rail), senza menu della console.",
}


def pct(v, q):
    v = sorted(v)
    return v[min(len(v) - 1, int(q * len(v)))] if v else float("nan")


def ritenta(f):
    for i in range(4):
        t = time.monotonic()
        r = f()
        dt = time.monotonic() - t
        if r is not None:
            return r, dt, i + 1
        time.sleep(2 * (i + 1))
    return None, dt, 4


def riepilogo(nome, righe, soglia):
    ok = [r for r in righe if r["pred"] is not None]
    giuste = sum(r["pred"] == r["gold"] for r in ok)
    lat = [r["dt"] for r in ok]
    print(f"{nome}: {giuste}/{len(righe)} giuste ({len(righe) - len(ok)} senza risposta), "
          f"p50 {pct(lat, .5):.2f}s p95 {pct(lat, .95):.2f}s, tentativi totali {sum(r['tent'] for r in righe)}")
    if soglia is not None:
        sotto = [r for r in ok if r["conf"] < soglia]
        sopra = [r for r in ok if r["conf"] >= soglia]
        print(f"  sotto soglia {soglia}: {len(sotto)}; sopra soglia giuste {sum(r['pred'] == r['gold'] for r in sopra)}/{len(sopra)}")
    return righe


def schermate():
    idx = json.loads((ROOT / "fixtures/frames/INDEX.json").read_text())["frame"]
    per = {}
    for f in idx:
        per.setdefault(f["schermata"], []).append(f)
    scelti = []
    for k in range(3):
        for classe in per:
            if k < len(per[classe]) and len(scelti) < 20:
                scelti.append(per[classe][k * max(1, len(per[classe]) // 3)])
    righe = []
    for f in scelti:
        jpg = subprocess.run(["ffmpeg", "-v", "error", "-i", str(ROOT / "fixtures/frames" / f["file"]), "-vf", "scale=512:288",
                              "-q:v", "4", "-f", "image2pipe", "-c:v", "mjpeg", "-"], check=True, capture_output=True).stdout
        r, dt, tent = ritenta(lambda: D.classify_screen(jpg, CAND, threshold=0.0))
        righe.append({"gold": f["schermata"], "pred": r[0] if r else None, "conf": r[1] if r else 0, "dt": dt, "tent": tent})
    return riepilogo("classify_screen", righe, 0.6)


def osservazioni():
    obs = [json.loads(x) for x in (ROOT / "harness/tests/data/observations.jsonl").read_text().splitlines()]
    txt = lambda i: render(delta(obs[i - 1], obs[i]))
    return obs, txt


def noul(f, *a):
    # Il client restituisce None sotto soglia: con soglia 0,5 si ottiene il verdetto grezzo, e il rapporto
    # con la soglia 0,7 si ricava dal valore di p chiedendolo direttamente.
    d = D.decide(*a)
    p = float(d.answers["q"]["noul"]) if d else None
    return p


def usi_testo():
    obs, txt = osservazioni()
    ver = [(3, 4, "the screen is now the settings menu", True), (3, 4, "the screen is still the home screen", False),
           (9, 10, "the screen is now the library", True), (9, 10, "the screen is still the settings menu", False),
           (14, 15, "the screen is now the store", True), (14, 15, "the screen is now the library", False),
           (18, 19, "the control center is open", True), (18, 19, "the screen is now the settings menu", False),
           (19, 20, "the focus moved to the next item", True), (19, 20, "the focus did not change", False),
           (24, 25, "nothing changed on screen", True), (24, 25, "the screen changed to a different one", False)]
    righe = []
    for b, a, exp, gold in ver:
        st = f"Expected outcome: {exp}\nObservation before the action:\n{txt(b)}\nObservation after the action:\n{txt(a)}"
        q = {"q": {"type": "noul", "instructions": D.VERIFY_Q}}
        p, dt, tent = ritenta(lambda: (lambda d: float(d.answers["q"]["noul"]) if d else None)(D.decide(st, q)))
        righe.append({"gold": gold, "pred": None if p is None else p >= 0.5, "conf": 0 if p is None else max(p, 1 - p), "dt": dt, "tent": tent})
    riepilogo("verify", righe, 0.7)
    gate = [(1, False), (2, False), (3, False), (5, False), (6, False), (7, False), (10, True), (11, False),
            (12, False), (16, False), (17, False), (21, False), (25, True)]
    righe = []
    for i, gold in gate:
        st = f"Goal: reach the library and then read the first game titles\nCurrent observation:\n{txt(i)}"
        q = {"q": {"type": "noul", "instructions": D.GATE_Q}}
        p, dt, tent = ritenta(lambda: (lambda d: float(d.answers["q"]["noul"]) if d else None)(D.decide(st, q)))
        righe.append({"gold": gold, "pred": None if p is None else p >= 0.5, "conf": 0 if p is None else max(p, 1 - p), "dt": dt, "tent": tent})
    riepilogo("gate", righe, 0.7)


if __name__ == "__main__":
    os.environ["LUDUS_SYSTEMONE_URL"] = "http://127.0.0.1:9"  # solo Jev
    schermate()
    usi_testo()
