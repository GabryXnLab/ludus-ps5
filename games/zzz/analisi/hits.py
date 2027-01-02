import json,numpy as np,subprocess,os,re,bisect
D='schivata-1798810477'; st=json.load(open(D+'/meta.json'))['start_ms']; W,H=640,360
L=lambda p:[json.loads(l) for l in open(D+p)]
fr=L('/frames.jsonl'); hp=[];G=[];Rr=[];on=[]
for f in fr:
    t=f['t_ms']-st
    if not(50000<t<160000 or t>255000): continue
    m=np.memmap(D+'/'+f['file'],np.uint8,'r',shape=(H,W,3))
    b=m[15:22,84:168].astype(int); gr=(b[...,1]>150)&(b[...,2]<110)&(b[...,1]-b[...,2]>90); rd=(b[...,0]>130)&(b[...,1]<60)&(b[...,2]<70)
    hp.append((t,int(gr.any(0).sum()),int((rd.sum(0)>=2).sum())))
    s=m[313:333,612:638].astype(int).max(2); on.append((t,(s<45).mean()>.6 and (s>110).mean()>.02))
    a=np.asarray(m[40:300:2]).astype(np.int16); r,g,bl=a[...,0],a[...,1],a[...,2]
    for Q,mk in((G,(r>225)&(g>170)&(bl<170)&(r-bl>70)),(Rr,(r>215)&(g<140)&(bl<150)&(r-g>90))): Q.append((t,mk.sum(1).max()>110 and mk.sum(0).max()>45))
def runs(x,gap):
    o=[]
    for t,v in x:
        if v:
            if o and t-o[-1][1]<gap: o[-1][1]=t
            else: o.append([t,t])
    return o
hits=[a for a,b in runs([(t,g>5 and r>=3) for t,g,r in hp],400)]
gold=[a for a,_ in runs(G,300)]; red=[a for a,_ in runs(Rr,300)]; ass=[(a,b-a) for a,b in runs(on,150) if b-a<1500]
out=subprocess.run([os.path.expanduser('~/.cache/ludus-remoto/target-main/debug/ludus'),'sound','scan',os.path.expanduser('~/ludus-workspace/games/zzz/sounds/attacco_medio'),D],capture_output=True,text=True).stdout
cues=[(int(float(a))-st,float(s)) for a,s in re.findall(r'([\d.]+) ms\s+punteggio ([\d.]+)',out)]
print('suoni',cues); print('oro',gold); print('rosso',red); print('assist',ass); print('colpi',hits)
P=[];p=0
for o in L('/owner.jsonl'):
    b=o['buttons']
    for k,n in((32,'R1'),(16,'L1'),(1,'X')):
        if b&k and not p&k: P.append((o['t_ms']-st,n))
    p=b
P=[x for x in P if 50000<x[0]<160000 or x[0]>255000]
def last(S,t,w): 
    c=[t-s for s in S if 0<=t-s<=w]; return min(c) if c else None
C=[c for c,_ in cues]
def tab(name,T_):
    n=len(T_); s=[last(C,t,1500) is not None for t in T_]; f=[last(gold+red,t,1500) is not None for t in T_]
    print(name,'totale',n,'| suono',sum(s),'| croce',sum(f),'| almeno uno',sum(a or b for a,b in zip(s,f)),'| nessuno',sum(not(a or b) for a,b in zip(s,f)))
tab('colpi subiti',hits)
for n in('R1','L1','X'): tab(n,[t for t,k in P if k==n])
print('suoni seguiti da colpo entro 1,5 s',sum(any(0<h-c<1500 for h in hits) for c in C),'su',len(C))
json.dump(dict(hits=hits,cues=cues,gold=gold,red=red,assist=ass,press=P),open('/tmp/boss.json','w'))
