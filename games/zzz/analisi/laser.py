# laser.py sessione [da_ms a_ms] : mirini dei droni = almeno due rette rosse sottili che attraversano l'immagine e si incrociano sul personaggio. Misura: quota di retta accesa della SECONDA
# migliore (ad almeno 12 gradi dalla prima). In battaglia-1 i mirini danno 0,60-0,90, il resto al massimo 0,53 (la croce rossa). Una sola retta non basta: le scie delle spade arrivano a 0,95.
# Episodi e distanza dai colpi subiti. Scrive ../zzz-analisi/laser-<sessione>.npz
import json,sys,subprocess,numpy as np
from multiprocessing import Pool
D=sys.argv[1]; m=json.load(open(D+'/meta.json')); W,H,st=m['width'],m['height'],m['start_ms']; fr=[json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')]; fr=[f for f in fr if 'file' in f]; t=np.array([f['t_ms']-st for f in fr]); lo,hi=(int(x) for x in (sys.argv[2:4] or (0,10**9)))
A=np.deg2rad(np.arange(0,180,1.)); n=len(A); RHO=np.arange(-60,61,2); S=np.arange(-300,301,4); c,s=np.cos(A)[:,None,None],np.sin(A)[:,None,None]   # rette attorno a (320,230)
X=np.rint(320+c*S-s*RHO[None,:,None]).astype(np.int32); Y=np.rint(230+s*S+c*RHO[None,:,None]).astype(np.int32); OK=(X>=4)&(X<636)&(Y>=45)&(Y<300)&(np.abs(S)>=24); L=OK.sum(2); I=np.where(OK,Y.clip(0,359)*640+X.clip(0,639),0)
def one(a):
    a=a.astype(np.int16); bat=(a[17:34,25:42].max(2)<40).mean()
    if not .25<bat<.55: return 0,0,0,0
    v=a[...,0]-a[...,1]; e=np.zeros(v.shape,bool)
    for ax in(0,1): e|=(v-np.maximum(np.roll(v,3,ax),np.roll(v,-3,ax)))>8
    e|=np.roll(e,1,0)|np.roll(e,1,1); e.flat[0]=False; q=e.ravel()[I].sum(2)/L; i=q.max(1).argmax(); w=np.where(np.abs((np.arange(n)-i+90)%180-90)>=12,q.max(1),0); return q[i].max(),w.max(),i,w.argmax()
def pezzo(a):   # ogni processo decodifica il suo tratto: frames.mkv è a 20 immagini al secondo fisse
    k,c=a; p=subprocess.run(['ffmpeg','-v','error','-threads','1','-ss',str(max(0,k/20-.01)),'-i',D+'/frames.mkv','-frames:v',str(c),'-f','rawvideo','-pix_fmt','rgb24','-'],stdout=subprocess.PIPE).stdout
    F=np.frombuffer(p,np.uint8).reshape(-1,H,W,3); assert len(F)==c,(k,c,len(F)); return np.array([one(f) for f in F])
if __name__=='__main__':
    assert W==640; ix=np.nonzero((t>=lo)&(t<=hi))[0]
    with Pool(5) as P: V=np.concatenate(P.map(pezzo,[(k,min(100,ix[-1]+1-k)) for k in range(ix[0],ix[-1]+1,100)],1))
    t=t[ix]; np.savez(f'../zzz-analisi/laser-{D}-{lo}.npz',t=t,V=V); h=json.load(open('../zzz-analisi/segnali-'+D+'.json'))['hits']; e=[]; print(D,'in battaglia',int((V[:,0]>0).sum()),'seconda retta p50/99',np.percentile(V[:,1],[50,99]).round(2))
    for k in np.nonzero(V[:,1]>=.57)[0]:
        if e and t[k]-e[-1][1]<250: e[-1][1]=int(t[k]); e[-1][2]+=1; e[-1][3]=max(e[-1][3],V[k,1])
        else: e.append([int(t[k]),int(t[k]),1,V[k,1],V[k,2],V[k,3]])
    for a,b,c_,q,g1,g2 in e: print(f'  {a} dura {b-a} ms, {c_} immagini, {q:.2f}, angoli {g1:.0f} {g2:.0f}; colpi nei 1200 ms dopo:',[x-a for x in h if 0<x-a<1200])
