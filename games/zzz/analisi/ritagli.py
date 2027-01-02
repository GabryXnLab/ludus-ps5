# ritagli.py uscita sessione… : livello 2 (DB.14). Per ogni immagine: ritaglio grigio 160×160 attorno al nemico (barra verde, come posa.py) a 32×32
# e quadro intero grigio a 64×36, in uscita/ritagli-<sessione>.npz. Sola lettura sulle sessioni; un filo, da lanciare con nice 19 a console libera.
import json,os,sys,time,numpy as np
from ritagli_frames import frames
O=sys.argv[1]; os.makedirs(O,exist_ok=True)
def small(g,h,w): a,b=g.shape[0]//h,g.shape[1]//w; return g[:a*h,:b*w].reshape(h,a,w,b).mean((1,3)).astype(np.uint8)
for D in sys.argv[2:]:
    m=json.load(open(D+'/meta.json')); W,H=m['width'],m['height']; k=W/640
    fr=[json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')]; fr=[f for f in fr if 'file' in f]
    C=[];Q=[];P=[];pos=None; t0=time.process_time()
    for a in frames(D,W,H,fr):
        y0,x0=int(95*k),int(230*k); b=a[y0:int(230*k),x0:int(560*k)].astype(np.int16); g=(b[...,1]>150)&(b[...,0]<150)&(b[...,2]<90); r=g.sum(1); y=int(r.argmax()); hit=bool(r[y]>=10*k)
        if hit: pos=(y+y0,int(np.median(np.nonzero(g[y])[0]))+x0)
        y,x=pos or (int(150*k),int(420*k)); s=int(160*k); y=min(max(y-int(10*k),0),H-s); x=min(max(x-s//2-int(30*k),0),W-s); g=a.mean(2)
        C.append(small(g[y:y+s,x:x+s],30 if s%32 else 32,30 if s%32 else 32)); Q.append(small(g,36,60)); P.append((hit,int(y/k),int(x/k)))
    np.savez_compressed(f'{O}/ritagli-{D}.npz',t=np.array([f['t_ms']-m['start_ms'] for f in fr]),crop=np.array(C),full=np.array(Q),pos=np.array(P,np.int16))
    print(D,len(fr),'immagini, barra vista',round(float(np.mean([p[0] for p in P])),2),f'{(time.process_time()-t0)/max(1,len(fr))*1000:.1f} ms di CPU a immagine',flush=True)
