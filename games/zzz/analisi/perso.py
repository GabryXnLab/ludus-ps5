# perso.py sessione : per ogni R1 di Ludus, durata e reazione a schermo (personaggio e icona R1) nei 400 ms dopo; serve a vedere i tocchi persi
import json,sys,numpy as np
D=sys.argv[1]; m=json.load(open(D+'/meta.json')); W,H,st=m['width'],m['height'],m['start_ms']; J=lambda p:[json.loads(l) for l in open(D+p) if l.strip().endswith('}')]
fr=[f for f in J('/frames.jsonl') if 'file' in f]; t=np.array([f['t_ms']-st for f in fr]); im=lambda x:np.fromfile(D+'/'+fr[min(len(t)-1,int(np.searchsorted(t,x)))]['file'],np.uint8).reshape(H,W,3).astype(np.int16)
p=None; out=[]
for o in J('/inputs.jsonl'):
    b=o['buttons']&32; x=o['t_ms']-st
    if b and p is None: p=x
    elif not b and p is not None: out.append((p,x-p)); p=None
for p,h in out:
    a=im(p-60); r=[im(p+d) for d in range(50,451,50)]
    c=[int((np.abs(x-a)[130:330,200:380].max(2)>25).mean()*100) for x in r]; i=[int(np.abs(x-a)[310:335,512:533].mean()) for x in r]
    print(p,h,'personaggio%',c,'icona',i)
