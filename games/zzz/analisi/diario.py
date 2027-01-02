# diario.py diario.jsonl numero-<sessione>.jsonl segnali-<sessione>.json inizio_ms : l'ascolto in Rust (`ludus reflex listen`) contro numero.py e segnali.py, sulla stessa registrazione (I3).
# Il diario conta dai ms della sessione, gli altri due da inizio_ms (`start_ms` di meta.json).
import json,sys
from ludus.damage_number import Spot,hits
from ludus.dodge_diary import parse
d=parse(open(sys.argv[1]).read().splitlines()); st=int(sys.argv[4]); g=json.load(open(sys.argv[3]))
N=[(t,[Spot(*s) for s in q]) for t,q in map(json.loads,open(sys.argv[2]))]
a={t:sorted(q) for t,q in N if q}; b={t-st:sorted(q) for t,q in d.spots}
print('immagini con macchie',len(a),'contro',len(b),'; identiche',sum(a[t]==b.get(t) for t in a),'; macchie diverse',[(t,a.get(t),b.get(t)) for t in sorted(set(a)|set(b)) if a.get(t)!=b.get(t)][:3])
def match(n,x,y,tol):
    y=sorted(y); u=set(); q=[]
    for t in sorted(x):
        k=[i for i in range(len(y)) if i not in u and abs(y[i]-t)<=tol]
        if k: i=min(k,key=lambda i:abs(y[i]-t)); u.add(i); q.append(y[i]-t)
    print(f'{n}: riferimento {len(x)}, Rust {len(y)}, in comune {len(q)}; solo riferimento {len(x)-len(q)}, solo Rust {[v for i,v in enumerate(y) if i not in u]}; scarto {min(q,default=0)}..{max(q,default=0)} ms')
match('colpi dal numero',hits(N),[t-st for t in d.hits()],0)
match('suono della perfetta',[c[0] for c in g['chimes']],[t-st for t in d.heard('zzz_hear_perfect')],120)
match('croce rossa (solo per confronto: in segnali.py è un altro rivelatore)',[c[0] for c in g['cross'] if c[2]=='rosso'],[t-st for t in d.heard('zzz_hear_cross')],300)
print('suono del segnale',len(d.heard('zzz_hear_cue')),'; sospese',d.suspended)
