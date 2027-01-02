# segnali.py sessione → ../zzz-analisi/segnali-<sessione>.json : tutto ciò che serve al giudice (harness/src/ludus/verdict.py).
# I campioni (perfetta.npy, scritte.npz) vengono dalla registrazione e restano sul PC.
import json,wave,sys,numpy as np
from multiprocessing import Pool
from scipy.signal import fftconvolve,butter,sosfilt,resample_poly
D=sys.argv[1]; A='../zzz-analisi/'; J=lambda p:[json.loads(l) for l in open(D+p) if l.strip().endswith('}')]
m=json.load(open(D+'/meta.json')); W,H,st=m['width'],m['height'],m['start_ms']
fr=[f for f in J('/frames.jsonl') if 'file' in f]; t=np.array([f['t_ms']-st for f in fr]); k=W/640
def line(v):   # quanto una riga (asse 0) spicca sulle vicine, in quota di lunghezza
    c=v-np.maximum(np.roll(v,5,0),np.roll(v,-5,0)); q=(c>28)[5:-5].mean(1); i=int(q.argmax()); return q[i],i+5
def one(i):
    a=np.fromfile(D+'/'+fr[i]['file'],np.uint8).reshape(H,W,3)
    if W!=640:
        y=(np.arange(360)*H/360).astype(int); x=(np.arange(640)*W/640).astype(int); a=a[y][:,x]
    f=a[30:310:2,::2].astype(np.int16); rb=f[...,0]-f[...,2]; h,y=line(rb); v,x=line(rb.T)
    g=f[max(0,y-1):y+2,::4].reshape(-1,3); g=g[g[:,0]>180]; gold=float(np.median(g[:,1]/g[:,0])) if len(g)>5 else 0.
    R,G,B=f[...,0],f[...,1],f[...,2]; vio=((B>130)&(R>100)&(B-G>50)&(R-G>20)).mean()
    return a[8:86,16:170].copy(),(h,v,gold,2*x,30+2*y,vio)
def go(r): z=[one(i) for i in r]; return np.array([a for a,_ in z]),[b for _,b in z]
def runs(ok,gap,mi=1):
    o=[]
    for i in np.nonzero(ok)[0]:
        if o and t[i]-t[o[-1][1]]<gap: o[-1][1]=i
        else: o.append([i,i])
    return [(int(t[a]),int(t[b])) for a,b in o if b-a+1>=mi]
def ncc(X,p):
    V=X[:,55:76,38:120].max(3).astype(np.float32); p=p-p.mean(); p/=np.linalg.norm(p); best=np.zeros(len(V))-1
    for dy in(-1,0,1):
        for dx in range(-9,10):
            w=V[:,6+dy:16+dy,11+dx:65+dx].reshape(len(V),-1); w=w-w.mean(1,keepdims=True); best=np.maximum(best,(w@p.ravel())/np.maximum(np.linalg.norm(w,axis=1),60))
    return best
def chimes():
    au=[a for a in J('/audio.jsonl') if 'offset' in a]; tt=np.array([a['t_ms']-st for a in au]); oo=np.array([a['offset'] for a in au])//6
    w=wave.open(D+'/audio.wav'); x=np.frombuffer(w.readframes(w.getnframes()),np.int16).reshape(-1,2).mean(1).astype(np.float32)
    x=resample_poly(sosfilt(butter(4,700,'hp',fs=48000,output='sos'),x),1,3).astype(np.float32); p=np.load(A+'perfetta.npy'); p=p-p.mean()
    e=np.sqrt(np.maximum(fftconvolve(x**2,np.ones(len(p),np.float32),'valid'),len(p)*9.)); c=fftconvolve(x,p[::-1],'valid')/e/np.linalg.norm(p); o=[]; idx=np.nonzero(c>.22)[0]
    while len(idx):
        g=idx[idx<idx[0]+4800]; j=g[np.argmax(c[g])]; q=max(0,np.searchsorted(oo,j,'right')-1); o.append((int(tt[q]+(j-oo[q])/16),round(float(c[j]),2))); idx=idx[idx>j+4800]
    return o
if __name__=='__main__':
    n=len(fr)
    with Pool(6) as P: R=P.map(go,[range(i,min(n,i+150)) for i in range(0,n,150)],1)
    X=np.concatenate([r[0] for r in R]); C=np.array([b for r in R for b in r[1]]); T=np.load(A+'scritte.npz'); pd,aa=ncc(X,T['PD']),ncc(X,T['AA'])
    # cifre dei punti vita prima e dopo (mediane, contro i lampi), ritratto fermo, barra non in salita: un calo di 10 punti si vede
    F=X[:,10:25,32:60].astype(np.int16); N=X[:,18:29,67:90].max(3).astype(np.float32); B=X[:,7:14,68:152].astype(np.int16)
    g=((B[...,1]>150)&(B[...,2]<110)&(B[...,1]-B[...,2]>90)).any(1).sum(1); ch=[]
    for i in range(8,n-8):
        if min(g[i-6:i+7])<=3: continue
        q=np.abs(np.median(N[i-6:i-1],0)-np.median(N[i+1:i+6],0)).mean()
        if q>12 and np.abs(np.median(F[i-6:i-1],0)-np.median(F[i+1:i+6],0)).mean()<5 and np.median(g[i+1:i+6])<=np.median(g[i-6:i-1]): ch.append((i,q))
    hits=[]; grp=[]
    for i,q in ch+[(10**9,0)]:
        if grp and i-grp[-1][0]>3: z=[j for j,w in grp if w>=.9*max(w for _,w in grp)]; hits.append(int(t[z[len(z)//2]])); grp=[]
        grp.append((i,q))
    cross=(C[:,0]>.33)&(C[:,1]>.33); cr=[]
    for a,b in runs(cross,200):
        i=int(np.searchsorted(t,a)); j=int(np.searchsorted(t,b)); z=i+int(C[i:j+1,0].argmax()); cr.append([a,b-a,'oro' if C[z,2]>.5 else 'rosso',int(C[z,3]),int(C[z,4]),round(C[z,0],2),round(C[z,1],2)])
    def presses(f):
        pr=[];p=0
        for o in J(f):
            b=o.get('buttons',p)
            for q,nm in((32,'R1'),(16,'L1'),(1,'X')):
                if b&q and not p&q: pr.append((o['t_ms']-st,nm))
            p=b
        return pr
    out=dict(press=presses('/owner.jsonl'),agent=presses('/inputs.jsonl'),chimes=chimes(),perfect_labels=[a for a,_ in runs((pd>.75)&(pd>aa),400,2)],assist_labels=[a for a,_ in runs((aa>.85)&(aa>pd),400,2)],hits=hits,clashes=[a for a,_ in runs(C[:,5]>.1,300,2)],blind=[r for r in runs(g<=3,300) if r[1]-r[0]>250],cross=cr)
    json.dump(out,open(A+'segnali-'+D+'.json','w')); print({q:len(v) for q,v in out.items()}); print('croci',cr); print('colpi',hits); print('cieco',out['blind'])
