# moto.py sessione… : movimento a schermo (differenza fra immagini, fuori da scritte e icone) prima dei colpi; quanto separa il "prima del colpo" dal resto
import json,sys,numpy as np
A='../zzz-analisi/'; allp=[];alln=[]
for D in sys.argv[1:]:
    m=json.load(open(D+'/meta.json')); W,H,st=m['width'],m['height'],m['start_ms']; fr=[json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')]; fr=[f for f in fr if 'file' in f]; t=np.array([f['t_ms']-st for f in fr])
    P=None;E=[]
    for f in fr:
        a=np.fromfile(D+'/'+f['file'],np.uint8).reshape(H,W,3)[90:310:4,100:500:4].astype(np.int16)
        d=np.abs(a-P).max(2) if P is not None else a[...,0]*0; P=a; b=d[:54,:100].reshape(6,9,10,10).mean((1,3)); E.append([(d>25).mean()*100,b.max(),(d>60).mean()*100])
    E=np.array(E); s=json.load(open(A+'segnali-'+D+'.json')); h=np.array(s['hits']); cr=np.array([c[0] for c in s['cross']]+[c[0] for c in s['chimes']]+[-9999])
    print(D,'colpi',len(h))
    g=lambda a,b:E[(t>=a)&(t<b)]
    print('  ms dal colpo  moto% blocco forti%'); 
    for k in range(-900,300,100): z=np.array([g(x+k,x+k+100).mean(0) for x in h if len(g(x+k,x+k+100))]); print('  %5d'%k,np.round(np.median(z,0),1),'p20',np.round(np.percentile(z,20,0),1))
    q=np.array([E[i] for i,x in enumerate(t) if not((h-x>-400)&(h-x<1000)).any() and not (abs(cr-x)<900).any()]); print('  lontano dai colpi: mediana',np.round(np.median(q,0),1),'p90',np.round(np.percentile(q,90,0),1),'n',len(q)) if len(q) else None
