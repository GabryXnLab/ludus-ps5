# colori.py sessione… : per la scelta L1/R1. Quota di giallo nell'icona L1 e di rosso a campo intero, 60-160 ms dopo ogni croce e lontano dalle croci
import json,sys,numpy as np
from posa import frames
for D in sys.argv[1:]:
    m=json.load(open(D+'/meta.json')); W,H,st=m['width'],m['height'],m['start_ms']; fr=[json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')]; fr=[f for f in fr if 'file' in f]; t=np.array([f['t_ms']-st for f in fr]); k=W/1280
    Y=[];R=[];P=[]
    for a in frames(D,W,H,fr):
        i=a[int(630*k):int(660*k),int(1170*k):int(1200*k)].astype(np.int16); r,g,b=i[...,0],i[...,1],i[...,2]; y=(np.abs(r-215)<=40)&(np.abs(g-175)<=40)&(np.abs(b-30)<=45); Y.append(y.mean()); P.append(np.median(i[y],0) if y.any() else [0,0,0])
        f=a[int(60*k):int(620*k)].astype(np.int16); q=(np.abs(f[...,0]-235)<=20)&(np.abs(f[...,1]-60)<=45)&(np.abs(f[...,2]-60)<=45); R.append(q.mean())
    Y,R=np.array(Y),np.array(R); s=json.load(open('../zzz-analisi/segnali-'+D+'.json')); far=np.ones(len(t),bool); print(D,'giallo medio',np.median(np.array(P),0))
    for c in s['cross']:
        w=(t>=c[0]+60)&(t<=c[0]+160); far&=~((t>c[0]-200)&(t<c[0]+600))
        if w.any() and min([abs(c[0]-x[0]) for x in s['chimes']]+[9999])>400: print('  ',c[0],c[2],'icona',np.round(Y[w].min(),2),np.round(Y[w].max(),2),'rosso×1e-4',np.round(R[w].max()*1e4,1))
    print('   lontano: icona p5/p50/p95',np.round(np.percentile(Y[far],[5,50,95]),2),'rosso×1e-4 p50/p99/max',np.round(np.percentile(R[far],[50,99,100])*1e4,1))
