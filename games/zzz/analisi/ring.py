import json,numpy as np
D='schivata-1798808603'; fr=[json.loads(l) for l in open(D+'/frames.jsonl')]; st=json.load(open(D+'/meta.json'))['start_ms']
t=np.array([f['t_ms']-st for f in fr]); W,H=480,270
def rd(i): return np.fromfile(D+'/'+fr[i]['file'],np.uint8).reshape(H,W,3)[200:270,400:480].astype(int)
# centro: medio sui primi fotogrammi con anello pieno
im=np.mean([rd(i) for i in range(1000,1400,50)],0)[30:55,30:58]; r,g,b=im[...,0],im[...,1],im[...,2]
ye=(r>110)&(g>90)&(b<100)&(r-b>50); ys,xs=np.nonzero(ye); cx,cy=30+(xs.min()+xs.max())/2,30+(ys.min()+ys.max())/2; R=(xs.max()-xs.min()+ys.max()-ys.min())/4
print('centro',400+cx,200+cy,'raggio',R,'pixel',ye.sum())
Y,X=np.mgrid[:70,:80]; d=np.hypot(X-cx,Y-cy); ang=(np.degrees(np.arctan2(X-cx,-(Y-cy)))%360)
ring=(d>R-1.8)&(d<R+.8); cen=d<R-3.5
def st_(i):
    a=rd(i); r,g,b=a[...,0],a[...,1],a[...,2]; y=(r>110)&(g>90)&(b<100)&(r-b>50)
    arc=[int(round(100*y[ring&(ang>=k)&(ang<k+20)].mean())) for k in range(0,360,20)]
    return arc,int(y[cen].sum()),int(a[cen].max(1).max() if 0 else np.sort(a[cen].mean(1))[-15:].mean())
idx=lambda ms:min(len(t)-1,int(np.searchsorted(t,ms)))
print('pieno',st_(1000),'zero',st_(5600))
O=[json.loads(l) for l in open(D+'/owner.jsonl')]; P=[];p=0
for o in O:
    v=o['buttons']&16
    if v and not p: P.append(o['t_ms']-st)
    p=v
cue=np.array([c[0]+30 for c in json.load(open('/tmp/cue-'+D+'.json'))])
for ms in P:
    c=cue[cue<ms+100]; a=st_(idx(ms-60)); z=st_(idx(ms+2500))
    print(ms,'dal suono',int(ms-c.max()),'| prima',sum(a[0])//18,a[1],a[2],'| dopo',sum(z[0])//18,z[1],z[2])
# andamento: somma dell'anello ogni 2 s dove cambia
last=None
for ms in range(214000,439000,500):
    a=st_(idx(ms)); s=(sum(a[0])//18, a[1]>10)
    if last is None or abs(s[0]-last[0])>4 or s[1]!=last[1]: print(ms,s,a[2],*[min(9,x//10) for x in a[0]],sep=' '); last=s
