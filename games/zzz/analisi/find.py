import json,numpy as np,sys
from scipy.io import wavfile
from scipy.signal import butter,sosfiltfilt,correlate,find_peaks
def load(d):
    sr,x=wavfile.read(d+'/audio.wav'); x=x.astype(np.float32).mean(1)/32768
    A=[json.loads(l) for l in open(d+'/audio.jsonl')]
    st=json.load(open(d+'/meta.json'))['start_ms']
    tm=np.array([a['t_ms'] for a in A])-st; of=np.array([a['offset'] for a in A])//2
    return sosfiltfilt(butter(4,1000,'hp',fs=sr,output='sos'),x),tm,of,st,x
y,tm,of,st,raw=load('fermo-0'); f0=json.loads(open('fermo-0/frames.jsonl').readline())['t_ms']-st
S=lambda ms:int(np.interp(ms+f0,tm,of)); sr=48000
a,b=int(-.03*sr),int(.32*sr)
T=sum(y[S(f)+int(l*48)+a:S(f)+int(l*48)+b] for f,l in((6402,0),(16108,17),(25801,-1),(35547,-22)))/4
env=np.sqrt(np.convolve(T**2,np.ones(480)/480,'same'))[240::480]; print('inviluppo dB/10ms da -30:',*(int(20*np.log10(v+1e-9)) for v in env))
np.save('/tmp/tmpl.npy',T)
def ncc(y):
    w=T-T.mean(); L=len(w); c=correlate(y,w,'valid','fft'); cs=np.r_[0,np.cumsum(y.astype(float)**2)]
    return c/(np.sqrt(cs[L:]-cs[:-L])*np.linalg.norm(w)+1e-6)
for d in sys.argv[1:]:
    y,tm,of,st,_=load(d); q=ncc(y); p,_=find_peaks(q,height=.15,distance=sr//4)
    h=np.histogram(q[p],[.15,.2,.25,.3,.35,.4,.5,.6,.7,.8,.9,1])[0]; print(d,'istogramma picchi .15 .2 .25 .3 .35 .4 .5 .6 .7 .8 .9:',*h)
    t=np.interp(p,of,tm)  # inizio finestra = lampo-30
    cue=[(int(a),round(float(s),2)) for a,s in zip(t,q[p]) if s>.3]; print(len(cue),cue)
    json.dump(cue,open('/tmp/cue-'+d+'.json','w'))
    try: ev=[json.loads(l) for l in open(d+'/events.jsonl')]
    except: continue
    print(ev[0] if ev else '-')
    O=[json.loads(l) for l in open(d+'/owner.jsonl')]
    def pr(bit):
        r=[];p0=0
        for o in O:
            v=o['buttons']&bit
            if v and not p0: r.append(o['t_ms']-st)
            p0=v
        return r
    if O:
        for n,bit in(('R1',32),('L1',16),('quadrato?8',8),('4',4),('2',2)): print(n,len(pr(bit)),pr(bit)[:60])
    B0=[e for e in ev if 'demo: barra' in json.dumps(e)]; 
    C=np.array([c[0]+30 for c in cue if c[1]>.4]); P=sorted([(t,'R1') for t in pr(32)]+[(t,'L1') for t in pr(16)])
    print('pressione: ritardo dal suono precedente'); print([(n,int(t),int(t-C[C<t].max()) if (C<t).any() else None) for t,n in P]); print('suoni senza pressione entro 1 s:',[int(c) for c in C if not any(0<t-c<1000 for t,_ in P)])
