# danno.py cartella-numeri conti… : colpi dal numero (ludus.damage_number) contro quelli dei punti vita (segnali-*.json), ± 200 ms (DB.15)
import json,sys; from pathlib import Path
from ludus.damage_number import Spot,hits
def leggi(f): return [(t,[Spot(*s) for s in q]) for t,q in map(json.loads,open(f))]
def coppie(a,b,w=200):   # ogni colpo si abbina una volta sola al più vicino
    b=list(b); o=[]
    for x in a:
        c=min(b,key=lambda y:abs(x-y),default=None)
        if c is not None and abs(x-c)<=w: o.append((x,c)); b.remove(c)
    return o
def conti(n):
    for d in sys.argv[2:]:
        if (f:=Path(d)/f'segnali-{n}.json').exists(): return json.loads(f.read_text())
if __name__=='__main__':
    T=[0]*4
    for f in sorted(Path(sys.argv[1]).glob('numero-*.jsonl')):
        n=f.stem[7:]; h=hits(leggi(f)); s=conti(n)
        if s is None: print(n,len(h),'senza conti',h); continue
        v=s['hits']; c=coppie(v,h); sv=[x for x in v if x not in {a for a,_ in c}]; sn=[x for x in h if x not in {b for _,b in c}]; r=[len(v),len(h),len(c),len(sn)]; T=[a+b for a,b in zip(T,r)]
        print(f'{n:24} vita {r[0]:3} numero {r[1]:3} insieme {r[2]:3} | solo vita {sv} | solo numero {sn}')
    print('TUTTE: vita',T[0],'numero',T[1],'insieme',T[2],'solo numero',T[3])
