# cieco.py cartella seme sessione:ms … : un foglio anonimo per caso (Cnn.jpg) e chiave.json, per il controllo a mano del giudice
import json,sys,random,numpy as np
from pathlib import Path
from PIL import Image
O=Path(sys.argv[1]); O.mkdir(exist_ok=True); c=sys.argv[3:]; random.Random(int(sys.argv[2])).shuffle(c); M={}; key={}
for n,e in enumerate(c,1):
    D,ms=e.rsplit(':',1); ms=int(ms)
    if D not in M:
        m=json.load(open(D+'/meta.json')); fr=[json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')]; fr=[f for f in fr if 'file' in f]; M[D]=(m['width'],m['height'],fr,np.array([f['t_ms']-m['start_ms'] for f in fr]))
    W,H,fr,t=M[D]; S=Image.new('RGB',(1600,1200))
    def im(d): return Image.frombytes('RGB',(W,H),open(D+'/'+fr[min(len(t)-1,int(np.searchsorted(t,ms+d)))]['file'],'rb').read()).resize((640,360))
    for i in range(8): S.paste(im(-200+220*i).crop((20,14,160,84)).resize((200,100),3),(i%8*200,0))
    for i in range(20): S.paste(im(-100+70*i).resize((400,225)).crop((0,0,400,220)),(i%4*400,100+i//4*220))
    S.save(O/f'C{n:02}.jpg',quality=80); key[f'C{n:02}']=e
json.dump(key,open(O/'chiave.json','w'))
