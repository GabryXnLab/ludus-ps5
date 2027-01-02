# giudica.py cartella/sessione : tabella dell'esito, attacco per attacco e tasto per tasto (da harness: uv run).
# I colpi subiti vengono dal numero del danno a schermo (NUMERI/numero-<sessione>.jsonl, da numero.py del ramo impara-nemico); senza, dai punti vita, che in allenamento ne perdono oltre metà.
import json,os,re,sys
from pathlib import Path
from collections import Counter
from ludus.damage_number import Spot,hits as damage
from ludus.verdict import Signals,judge,real_hits
d,n=Path(sys.argv[1]).parent,Path(sys.argv[1]).name; s=json.load(open(d/f'segnali-{n}.json')); st=json.load(open(d/f'meta-{n}.json'))['start_ms']
cues=[int(float(a))-st for a,_ in re.findall(r'([\d.]+) ms\s+punteggio ([\d.]+)',(d/f'suoni-{n}.txt').read_text())]
ev=[json.loads(l) for l in (d/f'eventi-{n}.jsonl').read_text().splitlines() if l.endswith('}')]
fired=[(e['t_ms']-st,e['event'].get('lat_ms'),e['event'].get('shadow')) for e in ev if 'fired' in e['event'].get('type','')]
cl=s.get('clashes',[]); num=Path(os.environ.get('NUMERI',Path.home()/'.cache/ludus-impara/num'))/f'numero-{n}.jsonl'; hp=s['hits']=real_hits(s['hits'],cl)
if num.exists(): s['hits']=damage([(t,[Spot(*x) for x in z]) for t,z in map(json.loads,num.read_text().splitlines())])
blind=[tuple(b) for b in s['blind']]; dark=lambda x:any(a<=x<=b for a,b in blind)
att=[]
for ms,src in sorted([(c[0],c[2]) for c in s['cross']]+[(c,'suono') for c in cues]):
    if dark(ms) or (src!='suono' and any(-150<ms-c<400 for c,_ in s['chimes'])): continue   # la perfetta disegna una riga simile alla croce
    if att and ms-att[-1][0]<350: att[-1][1].add(src)
    else: att.append([ms,{src}])
press=[tuple(p) for p in s['press']+s.get('agent',[]) if p[1] in('R1','L1') and not dark(p[0])]
V=judge(press,Signals([tuple(c) for c in s['chimes']],s['perfect_labels'],s['assist_labels'],s['hits'],[a for a,_ in att],blind,cl))
for b in('R1','L1'): print(b,sum(v.button==b for v in V),dict(Counter(v.outcome for v in V if v.button==b)))
for v in V: print(v.at,v.button,v.outcome,'|',v.why,'| dal segnale',next((v.at-a for a,_ in reversed(att) if 0<=v.at-a<1500),'-'))
print('ATTACCHI',len(att))
for i,(a,src) in enumerate(att):
    end=min(a+1300,att[i+1][0]+100 if i+1<len(att) else 1e12)
    r=[(v.at-a,v.button,v.outcome) for v in V if 0<=v.at-a<end-a]; h=[x-a for x in s['hits'] if 0<x-a<1300]
    print(a,'+'.join(sorted(src)),'| tasti',r,'| colpo',h)
if fired and att:
    sc=[f for f,_,_ in fired]; d_=[min((f-a for f in sc if -50<=f-a<700),default=None) for a,_ in att]; ok=sorted(x for x in d_ if x is not None)
    fa=[f for f in sc if not any(-50<=f-a<700 for a,_ in att)]
    print('SCATTI',len(sc),'| attacchi coperti',len(ok),'su',len(att),'| ritardo dal segnale p50',ok[len(ok)//2],'p95',ok[int(len(ok)*.95)],'| lat_ms max',max(l or 0 for _,l,_ in fired))
    print('mancati',[a for (a,_),x in zip(att,d_) if x is None],'| scatti senza attacco',fa)
print('COLPI',len(s['hits']),'(dal numero del danno; dai punti vita '+str(len(hp))+')' if num.exists() else '(SOLO dai punti vita: un minimo)','| senza attacco annunciato nei 700 ms prima',[h for h in s['hits'] if not any(0<h-a<=700 for a,_ in att)])
