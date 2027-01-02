# posa.py sessione… : DB.8b, secondo indizio a schermo. Ritaglio attorno al nemico (trovato dalla sua barra verde), ultimi 3 istanti, confronto coi
# ritagli delle ALTRE sessioni (i più vicini, nessun addestramento): quanto anticipa un colpo e quanti allarmi falsi
import json,sys,os,subprocess,numpy as np
A='../zzz-analisi/'; LO,HI=180,480; S=[]
def frames(D,W,H,fr):
    n=W*H*3
    if os.path.exists(D+'/frames.mkv'):
        p=subprocess.Popen(['ffmpeg','-v','error','-threads','2','-i',D+'/frames.mkv','-f','rawvideo','-pix_fmt','rgb24','-'],stdout=subprocess.PIPE)
        for _ in fr: yield np.frombuffer(p.stdout.read(n),np.uint8).reshape(H,W,3)
    else:
        for f in fr: yield np.fromfile(D+'/'+f['file'],np.uint8).reshape(H,W,3)
def load(D):
    m=json.load(open(D+'/meta.json')); W,H,st=m['width'],m['height'],m['start_ms']; fr=[json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')]; fr=[f for f in fr if 'file' in f]; t=np.array([f['t_ms']-st for f in fr]); C=[];ok=[];pos=None
    for a in frames(D,W,H,fr):
        b=a[95:230,230:560].astype(np.int16); g=(b[...,1]>150)&(b[...,0]<150)&(b[...,2]<90); r=g.sum(1); y=int(r.argmax()); hit=r[y]>=10
        if hit: x=int(np.median(np.nonzero(g[y])[0])); pos=(y+95,x+230)
        ok.append(hit); y,x=pos or (150,420); y0=min(max(y-10,0),H-160); x0=min(max(x-110,0),W-160)
        C.append(a[y0:y0+160,x0:x0+160].mean(2).reshape(16,10,16,10).mean((1,3)))
    C=np.array(C,np.float32); i=np.arange(len(C)); F=np.concatenate([C[np.maximum(i-k,0)].reshape(len(C),-1) for k in(0,2,4)],1); F-=F.mean(1,keepdims=True); F/=np.linalg.norm(F,axis=1,keepdims=True)+1e-6
    s=json.load(open(A+'segnali-'+D+'.json')); h=np.array(s['hits']); cr=np.array([c[0] for c in s['cross']]+[-9999]); pr=np.array([p[0] for p in s.get('agent',[])]+[-9999]); dt=h[None]-t[:,None]
    y=((dt>LO)&(dt<HI)).any(1); amb=((dt>-250)&(dt<=LO)|(dt>=HI)&(dt<HI+120)).any(1)&~y; dirty=((t[:,None]-pr>0)&(t[:,None]-pr<1300)).any(1)   # dopo un tasto la scena è nostra
    un=np.array([x for x in h if not ((x-cr>0)&(x-cr<700)).any()]); print(D,'immagini',len(t),'barra vista',round(np.mean(ok),2),'colpi',len(h),'senza annuncio',len(un)); return D,t,F,y,amb|dirty,h,un
if __name__=='__main__':
    S=[load(D) for D in sys.argv[1:]]; P=[]
    for D,t,F,y,amb,h,un in S:
        o=[s for s in S if s[0]!=D]; X=np.concatenate([s[2][~s[4]] for s in o]); Y=np.concatenate([s[3][~s[4]] for s in o]); d=F@X.T; k=np.argsort(-d,1)[:,:15]; P.append(Y[k].mean(1))
    for th in(.3,.4,.5,.6,.7,.8):
        r=[]
        for (D,t,F,y,amb,h,un),p in zip(S,P):
            on=p>=th; on=on&np.roll(on,1); got=sum(((t>x-HI)&(t<x-LO)&on).any() for x in un); q=on&~y&~amb; f=0; last=-9e9
            for x in t[q]:
                if x-last>500: f+=1; last=x
            r.append((got,len(un),f,round(f/((~amb).sum()/19.4/60),1)))
        print('soglia',th,'(presi, colpi senza annuncio, falsi, falsi al minuto)',r)
    print('falsi a 0.5: istante, dal segnale precedente, al colpo seguente, dal colpo precedente')
    for (D,t,F,y,amb,h,un),p in zip(S,P):
        on=p>=.5; on=on&np.roll(on,1); cr=np.array([c[0] for c in json.load(open(A+'segnali-'+D+'.json'))['cross']]+[-99999]); last=-9e9; o=[]
        for x in t[on&~y&~amb]:
            if x-last>500: o.append((int(x),int(min((x-c for c in cr if c<=x),default=0)),int(min((z-x for z in h if z>x),default=-1)),int(min((x-z for z in h if z<x),default=-1)))); last=x
        print(D,o)
        lead=[int(x-t[on&(t>x-900)&(t<x)].min()) for x in un if (on&(t>x-900)&(t<x)).any()]; print('  anticipo primo scatto',sorted(lead))
