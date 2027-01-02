# posa2.py conti ritagli : livello 2 (DB.14) contro le due regole vive, su TUTTI i colpi, anche senza segnale. Ogni battaglia giudicata con esempi e soglia
# presi solo dalle altre (la soglia si sceglie dentro le altre, lasciandone fuori una per volta). uv run --with numpy python ../games/zzz/analisi/posa2.py …
import json,os,re,sys,numpy as np
from pathlib import Path
from ludus.verdict import Signals
from ludus import dodge_learn as L, dodge_pose as Q
GIOCO=L.Game.load(Path(__file__).resolve().parents[1]/'dodge.json')
d,R=Path(sys.argv[1]),Path(sys.argv[2])
half=lambda c:c[:,:c.shape[1]//2*2,:c.shape[2]//2*2].reshape(len(c),c.shape[1]//2,2,c.shape[2]//2,2).mean((2,4))
def load(n):
    s=json.load(open(d/f'segnali-{n}.json')); st=json.load(open(d/f'meta-{n}.json'))['start_ms']; f=d/f'suoni-{n}.txt'; z=np.load(R/f'ritagli-{n}.npz'); t=z['t']
    cue=[int(float(a))-st for a,_ in re.findall(r'([\d.]+) ms\s+punteggio ([\d.]+)',f.read_text())] if f.exists() else [c[0] for c in json.load(open(d/f'cue-{n}.json'))]
    cue+=[c[0] for c in s['cross'] if not any(abs(c[0]-q)<400 for q in cue) and not any(-150<c[0]-q<400 for q,_ in s['chimes'])]
    b=L.steps(GIOCO,n,sorted(cue),Signals([tuple(c) for c in s['chimes']],s['perfect_labels'],s['assist_labels'],s['hits'],cue,[tuple(x) for x in s['blind']]),[p for p,b in s['press']+s.get('agent',[]) if b=='R1'],int(t[-1]))
    if os.environ.get('COLPI')=='numero': b=dal_numero(n,sorted(cue),s,int(t[-1]))
    return dict(n=n,t=t,b=b,y=Q.press_now(t,b),x=Q.features(half(z['crop'])),w=Q.features(half(z['full'])),bar=z['pos'][:,0].mean(),a=Q.since_anchor(t,b))
def dal_numero(n,cue,s,end):   # colpi letti dal numero del danno, uno per serie (DB.15): COLPI=numero nell'ambiente
    from ludus.damage_number import Spot,hits; from dataclasses import replace
    h=hits([(t,[Spot(*q) for q in r]) for t,r in map(json.loads,open(d.parent/'num'/f'numero-{n}.jsonl'))]); E={x for i,x in enumerate(h) if not i or x-h[i-1]>=GIOCO.deaf_after_hit+GIOCO.lead[0]}
    b=L.steps(GIOCO,n,cue,Signals([tuple(c) for c in s['chimes']],s['perfect_labels'],s['assist_labels'],h,cue,[tuple(x) for x in s['blind']]),[p for p,k in s['press']+s.get('agent',[]) if k=='R1'],end)
    return [replace(x,hits=tuple(q for q in x.hits if x.at+q in E)) for x in b]
def riga(nome,r): print(f"  {nome:36} prese {r.won:3} perse {r.lost:3} ({'-' if r.rate is None else f'{r.rate:.0%}'}) | non si sa {r.unknown:2} | vuoto {r.empty:3} | sordi {r.deaf} | veri {r.direct}",flush=True)
NEMICI={'Ambusher':'ombra-ambusher-1 vera-ambusher-s350 vera-ambusher-1 vera-ambusher-250b vera-ambusher-doppia vera-ambusher-catena vera-ambusher-catena2 tocchi-1 passo-500 misto-ambusher-1','Hati':'ombra-hati-1 vera-hati-d400 vera-hati-catena','Rustler':'ombra-rustler-2 vera-rustler-1 vera-rustler-catena2'}
tot={}
def prova(S,key,first,cache):
    # somiglianze una volta sola: P[i][j] = (valori, etichette) dei vicini di i presi dalla sola battaglia j
    K=Q.NEIGHBOURS; N=cache.setdefault(key,{})
    for i,a in enumerate(S if not N else []):
        for j,o in enumerate(S):
            if i!=j: q=a[key[0]]@o[key[0]].T; q=q-Q.closeness(a['a'],o['a']) if key[1:] else q; k=np.argpartition(-q,K-1,1)[:,:K]; N[i,j]=(np.take_along_axis(q,k,1),o['y'][k])
    def p(i,js): v=np.concatenate([N[i,j][0] for j in js],1); y=np.concatenate([N[i,j][1] for j in js],1); k=np.argpartition(-v,K-1,1)[:,:K]; return np.take_along_axis(y,k,1).mean(1)
    T=L.Score(); ths=[]
    for i,a in enumerate(S):
        js=[j for j in range(len(S)) if j!=i]; inner={j:p(j,[m for m in js if m!=j]) for j in js}
        th=Q.best_threshold(lambda h:sum((Q.judge_pose(S[j]['t'],inner[j],h,S[j]['b'],first) for j in js),L.Score())); ths.append(th)
        T+=Q.judge_pose(a['t'],p(i,js),th,a['b'],first)
    return T,ths
for e,v in NEMICI.items():
    if len(sys.argv)>3 and e not in sys.argv[3:]: continue
    S=[load(n) for n in v.split() if (R/f'ritagli-{n}.npz').exists()]
    if len(S)<3: print(e,'solo',len(S),'battaglie: non si misura'); continue
    cache={}; al=[s for a in S for s in a['b']]; print(e,len(S),'battaglie, barra vista',round(float(np.mean([a['bar'] for a in S])),2)); res={'due regole vive':L.evaluate(GIOCO.general,al)}
    for nome,key,first in(('posa da sola','x',{}),('quadro intero da solo','w',{}),('posa e tempo','x+',{}),('quadro intero e tempo','w+',{}),('regola al segnale, poi posa e tempo','x+',{L.CUE:GIOCO.general[L.CUE]}),('regole vive, posa nei tratti liberi','x',{k:GIOCO.general[k] for k in L.KINDS})): res[nome],ths=prova(S,key,first,cache); print('    soglie',nome,ths)
    for k,r in res.items(): riga(k,r); tot[k]=tot.get(k,L.Score())+r
print('TUTTI'); [riga(k,r) for k,r in tot.items()]
