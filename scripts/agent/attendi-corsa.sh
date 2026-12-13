#!/usr/bin/env bash
# uso (da dev-server): attendi-corsa.sh <unità systemd --user su ludus-pc> <etichetta>…
# Attende la fine di una corsa lanciata con systemd-run su ludus-pc (senza sleep a mano nel contesto) e stampa per ogni
# etichetta: esito del cancello, riuscite/totale, compiti falliti con motivo e coda del trial.log. Un solo giro di
# Bash al posto di attesa + tail + estrazioni ripetute (sess. 685f3bc6: 3 attese e ~10 letture di report a mano).
U=$1; shift
# Una riga ogni ~9 min: l'autopilota chiude una prova muta da 30 min (sess. 26ac2112: 55 min senza output).
for i in $(seq 1 110); do ssh -o ConnectTimeout=5 "$LUDUS_REMOTO_HOST" "systemctl --user is-active -q $U" || break
  (( i % 18 == 0 )) && echo "in corso $(date +%H:%M)"; sleep 30; done
ssh -o ConnectTimeout=8 "$LUDUS_REMOTO_HOST" "systemctl --user is-active -q $U" && { echo "ancora in corso dopo 55 min: rilancia"; exit 1; }
for L in "$@"; do
  ssh "$LUDUS_REMOTO_HOST" python3 - "$L" <<'PY'
import json, os, sys
L = sys.argv[1]
print("==", L)
try:
    d = json.load(open(os.path.expanduser(f"~/.cache/ludus-trial/{L}/report.json")))
except Exception as e:
    print("  report assente:", e)
    print("  " + "\n  ".join(open(os.path.expanduser(f"~/.cache/ludus-agent/{L}-rec/trial.log")).read().splitlines()[-4:]))
    sys.exit()
s = d["summary"]
print(f"  ok {s['ok']}/{s['run']} (su {s['tasks']}) gate {'PASSATO' if s['gate']['passed'] else 'no'} completo={d['complete']} {d['incomplete_reason']}"
      f" costo {s['mean_cost_usd'] or 0:.4f}$ tempo {s['mean_wall_s'] or 0:.0f}s protetti {s['protected_inputs']}")
for r in d["rows"]:
    if not r["ok"]:
        print(f"  KO {r['id']} final={r.get('final')} — {r.get('why','')[:120]}")
PY
done
