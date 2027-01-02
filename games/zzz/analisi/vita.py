# vita.py sessione : vita del personaggio in campo dalla barra (quota di colonne verdi/gialle/rosse piene) → cali con istante e quantità, anche piccoli. Serve per i colpi non annunciati
import json,sys,numpy as np
from posa import frames
for D in sys.argv[1:]:
    m=json.load(open(D+'/meta.json')); W,H,st=m['width'],m['height'],m['start_ms']; fr=[json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')]; fr=[f for f in fr if 'file' in f]; t=np.array([f['t_ms']-st for f in fr]); k=W/640; B=[];P=[];Bt=[]
    for a in frames(D,W,H,fr):
        b=a[int(18*k):int(25*k),int(86*k):int(190*k)].astype(np.int16); s=(b.max(2)-b.min(2)>110)&(b.max(2)>150); on=s.mean(0)>=.4; n=np.nonzero(on)[0]; B.append(n.max()+1 if len(n) else 0)
        P.append(a[int(18*k):int(33*k),int(44*k):int(80*k)].reshape(-1,3).mean(0)); q=a[int(17*k):int(34*k),int(25*k):int(42*k)]; Bt.append((q.max(2)<40).mean())
    B=np.array(B,float)/(104*k); P=np.array(P); Bt=np.array(Bt); bat=(Bt>.25)&(Bt<.55); r=[]
    i=6
    while i<len(t)-6:
        a,b=np.median(B[i-5:i]),np.median(B[i+1:i+6])
        if bat[i-5:i+6].all() and np.abs(np.median(P[i-5:i],0)-np.median(P[i+1:i+6],0)).max()<6 and a-b>=.0095: 
            j=max(range(i,min(i+4,len(t)-6)),key=lambda j:np.median(B[j-5:j])-np.median(B[j+1:j+6])); r.append((int(t[j]),round(float(np.median(B[j-5:j])),2),round(float(np.median(B[j-5:j])-np.median(B[j+1:j+6])),3))); i=j+6
        else: i+=1
    print(D,'battaglia da',t[bat][0],'a',t[bat][-1],'quota',bat.mean().round(2)); print('cali (ms, vita prima, calo)',r,'somma',round(sum(x[2] for x in r),2)); print('vita ogni 3 s',[(int(t[i]//1000),round(float(B[i]),2)) for i in range(0,len(t),60) if bat[i]])
