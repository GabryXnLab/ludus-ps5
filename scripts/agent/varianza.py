# uso (su ludus-pc): python3 varianza.py <corsa>,<corsa>,… — per ogni compito, primo turno in cui le richieste a DeepSeek
# differiscono (impronta «req» del log) e, a richiesta identica, se la risposta cambia (MISURE §Varianza).
import json, sys, os, re, itertools
base = os.path.expanduser("~/.cache/ludus-trial")
runs = sys.argv[1].split(",")
FREE = ("why", "expect", "summary", "note", "route")
def turns(run, task):
    p = f"{base}/{run}/{task}/agent.jsonl"
    if not os.path.exists(p): return None, None
    out, ok = [], None
    for l in open(p):
        e = json.loads(l)
        if e["kind"] == "llm": out.append({"req": e.get("req"), "calls": [], "outs": []})
        elif e["kind"] == "tool" and out:
            out[-1]["calls"].append(e["name"] + json.dumps({k: v for k, v in e["args"].items() if k not in FREE}, sort_keys=True, ensure_ascii=False))
            out[-1]["outs"].append(re.sub(r"t=[\d.]+ ?", "", e["out"]))
        if "success" in e: ok = e["success"]
    return out, ok
tasks = sorted({t for r in runs for t in os.listdir(f"{base}/{r}") if re.fullmatch(r"[ct]\d\d", t)})
same_req = same_req_diff_resp = 0
for t in tasks:
    d = {r: turns(r, t) for r in runs}
    d = {r: x for r, x in d.items() if x[0]}
    print(f"== {t}: " + " ".join(f"{r}={'ok' if x[1] else 'KO'}/{len(x[0])}" for r, x in d.items()))
    for (ra, (a, _)), (rb, (b, _)) in itertools.combinations(d.items(), 2):
        i = 0
        while i < min(len(a), len(b)) and a[i]["req"] == b[i]["req"]:
            same_req += 1
            if a[i]["calls"] != b[i]["calls"]:
                same_req_diff_resp += 1
                print(f"  {ra} vs {rb}: turno {i+1} STESSA RICHIESTA, risposta diversa: {a[i]['calls'][:1]} || {b[i]['calls'][:1]}")
                break
            i += 1
        else:
            if i < min(len(a), len(b)):
                pa, pb = (a[i-1]["outs"], b[i-1]["outs"]) if i else ([], [])
                diff = next(((x, y) for x, y in zip("\n".join(pa).splitlines(), "\n".join(pb).splitlines()) if x != y), None)
                print(f"  {ra} vs {rb}: richiesta diversa dal turno {i+1}" + (f"; obs: {diff[0][:110]!r} || {diff[1][:110]!r}" if diff else " (prompt iniziale)"))
print(f"turni a richiesta uguale: {same_req}, di cui risposta diversa: {same_req_diff_resp}")
