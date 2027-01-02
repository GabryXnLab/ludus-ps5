# laser_tutte.py [sessioni…] : la misura di laser.py su tutte le registrazioni, un filo, riprendibile. Per ogni immagine salva la quota di retta accesa di OGNI angolo (180 valori, 0-255):
# soglie, angoli e durata si scelgono dopo, senza rileggere le immagini. Le sessioni a 480×270 si ingrandiscono. Scrive ../zzz-analisi/angoli-<sessione>.npz
import json,sys,os,subprocess,numpy as np
A=np.deg2rad(np.arange(0,180,1.)); RHO=np.arange(-60,61,2); S=np.arange(-300,301,4); c,s=np.cos(A)[:,None,None],np.sin(A)[:,None,None]   # come in laser.py
X=np.rint(320+c*S-s*RHO[None,:,None]).astype(np.int32); Y=np.rint(230+s*S+c*RHO[None,:,None]).astype(np.int32); OK=(X>=4)&(X<636)&(Y>=45)&(Y<300)&(np.abs(S)>=24); L=OK.sum(2); I=np.where(OK,Y.clip(0,359)*640+X.clip(0,639),0).astype(np.int32)
def one(a):
    a=a.astype(np.int16)
    if not .25<(a[17:34,25:42].max(2)<40).mean()<.55: return None
    v=a[...,0]-a[...,1]; e=np.zeros(v.shape,bool)
    for ax in(0,1): e|=(v-np.maximum(np.roll(v,3,ax),np.roll(v,-3,ax)))>8
    e|=np.roll(e,1,0)|np.roll(e,1,1); e.flat[0]=False; return (e.ravel()[I].sum(2)/L).max(1)*255
for D in sys.argv[1:] or sorted(os.listdir('.')):
    o=f'../zzz-analisi/angoli-{D}.npz'
    if os.path.exists(o) or not os.path.exists(D+'/frames.jsonl'): continue
    m=json.load(open(D+'/meta.json')); fr=[json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')]; fr=[f for f in fr if 'file' in f]; t=np.array([f['t_ms']-m['start_ms'] for f in fr])
    W,H=m['width'],m['height']
    if os.path.exists(D+'/frames.mkv'): cmd=f'ffmpeg -v error -threads 1 -i {D}/frames.mkv -vf scale=640:360 -f rawvideo -pix_fmt rgb24 -'
    else: cmd=f'find {D}/frames -name "*.rgb" | sort | xargs cat | ffmpeg -v error -threads 1 -f rawvideo -pix_fmt rgb24 -s {W}x{H} -i - -vf scale=640:360 -f rawvideo -pix_fmt rgb24 -'
    p=subprocess.Popen(cmd,shell=True,stdout=subprocess.PIPE); V=[]; B=[]
    while len(b:=p.stdout.read(640*360*3))==640*360*3: q=one(np.frombuffer(b,np.uint8).reshape(360,640,3)); B.append(q is not None); V.append(np.zeros(180) if q is None else q)
    np.savez_compressed(o,t=t[:len(V)],V=np.rint(V).astype(np.uint8),B=np.array(B)); print(D,len(t),len(V),sum(B),flush=True)
