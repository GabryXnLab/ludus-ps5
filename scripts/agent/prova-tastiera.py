# Prova di type_text senza LLM (MISURE §F2.10), da lanciare su ludus-pc con la tastiera della ricerca PS5 aperta:
#   cd ~/ludus-remoto/main && LUDUS_COLLAUDO=1 uv run -q --directory harness python <questo file> "zelda" "astro bot" …
# Per ogni stringa: type_text, una riga JSON con esito e tempo, poi □ ×(len+1) per svuotare il campo.
import sys, time, json
from pathlib import Path
from ludus.agent import Agent, OcrProcess
from ludus.daemon import Daemon
d = Daemon(); d.request("subscribe")
W = Path("/tmp/tt20"); W.mkdir(exist_ok=True)
a = Agent(d, None, workdir=W, ocr=OcrProcess())
n = 0
acts = []
_a = a.tool_act
def tact(l, e=None):
    out = _a(l, e)
    if l != "Q":
        r = f"ACT {l!r} zone {a.focus_zone} | " + " / ".join(x for x in out.splitlines()[:3])
        acts.append(r); print(r, flush=True)
    return out
a.tool_act = tact
ok = 0
for s in sys.argv[1:]:
    acts.clear()
    t = time.time(); out = a.tool_type_text(s); dt = time.time() - t
    print(json.dumps({"s": s, "s_time": round(dt, 1), "out": out}, ensure_ascii=False), flush=True)
    if "fermato" in out or "coincide: no" in out:  # il campo riletto diverso è un errore (sessione 35: 20/20 contate, 18 giuste)
        print("FALLITA", repr(s), "ultime mosse:", *(r[:150] for r in acts[-8:]), sep="\n  ", flush=True)
    else:
        ok += 1
    for _ in range(len(s) + 1):
        a.tool_act("Q")
    a._pump(1.0)
print(f"RIEPILOGO {ok}/{len(sys.argv) - 1} stringhe scritte; per le fallite leggi le righe FALLITA", flush=True)
