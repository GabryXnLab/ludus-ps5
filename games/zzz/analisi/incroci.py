# incroci.py cartella(~/.cache/ludus-impara) altri-conti rette(~/.cache/ludus-schivata/rette) : punto DB.15, battaglie vere. Per ogni attacco (colpo dal numero o perfetta) dice che cosa lo precede:
# segnale d'attacco già noto, gruppo trovato nel suono, mirino, croce. Poi conta mirini e croci senza colpo. nice -n19 uv run --with numpy --with scipy python …
import sys,re,ast,json,numpy as np
from pathlib import Path
from ritroso import C,ALT,GIOCO,conti,load
from ludus import precursor as Pr
RETTE=Path(sys.argv[3]); PRIMA=(GIOCO.lead[0]+Pr.DELAY,Pr.LATEST)
VISTI={'battaglia-1':[92700],'schivata-1798810477':[117600]}      # mirini visti a occhio da ludus-schivata-5, non presi dalla regola
def rette(f,n): return [x[0] for l in open(RETTE/f) if l.split()[0]==n for x in ast.literal_eval(l[l.index('['):])]
S=[load(n) for n in VISTI]; M=Pr.Miner([a['tr']['suono'] for a in S],GIOCO,80); G=M.mine()
for a in S:
    n,T=a['n'],a['tr']['suono']; s=json.loads(conti(f'segnali-{n}.json').read_text()); st=json.loads(conti(f'meta-{n}.json').read_text())['start_ms']; E=set(a['ev'])
    z=np.load(RETTE/f'angoli-{n}.npz'); print(f"== {n}: durata {a['end']}, angoli {z['t'][0]}-{z['t'][-1]}, in battaglia {np.diff(z['t'],append=z['t'][-1:]).clip(0,200)[z['B']].sum()/6e4:.1f} min")
    fonti={'noto':sorted({b.at for b in a['b'] if b.kind=='cue'}),'suono':[int(T.t[i])+g.lag for g in G for i in Pr.onsets(T.t,T.x@g.template,g.threshold)],'mirino':rette('mirini.txt',n),'occhio':VISTI[n],'croce':rette('croci.txt',n),'croce segnali.py':[c[0] for c in s['cross']]}
    usati={k:set() for k in fonti}
    for q in map(int,T.strikes):
        r=[]
        for k,v in fonti.items():
            vicini=[x for x in v if (abs(x-q)<=M.slack if k=='suono' else PRIMA[0]<=q-x<=PRIMA[1])]; usati[k]|=set(vicini)
            tardi=[x for x in v if k!='suono' and -100<=q-x<PRIMA[0]]; usati[k]|=set(tardi)
            if vicini or tardi: r.append(f"{k} {[q-x for x in vicini]}"+(f" tardi {[q-x for x in tardi]}" if tardi else ''))
        R1=[q-p for p,k in s['press'] if k=='R1' and 0<=q-p<700]
        i=int(np.searchsorted(z['t'],q)); w=(z['t']>=q-1500)&(z['t']<=q)
        print(f"{q:7} {'colpo   ' if q in E else 'perfetta'} R1 {R1} | {'; '.join(r) or 'NIENTE'} | battaglia {z['B'][min(i,len(z['t'])-1)]} cieco {any(x<=q<=y for x,y in T.dead)}")
    for k,v in fonti.items(): print(f"  {k}: {len(v)} volte, senza colpo né perfetta {sorted(set(v)-usati[k]) if len(v)<60 else len(set(v)-usati[k])}")
