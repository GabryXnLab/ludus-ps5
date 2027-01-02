# viola.py sessione tasto : quota di viola (scontro della parata) a campo intero nei 1200 ms dopo ogni tasto, e il massimo lontano dai tasti
import json,sys,numpy as np
from posa import frames
D,K=sys.argv[1],{'L1':16,'R1':32}[sys.argv[2]]; m=json.load(open(D+'/meta.json')); W,H,st=m['width'],m['height'],m['start_ms']; J=lambda p:[json.loads(l) for l in open(D+p) if l.strip().endswith('}')]
fr=[f for f in J('/frames.jsonl') if 'file' in f]; t=np.array([f['t_ms']-st for f in fr]); V=[]
for a in frames(D,W,H,fr):
    f=a[30:310:2,::2].astype(np.int16); r,g,b=f[...,0],f[...,1],f[...,2]; V.append(((b>130)&(r>100)&(b-g>50)&(r-g>20)).mean()*100)
V=np.array(V); p=0; far=np.ones(len(t),bool); T=[]
for o in J('/inputs.jsonl'):
    b=o['buttons']&K
    if b and not p: T.append(o['t_ms']-st)
    p=b
for x in T: w=(t>x)&(t<x+1200); far&=~w; print(x,'viola% max',round(V[w].max(),1),'a',int(t[w][V[w].argmax()]-x),'| oltre 8% per',int((V[w]>8).sum()))
print('lontano p99/max',np.round(np.percentile(V[far],[99,100]),1))
