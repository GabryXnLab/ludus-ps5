# rossi.py sessione… : croce vista senza suono. Quota massima di rosso vivo in una riga e in una colonna a campo intero → scatti in più e falsi, a più soglie
import json,sys,numpy as np
from posa import frames
for D in sys.argv[1:]:
    m=json.load(open(D+'/meta.json')); W,H,st=m['width'],m['height'],m['start_ms']; fr=[json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')]; fr=[f for f in fr if 'file' in f]; t=np.array([f['t_ms']-st for f in fr]); k=W/1280; Q=[]
    for a in frames(D,W,H,fr):
        f=a[int(60*k):int(620*k),::2].astype(np.int16); q=(np.abs(f-np.array([230,50,70]))<=35).all(-1); Q.append((q.mean(),q.mean(1).max(),q.mean(0).max()))
    Q=np.array(Q); S=json.load(open('../zzz-analisi/segnali-'+D+'.json')); c=np.array([x[0] for x in S['cross']]+[-9**9]); print(D,round(t[-1]/1000),'s, croci',len(c)-1)
    for th in(.002,.004,.006,.01):
        on=Q[:,0]>=th; e=t[on&~np.roll(on,1)]; e=[int(x) for i,x in enumerate(e) if i==0 or x-e[i-1]>600]; v=[x for x in e if (np.abs(x-c)<250).any()]; print('  quota',th,'su croce',len(v),'altrove',[x for x in e if x not in v][:25])
    for s in S['cross']: i=(t>=s[0]-60)&(t<=s[0]+200); print('   ',s[0],s[2],np.round(Q[i].max(0),4)) if i.any() else 0
