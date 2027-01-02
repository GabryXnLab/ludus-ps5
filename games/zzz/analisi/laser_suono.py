# laser_suono.py sessione ms… : c'è un suono comune attorno ai mirini dei droni? Ogni mirino contro gli altri (pezzi da 120 ms, da -200 a +700 ms), canali sinistro, destro e somma,
# contro 200 gruppi di istanti a caso della stessa battaglia: conta solo ciò che supera il fondo
import sys,json,wave,numpy as np
from multiprocessing import Pool
from scipy.signal import fftconvolve,butter,sosfilt,resample_poly
D=sys.argv[1]; T=[int(x) for x in sys.argv[2:]]; st=json.load(open(D+'/meta.json'))['start_ms']; au=[json.loads(l) for l in open(D+'/audio.jsonl') if l.strip().endswith('}')]; au=[a for a in au if 'offset' in a]
tt=np.array([a['t_ms']-st for a in au]); oo=np.array([a['offset'] for a in au]); w=wave.open(D+'/audio.wav'); x=np.frombuffer(w.readframes(w.getnframes()),np.int16).reshape(-1,2).astype(np.float32); f=butter(4,1000,'hp',fs=48000,output='sos')
C=[resample_poly(sosfilt(f,y),1,3).astype(np.float32) for y in(x[:,0],x[:,1],x.mean(1))]
def win(c,ms): i=int(oo[np.searchsorted(tt,ms-200)]//6); return C[c][i:i+14400]
def nc(p,y):
    p=p-p.mean(); c=fftconvolve(y,p[::-1],'valid'); e=np.sqrt(np.maximum(fftconvolve(y**2,np.ones(len(p),np.float32),'valid'),len(p)*25.)); return float((c/e/max(1e-6,np.linalg.norm(p))).max())
def score(a):
    c,ts=a; S=[win(c,t) for t in ts]; return max(np.median([nc(S[i][d:d+1920],S[j]) for j in range(len(S)) if j!=i]) for i in range(len(S)) for d in range(0,12000,1920))
if __name__=='__main__':
    g=np.random.default_rng(5); G=[sorted(g.integers(36000,108000,len(T)).tolist()) for _ in range(40)]
    with Pool(6) as P:
        for c,n in enumerate(('sinistro','destro','somma')):
            r=P.map(score,[(c,T)]+[(c,q) for q in G],2); print(n,'mirini',round(r[0],3),'a caso p50/p95/max',np.round(np.percentile(r[1:],[50,95,100]),3),'posizione',sum(v>=r[0] for v in r[1:]),'su',len(G))
    E=lambda c,t:20*np.log10(np.sqrt((win(c,t)[3200:]**2).mean())+1); print('destra meno sinistra, dB:',[round(float(E(1,t)-E(0,t)),1) for t in T],'| a caso p5/p50/p95',np.percentile([E(1,t)-E(0,t) for q in G for t in q],[5,50,95]).round(1))
