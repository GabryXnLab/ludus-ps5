"""F0.6: DeepSeek (deepseek-flash) sui frame PS5 ridotti a 512x288.

Solo libreria standard + magick. Legge la chiave da ~/.config/ludus/.env (mai stampata).
  python3 deepseek_frames.py <cartella frame con INDEX.json> [n_frame=20] > risultati.json
Il riepilogo va su stderr, i dati grezzi (senza chiavi) su stdout.
"""

import base64
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

BASE = "https://api.deepseek.com"
MODEL = "deepseek-flash"
CLASSI = ["store", "hub_gioco", "impostazioni", "centro_controllo", "home_app", "libreria", "home"]


def load_env(path: Path) -> dict:
    out = {}
    for line in path.read_text().splitlines():
        if "=" in line and not line.lstrip().startswith("#"):
            k, v = line.split("=", 1)
            out[k.strip()] = v.strip().strip("'\"")
    return out


KEY = load_env(Path(os.path.expanduser("~/.config/ludus/.env")))["DEEPSEEK_API_KEY"]


def post(path: str, body: dict, base: str = BASE) -> tuple:
    req = urllib.request.Request(
        base + path, data=json.dumps(body).encode(), method="POST",
        headers={"Content-Type": "application/json", "Authorization": f"Bearer {KEY}"},
    )
    t = time.monotonic()
    try:
        with urllib.request.urlopen(req, timeout=120) as r:
            return r.status, time.monotonic() - t, json.loads(r.read())
    except urllib.error.HTTPError as e:
        return e.code, time.monotonic() - t, {"error_body": e.read().decode(errors="replace")[:600]}
    except (urllib.error.URLError, TimeoutError, OSError) as e:
        return type(e).__name__, time.monotonic() - t, {"error_body": str(e)[:300]}


def ridotto(src: Path) -> str:
    jpg = subprocess.run(
        ["magick", str(src), "-resize", "512x288!", "-quality", "85", "jpeg:-"],
        check=True, capture_output=True,
    ).stdout
    return "data:image/jpeg;base64," + base64.b64encode(jpg).decode()


def img_msg(uri: str, testo: str) -> list:
    return [{"role": "user", "content": [
        {"type": "image_url", "image_url": {"url": uri}},
        {"type": "text", "text": testo},
    ]}]


def main() -> int:
    d = Path(sys.argv[1])
    n = int(sys.argv[2]) if len(sys.argv) > 2 else 20
    frames = json.loads((d / "INDEX.json").read_text())["frame"]
    scelti = [frames[i * len(frames) // n] for i in range(n)]
    res: dict = {"modello": MODEL, "n_frame_disponibili": len(frames), "n_frame_usati": n}
    domanda = ("Questo è uno screenshot della PlayStation 5. Che schermata è? Scegli UNA classe tra: "
               + ", ".join(CLASSI) + ". Rispondi solo con JSON {\"classe\": ..., \"testo\": [testi leggibili]}.")

    # 1. token con e senza immagine
    uri0 = ridotto(d / scelti[0]["file"])
    c_t, _, o_t = post("/chat/completions", {"model": MODEL, "max_tokens": 5,
                       "messages": [{"role": "user", "content": domanda}]})
    c_i, dt_i, o_i = post("/chat/completions", {"model": MODEL, "max_tokens": 5,
                          "messages": img_msg(uri0, domanda)})
    res["token"] = {"solo_testo": [c_t, o_t.get("usage")], "con_immagine": [c_i, o_i.get("usage"), o_i.get("error_body")]}
    img_ok = c_i == 200
    print(f"token testo: {c_t} {o_t.get('usage')}\ntoken con immagine: {c_i} {o_i.get('usage')} {o_i.get('error_body','')}", file=sys.stderr)

    # 2. qualita' di lettura, senza e con thinking (con thinking max_tokens deve coprire il ragionamento)
    if img_ok:
        for modo in ("disabled", "enabled"):
            righe = []
            for f in scelti:
                code, dt, o = post("/chat/completions", {"model": MODEL, "max_tokens": 4000,
                                   "thinking": {"type": modo}, "messages": img_msg(ridotto(d / f["file"]), domanda)})
                u = o.get("usage") or {}
                txt = (o.get("choices") or [{}])[0].get("message", {}).get("content", "")
                righe.append({"file": f["file"], "etichetta": f["schermata"], "code": code, "dt": round(dt, 2),
                              "risposta": txt, "prompt_tokens": u.get("prompt_tokens"),
                              "completion_tokens": u.get("completion_tokens"), "errore": o.get("error_body")})
            res["lettura_" + modo] = righe

    # 3. tool strict + thinking
    tool = {"type": "function", "function": {
        "name": "schermata", "strict": True, "description": "Registra la classe della schermata",
        "parameters": {"type": "object", "properties": {"classe": {"type": "string", "enum": CLASSI}},
                       "required": ["classe"], "additionalProperties": False}}}
    prove = {}
    for nome, base, extra in [
        ("strict_beta_thinking", BASE + "/beta", {"thinking": {"type": "enabled"}}),
        ("strict_v1_thinking", BASE, {"thinking": {"type": "enabled"}}),
        ("strict_beta_senza_thinking", BASE + "/beta", {"thinking": {"type": "disabled"}}),
    ]:
        code, dt, o = post("/chat/completions", {
            "model": MODEL, "max_tokens": 2000, "tools": [tool],
            "messages": [{"role": "user", "content": "Sto guardando il menu delle impostazioni di sistema. Registra la schermata con lo strumento."}],
            **extra}, base=base)
        msg = (o.get("choices") or [{}])[0].get("message", {})
        prove[nome] = {"code": code, "dt": round(dt, 2), "tool_calls": msg.get("tool_calls"),
                       "ha_reasoning": bool(msg.get("reasoning_content")), "errore": o.get("error_body")}
    res["tool_strict"] = prove

    # 4. cache del prefisso
    prefisso = "Regole del gioco, ripetute per allungare il prefisso. " + " ".join(
        f"Regola {i}: la schermata home della PS5 mostra i riquadri dei giochi e delle app." for i in range(400))
    cache = []
    for k in range(3):
        code, dt, o = post("/chat/completions", {"model": MODEL, "max_tokens": 5, "messages": [
            {"role": "system", "content": prefisso}, {"role": "user", "content": f"Rispondi solo: {k}"}]})
        cache.append({"code": code, "dt": round(dt, 2), "usage": o.get("usage"), "errore": o.get("error_body")})
        time.sleep(3)
    res["cache"] = cache

    json.dump(res, sys.stdout, ensure_ascii=False, indent=1)
    for k in [k for k in res if k.startswith("lettura_")]:
        ok = 0
        for r in res[k]:
            try:
                t = r["risposta"].strip()
                ok += json.loads(t[t.index("{"):t.rindex("}") + 1]).get("classe") == r["etichetta"]
            except ValueError:
                pass
        lat = sorted(r["dt"] for r in res[k])
        print(f"{k}: classe corretta {ok}/{len(res[k])}, dt p50 {lat[len(lat)//2]}s max {lat[-1]}s", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
