# numero.py uscita sessione… : il numero del danno RICEVUTO (rosso cupo, bordo nero, §DB.15). Per ogni immagine scrive in uscita/numero-<sessione>.jsonl le macchie candidate
# [y, x, altezza, larghezza, area, quota di bordo scuro attorno, rosso, verde, blu medi]; i colpi li decide danno.py. Sola lettura sulle sessioni, un filo, nice 19.
import json,os,sys,time,numpy as np
from scipy.ndimage import label,find_objects,binary_dilation
from ritagli_frames import frames
Y0=40
def spots(a):
    b=a[Y0:330].astype(np.int16); r,g,bl=b[...,0],b[...,1],b[...,2]; m=(r>110)&(r-g>85)&(r-bl>60)&(bl-g>-12)&(g<85)
    if not m.any(): return []
    dark=b.max(2)<62; L,_=label(m,np.ones((3,3))); o=[]
    for i,s in enumerate(find_objects(L)):
        h,w=s[0].stop-s[0].start,s[1].stop-s[1].start
        if not(6<=h<=34 and 3<=w<=30): continue
        y0,x0=max(s[0].start-3,0),max(s[1].start-3,0); q=(slice(y0,s[0].stop+3),slice(x0,s[1].stop+3)); c=L[q]==i+1; n=int(c.sum())
        if n<14: continue
        ring=binary_dilation(c,np.ones((3,3)),2)&~binary_dilation(c,np.ones((3,3)),1); k=b[q][c].mean(0); o.append([s[0].start+Y0,s[1].start,h,w,n,round(float(dark[q][ring].mean()),2),*(int(v) for v in k)])
    return o
if __name__=='__main__':
    O=sys.argv[1]; os.makedirs(O,exist_ok=True)
    for D in sys.argv[2:]:
        m=json.load(open(D+'/meta.json')); W,H,st=m['width'],m['height'],m['start_ms']
        if W!=640: print(D,'non 640: saltata'); continue
        fr=[json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')]; fr=[f for f in fr if 'file' in f]; t0=time.process_time(); R=[]
        for f,a in zip(fr,frames(D,W,H,fr)): R.append([f['t_ms']-st,[s for s in spots(a) if s[5]>=.25]])
        open(f'{O}/numero-{D}.jsonl','w').write('\n'.join(map(json.dumps,R))); print(D,len(R),'immagini',f'{(time.process_time()-t0)/len(R)*1000:.1f} ms di CPU a immagine',flush=True)
