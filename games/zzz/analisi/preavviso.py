# preavviso.py sessione… : cerca un suono comune nei 900 ms prima dei colpi SENZA annuncio (DB.8b). Coppie di finestre, pezzi da 120 ms;
# il confronto è con finestre a caso della stessa sessione: conta solo ciò che supera il fondo.
import json,wave,sys,numpy as np
from multiprocessing import Pool
from scipy.signal import fftconvolve,butter,sosfilt,resample_poly
A='../zzz-analisi/'; SR=16000
def load(D):
    st=json.load(open(D+'/meta.json'))['start_ms']; au=[json.loads(l) for l in open(D+'/audio.jsonl') if l.strip().endswith('}')]; au=[a for a in au if 'offset' in a]
    w=wave.open(D+'/audio.wav'); x=np.frombuffer(w.readframes(w.getnframes()),np.int16).reshape(-1,2).mean(1).astype(np.float32)
    return resample_poly(sosfilt(butter(4,500,'hp',fs=48000,output='sos'),x),1,3).astype(np.float32),np.array([a['t_ms']-st for a in au]),np.array([a['offset'] for a in au])//6
def nc(p,y):
    p=p-p.mean(); c=fftconvolve(y,p[::-1],'valid'); e=np.sqrt(np.maximum(fftconvolve(y**2,np.ones(len(p),np.float32),'valid'),len(p)*25.)); return c/e/max(1e-6,np.linalg.norm(p))
def work(a):
    i,d,S=a; p=S[i][int(d*16):int(d*16)+int(.12*SR)]
    v=[(float(c.max()),int(c.argmax()/16)) for j,s in enumerate(S) if j!=i for c in[nc(p,s)]]; return sorted((x for x,_ in v),reverse=True),i,d,v
def best(S,P): return sorted(P.map(work,[(i,d,S) for i in range(len(S)) for d in range(0,890,60)],8),key=lambda r:-np.mean(r[0][:max(2,len(S)//3)]))[:4]
if __name__=='__main__':
    S=[];F=[];n=[];rng=np.random.default_rng(3)
    for D in sys.argv[1:]:
        x,tt,oo=load(D); g=json.load(open(A+'segnali-'+D+'.json')); c=[q[0] for q in g['cross']]; w=lambda ms:x[int(oo[np.searchsorted(tt,ms-950)]):][:int(1.05*SR)]
        for h in g['hits']:
            if h>1500 and not any(0<h-a<700 for a in c): S.append(w(h)); n.append((D,h))
        for _ in range(len(S)-len(F)): F.append(w(int(rng.integers(2000,tt[-1]-500))))
    S=S[:26];F=F[:26]; print(len(S),'colpi senza annuncio')
    with Pool(6) as P:
        for nome,Q in(('prima dei colpi',S),('fondo a caso',F)):
            print(nome)
            for v,i,d,z in best(Q,P): print('  ',n[i] if Q is S else '',f'pezzo a {d-950} ms dal colpo','migliori',[round(q,2) for q in v[:10]],'| ritardi',[l-950 for q,l in z if q>.35])
