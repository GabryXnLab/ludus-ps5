# rosso.py sessione… : colore e tolleranza che separano la croce rossa da quella d'oro, nelle immagini 40-160 ms dopo la croce
import json,sys,itertools,numpy as np
S=[]
for D in sys.argv[1:]:
    m=json.load(open(D+'/meta.json')); W,H,st=m['width'],m['height'],m['start_ms']; fr=[json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')]; fr=[f for f in fr if 'file' in f]
    s=json.load(open('../zzz-analisi/segnali-'+D+'.json')); ch=[c[0] for c in s['chimes']]
    for c in s['cross']:
        if any(-150<c[0]-x<400 for x in ch): continue
        for f in fr:
            d=f['t_ms']-st-c[0]
            if 40<=d<=110:
                a=np.fromfile(D+'/'+f['file'],np.uint8).reshape(H,W,3)[H*60//720:H*620//720].astype(np.int16).reshape(-1,3); S.append((c[2],D,c[0],a[a[:,0]>180],len(a)))
best=[]
for r,g,b,t in itertools.product((230,245,255),(30,50,70,90),(30,50,70,90),(25,35,45)):
    q=lambda a,n:(np.abs(a-np.array([r,g,b])).max(1)<=t).sum()/n*1e4
    R=sorted(q(a,n) for k,_,_,a,n in S if k=='rosso'); O=sorted(q(a,n) for k,_,_,a,n in S if k!='rosso'); best.append(((R[0]+.5)/(O[-1]+.5),(r,g,b,t),[round(x,1) for x in R],[round(x,1) for x in O[-5:]]))
for x in sorted(best,key=lambda z:-z[0])[:4]: print(x)
print([(D,c) for k,D,c,a,n in S if k=='rosso'])
