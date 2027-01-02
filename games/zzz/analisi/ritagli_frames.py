# immagini RGB di una sessione, una per volta, da frames.mkv o dai file .rgb
import os,subprocess,numpy as np
def frames(D,W,H,fr):
    n=W*H*3
    if os.path.exists(D+'/frames.mkv'):
        p=subprocess.Popen(['ffmpeg','-v','error','-threads','1','-i',D+'/frames.mkv','-f','rawvideo','-pix_fmt','rgb24','-'],stdout=subprocess.PIPE)
        for _ in fr:
            b=p.stdout.read(n)
            if len(b)<n: raise SystemExit(D+': video più corto di frames.jsonl')
            yield np.frombuffer(b,np.uint8).reshape(H,W,3)
    else:
        for f in fr: yield np.fromfile(D+'/'+f['file'],np.uint8).reshape(H,W,3)
