import json,sys,wave,numpy as np
from scipy.io import wavfile
from scipy.signal import butter,sosfiltfilt,correlate
D='schivata-1798808603'; sr,x=wavfile.read(D+'/audio.wav'); x=x.astype(np.float32).mean(1)
st=json.load(open(D+'/meta.json'))['start_ms']; A=[json.loads(l) for l in open(D+'/audio.jsonl')]
tm=np.array([a['t_ms'] for a in A])-st; of=np.array([a['offset'] for a in A])//2
y=sosfiltfilt(butter(4,[1000,7000],'bp',fs=sr,output='sos'),x).astype(np.float32)
I=[int(np.interp(c[0]+30,tm,of)) for c in json.load(open('/tmp/cue-'+D+'.json'))]
N=int(.35*sr); M=int(.06*sr); tpl=y[I[12]-240:I[12]-240+N]
for it in range(3):
    pos=[];w=[]
    for i in I:
        s=y[i-240-M:i-240+N+M]; c=correlate(s,tpl,'valid','fft'); k=int(c.argmax()); seg=s[k:k+N]
        pos.append(i-240-M+k); w.append(float(c[k]/np.linalg.norm(seg)/np.linalg.norm(tpl)))
    use=[p for p,q in zip(pos,w) if q>np.median(w)*.7]
    # mediana robusta ai colpi sovrapposti
    tpl=np.median([y[p:p+N]/np.sqrt((y[p:p+N]**2).mean()) for p in use],0)
    print(it,len(use),'ncc 350 ms: min %.2f med %.2f'%(min(w),np.median(w)))
e=np.sqrt(np.convolve(tpl**2,np.ones(240)/240,'same'))[120::240]; print('inviluppo 5 ms',*[int(100*v) for v in e[:30]])
out=(tpl/np.abs(tpl).max()*16000).astype(np.int16)
import os; p=os.path.expanduser('~/ludus-workspace/games/zzz/sounds/attacco_medio')
b=wave.open(p+'.wav','wb'); b.setnchannels(1); b.setsampwidth(2); b.setframerate(sr); b.writeframes(out.tobytes()); b.close()
j=json.load(open(p.replace('_medio','.json'))); j['id']='attacco_medio'; json.dump(j,open(p+'.json','w'),indent=1)
