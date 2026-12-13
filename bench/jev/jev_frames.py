"""F0.7: Jev (TypeSafe) `choice` sulla classe della schermata PS5; accuratezza e latenza da ludus-pc.

Solo libreria standard + magick. Chiave da ~/.config/ludus/.env (mai stampata); nel payload solo il frame.
  python3 jev_frames.py <cartella frame con INDEX.json> [solo-A] > risultati.json
Passata A: tutti i frame a 512x288; passata B: 10 frame (ogni 3) a 1280x720 originale.
Formato immagini: https://docs.typesafe.ai/images.md (header sperimentale Danger-Zone-Images).
"""

import base64
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.request
import uuid
from pathlib import Path

URL = "https://api.typesafe.ai/v1/systemone"
CRITERI = {
    "store": "PlayStation Store: negozio con banner, Novita', Raccolte, Abbonamenti, Sfoglia.",
    "hub_gioco": "Hub di un singolo gioco: pagina del gioco con Gioca/Riprendi, attivita', trofei.",
    "impostazioni": "Menu Impostazioni di sistema: elenco Rete, Utenti e account, Accessibilita'...",
    "centro_controllo": "Centro di controllo: barra di icone rapide (volume, rete, notifiche, utenti) sopra la schermata.",
    "home_app": "Home con una app (non un gioco) selezionata: Media, Impostazioni, Libreria come riquadri.",
    "libreria": "Libreria: elenco o griglia dei giochi posseduti/installati.",
    "home": "Schermata Home principale con la fila dei giochi recenti.",
}


def load_env(path: Path) -> dict:
    out = {}
    for line in path.read_text().splitlines():
        if "=" in line and not line.lstrip().startswith("#"):
            k, v = line.split("=", 1)
            out[k.strip()] = v.strip().strip("'\"")
    return out


KEY = load_env(Path(os.path.expanduser("~/.config/ludus/.env")))["TYPESAFE_API_KEY"]


def jpeg_b64(src: Path, size: str | None) -> str:
    args = ["magick", str(src)] + (["-resize", size + "!"] if size else []) + ["-quality", "85", "jpeg:-"]
    return base64.b64encode(subprocess.run(args, check=True, capture_output=True).stdout).decode()


def choice(b64: str) -> tuple:
    ref = str(uuid.uuid4()) + "-schermata"
    body = {"model": "jev-latest", "state": {"schermata": ref},
            "assets": {ref: {"type": "image", "format": "jpg", "data_base64": b64}},
            "questions": {"classe": {"type": "choice",
                                     "instructions": "Which PlayStation 5 screen is shown in `schermata`?",
                                     "criteria": CRITERI}}}
    req = urllib.request.Request(URL, data=json.dumps(body).encode(), method="POST", headers={
        "Content-Type": "application/json", "Authorization": f"Bearer {KEY}",
        "TypeSafe-Danger-Zone-Images": "true"})
    t = time.monotonic()
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return r.status, time.monotonic() - t, json.loads(r.read())
    except urllib.error.HTTPError as e:
        return e.code, time.monotonic() - t, {"error_body": e.read().decode(errors="replace")[:400]}
    except (urllib.error.URLError, TimeoutError, OSError) as e:
        return type(e).__name__, time.monotonic() - t, {"error_body": str(e)[:300]}


def choice_retry(b64: str) -> tuple:
    # 529 system_overloaded e' frequente: si riprova (max 3 volte) e si conta quanti tentativi sono serviti
    for tentativo in range(1, 5):
        code, dt, o = choice(b64)
        if code != 529:
            break
        time.sleep(2 * tentativo)
    return code, dt, o, tentativo


def main() -> int:
    d = Path(sys.argv[1])
    frames = json.loads((d / "INDEX.json").read_text())["frame"]
    res = {"n_frame": len(frames)}
    passate = [("A_512x288", "512x288", frames), ("B_1280x720", None, frames[::3])]
    if len(sys.argv) > 2 and sys.argv[2] == "solo-A":
        passate = passate[:1]
    for nome, size, sub in passate:
        righe = []
        for f in sub:
            code, dt, o, tent = choice_retry(jpeg_b64(d / f["file"], size))
            a = (o.get("answers") or {}).get("classe") or {}
            righe.append({"file": f["file"], "etichetta": f["schermata"], "code": code, "tentativi": tent, "dt": round(dt, 3),
                          "risposta": a.get("choice") or a.get("answer") or a, "confidence": a.get("confidence"),
                          "errore": o.get("error_body"), "usage": o.get("usage")})
        res[nome] = righe
        ok = sum(r["risposta"] == r["etichetta"] for r in righe)
        per_classe = {}
        for r in righe:
            c = per_classe.setdefault(r["etichetta"], [0, 0])
            c[0] += r["risposta"] == r["etichetta"]
            c[1] += 1
        print(f"{nome}: per classe {per_classe}; tentativi {sum(r['tentativi'] for r in righe)}", file=sys.stderr)
        lat = sorted(r["dt"] for r in righe if r["code"] == 200)
        if lat:
            p = lambda q: lat[min(len(lat) - 1, int(q * len(lat)))]
            print(f"{nome}: {ok}/{len(righe)} corretti, p50 {p(.5)}s p95 {p(.95)}s", file=sys.stderr)
        else:
            print(f"{nome}: nessuna risposta 200: {righe[0]['errore']}", file=sys.stderr)
    json.dump(res, sys.stdout, ensure_ascii=False, indent=1)
    return 0


if __name__ == "__main__":
    sys.exit(main())
