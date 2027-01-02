# finestre.py sessione da:a[,da:a…] [y0:y1:x0:x1] > finestre.npz : immagini a colori di una registrazione (ms dall'inizio), sola lettura. Serve a GUARDARE prima di misurare (DB.15).
import io,json,os,subprocess,sys,numpy as np
D=sys.argv[1]; R=[tuple(map(int,r.split(':'))) for r in sys.argv[2].split(',')]; y0,y1,x0,x1=map(int,sys.argv[3].split(':')) if len(sys.argv)>3 else (0,360,0,640)
m=json.load(open(D+'/meta.json')); W,H,st=m['width'],m['height'],m['start_ms']; fr=[json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')]; fr=[f for f in fr if 'file' in f]; n=W*H*3
want=[any(a<=f['t_ms']-st<=b for a,b in R) for f in fr]; T=[];X=[]
p=subprocess.Popen(['ffmpeg','-v','error','-threads','1','-i',D+'/frames.mkv','-f','rawvideo','-pix_fmt','rgb24','-'],stdout=subprocess.PIPE) if os.path.exists(D+'/frames.mkv') else None
for f,w in zip(fr,want):
    if p:
        b=p.stdout.read(n)
        if len(b)<n: raise SystemExit(D+': video più corto di frames.jsonl')
    elif w: b=open(D+'/'+f['file'],'rb').read()
    if w: T.append(f['t_ms']-st); X.append(np.frombuffer(b,np.uint8).reshape(H,W,3)[y0:y1,x0:x1])
if p: p.kill()
o=io.BytesIO(); np.savez_compressed(o,t=np.array(T),x=np.array(X)); sys.stdout.buffer.write(o.getvalue())
