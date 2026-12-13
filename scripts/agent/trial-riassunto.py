"""Riassume agent.jsonl dei compiti del corridore (una riga per mossa), per diagnosticare senza leggere i log grezzi.
Uso: trial-riassunto.py <dir-compito>…  (su ludus-pc: ssh ludus-pc 'cd ~/.cache/ludus-trial; python3 -' < questo corsa-N/tNN)"""
import json, os, sys

for p in sys.argv[1:]:
    print("=====", p)
    for l in open(os.path.join(p, "agent.jsonl")):
        e = json.loads(l)
        k = e["kind"]
        if k == "llm":
            if e.get("text"):
                print("  ·", e["text"][:160].replace("\n", " "))
        elif k == "tool":
            o = e.get("out", "").replace("\n", " | ")[:150]
            a = {x: str(y)[:80] for x, y in e.get("args", {}).items()}
            print("  ", e["name"], a, "→", o)
        else:
            print("  [" + k + "]", str({x: y for x, y in e.items() if x != "ts"})[:200])
